mod common;

use hoho_core::{
    Answer, Engine, Key, KeyEvent, Learning, Mode, Primary, Reading, Record, Session, Settings,
};
use serde_json::{json, Value};
use std::{fs, path::PathBuf};

fn new_engine() -> Engine {
    Engine::new(
        common::japanese_lexicon(),
        Learning::in_memory(),
        Settings {
            primary: Primary::Fixed(Reading::Quick),
            ..Settings::default()
        },
    )
}

fn directory(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("hoho-preference-{name}-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    dir
}

fn type_code(engine: &mut Engine, session: &mut Session, code: &str, before: &str) -> Answer {
    let mut answer = None;
    for c in code.chars() {
        answer = Some(session.key(engine, &KeyEvent::new(Key::Character(c), 100, Some(before))));
    }
    answer.unwrap()
}

#[test]
fn an_explicit_phrase_survives_restart_without_leaking_into_automatic_learning_on_edit() {
    let dir = directory("personal");
    let mut engine = Engine::with_lexicon(common::fixture_lexicon(), &dir);
    let phrase = "測試 ABC 🌱";
    engine.set_preference(" ZZ ", phrase, "always").unwrap();
    engine.set_preference("zz", "另一個", "boost").unwrap();
    engine.set_preference("zz", "另一個", "chinese").unwrap();
    engine.set_preference("zz", phrase, "always").unwrap();
    let mut reopened = Engine::with_lexicon(common::fixture_lexicon(), &dir);
    assert_eq!(
        serde_json::from_str::<Value>(&reopened.preferences_json()).unwrap(),
        json!([{"key":"zz","text":phrase,"action":"always"}])
    );
    let mut session = Session::new(&mut reopened, Mode::Mixed);
    let answer = type_code(&mut reopened, &mut session, "zz", "你");
    assert_eq!(answer.candidates[0].text, phrase);
    assert!(reopened.learning().is_empty());
    assert_eq!(
        session
            .key(&mut reopened, &KeyEvent::new(Key::Space, 200, Some("你")))
            .commit,
        phrase
    );
    reopened.set_preference("ZZ", phrase, "reset").unwrap();
    assert_eq!(reopened.preferences_json(), "[]");
    assert_eq!(reopened.learning().count("zz", phrase), 1);
    reopened.set_preference("ZZ", phrase, "forget").unwrap();
    assert_eq!(reopened.learning().count("zz", phrase), 0);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_page_relative_edit_refreshes_the_first_page_without_a_commit() {
    let mut engine = new_engine();
    engine.set_settings_json(r#"{"page_size":2}"#).unwrap();
    let mut session = Session::new(&mut engine, Mode::Mixed);
    let page = type_code(&mut engine, &mut session, "hi", "你");
    assert_eq!(page.candidates.len(), 2);
    assert!(session.set_preference(&mut engine, 2, "always").is_err());
    let next = session.key(&mut engine, &KeyEvent::new(Key::PageDown, 200, Some("你")));
    assert_ne!(next.page, page.page);
    assert_ne!(next.candidates[0].text, page.candidates[0].text);
    let refreshed = session.set_preference(&mut engine, 0, "always").unwrap();
    assert_eq!(refreshed.page, page.page);
    assert_eq!(refreshed.candidates[0].text, next.candidates[0].text);
    assert!(refreshed.commit.is_empty());
    assert_eq!(refreshed.delete_before, 0);
    assert!(engine.learning().is_empty());
}

#[test]
fn forgetting_a_choice_removes_its_bonus_and_context_but_leaves_other_codes_alone() {
    let dir = directory("forget");
    let mut engine = Engine::with_lexicon(common::fixture_lexicon(), &dir);
    engine.set_settings_json(r#"{"primary":"quick"}"#).unwrap();
    let mut session = Session::new(&mut engine, Mode::Mixed);
    type_code(&mut engine, &mut session, "hi", "你");
    let chosen = session.key(
        &mut engine,
        &KeyEvent::new(Key::Character('2'), 200, Some("你")),
    );
    assert_eq!(chosen.commit, "我");
    assert!(engine.learning().choice_bonus("hi", "我", None) > 0);
    assert!(!engine.learning().after("你", "hi").is_empty());
    engine.learning_mut().commit(
        300,
        &[
            Record::ContextNext {
                key: "hi".into(),
                text: "我".into(),
                next: "好".into(),
            },
            Record::Pick {
                key: "ngo".into(),
                text: "我".into(),
                readings: 0,
            },
            Record::Pick {
                key: "hi".into(),
                text: "得".into(),
                readings: 0,
            },
        ],
        0,
    );
    engine.set_preference("hi", "我", "always").unwrap();
    engine.set_preference("hi", "我", "forget").unwrap();
    let restored = Learning::open(&dir);
    assert_eq!(restored.count("hi", "我"), 0);
    assert_eq!(restored.choice_bonus("hi", "我", None), 0);
    assert!(restored.after("你", "hi").is_empty());
    assert!(restored.ahead_of("hi", "好").is_empty());
    assert_eq!(restored.count("ngo", "我"), 1);
    assert_eq!(restored.count("hi", "得"), 1);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn invalid_input_and_storage_failures_do_not_overwrite_other_entries() {
    let dir = directory("invalid");
    let path = dir.join("preferences.json");
    let mut engine = Engine::with_lexicon(common::fixture_lexicon(), &dir);
    engine.set_preference("a-b", "好", "boost").unwrap();
    let before = engine.preferences_json();
    for (key, text) in [
        ("", "我"),
        ("-hi", "我"),
        ("h i", "我"),
        ("hi", " "),
        ("hi", "我\n你"),
        ("hi", "字\u{2028}詞"),
        (&"x".repeat(65), "我"),
        ("z", &"人".repeat(129)),
    ] {
        assert!(engine.set_preference(key, text, "always").is_err());
    }
    assert!(engine.set_preference("hi", "我", "unknown").is_err());
    fs::create_dir(dir.join("preferences.json.tmp")).unwrap();
    assert!(engine.set_preference("hi", "我", "always").is_err());
    assert_eq!(engine.preferences_json(), before);
    assert_eq!(fs::read_to_string(&path).unwrap(), before);
    fs::write(&path, "[{}]").unwrap();
    fs::remove_dir(dir.join("preferences.json.tmp")).unwrap();
    let mut reopened = Engine::with_lexicon(common::fixture_lexicon(), &dir);
    assert!(reopened.set_preference("hi", "我", "always").is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), "[{}]");
    assert_eq!(reopened.preferences_json(), "null");
    let mut no_dir = Engine::with_lexicon(common::fixture_lexicon(), &path);
    assert!(no_dir.set_preference("hi", "我", "always").is_err());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_fragment_keeps_personal_words_without_applying_their_standalone_priority() {
    let mut engine = new_engine();
    engine.set_preference("vd", "好朋友", "always").unwrap();
    let mut session = Session::new(&mut engine, Mode::Mixed);
    assert_eq!(
        type_code(&mut engine, &mut session, "vd", "你").candidates[0].text,
        "好朋友"
    );
    session.key(&mut engine, &KeyEvent::new(Key::Escape, 120, Some("你")));
    type_code(&mut engine, &mut session, "hivd", "你");
    let menu = session.key(
        &mut engine,
        &KeyEvent::new(Key::Character('3'), 200, Some("你")),
    );
    assert_eq!(menu.candidates[0].text, "好");
    let at = menu
        .candidates
        .iter()
        .position(|i| i.text == "好朋友")
        .unwrap();
    assert_eq!(
        session.choose(&mut engine, at, 300, Some("你")).commit,
        "我好朋友"
    );
    assert_eq!(engine.learning().count("vd", "好朋友"), 0);
    assert_eq!(engine.learning().count("hivd", "我好朋友"), 1);
}

#[test]
fn source_info_distinguishes_learned_ranking_manual_pins_and_new_entries() {
    let mut engine = new_engine();
    let mut s = Session::new(&mut engine, Mode::Mixed);
    for n in 0..6 {
        let answer = type_code(&mut engine, &mut s, "hi", "");
        let at = answer
            .candidates
            .iter()
            .position(|c| c.text == "我")
            .unwrap();
        assert_eq!(answer.candidates[at].note, "速成");
        assert_eq!(s.choose(&mut engine, at, 200 + n, Some("")).commit, "我");
    }
    let answer = type_code(&mut engine, &mut s, "hi", "");
    let json: Value = serde_json::from_str(&answer.to_json()).unwrap();
    let first = &json["candidates"][0];
    assert_eq!(first["text"], "我");
    assert_eq!(first["pick_count"], 6);
    assert!(first.get("pinned").is_none());
    for action in ["boost", "always", "chinese", "lower", "reset"] {
        let at = s.menu().iter().position(|i| i.text == "我").unwrap();
        let answer = s.set_preference(&mut engine, at, action).unwrap();
        let json: Value = serde_json::from_str(&answer.to_json()).unwrap();
        let row = json["candidates"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["text"] == "我")
            .unwrap();
        assert_eq!(row["note"], "速成");
        assert_eq!(
            row["pinned"].as_bool().unwrap_or(false),
            matches!(action, "always" | "chinese")
        );
        assert_eq!(
            row["preference"].as_str(),
            (action != "reset").then_some(action)
        );
        assert_eq!(row["pick_count"], 6);
    }
    s.key(&mut engine, &KeyEvent::new(Key::Escape, 250, Some("")));
    engine.set_preference("hi", "你好！", "always").unwrap();
    for _ in 0..2 {
        let answer = type_code(&mut engine, &mut s, "hi", "");
        assert_eq!(answer.candidates[0].text, "你好！");
        assert_eq!(answer.candidates[0].note, "自訂");
        assert_eq!(s.choose(&mut engine, 0, 300, Some("")).commit, "你好！");
    }
    assert_eq!(engine.learning().count("hi", "你好！"), 2);
    engine
        .set_settings_json(r#"{"no_learning_apps":["local.private"]}"#)
        .unwrap();
    s.set_app(Some("local.private"));
    let invisible = type_code(&mut engine, &mut s, "hi", "");
    assert!(!invisible.to_json().contains("pick_count"));
}

#[test]
fn learned_phrases_and_previews_do_not_copy_single_character_metadata() {
    let mut engine = new_engine();
    let mut s = Session::new(&mut engine, Mode::Mixed);
    type_code(&mut engine, &mut s, "hi", "你");
    assert_eq!(s.choose(&mut engine, 1, 200, Some("你")).commit, "我");
    type_code(&mut engine, &mut s, "vd", "你我");
    assert_eq!(s.choose(&mut engine, 1, 300, Some("你我")).commit, "她");
    engine.set_preference("hi", "我", "always").unwrap();
    let joined = type_code(&mut engine, &mut s, "hivd", "你");
    assert!(joined
        .candidates
        .iter()
        .any(|c| c.text == "我她" && c.note == "學習"));
    assert!(joined
        .candidates
        .iter()
        .any(|c| c.text == "的好" && c.note == "拼句"));
    let json: Value = serde_json::from_str(&joined.to_json()).unwrap();
    let prefix = json["candidates"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["text"] == "我")
        .unwrap();
    assert_eq!(prefix["note"], "速成");
    assert!(prefix.get("pinned").is_none() && prefix.get("pick_count").is_none());
    let learned = joined
        .candidates
        .iter()
        .position(|c| c.text == "我她")
        .unwrap();
    let pinned = s.set_preference(&mut engine, learned, "always").unwrap();
    assert_eq!(pinned.candidates[0].text, "我她");
    assert_eq!(pinned.candidates[0].note, "學習");
    assert!(pinned.candidates[0].pinned);
}
