//! One TSF text service instance per host thread. This adapter only sees
//! keystrokes offered by the active text store; no system-wide keyboard hook.
pub(crate) mod keys;

use crate::edit::{self, Input};
use crate::registration::ModuleLock;
use hoho_core::{Key, KeyEvent};
use std::cell::RefCell;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};
use windows::Win32::Foundation::{E_FAIL, LPARAM, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyboardState, ToUnicode};
use windows::Win32::UI::TextServices::*;
use windows_core::{implement, IUnknownImpl, Interface, Ref, Result, BOOL, GUID};

pub(crate) fn create_service() -> Result<ITfTextInputProcessor> {
    let service: ITfTextInputProcessorEx = Service {
        active: RefCell::new(None),
        _lock: ModuleLock::default(),
    }
    .into();
    service.cast()
}

struct Active {
    id: u32,
    manager: ITfKeystrokeMgr,
    source: ITfSource,
    document_cookie: u32,
    focus_cookie: Option<u32>,
    input: Rc<RefCell<Input>>,
}

impl Drop for Active {
    fn drop(&mut self) {
        unsafe {
            let _ = self.manager.UnadviseKeyEventSink(self.id);
            let _ = self.source.UnadviseSink(self.document_cookie);
            if let Some(cookie) = self.focus_cookie {
                let _ = self.source.UnadviseSink(cookie);
            }
        }
    }
}

#[implement(
    ITfTextInputProcessorEx,
    ITfKeyEventSink,
    ITfThreadMgrEventSink,
    ITfThreadFocusSink
)]
struct Service {
    active: RefCell<Option<Active>>,
    _lock: ModuleLock,
}

impl Service_Impl {
    fn detach(&self) -> Result<()> {
        // Never hold a borrow across Unadvise: TSF may synchronously call back.
        let previous = self
            .active
            .try_borrow_mut()
            .map_err(|_| TF_E_LOCKED)?
            .take();
        drop(previous);
        Ok(())
    }

    fn activate(&self, manager: Ref<'_, ITfThreadMgr>, id: u32, flags: u32) -> Result<()> {
        self.detach()?;
        let thread = manager.ok()?;
        // Some hosts call Activate instead of ActivateEx and expose secure
        // mode only through the thread manager.
        let thread_flags = thread
            .cast::<ITfThreadMgrEx>()
            .and_then(|ex| unsafe { ex.GetActiveFlags() })
            .unwrap_or(0);
        if (flags | thread_flags) & (TF_TMAE_SECUREMODE | TF_TMAE_UIELEMENTENABLEDONLY) != 0 {
            return Ok(());
        }
        let keys: ITfKeystrokeMgr = thread.cast()?;
        let source: ITfSource = thread.cast()?;
        let input = Rc::new(RefCell::new(Input::new(crate::open_engine()?)));
        let sink: ITfKeyEventSink = self.to_interface();
        let docs: ITfThreadMgrEventSink = self.to_interface();
        let focus: ITfThreadFocusSink = self.to_interface();
        unsafe {
            let document_cookie = source.AdviseSink(&ITfThreadMgrEventSink::IID, &docs)?;
            let focus_cookie = source.AdviseSink(&ITfThreadFocusSink::IID, &focus).ok();
            if let Err(error) = keys.AdviseKeyEventSink(id, &sink, true) {
                let _ = source.UnadviseSink(document_cookie);
                if let Some(cookie) = focus_cookie {
                    let _ = source.UnadviseSink(cookie);
                }
                return Err(error);
            }
            let active = Active {
                id,
                manager: keys,
                source,
                document_cookie,
                focus_cookie,
                input,
            };
            *self.active.try_borrow_mut().map_err(|_| TF_E_LOCKED)? = Some(active);
        }
        Ok(())
    }

    fn current(&self) -> Option<(u32, Rc<RefCell<Input>>)> {
        let active = self.active.try_borrow().ok()?;
        active
            .as_ref()
            .map(|binding| (binding.id, binding.input.clone()))
    }

    fn cancel(&self) {
        if let Some((_, input)) = self.current() {
            if let Ok(mut state) = input.try_borrow_mut() {
                state.cancel();
            }
        }
    }

    fn stroke(
        &self,
        context: Ref<'_, ITfContext>,
        w: WPARAM,
        l: LPARAM,
        up: bool,
        test: bool,
    ) -> bool {
        let (Some(context), Some((id, input))) = (context.as_ref(), self.current()) else {
            return false;
        };
        let Some(event) = translate(w, l, up) else {
            return false;
        };
        let Ok(state) = input.try_borrow() else {
            return false;
        };
        if !state.interested(&event) {
            return false;
        }
        drop(state);
        if edit::unavailable(context) {
            self.cancel();
            return false;
        }
        if keys::conversion_shortcut(&event) && l.0 & (1 << 30) != 0 {
            // Holding the key must not repeatedly convert the same message.
            return true;
        }
        if test {
            // Test messages can be repeated without an actual keystroke.
            return true;
        }
        match edit::process(context, id, input, event) {
            Ok(eaten) => eaten,
            Err(_) => {
                // A refused lock is not a successful commit. Let the host
                // process this key and drop the stale selection anchor.
                self.cancel();
                false
            }
        }
    }

    fn key(
        &self,
        context: Ref<'_, ITfContext>,
        w: WPARAM,
        l: LPARAM,
        up: bool,
        test: bool,
    ) -> BOOL {
        catch_unwind(AssertUnwindSafe(|| self.stroke(context, w, l, up, test)))
            .unwrap_or(false)
            .into()
    }
}

fn translate(w: WPARAM, l: LPARAM, up: bool) -> Option<KeyEvent<'static>> {
    let vk = u32::try_from(w.0).ok().filter(|v| *v <= 255)?;
    if !keys::consider(vk, up, l.0 & (1 << 30) != 0) {
        return None;
    }
    let scan = ((l.0 >> 16) & 0xff) as u32;
    let mut state = [0u8; 256];
    unsafe { GetKeyboardState(&mut state).ok()? };
    let pressed = |v: usize| state[v] & 0x80 != 0;
    let control = pressed(0x11);
    let option = pressed(0x12);
    let command = pressed(0x5b) || pressed(0x5c);
    let caps_lock = state[0x14] & 1 != 0;
    let shift = pressed(0x10);
    let text = if !up && !option && !command {
        // Control shortcuts are named by the underlying printable key.
        for v in [0x11, 0xa2, 0xa3] {
            state[v] = 0;
        }
        let mut text = [0u16; 4];
        // Flag 4 leaves the host's pending dead key unchanged (Windows 10 1607+).
        let len = unsafe { ToUnicode(vk, scan, Some(&state), &mut text, 4) };
        (len == 1).then(|| char::from_u32(text[0] as u32)).flatten()
    } else {
        None
    };
    let key = keys::decode(vk, scan, text);
    let time_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_millis() as u64;
    Some(KeyEvent {
        key,
        shift,
        control,
        option,
        command,
        caps_lock,
        time_ms,
        release: if key == Key::CapsLock { !caps_lock } else { up },
        before_caret: None,
    })
}

impl ITfTextInputProcessor_Impl for Service_Impl {
    fn Activate(&self, manager: Ref<ITfThreadMgr>, id: u32) -> Result<()> {
        self.ActivateEx(manager, id, 0)
    }

    fn Deactivate(&self) -> Result<()> {
        catch_unwind(AssertUnwindSafe(|| self.detach())).unwrap_or_else(|_| Err(E_FAIL.into()))
    }
}

impl ITfTextInputProcessorEx_Impl for Service_Impl {
    fn ActivateEx(&self, manager: Ref<ITfThreadMgr>, id: u32, flags: u32) -> Result<()> {
        catch_unwind(AssertUnwindSafe(|| self.activate(manager, id, flags)))
            .unwrap_or_else(|_| Err(E_FAIL.into()))
    }
}

impl ITfKeyEventSink_Impl for Service_Impl {
    fn OnSetFocus(&self, foreground: BOOL) -> Result<()> {
        if !foreground.as_bool() {
            self.cancel()
        }
        Ok(())
    }

    fn OnTestKeyDown(&self, ctx: Ref<ITfContext>, w: WPARAM, l: LPARAM) -> Result<BOOL> {
        Ok(self.key(ctx, w, l, false, true))
    }

    fn OnTestKeyUp(&self, ctx: Ref<ITfContext>, w: WPARAM, l: LPARAM) -> Result<BOOL> {
        Ok(self.key(ctx, w, l, true, true))
    }

    fn OnKeyDown(&self, ctx: Ref<ITfContext>, w: WPARAM, l: LPARAM) -> Result<BOOL> {
        Ok(self.key(ctx, w, l, false, false))
    }

    fn OnKeyUp(&self, ctx: Ref<ITfContext>, w: WPARAM, l: LPARAM) -> Result<BOOL> {
        Ok(self.key(ctx, w, l, true, false))
    }

    fn OnPreservedKey(&self, _: Ref<ITfContext>, _: *const GUID) -> Result<BOOL> {
        Ok(false.into())
    }
}

impl ITfThreadFocusSink_Impl for Service_Impl {
    fn OnSetThreadFocus(&self) -> Result<()> {
        Ok(())
    }
    fn OnKillThreadFocus(&self) -> Result<()> {
        self.cancel();
        Ok(())
    }
}

impl ITfThreadMgrEventSink_Impl for Service_Impl {
    fn OnInitDocumentMgr(&self, _: Ref<ITfDocumentMgr>) -> Result<()> {
        Ok(())
    }
    fn OnUninitDocumentMgr(&self, _: Ref<ITfDocumentMgr>) -> Result<()> {
        Ok(())
    }
    fn OnSetFocus(&self, _: Ref<ITfDocumentMgr>, _: Ref<ITfDocumentMgr>) -> Result<()> {
        self.cancel();
        Ok(())
    }
    fn OnPushContext(&self, _: Ref<ITfContext>) -> Result<()> {
        self.cancel();
        Ok(())
    }
    fn OnPopContext(&self, _: Ref<ITfContext>) -> Result<()> {
        self.cancel();
        Ok(())
    }
}
