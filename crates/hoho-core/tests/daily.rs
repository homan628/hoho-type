mod common;

use hoho_core::{Engine, Key, KeyEvent, Learning, Mode, Record, Session, Settings};
use serde_json::Value;
fn user(case: &str) -> std::path::PathBuf {
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!(
        "daily-{}-{}",
        std::process::id(),
        case
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn snippets_survive_reopening_and_learning_reset() {
    let dir = user("snippets");
    let mut engine = Engine::with_lexicon(common::japanese_lexicon(), &dir);
    assert!(!engine.set_snippet("bad key", "test"));
    assert!(!engine.set_snippet("nul", "bad\0input"));
    assert!(engine.set_snippet("sig", "Test\n{date} {time}"));
    engine.clear_learning();
    drop(engine);
    let mut e = Engine::with_lexicon(common::japanese_lexicon(), &dir);
    let mut s = Session::new(&mut e, Mode::Mixed);
    for c in ";sig".chars() {
        s.key(
            &mut e,
            &KeyEvent::new(Key::Character(c), 1_794_577_080_000, Some("")),
        );
    }
    let answer = s.key(
        &mut e,
        &KeyEvent::new(Key::Return, 1_794_577_080_000, Some("")),
    );
    assert_eq!(answer.commit, "Test\n2026-11-13 21:38");
    assert!(e.learning().picks("sig").is_empty());
    assert!(e.set_snippet("sig", ""));
    assert_eq!(e.snippets_json(), "[]");
}

#[test]
fn a_bad_snippet_file_cannot_be_overwritten() {
    let dir = user("bad");
    std::fs::write(dir.join("snippets.json"), "oops").unwrap();
    let mut e = Engine::with_lexicon(common::japanese_lexicon(), &dir);
    assert_eq!(e.snippets_json(), "null");
    assert!(!e.set_snippet("addr", "here"));
    assert_eq!(
        std::fs::read_to_string(dir.join("snippets.json")).unwrap(),
        "oops"
    );
}

#[test]
fn query_and_reset_are_limited_to_one_code_and_keep_preferences() {
    let dir = user("learning");
    let mut e = Engine::with_lexicon(common::japanese_lexicon(), &dir);
    e.set_preference("hi", "我", "always").unwrap();
    for (k, t) in [("hi", "我"), ("hi", "我"), ("hiao", "我是")] {
        e.learning_mut().commit(
            1_794_577_080_000,
            &[Record::Pick {
                key: k.into(),
                text: t.into(),
                readings: 1,
            }],
            3,
        );
    }
    let rows: Value = serde_json::from_str(&e.learning_info_json("hi", 1_794_577_081_000)).unwrap();
    assert_eq!(rows[0]["count"], 2);
    assert_eq!(rows[0]["score"], 4);
    assert_eq!(rows[0]["day"], "2026-11-13");
    assert!(!e.reset_learning(""));
    assert!(e.reset_learning("hi"));
    drop(e);
    let e = Engine::with_lexicon(common::japanese_lexicon(), &dir);
    assert_eq!(e.learning().count("hi", "我"), 0);
    assert_eq!(e.learning().count("hiao", "我是"), 1);
    assert!(e.preferences_json().contains("always"));
}

#[test]
fn plain_shift_never_changes_mode_when_used_for_a_capital() {
    let mut e = Engine::new(
        common::japanese_lexicon(),
        Learning::in_memory(),
        Settings::default(),
    );
    e.set_settings_json(r#"{"left_shift":"english","right_shift":"english"}"#)
        .unwrap();
    for side in [Key::LeftShift, Key::RightShift, Key::UnspecifiedShift] {
        let mut s = Session::new(&mut e, Mode::Mixed);
        let mut down = KeyEvent::new(side, 10, Some(""));
        down.shift = true;
        s.key(&mut e, &down);
        let mut letter = KeyEvent::new(Key::Character('A'), 40, Some(""));
        letter.shift = true;
        s.key(&mut e, &letter);
        let mut up = KeyEvent::new(side, 60, Some(""));
        up.release = true;
        assert_eq!(s.key(&mut e, &up).wake_ms, None);
        s.finish(&mut e, 400);
    }
}

#[test]
fn plain_shift_rejects_caret_movement_outside_the_last_64_characters() {
    let mut engine = Engine::new(
        common::fixture_lexicon(),
        Learning::in_memory(),
        Settings::default(),
    );
    engine
        .set_settings_json(r#"{"left_shift":"english"}"#)
        .unwrap();
    let mut session = Session::new(&mut engine, Mode::Mixed);

    // TSF can report up to 128 UTF-16 units. The application handled Left
    // itself, so there is no intervening key event for the engine to see.
    let before = "a".repeat(70);
    let after = "a".repeat(69);
    let mut down = KeyEvent::new(Key::LeftShift, 10, Some(&before));
    down.shift = true;
    session.key(&mut engine, &down);
    let mut up = KeyEvent::new(Key::LeftShift, 60, Some(&after));
    up.release = true;
    let answer = session.key(&mut engine, &up);
    session.wake(&mut engine, 400, Some(&after));
    assert_eq!(session.mode(&engine), hoho_core::ModeShown::Mixed);
    assert_eq!(answer.wake_ms, None);
}

#[test]
fn paired_closers_are_marked_not_inserted_and_never_duplicated() {
    let mut e = Engine::new(
        common::japanese_lexicon(),
        Learning::in_memory(),
        Settings::default(),
    );
    e.set_settings_json(r#"{"paired_punctuation":true,"punctuation":"full"}"#)
        .unwrap();
    let mut s = Session::new(&mut e, Mode::Mixed);
    let mut press = |key, context: &str| s.key(&mut e, &KeyEvent::new(key, 0, Some(context)));
    let a = press(Key::Character('['), "");
    assert_eq!(a.commit, "「");
    let edit = a.preedit.unwrap();
    assert_eq!((edit.text.as_str(), edit.caret), ("」", 0));
    let a = press(Key::Character('('), "「");
    assert_eq!(a.preedit.unwrap().text, "）」");
    assert_eq!(press(Key::Tab, "「（").commit, "）");
    let closed = press(Key::Character(']'), "「（）");
    assert_eq!(closed.commit, "」");
    assert!(closed.preedit.is_none());
    let _ = press(Key::Character('<'), "");
    let del = press(Key::Backspace, "《");
    assert_eq!(del.delete_before, 1);
    assert!(del.preedit.is_none());
}

#[test]
fn settings_are_applied_only_after_the_whole_update_is_saved() {
    let dir = user("settings").join("first-run");
    let mut e = Engine::with_lexicon(common::fixture_lexicon(), &dir);
    assert!(dir.is_dir());
    e.set_settings_json(r#"{"primary":"pinyin","left_shift":"english"}"#)
        .unwrap();
    let path = dir.join(hoho_core::SETTINGS_FILE);
    let before = e.settings_json();
    let original = std::fs::read(&path).unwrap();

    // A directory in place of the staging file blocks writes even as root.
    let blocked = path.with_extension("json.tmp");
    std::fs::create_dir(&blocked).unwrap();
    let changes = r#"{"primary":"quick","left_shift":"none","auto_punctuation":true}"#;
    assert!(e.set_settings_json(changes).is_err());
    assert_eq!(e.settings_json(), before);
    assert_eq!(std::fs::read(&path).unwrap(), original);

    std::fs::remove_dir(&blocked).unwrap();
    e.set_settings_json(changes).unwrap();
    let reopened = Engine::with_lexicon(common::fixture_lexicon(), &dir);
    assert_eq!(e.settings_json(), reopened.settings_json());
    assert_ne!(e.settings_json(), before);
}

#[test]
fn manual_translations_are_listed_and_reset_atomically_for_the_exact_code() {
    let dir = user("translation-reset");
    let mut engine = Engine::with_lexicon(common::fixture_lexicon(), &dir);
    let now = 1_794_577_080_000;
    engine.set_preference("input", "輸入", "always").unwrap();
    for (key, text) in [
        ("input", "入力"),
        ("tr:input:input", "入力"),
        ("tr:input:input", "入力"),
        ("tr:input:輸入", "input"),
        ("tr:inputx:input", "入力"),
        ("inputx", "輸入"),
        ("@J:can4", "塵"),
    ] {
        engine.learning_mut().commit(
            now,
            &[Record::Pick {
                key: key.into(),
                text: text.into(),
                readings: 0,
            }],
            3,
        );
    }
    engine.learning_mut().flush();
    let info = engine.learning_info_json("input", now);
    let rows: Vec<Value> = serde_json::from_str(&info).unwrap();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0]["text"], "入力");
    assert_eq!(rows[0]["translationSource"], "input");
    assert_eq!(rows[0]["count"], 2);
    assert_eq!(rows[0]["score"], 4);
    assert!(rows
        .iter()
        .any(|r| r["translationSource"] == "輸入" && r["text"] == "input"));
    assert!(rows
        .iter()
        .any(|r| r.get("translationSource").is_none() && r["text"] == "入力"));
    assert_eq!(engine.learning_info_json("tr:input:input", now), "[]");
    assert!(!engine.reset_learning("tr:input:input"));

    let temp = dir.join("learning.tsv.tmp");
    std::fs::create_dir(&temp).unwrap();
    assert!(!engine.reset_learning("input"));
    assert_eq!(engine.learning_info_json("input", now), info);
    let reopened = Engine::with_lexicon(common::fixture_lexicon(), &dir);
    assert_eq!(reopened.learning_info_json("input", now), info);
    std::fs::remove_dir(temp).unwrap();
    assert!(engine.reset_learning("input"));
    assert_eq!(engine.learning_info_json("input", now), "[]");
    drop(engine);
    let reopened = Engine::with_lexicon(common::fixture_lexicon(), &dir);
    assert_eq!(reopened.learning_info_json("input", now), "[]");
    assert_eq!(reopened.learning().count("tr:input:input", "入力"), 0);
    assert_eq!(reopened.learning().count("tr:input:輸入", "input"), 0);
    assert_eq!(reopened.learning().count("tr:inputx:input", "入力"), 1);
    assert_eq!(reopened.learning().count("inputx", "輸入"), 1);
    assert_eq!(reopened.learning().count("@J:can4", "塵"), 1);
    assert!(reopened.preferences_json().contains("always"));
}
