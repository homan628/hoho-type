mod common;

use hoho_core::{
    Dict, DictBuilder, DictKind, Engine, Key, KeyEvent, Learning, Mode, Session, Settings,
};
use serde_json::json;

fn engine() -> Engine {
    let mut lexicon = common::japanese_lexicon();
    let mut builder = DictBuilder::new(DictKind::Languages);
    for (key, text) in [
        ("brands:hello", "Hello"),
        ("brands:digitalocean", "DigitalOcean"),
        (
            "brands:digitaloceanappplatform",
            "DigitalOcean App Platform",
        ),
        ("brands:alange", "A. Lange & Söhne"),
        ("fr:cafe", "café"),
        ("es:cafe", "café"),
        ("de:munchen", "München"),
        ("it:citta", "città"),
        ("places:dalat", "Đà Lạt"),
    ] {
        builder.add(key.as_bytes(), text, 30.0).unwrap();
    }
    builder
        .add(
            b"brands:digitalequipmentcorporation",
            "Digital Equipment Corporation",
            1.0,
        )
        .unwrap();
    lexicon
        .insert(
            DictKind::Languages,
            Dict::from_bytes(builder.build().unwrap()).unwrap(),
        )
        .unwrap();
    Engine::new(lexicon, Learning::in_memory(), Settings::default())
}

fn typed(engine: &mut Engine, input: &str) -> Session {
    let mut session = Session::new(engine, Mode::Mixed);
    for letter in input.chars() {
        session.key(
            engine,
            &KeyEvent::new(Key::Character(letter), 100, Some("你")),
        );
    }
    session
}

#[test]
fn extra_settings_are_optional_validated_and_round_trip_without_changing_manual_width() {
    let mut settings = Settings::default();
    assert_eq!(settings.extra_languages, ["brands", "people", "places"]);
    assert!(!settings.auto_punctuation);
    settings.apply_json(&json!({"auto_punctuation":true,"punctuation":"full","extra_languages":["de","es","es","ko"]})).unwrap();
    assert_eq!(settings.extra_languages, ["de", "es", "ko"]);
    let saved = settings.to_json();
    assert_eq!(saved["punctuation"], "full");
    let mut restored = Settings::default();
    restored.apply_json(&saved).unwrap();
    assert_eq!(settings, restored);
    for invalid in [json!(["de", "bad"]), json!([null]), json!(3)] {
        assert!(settings
            .apply_json(&json!({"auto_punctuation":false,"extra_languages":invalid}))
            .is_err());
        assert_eq!(settings, restored);
    }
    settings.apply_json(&json!({"extra_languages":[]})).unwrap();
    assert!(settings.extra_languages.is_empty());
}

#[test]
fn one_spelling_shared_by_two_languages_remains_until_both_are_off() {
    let mut engine = engine();
    for options in [r#"["fr","es"]"#, r#"["es"]"#] {
        engine
            .set_settings_json(&format!(r#"{{"extra_languages":{options}}}"#))
            .unwrap();
        let mut session = typed(&mut engine, "cafe");
        let menu = session.menu();
        assert_eq!(menu.iter().filter(|row| row.text == "café").count(), 1);
        let pos = menu.iter().position(|r| r.text == "café").unwrap();
        session.choose(&mut engine, pos, 200, Some("你"));
    }
    engine
        .set_settings_json(r#"{"extra_languages":[]}"#)
        .unwrap();
    assert!(!typed(&mut engine, "cafe")
        .menu()
        .iter()
        .any(|i| i.text == "café"));
    assert_eq!(engine.learning().count("cafe", "café"), 2);
}

#[test]
fn the_prefix_choice_keeps_its_own_key_and_language_switch() {
    let mut engine = engine();
    let mut session = typed(&mut engine, "alan");
    let row = session
        .menu()
        .iter()
        .position(|i| i.text == "A. Lange & Söhne")
        .unwrap();
    assert!(row < 9);
    let answer = session.choose(&mut engine, row, 200, Some("你"));
    assert_eq!(answer.commit, "A. Lange & Söhne ");
    assert_eq!(
        typed(&mut engine, "alan").menu()[0].text,
        "A. Lange & Söhne"
    );
    engine
        .set_settings_json(r#"{"extra_languages":["de","it"]}"#)
        .unwrap();
    assert!(!typed(&mut engine, "alan")
        .menu()
        .iter()
        .any(|i| i.text == "A. Lange & Söhne"));
    assert!(typed(&mut engine, "munchen")
        .menu()
        .iter()
        .any(|i| i.text == "München"));
    assert!(typed(&mut engine, "citta")
        .menu()
        .iter()
        .any(|i| i.text == "città"));
}

#[test]
fn sentence_capitalization_keeps_both_sources_without_changing_the_lowercase_word() {
    let mut engine = engine();
    let mut session = Session::new(&mut engine, Mode::Mixed);
    for letter in "hello".chars() {
        session.key(
            &mut engine,
            &KeyEvent::new(Key::Character(letter), 100, Some("")),
        );
    }
    let menu = session.menu();
    assert_eq!(menu.iter().filter(|row| row.text == "Hello").count(), 1);
    assert_eq!(menu[0].text, "Hello");
    assert_eq!(menu[0].sources, ["英文", "品牌"]);
    assert_eq!(menu[1].text, "hello");
    assert!(!menu[1].sources.iter().any(|s| s == "品牌"));
}

#[test]
fn an_old_brand_pick_below_the_new_completion_limit_obeys_the_switch() {
    let mut engine = engine();
    let old = "Digital Equipment Corporation";
    engine.learning_mut().commit(
        10,
        &[hoho_core::Record::Pick {
            key: "digital".into(),
            text: old.into(),
            readings: 0,
        }],
        5,
    );
    assert!(typed(&mut engine, "digital")
        .menu()
        .iter()
        .any(|i| i.text == old));
    engine
        .set_settings_json(r#"{"extra_languages":["places"]}"#)
        .unwrap();
    assert!(!typed(&mut engine, "digital")
        .menu()
        .iter()
        .any(|i| i.text == old));
    assert_eq!(engine.learning().count("digital", old), 1);
}
