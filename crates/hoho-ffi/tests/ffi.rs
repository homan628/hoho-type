//! The exported functions, called the way a shell calls them.

use std::ffi::{c_char, CStr, CString};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use hoho::*;
use serde_json::Value;

const KEY_CHARACTER: u32 = 0;
const KEY_SPACE: u32 = 1;
const KEY_RETURN: u32 = 2;
const KEY_BACKSPACE: u32 = 3;
const KEY_ESCAPE: u32 = 4;
const KEY_OTHER: u32 = 15;
const KEY_LEFT_SHIFT: u32 = 20;
const KEY_RIGHT_SHIFT: u32 = 21;
const KEY_CAPS_LOCK: u32 = 22;
const KEY_UNSPECIFIED_SHIFT: u32 = 24;
const FLAG_SHIFT: u32 = 1;
const FLAG_CONTROL: u32 = 2;
const FLAG_CAPS_LOCK: u32 = 16;
const FLAG_RELEASE: u32 = 32;

fn dict_dir() -> &'static PathBuf {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let tsv = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/scripts/tables");
        let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("ffi-dict");
        hoho_dictc::compile_to_dir(&tsv, &out).expect("tables compile");
        out
    })
}

fn user_dir(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("ffi-user-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn c(text: &str) -> CString {
    CString::new(text).unwrap()
}

fn open(user: &Path) -> *mut HohoEngine {
    let dict = c(dict_dir().to_str().unwrap());
    let user = c(user.to_str().unwrap());
    let mut error: *mut c_char = std::ptr::null_mut();
    // SAFETY: both strings end with a zero byte; `error` may be written.
    let engine = unsafe { hoho_engine_open(dict.as_ptr(), user.as_ptr(), &mut error) };
    assert!(!engine.is_null());
    assert!(error.is_null());
    engine
}

/// An engine for a user who types Quick.
fn open_quick(user: &Path) -> *mut HohoEngine {
    let engine = open(user);
    let quick = c(r#"{"primary":"quick"}"#);
    // SAFETY: the engine is open; the string ends with a zero byte.
    assert_eq!(
        unsafe { hoho_engine_set_settings(engine, quick.as_ptr()) },
        1
    );
    engine
}

/// The JSON of an answer. The pointer is only read before the next call.
fn json(answer: *const c_char) -> Value {
    assert!(!answer.is_null());
    // SAFETY: the engine returned a string that ends with a zero byte and
    // stays valid until the next call on the session.
    let text = unsafe { CStr::from_ptr(answer) }.to_str().unwrap();
    serde_json::from_str(text).unwrap_or_else(|e| panic!("{e}: {text}"))
}

struct Typist {
    session: *mut HohoSession,
    time_ms: u64,
    field: String,
    tell: bool,
}

impl Typist {
    fn new(engine: *mut HohoEngine, mode: u32) -> Typist {
        // SAFETY: `engine` is an open engine.
        let session = unsafe { hoho_session_new(engine, mode) };
        assert!(!session.is_null());
        Typist {
            session,
            time_ms: 1_794_577_080_000,
            field: String::new(),
            tell: true,
        }
    }

    fn event(&mut self, key: u32, character: u32, flags: u32) -> Value {
        self.time_ms += 100;
        let before = c(&self.field);
        let event = HohoKeyEvent {
            key,
            character,
            flags,
            time_ms: self.time_ms,
            before_caret: if self.tell {
                before.as_ptr()
            } else {
                std::ptr::null()
            },
        };
        // SAFETY: the session is live and the event and its string outlive the call.
        let answer = json(unsafe { hoho_session_key(self.session, &event) });
        self.apply(&answer, key, character);
        answer
    }

    fn apply(&mut self, answer: &Value, key: u32, character: u32) {
        for _ in 0..answer["delete_before"].as_u64().unwrap_or(0) {
            self.field.pop();
        }
        self.field.push_str(answer["commit"].as_str().unwrap_or(""));
        if answer["handled"] == Value::Bool(false) {
            match key {
                KEY_CHARACTER => self.field.extend(char::from_u32(character)),
                KEY_SPACE => self.field.push(' '),
                KEY_BACKSPACE => {
                    self.field.pop();
                }
                _ => {}
            }
        }
    }

    fn type_text(&mut self, text: &str) -> Value {
        let mut last = Value::Null;
        for ch in text.chars() {
            last = self.event(KEY_CHARACTER, ch as u32, 0);
        }
        last
    }

    fn key(&mut self, key: u32) -> Value {
        self.event(key, 0, 0)
    }

    /// A Shift key pressed and let go alone, then the wait the answer asks
    /// for, with no other key: the answer to the wake.
    fn tap(&mut self, key: u32) -> Value {
        self.event(key, 0, FLAG_SHIFT);
        let answer = self.event(key, 0, FLAG_RELEASE);
        let wait = answer["wake_ms"]
            .as_u64()
            .expect("the answer asks to be woken");
        assert_eq!(wait, 150);
        self.wake(wait)
    }

    fn wake(&mut self, wait: u64) -> Value {
        self.time_ms += wait;
        let before = c(&self.field);
        let before = if self.tell {
            before.as_ptr()
        } else {
            std::ptr::null()
        };
        // SAFETY: the session is live and the string outlives the call.
        let answer = json(unsafe { hoho_session_wake(self.session, self.time_ms, before) });
        self.apply(&answer, KEY_OTHER, 0);
        answer
    }

    fn free(self) {
        // SAFETY: the session is live and not used again.
        unsafe { hoho_session_free(self.session) };
    }
}

fn candidates(answer: &Value) -> Vec<String> {
    answer["candidates"]
        .as_array()
        .map(|list| {
            list.iter()
                .map(|c| c["text"].as_str().unwrap().to_owned())
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn typing_through_the_c_interface() {
    let user = user_dir("typing");
    let engine = open_quick(&user);
    let mut typist = Typist::new(engine, 0);
    typist.field = "我".to_owned();

    let answer = typist.type_text("hi");
    assert_eq!(answer["handled"], true);
    // The text being typed shows the first candidate; the letters come apart.
    assert_eq!(answer["preedit"]["text"], "的");
    assert_eq!(answer["input"], "hi");
    assert_eq!(answer["preedit"]["caret"], 1);
    assert_eq!(
        answer["preedit"]["segments"],
        serde_json::json!([{"start": 0, "length": 1, "focused": true}])
    );
    assert_eq!(answer["mode"], "mixed");
    assert_eq!(answer["page"], 0);
    assert_eq!(answer["page_count"], 2);
    assert_eq!(answer["highlighted"], 0);
    let menu = candidates(&answer);
    assert_eq!(menu[0], "的");
    assert_eq!(answer["candidates"][0]["label"], "1");
    assert!(answer["candidates"][0]["note"].is_string());
    assert!(answer.get("commit").is_none());
    assert!(answer.get("delete_before").is_none());

    // Space commits the first candidate.
    let answer = typist.key(KEY_SPACE);
    assert_eq!(answer["commit"], "的");
    assert!(answer.get("preedit").is_none());
    assert!(answer.get("candidates").is_none());
    assert_eq!(answer["page_count"], 0);
    assert_eq!(typist.field, "我的");

    // A digit chooses; Backspace right after deletes as usual.
    typist.type_text("hi");
    let answer = typist.event(KEY_CHARACTER, '2' as u32, 0);
    assert_eq!(answer["commit"], "我");
    assert_eq!(typist.field, "我的我");
    let answer = typist.key(KEY_BACKSPACE);
    assert_eq!(answer["handled"], false);
    assert!(answer.get("delete_before").is_none());
    assert!(answer.get("preedit").is_none());
    assert_eq!(typist.field, "我的");

    // With the setting on, Backspace right after takes it back.
    let take_back = c(r#"{"backspace_takes_back":true}"#);
    // SAFETY: the engine is open; the string ends with a zero byte.
    assert_eq!(
        unsafe { hoho_engine_set_settings(engine, take_back.as_ptr()) },
        1
    );
    typist.type_text("hi");
    let place = candidates(&typist.type_text(""));
    assert!(place.is_empty());
    let answer = typist.event(KEY_CHARACTER, '2' as u32, 0);
    assert_eq!(answer["commit"], "我");
    let answer = typist.key(KEY_BACKSPACE);
    assert_eq!(answer["delete_before"], 1);
    assert_eq!(answer["input"], "hi");
    assert_eq!(typist.field, "我的");
    let answer = typist.key(KEY_ESCAPE);
    assert!(answer.get("preedit").is_none());

    // Nothing typed: the key goes to the app.
    let answer = typist.key(KEY_SPACE);
    assert_eq!(answer["handled"], false);
    let answer = typist.key(KEY_RETURN);
    assert_eq!(answer["handled"], false);

    // A click on the second candidate.
    typist.type_text("hi");
    let before = c(&typist.field);
    // SAFETY: the session is live; the string ends with a zero byte.
    let answer =
        json(unsafe { hoho_session_choose(typist.session, 1, typist.time_ms, before.as_ptr()) });
    assert_eq!(answer["commit"], "我");
    // The deliberate choice moves 我 ahead. Click it again on its new
    // row to check below that the repeated choice survives a restart.
    let page = typist.type_text("hi");
    assert_eq!(page["candidates"][0]["text"], "我");
    assert_eq!(page["candidates"][1]["text"], "的");
    let before = c(&typist.field);
    // SAFETY: as above.
    let answer =
        json(unsafe { hoho_session_choose(typist.session, 0, typist.time_ms, before.as_ptr()) });
    assert_eq!(answer["commit"], "我");
    // A click outside the page does nothing.
    typist.type_text("hi");
    // SAFETY: as above; a NULL string is allowed.
    let answer =
        json(unsafe { hoho_session_choose(typist.session, 99, typist.time_ms, std::ptr::null()) });
    assert!(answer.get("commit").is_none());
    assert_eq!(answer["input"], "hi");
    let shown = answer["preedit"]["text"].clone();

    // Losing focus commits what the text being typed shows.
    // SAFETY: the session is live.
    let answer = json(unsafe { hoho_session_finish(typist.session, typist.time_ms) });
    assert_eq!(answer["commit"], shown);
    assert_eq!(answer["handled"], true);

    typist.free();
    // SAFETY: the engine is open and not used again.
    unsafe { hoho_engine_close(engine) };

    // What was learned is on disk and comes back.
    let engine = open(&user);
    let mut typist = Typist::new(engine, 0);
    typist.field = "我".to_owned();
    let answer = typist.type_text("hi");
    assert_eq!(candidates(&answer)[0], "我");
    typist.free();
    // SAFETY: as above.
    unsafe { hoho_engine_close(engine) };
}

#[test]
fn unspecified_shift_needs_two_unambiguous_taps_and_matching_settings() {
    let engine = open(&user_dir("unspecified-shift"));
    let mut typist = Typist::new(engine, 0);
    for (left, right) in [
        ("double_english", "next"),
        ("english", "double_english"),
        ("double_english", "double_english"),
    ] {
        let settings = c(&format!(
            r#"{{"left_shift":"{left}","right_shift":"{right}"}}"#
        ));
        // SAFETY: the engine is open and the string is NUL-terminated.
        assert_eq!(
            unsafe { hoho_engine_set_settings(engine, settings.as_ptr()) },
            1
        );
        for i in 0..2 {
            typist.event(KEY_UNSPECIFIED_SHIFT, 0, FLAG_SHIFT);
            let reply = typist.event(KEY_UNSPECIFIED_SHIFT, 0, FLAG_RELEASE);
            if i == 1 && left == right {
                assert_eq!(reply["wake_ms"], 150);
                assert_eq!(typist.wake(150)["mode"], "english");
            } else {
                assert!(reply.get("wake_ms").is_none());
                assert_eq!(reply["mode"], "mixed");
            }
        }
    }
    typist.free();
    // SAFETY: no session remains.
    unsafe { hoho_engine_close(engine) };
}

#[test]
fn shift_caps_lock_and_modes() {
    let engine = open(&user_dir("modes"));
    let mut typist = Typist::new(engine, 0);

    // By default Shift alone does nothing.
    typist.event(KEY_LEFT_SHIFT, 0, FLAG_SHIFT);
    let answer = typist.event(KEY_LEFT_SHIFT, 0, FLAG_RELEASE);
    assert!(answer.get("wake_ms").is_none());
    assert_eq!(answer["mode"], "mixed");
    let both = c(r#"{"left_shift":"english","right_shift":"next"}"#);
    // SAFETY: the engine is open; the string ends with a zero byte.
    assert_eq!(
        unsafe { hoho_engine_set_settings(engine, both.as_ptr()) },
        1
    );

    // Left Shift alone: English, once the moment for a late key has passed.
    typist.event(KEY_LEFT_SHIFT, 0, FLAG_SHIFT);
    let answer = typist.event(KEY_LEFT_SHIFT, 0, FLAG_RELEASE);
    assert_eq!(answer["mode"], "mixed");
    assert_eq!(answer["wake_ms"], 150);
    let answer = typist.wake(150);
    assert_eq!(answer["mode"], "english");
    let answer = typist.type_text("hi");
    assert_eq!(answer["handled"], false);
    assert_eq!(typist.field, "hi");
    let answer = typist.tap(KEY_LEFT_SHIFT);
    assert_eq!(answer["mode"], "mixed");

    // A key typed with Shift that the app passes on after the release.
    typist.event(KEY_RIGHT_SHIFT, 0, FLAG_SHIFT);
    typist.event(KEY_RIGHT_SHIFT, 0, FLAG_RELEASE);
    typist.time_ms -= 70;
    let answer = typist.event(KEY_CHARACTER, '?' as u32, FLAG_SHIFT);
    assert_eq!(answer["mode"], "mixed");
    assert_eq!(answer["handled"], false);
    let answer = typist.wake(150);
    assert_eq!(answer["mode"], "mixed");
    assert_eq!(typist.field, "hi?");

    // Shift held for another key is not Shift alone.
    typist.event(KEY_LEFT_SHIFT, 0, FLAG_SHIFT);
    let answer = typist.event(KEY_OTHER, 0, FLAG_SHIFT);
    assert_eq!(answer["handled"], false);
    let answer = typist.event(KEY_LEFT_SHIFT, 0, FLAG_RELEASE);
    assert_eq!(answer["mode"], "mixed");
    // A key value that has no name is the same.
    typist.event(KEY_RIGHT_SHIFT, 0, FLAG_SHIFT);
    typist.event(999, 0, FLAG_SHIFT);
    let answer = typist.event(KEY_RIGHT_SHIFT, 0, FLAG_RELEASE);
    assert_eq!(answer["mode"], "mixed");
    // Held too long.
    typist.event(KEY_LEFT_SHIFT, 0, FLAG_SHIFT);
    typist.time_ms += 2000;
    let answer = typist.event(KEY_LEFT_SHIFT, 0, FLAG_RELEASE);
    assert_eq!(answer["mode"], "mixed");

    // Caps Lock: down is on, up is off.
    let answer = typist.event(KEY_CAPS_LOCK, 0, FLAG_CAPS_LOCK);
    assert_eq!(answer["mode"], "english");
    let answer = typist.event(KEY_CHARACTER, 'A' as u32, FLAG_CAPS_LOCK);
    assert_eq!(answer["handled"], false);
    let answer = typist.event(KEY_CAPS_LOCK, 0, FLAG_RELEASE);
    assert_eq!(answer["mode"], "mixed");

    // Right Shift alone goes to the next of the list: English, and back.
    let answer = typist.tap(KEY_RIGHT_SHIFT);
    assert_eq!(answer["mode"], "english");
    let answer = typist.tap(KEY_RIGHT_SHIFT);
    assert_eq!(answer["mode"], "mixed");

    // The system's input menu.
    typist.type_text("ni");
    // SAFETY: the session is live.
    let answer =
        json(unsafe { hoho_session_set_mode(typist.session, HOHO_MODE_ENGLISH, typist.time_ms) });
    assert_eq!(answer["commit"], "ni");
    assert_eq!(answer["mode"], "english");
    // A mode the shell has no name for is mixed.
    // SAFETY: the session is live.
    let answer = json(unsafe { hoho_session_set_mode(typist.session, 1, typist.time_ms) });
    assert_eq!(answer["mode"], "mixed");
    typist.free();

    // A session started with such a mode is in mixed typing.
    let mut typist = Typist::new(engine, 1);
    let answer = typist.type_text("a");
    assert_eq!(answer["mode"], "mixed");
    assert_eq!(answer["input"], "a");
    typist.free();
    // SAFETY: the engine is open and not used again.
    unsafe { hoho_engine_close(engine) };
}

/// The state a shell asks for when a field gets focus.
fn state(session: *mut HohoSession) -> Value {
    // SAFETY: the session is live; a NULL event is allowed.
    json(unsafe { hoho_session_key(session, std::ptr::null()) })
}

#[test]
fn the_way_of_typing_and_the_width_of_punctuation_are_the_engine_s() {
    let user = user_dir("shared-state");
    let engine = open(&user);
    let right = c(r#"{"right_shift":"next"}"#);
    // SAFETY: the engine is open; the string ends with a zero byte.
    assert_eq!(
        unsafe { hoho_engine_set_settings(engine, right.as_ptr()) },
        1
    );
    let mut first = Typist::new(engine, 0);
    let answer = state(first.session);
    assert_eq!(answer["mode"], "mixed");
    assert_eq!(answer["punctuation"], "half");
    assert_eq!(answer["highlighted"], -1);

    // Right Shift alone in one field: the other field is in English too,
    // and its state says so before any key.
    first.tap(KEY_RIGHT_SHIFT);
    let mut second = Typist::new(engine, 0);
    let answer = state(second.session);
    assert_eq!(answer["mode"], "english");
    assert_eq!(answer["punctuation"], "half");
    let answer = second.tap(KEY_RIGHT_SHIFT);
    assert_eq!(answer["mode"], "mixed");
    assert_eq!(answer["punctuation"], "half");
    let answer = state(first.session);
    assert_eq!(answer["mode"], "mixed");

    // Settings changed by the settings window show in the next answer.
    let full = c(r#"{"punctuation":"full"}"#);
    // SAFETY: the engine is open and the string ends with a zero byte.
    assert_eq!(
        unsafe { hoho_engine_set_settings(engine, full.as_ptr()) },
        1
    );
    assert_eq!(state(first.session)["punctuation"], "full");
    assert_eq!(state(second.session)["punctuation"], "full");
    first.free();
    second.free();

    // Control+. in mixed typing, then the settings window: the setting wins.
    let mut third = Typist::new(engine, 0);
    let answer = third.event(KEY_CHARACTER, '.' as u32, FLAG_CONTROL);
    assert_eq!(answer["punctuation"], "half");
    assert_eq!(answer["auto_punctuation"], true);
    let full = c(r#"{"punctuation":"full","auto_punctuation":false}"#);
    // SAFETY: the engine is open and the string ends with a zero byte.
    assert_eq!(
        unsafe { hoho_engine_set_settings(engine, full.as_ptr()) },
        1
    );
    assert_eq!(state(third.session)["punctuation"], "full");
    third.type_text("a");
    let answer = third.event(KEY_CHARACTER, ',' as u32, 0);
    assert!(answer["commit"].as_str().unwrap().ends_with('，'));

    // The English entry of the input menu: letters go to the app, for
    // every field, until another entry is chosen.
    // SAFETY: the session is live.
    let answer = json(unsafe { hoho_session_set_mode(third.session, HOHO_MODE_ENGLISH, 0) });
    assert_eq!(answer["mode"], "english");
    assert_eq!(answer["punctuation"], "half");
    let answer = third.type_text("b");
    assert_eq!(answer["handled"], false);
    let other = Typist::new(engine, HOHO_MODE_ENGLISH);
    assert_eq!(state(other.session)["mode"], "english");
    // SAFETY: the session is live.
    let answer = json(unsafe { hoho_session_set_mode(other.session, 0, 0) });
    assert_eq!(answer["mode"], "mixed");
    assert_eq!(state(third.session)["mode"], "mixed");
    other.free();
    third.free();
    // SAFETY: the engine is open and not used again.
    unsafe { hoho_engine_close(engine) };

    // A first session in the English entry starts in English typing.
    let engine = open(&user);
    let typist = Typist::new(engine, HOHO_MODE_ENGLISH);
    assert_eq!(state(typist.session)["mode"], "english");
    typist.free();
    // SAFETY: the engine is open and not used again.
    unsafe { hoho_engine_close(engine) };

    // Opened again: the widths stay, the way of typing is mixed again.
    let engine = open(&user);
    let typist = Typist::new(engine, 0);
    let answer = state(typist.session);
    assert_eq!(answer["mode"], "mixed");
    assert_eq!(answer["punctuation"], "full");
    // SAFETY: the engine is open.
    let settings = unsafe { hoho_engine_settings(engine) };
    // SAFETY: the engine returned a string that ends with a zero byte.
    let text = unsafe { CStr::from_ptr(settings) }
        .to_str()
        .unwrap()
        .to_owned();
    // SAFETY: the string came from the engine and is not used again.
    unsafe { hoho_string_free(settings) };
    let settings: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(settings["punctuation"], "full");
    assert!(settings.get("japanese_punctuation").is_none());
    typist.free();
    // SAFETY: the engine is open and not used again.
    unsafe { hoho_engine_close(engine) };
}

#[test]
fn backspace_without_the_text_before_the_caret_never_deletes_for_the_app() {
    let engine = open_quick(&user_dir("null-context"));
    let mut typist = Typist::new(engine, 0);
    typist.tell = false;
    typist.type_text("hi");
    let answer = typist.event(KEY_CHARACTER, '2' as u32, 0);
    assert_eq!(answer["commit"], "我");
    let answer = typist.key(KEY_BACKSPACE);
    assert_eq!(answer["handled"], false);
    assert!(answer.get("delete_before").is_none());
    assert!(answer.get("preedit").is_none());
    // The choice was taken back all the same.
    let answer = typist.type_text("hi");
    assert_eq!(candidates(&answer)[0], "的");
    typist.free();
    // SAFETY: the engine is open and not used again.
    unsafe { hoho_engine_close(engine) };
}

#[test]
fn settings_and_learning_files() {
    let user = user_dir("settings");
    let engine = open(&user);
    // SAFETY: the engine is open.
    let pointer = unsafe { hoho_engine_settings(engine) };
    let settings = json(pointer);
    // SAFETY: the string came from the engine and is freed once.
    unsafe { hoho_string_free(pointer) };
    assert_eq!(settings["punctuation"], "half");
    assert_eq!(settings["english_auto_capital"], true);
    assert_eq!(settings["primary_detected"], "unknown");
    assert_eq!(settings["shift_tap_ms"], 300);
    assert_eq!(settings["english_space"], "auto");
    assert_eq!(settings["backspace_takes_back"], false);
    assert_eq!(settings["left_shift"], "none");
    assert_eq!(settings["right_shift"], "none");

    let change = c(r#"{"punctuation":"full","primary":"quick"}"#);
    // SAFETY: the engine is open; the string ends with a zero byte.
    assert_eq!(
        unsafe { hoho_engine_set_settings(engine, change.as_ptr()) },
        1
    );
    for bad in [r#"{"punctuation":"wide"}"#, "{", "", "[]", r#"{"nope":1}"#] {
        let bad = c(bad);
        // SAFETY: as above.
        assert_eq!(unsafe { hoho_engine_set_settings(engine, bad.as_ptr()) }, 0);
    }

    let mut typist = Typist::new(engine, 0);
    typist.type_text("hi");
    let answer = typist.event(KEY_CHARACTER, ',' as u32, 0);
    assert_eq!(answer["commit"], "的，");
    typist.type_text("hi");
    typist.event(KEY_CHARACTER, '2' as u32, 0);
    typist.free();

    let export = user.join("export.tsv");
    let path = c(export.to_str().unwrap());
    // SAFETY: the engine is open; the string ends with a zero byte.
    assert_eq!(
        unsafe { hoho_engine_export_learning(engine, path.as_ptr()) },
        1
    );
    let text = std::fs::read_to_string(&export).unwrap();
    assert!(text.contains("p\thi\t我\t1\t"), "{text}");
    // SAFETY: the engine is open.
    unsafe { hoho_engine_clear_learning(engine) };
    assert!(!user.join("learning.tsv").exists());
    // SAFETY: as above.
    assert_eq!(
        unsafe { hoho_engine_import_learning(engine, path.as_ptr()) },
        1
    );
    assert_eq!(
        unsafe { hoho_engine_import_learning(engine, path.as_ptr()) },
        1
    );
    let missing = c(user.join("nowhere/missing.tsv").to_str().unwrap());
    // SAFETY: as above.
    assert_eq!(
        unsafe { hoho_engine_import_learning(engine, missing.as_ptr()) },
        0
    );
    assert_eq!(
        unsafe { hoho_engine_export_learning(engine, missing.as_ptr()) },
        0
    );
    // Counts add up: one choice of 我, imported twice.
    let again = user.join("export-again.tsv");
    let path = c(again.to_str().unwrap());
    // SAFETY: as above.
    assert_eq!(
        unsafe { hoho_engine_export_learning(engine, path.as_ptr()) },
        1
    );
    let text = std::fs::read_to_string(&again).unwrap();
    assert!(text.contains("p\thi\t我\t2\t"), "{text}");
    assert!(text.contains("p\thi\t的\t2\t"), "{text}");
    // SAFETY: the engine is open.
    unsafe {
        hoho_engine_flush(engine);
        hoho_engine_close(engine);
    }

    // The settings were saved.
    let engine = open(&user);
    // SAFETY: the engine is open.
    let pointer = unsafe { hoho_engine_settings(engine) };
    let settings = json(pointer);
    // SAFETY: as above.
    unsafe {
        hoho_string_free(pointer);
        hoho_engine_close(engine);
    }
    assert_eq!(settings["punctuation"], "full");
    assert_eq!(settings["primary"], "quick");
    assert_eq!(settings["primary_detected"], "quick");
}

#[test]
fn broken_settings_are_preserved_across_startup_sync_and_typing() {
    let user = user_dir("broken-settings");
    std::fs::create_dir_all(&user).unwrap();
    let path = user.join("settings.json");
    let original = br#"{"learning":false,"primary":"quick""#;
    std::fs::write(&path, original).unwrap();
    let engine = open(&user);
    for update in [
        r#"{"utc_offset_minutes":540}"#,
        r#"{"menu_arrangement":"horizontal"}"#,
        r#"{"learning":true}"#,
    ] {
        let patch = c(update);
        // SAFETY: the engine is open and patch is a C string.
        assert_eq!(
            unsafe { hoho_engine_set_settings(engine, patch.as_ptr()) },
            0
        );
    }
    let mut t = Typist::new(engine, 0);
    t.type_text("hi");
    assert!(!t.key(KEY_SPACE)["commit"].as_str().unwrap().is_empty());
    assert_eq!(std::fs::read(&path).unwrap(), original);
    // A repaired original must not be overwritten by a partial profile
    // from this process. The next launch can load it as usual.
    let repaired = br#"{"version":2,"primary":"quick","learning":true}"#;
    std::fs::write(&path, repaired).unwrap();
    t.event(KEY_CHARACTER, '.' as u32, FLAG_CONTROL);
    t.free();
    // SAFETY: the engine is live, and settings is freed once.
    unsafe {
        let settings = hoho_engine_settings(engine);
        assert_eq!(json(settings)["learning"], false);
        hoho_string_free(settings);
        hoho_engine_close(engine);
    }
    assert_eq!(std::fs::read(&path).unwrap(), repaired);
    assert!(!user.join("learning.tsv").exists());
    let engine = open(&user);
    // SAFETY: the reopened engine is live and the returned string is freed.
    unsafe {
        let settings = hoho_engine_settings(engine);
        let values = json(settings);
        hoho_string_free(settings);
        assert_eq!(values["learning"], true);
        assert_eq!(values["primary"], "quick");
        hoho_engine_close(engine);
    }
}

#[test]
fn failed_import_is_reported_and_can_be_retried_once() {
    let user = user_dir("import-retry");
    let engine = open(&user);
    let export = user.join("export.tsv");
    std::fs::write(&export, "hoho-learning\t1\nfolded\t1\np\thi\t我\t1\t0\t0\n").unwrap();
    let path = c(export.to_str().unwrap());
    let temp = user.join("learning.tsv.tmp");
    std::fs::create_dir(&temp).unwrap();
    // SAFETY: the handle is live and the path is a C string.
    unsafe {
        assert_eq!(hoho_engine_import_learning(engine, path.as_ptr()), 0);
        std::fs::remove_dir(&temp).unwrap();
        assert_eq!(hoho_engine_import_learning(engine, path.as_ptr()), 1);
        hoho_engine_close(engine);
    }
    let saved = std::fs::read_to_string(user.join("learning.tsv")).unwrap();
    assert!(saved.contains("p\thi\t我\t1\t"));
}

#[test]
fn clear_reports_file_errors_and_preserves_learning_until_retry() {
    let user = user_dir("clear-retry");
    std::fs::create_dir_all(&user).unwrap();
    let snapshot = user.join("learning.tsv");
    let text = "hoho-learning\t1\nfolded\t1\np\thi\t我\t1\t0\t0\n";
    std::fs::write(&snapshot, text).unwrap();
    let engine = open(&user);
    let temp = user.join("learning.tsv.tmp");
    std::fs::create_dir(&temp).unwrap();
    let info = c("hi");
    // SAFETY: the engine is live, the key is a C string and the returned
    // JSON is freed after it is read.
    unsafe {
        assert_eq!(hoho_engine_try_clear_learning(engine), 0);
        assert_eq!(hoho_engine_reset_learning(engine, info.as_ptr()), 0);
        assert_eq!(std::fs::read_to_string(&snapshot).unwrap(), text);
        let answer = hoho_engine_learning_info(engine, info.as_ptr(), 10);
        assert_eq!(json(answer)[0]["count"], 1);
        hoho_string_free(answer);
        std::fs::remove_dir(&temp).unwrap();
        assert_eq!(hoho_engine_try_clear_learning(engine), 1);
        assert_eq!(hoho_engine_try_clear_learning(engine), 1);
        hoho_engine_close(engine);
    }
    assert!(!snapshot.exists());
}

#[test]
fn null_and_garbage_arguments_do_not_crash() {
    // SAFETY: every call below passes NULL where the header allows it, or
    // a string that ends with a zero byte.
    unsafe {
        let mut error: *mut c_char = std::ptr::null_mut();
        assert!(hoho_engine_open(std::ptr::null(), std::ptr::null(), &mut error).is_null());
        assert!(!error.is_null());
        hoho_string_free(error);
        assert!(
            hoho_engine_open(std::ptr::null(), std::ptr::null(), std::ptr::null_mut()).is_null()
        );

        // A directory without dictionaries, and a path that is not UTF-8.
        let empty = user_dir("no-dict");
        std::fs::create_dir_all(&empty).unwrap();
        let empty_c = c(empty.to_str().unwrap());
        let mut error: *mut c_char = std::ptr::null_mut();
        assert!(hoho_engine_open(empty_c.as_ptr(), empty_c.as_ptr(), &mut error).is_null());
        let message = CStr::from_ptr(error).to_str().unwrap().to_owned();
        assert!(message.contains("no dictionary files"), "{message}");
        hoho_string_free(error);
        let garbage = CString::new(vec![0xff, 0xfe, b'/', 0xc3]).unwrap();
        assert!(
            hoho_engine_open(garbage.as_ptr(), garbage.as_ptr(), std::ptr::null_mut()).is_null()
        );

        hoho_engine_flush(std::ptr::null_mut());
        hoho_engine_close(std::ptr::null_mut());
        hoho_string_free(std::ptr::null_mut());
        hoho_engine_clear_learning(std::ptr::null_mut());
        assert_eq!(hoho_engine_try_clear_learning(std::ptr::null_mut()), 0);
        assert!(hoho_engine_settings(std::ptr::null_mut()).is_null());
        assert_eq!(
            hoho_engine_set_settings(std::ptr::null_mut(), std::ptr::null()),
            0
        );
        assert_eq!(
            hoho_engine_export_learning(std::ptr::null_mut(), std::ptr::null()),
            0
        );
        assert_eq!(
            hoho_engine_import_learning(std::ptr::null_mut(), std::ptr::null()),
            0
        );
        assert!(hoho_session_new(std::ptr::null_mut(), 0).is_null());
        hoho_session_free(std::ptr::null_mut());
        assert!(hoho_session_key(std::ptr::null_mut(), std::ptr::null()).is_null());
        assert!(hoho_session_choose(std::ptr::null_mut(), 0, 0, std::ptr::null()).is_null());
        assert!(hoho_session_finish(std::ptr::null_mut(), 0).is_null());
        assert!(hoho_session_set_mode(std::ptr::null_mut(), 0, 0).is_null());
        assert!(hoho_session_wake(std::ptr::null_mut(), 0, std::ptr::null()).is_null());
    }

    let engine = open(&user_dir("garbage"));
    // SAFETY: the engine is open; NULL strings are allowed.
    unsafe {
        assert_eq!(hoho_engine_set_settings(engine, std::ptr::null()), 0);
        assert_eq!(hoho_engine_export_learning(engine, std::ptr::null()), 0);
        assert_eq!(hoho_engine_import_learning(engine, std::ptr::null()), 0);
    }
    let mut typist = Typist::new(engine, 77);
    // SAFETY: the session is live; a NULL event is allowed.
    let answer = json(unsafe { hoho_session_key(typist.session, std::ptr::null()) });
    assert_eq!(answer["handled"], false);
    assert_eq!(answer["mode"], "mixed");
    // Characters that are not Unicode scalars, control characters, flags
    // that mean nothing, and text before the caret that is not UTF-8.
    let garbage = CString::new(vec![0xff, 0xe6, 0x88, b'a', 0xc0]).unwrap();
    for (key, character, flags) in [
        (KEY_CHARACTER, 0xD800, 0),
        (KEY_CHARACTER, 0x11_0000, 0),
        (KEY_CHARACTER, u32::MAX, u32::MAX),
        (KEY_CHARACTER, 0, 0),
        (KEY_CHARACTER, 7, 0),
        (KEY_CHARACTER, 'h' as u32, 0),
        (u32::MAX, 0, 0),
        (KEY_CHARACTER, '中' as u32, 0),
        (KEY_CHARACTER, 0x1F600, 0),
        (KEY_SPACE, 0, u32::MAX),
    ] {
        let event = HohoKeyEvent {
            key,
            character,
            flags,
            time_ms: u64::MAX,
            before_caret: garbage.as_ptr(),
        };
        // SAFETY: the session is live; the string ends with a zero byte.
        let answer = json(unsafe { hoho_session_key(typist.session, &event) });
        assert!(answer["handled"].is_boolean());
        assert!(answer["mode"].is_string());
    }
    // SAFETY: the session is live.
    json(unsafe { hoho_session_set_mode(typist.session, u32::MAX, 0) });
    json(unsafe { hoho_session_choose(typist.session, u32::MAX, 0, garbage.as_ptr()) });
    typist.time_ms = 0;
    typist.key(KEY_ESCAPE);
    typist.free();
    // SAFETY: the engine is open and not used again.
    unsafe { hoho_engine_close(engine) };
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

#[test]
fn random_keys_never_crash_and_always_answer_json() {
    let engine = open(&user_dir("fuzz"));
    let shift = c(r#"{"left_shift":"english","right_shift":"next"}"#);
    // SAFETY: the engine is open; the string ends with a zero byte.
    assert_eq!(
        unsafe { hoho_engine_set_settings(engine, shift.as_ptr()) },
        1
    );
    let contexts: Vec<CString> = ["", "我", "It is", "Done. ", "これは", "a\n", "\u{feff}"]
        .iter()
        .map(|t| c(t))
        .chain([CString::new(vec![0xff, 0x80, 0xe6]).unwrap()])
        .collect();
    let letters = "hivdofonjnohneihounihongokyouwatashiextTHEiaeou";
    let marks = ",.?!;:'\"-=[]()0123456789 /\\~^_@#";
    for mode in [0u32, 1] {
        let mut rng = Rng(0x9E37_79B9_7F4A_7C15 + u64::from(mode));
        // SAFETY: the engine is open.
        let session = unsafe { hoho_session_new(engine, mode) };
        let mut time_ms = 1_794_577_080_000u64;
        for step in 0..6000 {
            time_ms += rng.below(900) as u64;
            let before = match rng.below(contexts.len() + 2) {
                n if n < contexts.len() => contexts[n].as_ptr(),
                _ => std::ptr::null(),
            };
            let flags = match rng.below(12) {
                0 => FLAG_SHIFT,
                1 => 2,
                2 => 4,
                3 => 8,
                4 => FLAG_CAPS_LOCK,
                5 => FLAG_RELEASE,
                6 => rng.next() as u32,
                _ => 0,
            };
            let (key, character) = match rng.below(20) {
                0..=8 => {
                    let at = rng.below(letters.len());
                    (KEY_CHARACTER, u32::from(letters.as_bytes()[at]))
                }
                9..=10 => {
                    let at = rng.below(marks.len());
                    (KEY_CHARACTER, u32::from(marks.as_bytes()[at]))
                }
                11 => (KEY_CHARACTER, rng.next() as u32),
                12..=13 => (KEY_SPACE, 0),
                14 => (KEY_BACKSPACE, 0),
                15 => (rng.below(26) as u32, 0),
                16 => (KEY_LEFT_SHIFT + rng.below(4) as u32, 0),
                17 => (KEY_RETURN, 0),
                18 => (KEY_ESCAPE, 0),
                _ => (rng.next() as u32, rng.next() as u32),
            };
            let event = HohoKeyEvent {
                key,
                character,
                flags,
                time_ms,
                before_caret: before,
            };
            // SAFETY: the session is live; strings end with a zero byte.
            let answer = json(unsafe {
                match rng.below(40) {
                    0 => hoho_session_choose(session, rng.below(12) as u32, time_ms, before),
                    1 => hoho_session_finish(session, time_ms),
                    2 => hoho_session_set_mode(session, rng.below(3) as u32, time_ms),
                    3 => hoho_session_wake(session, time_ms, before),
                    _ => hoho_session_key(session, &event),
                }
            });
            assert!(answer["handled"].is_boolean(), "step {step}");
            let page = candidates(&answer);
            assert!(page.len() <= 9);
            // -1 when nothing is highlighted.
            let highlighted = answer["highlighted"].as_i64().unwrap();
            assert!(highlighted >= -1, "step {step}");
            assert!(answer["mode"].is_string(), "step {step}");
            assert!(
                answer["punctuation"] == "half" || answer["punctuation"] == "full",
                "step {step}"
            );
            if page.is_empty() {
                assert_eq!(highlighted, -1, "step {step}");
            } else {
                assert!(highlighted < page.len() as i64);
                assert!(answer["page"].as_u64().unwrap() < answer["page_count"].as_u64().unwrap());
            }
            if let Some(preedit) = answer.get("preedit") {
                let length = preedit["text"].as_str().unwrap().chars().count() as u64;
                assert!(length > 0);
                assert_eq!(preedit["caret"], length);
                let mut at = 0;
                for segment in preedit["segments"].as_array().unwrap() {
                    assert_eq!(segment["start"], at);
                    at += segment["length"].as_u64().unwrap();
                }
                assert_eq!(at, length, "step {step}: {preedit}");
            }
            if step % 500 == 0 {
                // SAFETY: the engine is open.
                unsafe { hoho_engine_flush(engine) };
            }
        }
        // SAFETY: the session is live and not used again.
        unsafe { hoho_session_free(session) };
    }
    // SAFETY: the engine is open and not used again.
    unsafe { hoho_engine_close(engine) };
}

#[test]
fn the_same_keys_give_the_same_answers() {
    let run = |name: &str| -> Vec<String> {
        let engine = open(&user_dir(name));
        let mut typist = Typist::new(engine, 0);
        let mut seen = Vec::new();
        for word in [
            "hi", "of", "neihou", "the", "nihongo", "hivd", "jnoh", "ext",
        ] {
            for _ in 0..3 {
                seen.push(typist.type_text(word).to_string());
                seen.push(typist.event(KEY_CHARACTER, '2' as u32, 0).to_string());
                seen.push(typist.key(KEY_SPACE).to_string());
            }
        }
        typist.free();
        // SAFETY: the engine is open and not used again.
        unsafe { hoho_engine_close(engine) };
        seen
    };
    assert_eq!(run("same-a"), run("same-b"));
}

#[test]
fn a_session_outlives_its_engine_handle() {
    let engine = open(&user_dir("outlive"));
    let mut typist = Typist::new(engine, 0);
    // The header asks for sessions to be freed first; the other order must
    // still not touch freed memory.
    // SAFETY: the engine handle is not used again.
    unsafe { hoho_engine_close(engine) };
    let answer = typist.type_text("hi");
    assert_eq!(answer["input"], "hi");
    typist.free();
}

#[test]
fn an_app_that_edits_late_gets_no_space_after_an_english_word() {
    let user = user_dir("late-edits");
    let engine = open_quick(&user);
    let commit_of_hello = |late: bool| {
        let mut typist = Typist::new(engine, 0);
        if late {
            // SAFETY: the session is open and used by this thread only.
            unsafe { hoho_session_set_late_edits(typist.session, 1) };
        }
        typist.field = "我".to_owned();
        let answer = typist.type_text("hello");
        let at = candidates(&answer)
            .iter()
            .position(|c| c == "hello")
            .expect("hello is on the first page");
        let answer = typist.event(KEY_CHARACTER, u32::from(b'1') + at as u32, 0);
        let commit = answer["commit"].as_str().unwrap_or_default().to_owned();
        typist.free();
        commit
    };
    assert_eq!(commit_of_hello(false), "hello ");
    assert_eq!(commit_of_hello(true), "hello");
    // SAFETY: the engine is open and no session uses it any more.
    unsafe { hoho_engine_close(engine) };
}

#[test]
fn changing_a_candidate_reorders_without_committing_and_uses_the_visible_page() {
    let user = user_dir("preferences");
    let engine = open_quick(&user);
    let mut typist = Typist::new(engine, 0);
    let first = typist.type_text("hi");
    assert_eq!(first["candidates"][1]["text"], "我");
    assert_eq!(first["candidates"][1]["can_customize"], true);
    assert!(first["candidates"][1].get("base").is_none());
    let action = c("always");
    // SAFETY: the session and engine are live; arguments are NULL or
    // nul-terminated, and returned JSON is read before its next use.
    unsafe {
        let session = typist.session;
        assert!(hoho_session_set_preference(session, 9, action.as_ptr()).is_null());
        assert!(hoho_session_set_preference(session, 1, std::ptr::null()).is_null());
        assert!(hoho_session_set_preference(session, 1, c("unknown").as_ptr()).is_null());
        let reply = json(hoho_session_set_preference(session, 1, action.as_ptr()));
        assert_eq!(reply["preedit"]["text"], "我");
        assert_eq!(reply["input"], "hi");
        assert_eq!(reply["candidates"][0]["text"], "我");
        assert!(reply.get("commit").is_none());
        assert!(reply.get("delete_before").is_none());

        let list = hoho_engine_preferences(engine);
        assert_eq!(
            json(list),
            serde_json::json!([{"key":"hi", "text":"我", "action":"always"}])
        );
        hoho_string_free(list);
        assert_eq!(typist.key(KEY_SPACE)["commit"], "我");
        assert!(hoho_session_set_preference(session, 0, action.as_ptr()).is_null());
        assert_eq!(
            hoho_engine_set_preference(
                engine,
                c("hi").as_ptr(),
                c("我").as_ptr(),
                c("reset").as_ptr()
            ),
            1
        );
        let list = hoho_engine_preferences(engine);
        assert_eq!(json(list), serde_json::json!([]));
        hoho_string_free(list);
    }
    typist.free();
    // SAFETY: the engine is live and is not used again.
    unsafe { hoho_engine_close(engine) }
}

#[test]
fn preference_api_rejects_bad_pointers_and_invalid_utf8() {
    let engine = open(&user_dir("preference-errors"));
    let null = std::ptr::null();
    let bad = [0xff_u8, 0];
    let action = c("always");
    let key = c("hi");
    // SAFETY: all handles are live or NULL, strings are nul-terminated or NULL.
    unsafe {
        assert!(hoho_engine_preferences(std::ptr::null_mut()).is_null());
        assert!(hoho_session_set_preference(std::ptr::null_mut(), 0, action.as_ptr()).is_null());
        assert_eq!(
            hoho_engine_set_preference(engine, key.as_ptr(), null, action.as_ptr()),
            0
        );
        assert_eq!(
            hoho_engine_set_preference(engine, key.as_ptr(), bad.as_ptr().cast(), action.as_ptr()),
            0
        );
        assert_eq!(
            hoho_engine_set_preference(std::ptr::null_mut(), null, null, null),
            0
        );
        hoho_engine_close(engine);
    }
}

#[test]
fn one_off_conversion_accepts_only_utf8_and_keeps_the_users_script() {
    let engine = open(&user_dir("conversion"));
    let key = c("謝謝🙂");
    let bad = [0xff_u8, 0];
    // SAFETY: pointers are NULL or point to a live handle or terminated
    // string. Each returned string is read and freed before closing the engine.
    unsafe {
        assert!(hoho_engine_toggle_chinese(std::ptr::null_mut(), key.as_ptr()).is_null());
        assert!(hoho_engine_toggle_chinese(engine, std::ptr::null()).is_null());
        assert!(hoho_engine_toggle_chinese(engine, bad.as_ptr().cast()).is_null());
        let result = hoho_engine_toggle_chinese(engine, key.as_ptr());
        assert!(!result.is_null());
        assert_eq!(CStr::from_ptr(result).to_str().unwrap(), "谢谢🙂");
        hoho_string_free(result);
        let settings = hoho_engine_settings(engine);
        assert_eq!(json(settings)["script"], "traditional");
        hoho_string_free(settings);
        hoho_engine_close(engine);
    }
}

#[test]
fn looking_up_codes_is_read_only_and_accepts_only_valid_text() {
    let engine = open(&user_dir("input-codes"));
    let key = c("我");
    let bad = [0xff_u8, 0];
    // SAFETY: all handles are live or NULL and all strings are terminated
    // or NULL. Each returned string is read before it is freed exactly once.
    unsafe {
        assert!(hoho_engine_codes(std::ptr::null_mut(), key.as_ptr()).is_null());
        assert!(hoho_engine_codes(engine, std::ptr::null()).is_null());
        assert!(hoho_engine_codes(engine, bad.as_ptr().cast()).is_null());
        let codes = hoho_engine_codes(engine, key.as_ptr());
        let expected = serde_json::json!({"reading":"quick", "key":"hi"});
        assert!(json(codes).as_array().unwrap().contains(&expected));
        hoho_string_free(codes);
        let list = hoho_engine_preferences(engine);
        assert_eq!(json(list), serde_json::json!([]));
        hoho_string_free(list);
        hoho_engine_close(engine);
    }
}

#[test]
fn simplified_candidates_keep_the_spelling_for_code_lookup() {
    let engine = open_quick(&user_dir("simplified-codes"));
    let simplified = c(r#"{"script":"simplified"}"#);
    // SAFETY: the engine is open and the settings string is terminated.
    assert_eq!(
        unsafe { hoho_engine_set_settings(engine, simplified.as_ptr()) },
        1
    );
    let mut typist = Typist::new(engine, 0);
    let page = typist.type_text("jn");
    let row = page["candidates"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["text"] == "输")
        .unwrap();
    assert_eq!(row["base"], "輸");
    typist.free();
    // SAFETY: the engine is live and is not used again.
    unsafe { hoho_engine_close(engine) }
}
