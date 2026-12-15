//! The C interface of the hoho type engine: the functions declared in
//! `include/hoho.h`, and nothing else.
//!
//! This is the only crate that hands out and takes back raw pointers. Every
//! `unsafe` block says why it is sound, given what the header asks of the
//! caller. Nothing here panics across the boundary: a panic inside the
//! engine is caught and the call answers as if it had done nothing.

#![deny(unsafe_op_in_unsafe_fn)]
#![warn(missing_docs)]

use std::ffi::{c_char, CStr, CString};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};

use hoho_core::{Engine, Key, KeyEvent, Mode, Session};

/// `HOHO_MODE_ENGLISH`.
pub const HOHO_MODE_ENGLISH: u32 = 2;

const FLAG_SHIFT: u32 = 1;
const FLAG_CONTROL: u32 = 2;
const FLAG_OPTION: u32 = 4;
const FLAG_COMMAND: u32 = 8;
const FLAG_CAPS_LOCK: u32 = 16;
const FLAG_RELEASE: u32 = 32;

/// An engine handle. The engine is shared with its sessions, so a session
/// that outlives `hoho_engine_close` still has an engine to talk to.
pub struct HohoEngine {
    shared: Arc<Mutex<Engine>>,
}

/// A session handle: the typing state and the last answer.
pub struct HohoSession {
    shared: Arc<Mutex<Engine>>,
    session: Session,
    answer: CString,
}

/// `HohoKeyEvent` of the header.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct HohoKeyEvent {
    /// `HOHO_KEY_*`.
    pub key: u32,
    /// The Unicode scalar a printing key types.
    pub character: u32,
    /// `HOHO_FLAG_*`.
    pub flags: u32,
    /// Milliseconds since 1970.
    pub time_ms: u64,
    /// The text before the caret, or NULL.
    pub before_caret: *const c_char,
}

fn lock(shared: &Mutex<Engine>) -> MutexGuard<'_, Engine> {
    // A panic while the lock was held is caught at the boundary; the
    // engine's own data stays consistent enough to go on.
    shared
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The text of a C string argument. `None` for NULL; bytes that are not
/// UTF-8 are replaced, never an error.
///
/// # Safety
/// `pointer` is NULL or points to bytes that end with a zero byte and stay
/// valid for the call.
unsafe fn text_of(pointer: *const c_char) -> Option<String> {
    if pointer.is_null() {
        return None;
    }
    // SAFETY: not NULL, and the header requires a string that ends with a
    // zero byte and is not changed during the call.
    let bytes = unsafe { CStr::from_ptr(pointer) }.to_bytes();
    Some(String::from_utf8_lossy(bytes).into_owned())
}

/// A C string for `text`; a zero byte inside ends it there.
fn c_string(text: String) -> CString {
    let mut bytes = text.into_bytes();
    if let Some(end) = bytes.iter().position(|b| *b == 0) {
        bytes.truncate(end);
    }
    CString::new(bytes).unwrap_or_default()
}

fn key_of(key: u32, character: u32) -> Key {
    match key {
        0 => char::from_u32(character)
            .filter(|c| !c.is_control())
            .map_or(Key::Other, Key::Character),
        1 => Key::Space,
        2 => Key::Return,
        3 => Key::Backspace,
        4 => Key::Escape,
        5 => Key::Tab,
        6 => Key::Up,
        7 => Key::Down,
        8 => Key::Left,
        9 => Key::Right,
        10 => Key::PageUp,
        11 => Key::PageDown,
        12 => Key::Delete,
        13 => Key::Home,
        14 => Key::End,
        20 => Key::LeftShift,
        21 => Key::RightShift,
        22 => Key::CapsLock,
        23 => Key::OtherModifier,
        24 => Key::UnspecifiedShift,
        _ => Key::Other,
    }
}

fn mode_of(mode: u32) -> Mode {
    match mode {
        HOHO_MODE_ENGLISH => Mode::English,
        _ => Mode::Mixed,
    }
}

/// Opens the dictionaries in `dict_dir` and the user's files in `user_dir`.
///
/// # Safety
/// `dict_dir` and `user_dir` are NULL or strings that end with a zero byte.
/// `error_out` is NULL or points to a `char *` that may be written.
#[no_mangle]
pub unsafe extern "C" fn hoho_engine_open(
    dict_dir: *const c_char,
    user_dir: *const c_char,
    error_out: *mut *mut c_char,
) -> *mut HohoEngine {
    // SAFETY: the caller's promise about the two strings is passed on.
    let (dict_dir, user_dir) = unsafe { (text_of(dict_dir), text_of(user_dir)) };
    let opened = catch_unwind(|| {
        let (Some(dict_dir), Some(user_dir)) = (dict_dir, user_dir) else {
            return Err("dict_dir and user_dir must not be NULL".to_owned());
        };
        Engine::open(&PathBuf::from(dict_dir), &PathBuf::from(user_dir)).map_err(|e| e.to_string())
    })
    .unwrap_or_else(|_| Err("the engine failed while opening".to_owned()));
    match opened {
        Ok(engine) => Box::into_raw(Box::new(HohoEngine {
            shared: Arc::new(Mutex::new(engine)),
        })),
        Err(message) => {
            if !error_out.is_null() {
                // SAFETY: not NULL, and the header requires it to point to
                // a `char *` the engine may set.
                unsafe { *error_out = c_string(message).into_raw() };
            }
            std::ptr::null_mut()
        }
    }
}

/// The engine behind a handle, or `None` for NULL.
///
/// # Safety
/// `engine` is NULL or a handle from `hoho_engine_open` that was not closed.
unsafe fn engine_of<'a>(engine: *mut HohoEngine) -> Option<&'a HohoEngine> {
    // SAFETY: a handle that is not NULL came from `Box::into_raw` in
    // `hoho_engine_open` and, as the header requires, was not closed yet.
    unsafe { engine.as_ref() }
}

/// Writes pending learning to disk.
///
/// # Safety
/// `engine` is NULL or a handle from `hoho_engine_open` that was not closed.
#[no_mangle]
pub unsafe extern "C" fn hoho_engine_flush(engine: *mut HohoEngine) {
    // SAFETY: the caller's promise is the one `engine_of` needs.
    if let Some(engine) = unsafe { engine_of(engine) } {
        let _ = catch_unwind(AssertUnwindSafe(|| lock(&engine.shared).flush()));
    }
}

/// Flushes and frees the engine handle.
///
/// # Safety
/// `engine` is NULL or a handle from `hoho_engine_open` that was not closed;
/// it is not used again.
#[no_mangle]
pub unsafe extern "C" fn hoho_engine_close(engine: *mut HohoEngine) {
    if engine.is_null() {
        return;
    }
    // SAFETY: the handle came from `Box::into_raw` in `hoho_engine_open`
    // and the caller gives it up with this call.
    let engine = unsafe { Box::from_raw(engine) };
    let _ = catch_unwind(AssertUnwindSafe(|| lock(&engine.shared).flush()));
}

/// Frees a string the engine returned.
///
/// # Safety
/// `string` is NULL or a string returned by `hoho_engine_open` (through
/// `error_out`), `hoho_engine_settings`, `hoho_engine_preferences`, or `hoho_engine_codes`,
/// not freed before.
#[no_mangle]
pub unsafe extern "C" fn hoho_string_free(string: *mut c_char) {
    if !string.is_null() {
        // SAFETY: the string came from `CString::into_raw` in this crate
        // and is freed once.
        drop(unsafe { CString::from_raw(string) });
    }
}

/// The settings as a JSON object.
///
/// # Safety
/// `engine` is NULL or a handle from `hoho_engine_open` that was not closed.
#[no_mangle]
pub unsafe extern "C" fn hoho_engine_settings(engine: *mut HohoEngine) -> *mut c_char {
    // SAFETY: the caller's promise is the one `engine_of` needs.
    let Some(engine) = (unsafe { engine_of(engine) }) else {
        return std::ptr::null_mut();
    };
    match catch_unwind(AssertUnwindSafe(|| lock(&engine.shared).settings_json())) {
        Ok(json) => c_string(json).into_raw(),
        Err(_) => std::ptr::null_mut(),
    }
}

/// Changes settings; returns 1 when they were accepted.
///
/// # Safety
/// `engine` is NULL or a handle from `hoho_engine_open` that was not closed.
/// `json` is NULL or a string that ends with a zero byte.
#[no_mangle]
pub unsafe extern "C" fn hoho_engine_set_settings(
    engine: *mut HohoEngine,
    json: *const c_char,
) -> i32 {
    // SAFETY: the caller's promises are the ones the two helpers need.
    let (engine, json) = unsafe { (engine_of(engine), text_of(json)) };
    let (Some(engine), Some(json)) = (engine, json) else {
        return 0;
    };
    let accepted = catch_unwind(AssertUnwindSafe(|| {
        lock(&engine.shared).set_settings_json(&json).is_ok()
    }));
    i32::from(accepted.unwrap_or(false))
}

/// Explicit preference edits and lookups must not target another spelling
/// by replacing invalid UTF-8.
///
/// # Safety
/// `pointer` is NULL or points to a string terminated by a zero byte.
unsafe fn strict_text(pointer: *const c_char) -> Option<String> {
    if pointer.is_null() {
        return None;
    }
    // SAFETY: the caller guarantees a readable nul-terminated string.
    unsafe { CStr::from_ptr(pointer) }
        .to_str()
        .ok()
        .map(str::to_owned)
}

/// Toggle the script of completed Chinese text. Returns NULL when there
/// is nothing to change. Free a non-NULL result with hoho_string_free.
///
/// # Safety
/// `engine` is NULL or an open engine. `text` is NULL or nul-terminated.
#[no_mangle]
pub unsafe extern "C" fn hoho_engine_toggle_chinese(
    engine: *mut HohoEngine,
    text: *const c_char,
) -> *mut c_char {
    // SAFETY: the caller promises a valid handle and string, or NULL.
    let (Some(engine), Some(text)) = (unsafe { (engine_of(engine), strict_text(text)) }) else {
        return std::ptr::null_mut();
    };
    catch_unwind(AssertUnwindSafe(|| {
        lock(&engine.shared)
            .lexicon()
            .toggle_chinese(&text)
            .map(|s| c_string(s).into_raw())
            .unwrap_or(std::ptr::null_mut())
    }))
    .unwrap_or(std::ptr::null_mut())
}

/// Input codes for the given dictionary spelling, as a JSON array.
/// Free the result with `hoho_string_free`.
///
/// # Safety
/// `engine` is NULL or an open engine. `text` is NULL or nul-terminated.
#[no_mangle]
pub unsafe extern "C" fn hoho_engine_codes(
    engine: *mut HohoEngine,
    text: *const c_char,
) -> *mut c_char {
    // SAFETY: the caller promises a valid handle and string, or NULL.
    let (Some(engine), Some(text)) = (unsafe { (engine_of(engine), strict_text(text)) }) else {
        return std::ptr::null_mut();
    };
    catch_unwind(AssertUnwindSafe(|| {
        c_string(lock(&engine.shared).codes_json(&text)).into_raw()
    }))
    .unwrap_or(std::ptr::null_mut())
}

/// Manual candidate preferences as a JSON array; free with `hoho_string_free`.
///
/// # Safety
/// `engine` is NULL or an open engine handle.
#[no_mangle]
pub unsafe extern "C" fn hoho_engine_preferences(engine: *mut HohoEngine) -> *mut c_char {
    // SAFETY: the caller's promise is the one engine_of needs.
    let Some(engine) = (unsafe { engine_of(engine) }) else {
        return std::ptr::null_mut();
    };
    catch_unwind(AssertUnwindSafe(|| {
        c_string(lock(&engine.shared).preferences_json()).into_raw()
    }))
    .unwrap_or(std::ptr::null_mut())
}

/// Edits one manual preference. Returns 1 on success and 0 on failure.
///
/// # Safety
/// `engine` is NULL or an open engine handle; each string is NULL or
/// terminated by a zero byte.
#[no_mangle]
pub unsafe extern "C" fn hoho_engine_set_preference(
    engine: *mut HohoEngine,
    key: *const c_char,
    text: *const c_char,
    action: *const c_char,
) -> i32 {
    // SAFETY: the caller promises a valid handle and strings, or NULL.
    let values = unsafe {
        (
            engine_of(engine),
            strict_text(key),
            strict_text(text),
            strict_text(action),
        )
    };
    let (Some(engine), Some(key), Some(text), Some(action)) = values else {
        return 0;
    };
    let accepted = catch_unwind(AssertUnwindSafe(|| {
        lock(&engine.shared)
            .set_preference(&key, &text, &action)
            .is_ok()
    }));
    i32::from(accepted.unwrap_or(false))
}

/// Learning calls that use an external file.
enum LearningCall {
    Export,
    Import,
}

/// # Safety
/// As for `hoho_engine_export_learning`.
unsafe fn learning_file(engine: *mut HohoEngine, path: *const c_char, call: LearningCall) -> i32 {
    // SAFETY: the caller's promises are the ones the two helpers need.
    let (engine, path) = unsafe { (engine_of(engine), text_of(path)) };
    let (Some(engine), Some(path)) = (engine, path) else {
        return 0;
    };
    let done = catch_unwind(AssertUnwindSafe(|| {
        let path = PathBuf::from(path);
        let mut engine = lock(&engine.shared);
        match call {
            LearningCall::Export => engine.export_learning(&path).is_ok(),
            LearningCall::Import => engine.merge_learning(&path).is_ok(),
        }
    }));
    i32::from(done.unwrap_or(false))
}

/// Writes everything learned to one text file; returns 1 when written.
///
/// # Safety
/// `engine` is NULL or a handle from `hoho_engine_open` that was not closed.
/// `path` is NULL or a string that ends with a zero byte.
#[no_mangle]
pub unsafe extern "C" fn hoho_engine_export_learning(
    engine: *mut HohoEngine,
    path: *const c_char,
) -> i32 {
    // SAFETY: the same promises.
    unsafe { learning_file(engine, path, LearningCall::Export) }
}

/// Adds an exported file to what was learned; returns 1 when added.
///
/// # Safety
/// As for `hoho_engine_export_learning`.
#[no_mangle]
pub unsafe extern "C" fn hoho_engine_import_learning(
    engine: *mut HohoEngine,
    path: *const c_char,
) -> i32 {
    // SAFETY: the same promises.
    unsafe { learning_file(engine, path, LearningCall::Import) }
}

/// Forgets everything learned. Returns 1 only after all files are removed.
///
/// # Safety
/// `engine` is NULL or a handle from `hoho_engine_open` that was not closed.
#[no_mangle]
pub unsafe extern "C" fn hoho_engine_try_clear_learning(engine: *mut HohoEngine) -> i32 {
    // SAFETY: the caller's promise is the one `engine_of` needs.
    let Some(engine) = (unsafe { engine_of(engine) }) else {
        return 0;
    };
    let done = catch_unwind(AssertUnwindSafe(|| {
        lock(&engine.shared).try_clear_learning().is_ok()
    }));
    i32::from(done.unwrap_or(false))
}

/// Compatibility entry point for clients that do not request the result.
///
/// # Safety
/// As for `hoho_engine_try_clear_learning`.
#[no_mangle]
pub unsafe extern "C" fn hoho_engine_clear_learning(engine: *mut HohoEngine) {
    // SAFETY: the same promises.
    unsafe { hoho_engine_try_clear_learning(engine) };
}

/// A session for one text field.
///
/// # Safety
/// `engine` is NULL or a handle from `hoho_engine_open` that was not closed.
#[no_mangle]
pub unsafe extern "C" fn hoho_session_new(engine: *mut HohoEngine, mode: u32) -> *mut HohoSession {
    // SAFETY: the caller's promise is the one `engine_of` needs.
    let Some(engine) = (unsafe { engine_of(engine) }) else {
        return std::ptr::null_mut();
    };
    let session = catch_unwind(AssertUnwindSafe(|| {
        Session::new(&mut lock(&engine.shared), mode_of(mode))
    }));
    let Ok(session) = session else {
        return std::ptr::null_mut();
    };
    Box::into_raw(Box::new(HohoSession {
        shared: Arc::clone(&engine.shared),
        session,
        answer: CString::default(),
    }))
}

/// Frees a session.
///
/// # Safety
/// `session` is NULL or a handle from `hoho_session_new` that was not
/// freed; it is not used again.
#[no_mangle]
pub unsafe extern "C" fn hoho_session_free(session: *mut HohoSession) {
    if !session.is_null() {
        // SAFETY: the handle came from `Box::into_raw` in
        // `hoho_session_new` and the caller gives it up with this call.
        drop(unsafe { Box::from_raw(session) });
    }
}

/// Runs `call` on the session and keeps its JSON answer in the session.
///
/// # Safety
/// `session` is NULL or a handle from `hoho_session_new` that was not
/// freed, and no other call uses it at the same time.
unsafe fn answer_of(
    session: *mut HohoSession,
    call: impl FnOnce(&mut Session, &mut Engine) -> String,
) -> *const c_char {
    // SAFETY: the caller promises the same handle lifetime and exclusivity.
    unsafe {
        checked_answer_of(session, Some(r#"{"handled":false}"#), |session, engine| {
            Some(call(session, engine))
        })
    }
}

/// Like `answer_of`, but converts a rejected action into NULL.
///
/// # Safety
/// `session` is NULL or a live session not in use by another call.
unsafe fn checked_answer_of(
    session: *mut HohoSession,
    on_panic: Option<&str>,
    call: impl FnOnce(&mut Session, &mut Engine) -> Option<String>,
) -> *const c_char {
    // SAFETY: a handle that is not NULL came from `Box::into_raw` in
    // `hoho_session_new`, was not freed, and the header requires that one
    // thread at a time uses it, so this is the only reference.
    let Some(handle) = (unsafe { session.as_mut() }) else {
        return std::ptr::null();
    };
    let shared = Arc::clone(&handle.shared);
    let json = catch_unwind(AssertUnwindSafe(|| {
        let mut engine = lock(&shared);
        call(&mut handle.session, &mut engine)
    }))
    .unwrap_or_else(|_| on_panic.map(str::to_owned));
    let Some(json) = json else {
        return std::ptr::null();
    };
    handle.answer = c_string(json);
    handle.answer.as_ptr()
}

/// A key press, or a modifier press or release.
///
/// # Safety
/// `session` is NULL or a handle from `hoho_session_new` that was not
/// freed. `event` is NULL or points to a `HohoKeyEvent` whose
/// `before_caret` is NULL or a string that ends with a zero byte.
#[no_mangle]
pub unsafe extern "C" fn hoho_session_key(
    session: *mut HohoSession,
    event: *const HohoKeyEvent,
) -> *const c_char {
    // SAFETY: not NULL means a readable `HohoKeyEvent`, as the header requires.
    let event = unsafe { event.as_ref() }.copied();
    // SAFETY: the header requires `before_caret` to be NULL or a string
    // that ends with a zero byte.
    let before = event.and_then(|e| unsafe { text_of(e.before_caret) });
    // SAFETY: the caller's promise about `session` is passed on.
    unsafe {
        answer_of(session, |session, engine| {
            let Some(event) = event else {
                // Nothing was pressed: the answer shows the state as it is.
                return session.state(engine).to_json();
            };
            let flag = |bit: u32| event.flags & bit != 0;
            let key = KeyEvent {
                key: key_of(event.key, event.character),
                shift: flag(FLAG_SHIFT),
                control: flag(FLAG_CONTROL),
                option: flag(FLAG_OPTION),
                command: flag(FLAG_COMMAND),
                caps_lock: flag(FLAG_CAPS_LOCK),
                release: flag(FLAG_RELEASE),
                time_ms: event.time_ms,
                before_caret: before.as_deref(),
            };
            session.key(engine, &key).to_json()
        })
    }
}

/// The time an answer's `wake_ms` asked for has passed with no other call
/// on the session.
///
/// # Safety
/// `session` is NULL or a handle from `hoho_session_new` that was not
/// freed. `before_caret` is NULL or a string that ends with a zero byte.
#[no_mangle]
pub unsafe extern "C" fn hoho_session_wake(
    session: *mut HohoSession,
    time_ms: u64,
    before_caret: *const c_char,
) -> *const c_char {
    // SAFETY: the caller's promise about the string is passed on.
    let before = unsafe { text_of(before_caret) };
    // SAFETY: the caller's promise about `session` is passed on.
    unsafe {
        answer_of(session, |session, engine| {
            session.wake(engine, time_ms, before.as_deref()).to_json()
        })
    }
}

/// The user clicked a candidate of the page shown.
///
/// # Safety
/// `session` is NULL or a handle from `hoho_session_new` that was not
/// freed. `before_caret` is NULL or a string that ends with a zero byte.
#[no_mangle]
pub unsafe extern "C" fn hoho_session_choose(
    session: *mut HohoSession,
    index: u32,
    time_ms: u64,
    before_caret: *const c_char,
) -> *const c_char {
    // SAFETY: the caller's promise about the string is passed on.
    let before = unsafe { text_of(before_caret) };
    // SAFETY: the caller's promise about `session` is passed on.
    unsafe {
        answer_of(session, |session, engine| {
            session
                .choose(engine, index as usize, time_ms, before.as_deref())
                .to_json()
        })
    }
}

/// Updates the current page and marked text without committing the candidate.
/// A rejected edit returns NULL.
///
/// # Safety
/// `session` is NULL or a live session not in use by another call.
/// `action` is NULL or terminated by a zero byte.
#[no_mangle]
pub unsafe extern "C" fn hoho_session_set_preference(
    session: *mut HohoSession,
    index: u32,
    action: *const c_char,
) -> *const c_char {
    // SAFETY: the caller promises a readable string or NULL.
    let Some(action) = (unsafe { strict_text(action) }) else {
        return std::ptr::null();
    };
    // SAFETY: the caller's promise about the session is passed on.
    unsafe {
        checked_answer_of(session, None, |session, engine| {
            session
                .set_preference(engine, index as usize, &action)
                .ok()
                .map(|answer| answer.to_json())
        })
    }
}

/// The field lost focus, or the app asks to finish the text being typed.
///
/// # Safety
/// `session` is NULL or a handle from `hoho_session_new` that was not freed.
#[no_mangle]
pub unsafe extern "C" fn hoho_session_finish(
    session: *mut HohoSession,
    time_ms: u64,
) -> *const c_char {
    // SAFETY: the caller's promise about `session` is passed on.
    unsafe {
        answer_of(session, |session, engine| {
            session.finish(engine, time_ms).to_json()
        })
    }
}

/// The app acts on a key passed on to it before the deletions of the same
/// answer reach its text (Chrome's own fields): nonzero `on`.
///
/// # Safety
/// `session` is NULL or a handle from `hoho_session_new` that was not
/// freed, and no other call uses it at the same time.
#[no_mangle]
pub unsafe extern "C" fn hoho_session_set_late_edits(session: *mut HohoSession, on: u32) {
    // SAFETY: a handle that is not NULL came from `Box::into_raw` in
    // `hoho_session_new` and was not freed; the header requires one thread
    // at a time.
    if let Some(handle) = unsafe { session.as_mut() } {
        handle.session.set_late_edits(on != 0);
    }
}

/// The app the field is in, by bundle identifier; NULL when unknown.
/// Nothing is learned in the apps the settings name.
///
/// # Safety
/// `session` is NULL or a handle from `hoho_session_new` that was not
/// freed, and no other call uses it at the same time; `app` is NULL or a
/// string that ends with a zero byte.
#[no_mangle]
pub unsafe extern "C" fn hoho_session_set_app(session: *mut HohoSession, app: *const c_char) {
    // SAFETY: the caller's promise is the one `text_of` needs.
    let app = unsafe { text_of(app) };
    // SAFETY: a handle that is not NULL came from `Box::into_raw` in
    // `hoho_session_new` and was not freed; the header requires one thread
    // at a time.
    if let Some(handle) = unsafe { session.as_mut() } {
        handle.session.set_app(app.as_deref());
    }
}

/// The system switched to another entry of the input menu.
///
/// # Safety
/// `session` is NULL or a handle from `hoho_session_new` that was not freed.
#[no_mangle]
pub unsafe extern "C" fn hoho_session_set_mode(
    session: *mut HohoSession,
    mode: u32,
    time_ms: u64,
) -> *const c_char {
    // SAFETY: the caller's promise about `session` is passed on.
    unsafe {
        answer_of(session, |session, engine| {
            session.set_mode(engine, mode_of(mode), time_ms).to_json()
        })
    }
}

/// User-defined semicolon shortcuts. Free the array with hoho_string_free.
///
/// # Safety
/// The engine handle must be open or NULL.
#[no_mangle]
pub unsafe extern "C" fn hoho_engine_snippets(engine: *mut HohoEngine) -> *mut c_char {
    // SAFETY: required by the caller.
    let Some(engine) = (unsafe { engine_of(engine) }) else {
        return std::ptr::null_mut();
    };
    catch_unwind(AssertUnwindSafe(|| {
        c_string(lock(&engine.shared).snippets_json()).into_raw()
    }))
    .unwrap_or(std::ptr::null_mut())
}

/// Add or replace a shortcut. An empty string deletes it.
///
/// # Safety
/// The engine must be open or NULL. Both strings are NULL or nul-terminated.
#[no_mangle]
pub unsafe extern "C" fn hoho_engine_set_snippet(
    engine: *mut HohoEngine,
    key: *const c_char,
    text: *const c_char,
) -> i32 {
    // SAFETY: required by the caller.
    let (Some(engine), Some(key), Some(text)) =
        (unsafe { (engine_of(engine), strict_text(key), strict_text(text)) })
    else {
        return 0;
    };
    i32::from(
        catch_unwind(AssertUnwindSafe(|| {
            lock(&engine.shared).set_snippet(&key, &text)
        }))
        .unwrap_or(false),
    )
}

/// Read the learning for an exact code. Free with hoho_string_free.
///
/// # Safety
/// The engine must be open or NULL and key NULL or nul-terminated.
#[no_mangle]
pub unsafe extern "C" fn hoho_engine_learning_info(
    engine: *mut HohoEngine,
    key: *const c_char,
    now_ms: u64,
) -> *mut c_char {
    // SAFETY: required by the caller.
    let (Some(engine), Some(key)) = (unsafe { (engine_of(engine), strict_text(key)) }) else {
        return std::ptr::null_mut();
    };
    catch_unwind(AssertUnwindSafe(|| {
        c_string(lock(&engine.shared).learning_info_json(&key, now_ms)).into_raw()
    }))
    .unwrap_or(std::ptr::null_mut())
}

/// Reset the learning for an exact code without removing manual preferences.
///
/// # Safety
/// The engine must be open or NULL and key NULL or nul-terminated.
#[no_mangle]
pub unsafe extern "C" fn hoho_engine_reset_learning(
    engine: *mut HohoEngine,
    key: *const c_char,
) -> i32 {
    // SAFETY: required by the caller.
    let (Some(engine), Some(key)) = (unsafe { (engine_of(engine), strict_text(key)) }) else {
        return 0;
    };
    i32::from(
        catch_unwind(AssertUnwindSafe(|| {
            lock(&engine.shared).reset_learning(&key)
        }))
        .unwrap_or(false),
    )
}
