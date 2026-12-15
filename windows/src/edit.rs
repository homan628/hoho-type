//! Every TSF range access happens inside a synchronous edit session. The
//! unconfirmed text lives in the candidate window; TSF creates the default
//! composition for a single SetText only when a choice is committed.
use crate::candidate::CandidateWindow;
use crate::registration::ModuleLock;
use crate::tsf::keys::{
    conversion_shortcut, conversion_span, delete_units, dispatch, protected_control,
    sensitive_scope, CONVERSION_LIMIT,
};
use hoho_core::{Answer, Engine, KeyEvent, Mode, Session};
use std::cell::{Cell, RefCell};
use std::mem::ManuallyDrop;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::ptr::null;
use std::rc::{Rc, Weak};
use windows::Win32::Foundation::{E_ACCESSDENIED, E_FAIL, RECT};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Input::KeyboardAndMouse::GetFocus;
use windows::Win32::UI::TextServices::*;
use windows::Win32::UI::WindowsAndMessaging::{GetClassNameW, GetWindowLongPtrW, GWL_STYLE};
use windows_core::{implement, IUnknown, Interface, Ref, Result, BOOL, GUID};

// Empty or disabled text stores, including many protected input fields, must
// not be read or shown in the candidate window.
pub(crate) fn unavailable(context: &ITfContext) -> bool {
    unsafe {
        let Ok(status) = context.GetStatus() else {
            return true;
        };
        if status.dwDynamicFlags & (TF_SD_READONLY | TF_SD_LOADING) != 0 {
            return true;
        }
        let hwnd = GetFocus();
        if !hwnd.is_invalid() {
            let mut class = [0u16; 256];
            let len = GetClassNameW(hwnd, &mut class);
            if len > 0
                && protected_control(
                    &String::from_utf16_lossy(&class[..len as usize]),
                    GetWindowLongPtrW(hwnd, GWL_STYLE) as i32,
                )
            {
                return true;
            }
        }
        let Ok(manager) = context.cast::<ITfCompartmentMgr>() else {
            return false;
        };
        let set = |guid: &GUID| {
            manager
                .GetCompartment(guid)
                .and_then(|c| c.GetValue())
                .is_ok_and(|v| i32::try_from(&v).is_ok_and(|i| i != 0))
        };
        set(&GUID_COMPARTMENT_KEYBOARD_DISABLED) || set(&GUID_COMPARTMENT_EMPTYCONTEXT)
    }
}

fn protected(context: &ITfContext, ec: u32, selection: &ITfRange) -> bool {
    unsafe {
        let scope = context
            .GetAppProperty(&GUID_PROP_INPUTSCOPE)
            .and_then(|p| p.GetValue(ec, selection))
            .and_then(|v| IUnknown::try_from(&v))
            .and_then(|v| v.cast::<ITfInputScope>());
        // A normal desktop text store need not advertise an input scope.
        let scope = match scope {
            Ok(scope) => scope,
            Err(error) => return error.code() == E_ACCESSDENIED,
        };
        let mut entries = std::ptr::null_mut();
        let mut len = 0;
        if scope.GetInputScopes(&mut entries, &mut len).is_err() {
            return true;
        }
        if entries.is_null() {
            return len != 0;
        }
        // GetInputScopes returns a COM task-allocator array owned by the caller.
        let skip = len > 256
            || std::slice::from_raw_parts(entries, len as usize)
                .iter()
                .any(|s| sensitive_scope(s.0));
        CoTaskMemFree(Some(entries.cast()));
        skip
    }
}

fn selection(context: &ITfContext, ec: u32) -> Result<ITfRange> {
    let mut result = [TF_SELECTION::default()];
    let mut count = 0;
    unsafe {
        let status = context.GetSelection(ec, TF_DEFAULT_SELECTION, &mut result, &mut count);
        let range = ManuallyDrop::take(&mut result[0].range);
        status?;
        if count != 1 || result[0].style.fInterimChar.as_bool() {
            return Err(TF_E_NOSELECTION.into());
        }
        range.ok_or_else(|| TF_E_NOSELECTION.into())
    }
}

fn before_caret(range: &ITfRange, ec: u32) -> Result<String> {
    // The engine uses at most 64 Unicode scalars.
    let mut buf = [0u16; 128];
    let mut read = 0;
    unsafe {
        let before = range.Clone()?;
        before.Collapse(ec, TF_ANCHOR_START)?;
        let mut moved = 0;
        before.ShiftStart(ec, -(buf.len() as i32), &mut moved, null())?;
        before.GetText(ec, 0, &mut buf, &mut read)?;
    }
    let text = buf.get(..read as usize).ok_or(E_FAIL)?;
    Ok(String::from_utf16_lossy(text))
}

fn caret_rect(ctx: &ITfContext, ec: u32, range: &ITfRange) -> Result<RECT> {
    unsafe {
        let view = ctx.GetActiveView()?;
        let caret = range.Clone()?;
        caret.Collapse(ec, TF_ANCHOR_START)?;
        let mut rect = RECT::default();
        let mut clipped = BOOL::default();
        view.GetTextExt(ec, &caret, &mut rect, &mut clipped)?;
        Ok(rect)
    }
}

fn replace(
    ctx: &ITfContext,
    ec: u32,
    range: &ITfRange,
    before: Option<&str>,
    answer: &Answer,
) -> Result<()> {
    unsafe {
        if answer.delete_before != 0 {
            // Never apply a pending undo or spacing correction to a selection.
            if !range.IsEmpty(ec)?.as_bool() {
                return Err(TF_E_INVALIDPOS.into());
            }
            let amount = before
                .and_then(|s| delete_units(s, answer.delete_before))
                .ok_or(TF_E_INVALIDPOS)?;
            let mut moved = 0;
            range.ShiftStart(ec, -amount, &mut moved, null())?;
            if moved.unsigned_abs() != amount as u32 {
                return Err(TF_E_INVALIDPOS.into());
            }
        }
    }
    write_text(ctx, ec, range, &answer.commit, false)
}

fn write_text(
    ctx: &ITfContext,
    ec: u32,
    range: &ITfRange,
    text: &str,
    keep_selection: bool,
) -> Result<()> {
    let data: Vec<u16> = text.encode_utf16().collect();
    unsafe {
        range.SetText(ec, 0, &data)?;
        // Once SetText has succeeded we must not dispatch the original key a
        // second time, even if the store sets its own caret and refuses ours.
        if keep_selection || range.Collapse(ec, TF_ANCHOR_END).is_ok() {
            let mut position = TF_SELECTION {
                range: ManuallyDrop::new(Some(range.clone())),
                style: TF_SELECTIONSTYLE {
                    ase: TF_AE_NONE,
                    fInterimChar: false.into(),
                },
            };
            let _ = ctx.SetSelection(ec, std::slice::from_ref(&position));
            ManuallyDrop::drop(&mut position.range);
        }
    }
    Ok(())
}

struct Anchor {
    context: ITfContext,
    range: ITfRange,
}

impl Anchor {
    fn matches(&self, ctx: &ITfContext, ec: u32, range: &ITfRange) -> bool {
        unsafe {
            self.context == *ctx
                && self
                    .range
                    .IsEqualStart(ec, range, TF_ANCHOR_START)
                    .is_ok_and(BOOL::as_bool)
                && self
                    .range
                    .IsEqualEnd(ec, range, TF_ANCHOR_END)
                    .is_ok_and(BOOL::as_bool)
        }
    }
}

// TSF can move the caret without sending a key (e.g. mouse selection).
// The sink uses a weak reference: retaining the host and the service on
// both sides would keep the DLL loaded indefinitely.
#[implement(ITfTextEditSink)]
struct CaretSink {
    input: Weak<RefCell<Input>>,
    _lock: ModuleLock,
}

impl ITfTextEditSink_Impl for CaretSink_Impl {
    fn OnEndEdit(&self, ctx: Ref<ITfContext>, ec: u32, changes: Ref<ITfEditRecord>) -> Result<()> {
        let (Some(input), Some(ctx), Some(changes)) =
            (self.input.upgrade(), ctx.as_ref(), changes.as_ref())
        else {
            return Ok(());
        };
        if !unsafe { changes.GetSelectionStatus()? }.as_bool() {
            return Ok(());
        }
        if let Ok(mut state) = input.try_borrow_mut() {
            if state
                .anchor
                .as_ref()
                .is_some_and(|a| !selection(ctx, ec).is_ok_and(|s| a.matches(ctx, ec, &s)))
            {
                // Keep the subscription until TSF has returned from this callback.
                state.clear_selection();
            }
        }
        Ok(())
    }
}

struct Watch {
    source: ITfSource,
    cookie: u32,
}

impl Watch {
    fn attach(ctx: &ITfContext, input: Weak<RefCell<Input>>) -> Result<Self> {
        let source: ITfSource = ctx.cast()?;
        let sink: ITfTextEditSink = CaretSink {
            input,
            _lock: ModuleLock::default(),
        }
        .into();
        let cookie = unsafe { source.AdviseSink(&ITfTextEditSink::IID, &sink)? };
        Ok(Self { source, cookie })
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        unsafe {
            let _ = self.source.UnadviseSink(self.cookie);
        }
    }
}

pub(crate) struct Input {
    engine: Engine,
    session: Session,
    window: CandidateWindow,
    anchor: Option<Anchor>,
    watch: Option<Watch>,
}

impl Input {
    pub(crate) fn new(mut engine: Engine) -> Self {
        let session = Session::new(&mut engine, Mode::Mixed);
        Self {
            engine,
            session,
            window: CandidateWindow::default(),
            anchor: None,
            watch: None,
        }
    }

    pub(crate) fn interested(&self, event: &KeyEvent<'_>) -> bool {
        crate::tsf::keys::should_dispatch(event, self.composing(), &self.engine)
    }

    fn composing(&self) -> bool {
        self.anchor.is_some()
    }

    pub(crate) fn cancel(&mut self) {
        self.clear_selection();
        self.watch = None;
    }

    fn clear_selection(&mut self) {
        self.session.finish(&mut self.engine, 0);
        self.anchor = None;
        self.window.hide();
    }

    fn apply(&mut self, ctx: &ITfContext, ec: u32, stroke: KeyEvent<'static>) -> Result<bool> {
        let range = selection(ctx, ec)?;
        if protected(ctx, ec, &range) {
            self.cancel();
            return Ok(false);
        }
        if self
            .anchor
            .as_ref()
            .is_some_and(|a| !a.matches(ctx, ec, &range))
        {
            self.cancel();
        }
        if conversion_shortcut(&stroke) && !self.composing() {
            // Work entirely inside the current synchronous read-write
            // edit session. Do not cache host text between keystrokes.
            self.session.finish(&mut self.engine, stroke.time_ms);
            let selected = !unsafe { range.IsEmpty(ec)? }.as_bool();
            let target = unsafe { range.Clone()? };
            let mut buf = vec![0u16; CONVERSION_LIMIT + 1];
            let mut moved = 0;
            let mut read = 0;
            unsafe {
                if !selected {
                    target.ShiftStart(ec, -(buf.len() as i32), &mut moved, null())?;
                }
                let scan = target.Clone()?;
                scan.GetText(ec, TF_TF_MOVESTART, &mut buf, &mut read)?;
                if !scan.IsEmpty(ec)?.as_bool() || (!selected && moved.unsigned_abs() != read) {
                    return Ok(false);
                }
            }
            let Some((skip, original)) = buf
                .get(..read as usize)
                .and_then(|s| conversion_span(s, selected))
            else {
                return Ok(false);
            };
            if skip > 0 {
                unsafe { target.ShiftStart(ec, skip as i32, &mut moved, null())? };
                if moved != skip as i32 {
                    return Ok(false);
                }
            }
            if protected(ctx, ec, &target) {
                return Ok(false);
            }
            let Some(converted) = self.engine.lexicon().toggle_chinese(&original) else {
                return Ok(false);
            };
            write_text(ctx, ec, &target, &converted, selected)?;
            return Ok(true);
        }
        let before = if self.engine.direct_english() || stroke.caps_lock {
            None
        } else if unsafe { range.IsEmpty(ec)? }.as_bool() {
            before_caret(&range, ec).ok()
        } else {
            // A non-empty selection cannot be part of an earlier commit.
            Some(String::new())
        };
        let event = KeyEvent {
            before_caret: before.as_deref(),
            ..stroke
        };
        let answer = dispatch(&mut self.session, &mut self.engine, &event);
        let writes = !answer.commit.is_empty() || answer.delete_before > 0;
        if writes {
            replace(ctx, ec, &range, before.as_deref(), &answer)?;
        }
        if answer.preedit.is_some() || !answer.candidates.is_empty() {
            let caret = caret_rect(ctx, ec, &range).unwrap_or_default();
            if let Err(error) = self.window.update(&answer, caret) {
                self.cancel();
                if !writes {
                    return Err(error);
                }
            } else {
                self.anchor = Some(Anchor {
                    context: ctx.clone(),
                    range,
                });
            }
        } else {
            self.anchor = None;
            self.window.hide();
        }
        Ok(answer.handled)
    }
}

#[implement(ITfEditSession)]
struct Edit {
    ctx: ITfContext,
    input: Rc<RefCell<Input>>,
    stroke: KeyEvent<'static>,
    handled: Rc<Cell<bool>>,
    _lock: ModuleLock,
}

impl ITfEditSession_Impl for Edit_Impl {
    fn DoEditSession(&self, ec: u32) -> Result<()> {
        catch_unwind(AssertUnwindSafe(|| {
            let mut input = self.input.try_borrow_mut().map_err(|_| TF_E_LOCKED)?;
            self.handled.set(input.apply(&self.ctx, ec, self.stroke)?);
            Ok(())
        }))
        .unwrap_or_else(|_| Err(E_FAIL.into()))
    }
}

pub(crate) fn process(
    ctx: &ITfContext,
    client_id: u32,
    input: Rc<RefCell<Input>>,
    stroke: KeyEvent<'static>,
) -> Result<bool> {
    let handled = Rc::new(Cell::new(false));
    let edit: ITfEditSession = Edit {
        ctx: ctx.clone(),
        input: input.clone(),
        stroke,
        handled: handled.clone(),
        _lock: ModuleLock::default(),
    }
    .into();
    unsafe {
        ctx.RequestEditSession(client_id, &edit, TF_ES_SYNC | TF_ES_READWRITE)?
            .ok()?;
    }
    if let Ok(mut state) = input.try_borrow_mut() {
        if state.composing() {
            if state.watch.is_none() {
                // Some hosts do not offer a sink. Anchor::matches is always
                // checked before the next key, so this is just UI cleanup.
                state.watch = Watch::attach(ctx, Rc::downgrade(&input)).ok();
            }
        } else {
            state.watch = None;
        }
    }
    Ok(handled.get())
}
