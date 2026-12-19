mod common;

use hoho_core::{Answer, Engine, Key, KeyEvent, Learning, Mode, Punctuation, Session, Settings};

fn engine() -> Engine {
    Engine::new(
        common::japanese_lexicon(),
        Learning::in_memory(),
        Settings {
            auto_punctuation: true,
            ..Settings::default()
        },
    )
}

fn type_code(engine: &mut Engine, session: &mut Session, code: &str, before: &str) -> Answer {
    let mut reply = None;
    for c in code.chars() {
        reply = Some(session.key(engine, &KeyEvent::new(Key::Character(c), 100, Some(before))));
    }
    reply.unwrap()
}

#[test]
fn a_dotted_address_may_only_retract_its_own_latest_learning() {
    for interleaved in [false, true] {
        let mut engine = Engine::new(
            common::fixture_lexicon(),
            Learning::in_memory(),
            Settings {
                primary: hoho_core::Primary::Fixed(hoho_core::Reading::Quick),
                auto_punctuation: true,
                ..Settings::default()
            },
        );
        let mut first = Session::new(&mut engine, Mode::Mixed);
        let mut second = Session::new(&mut engine, Mode::Mixed);
        let prefix = type_code(&mut engine, &mut first, "hi.", "");
        assert_eq!(prefix.commit, "的。");
        assert_eq!(engine.learning().count("hi", "的"), 1);
        if interleaved {
            type_code(&mut engine, &mut second, "of", "");
            second.key(&mut engine, &KeyEvent::new(Key::Space, 100, Some("")));
            assert_eq!(engine.learning().count("of", "你"), 1);
        }
        let reply = type_code(&mut engine, &mut first, "ok@", &prefix.commit);
        if interleaved {
            assert_eq!(reply.delete_before, 0);
            assert_eq!(reply.commit, "ok@");
            assert_eq!(engine.learning().count("hi", "的"), 1);
            assert_eq!(engine.learning().count("of", "你"), 1);
        } else {
            assert_eq!(reply.delete_before, 2);
            assert_eq!(reply.commit, "hi.ok@");
            assert_eq!(engine.learning().count("hi", "的"), 0);
        }
    }
}

#[test]
fn the_width_tracks_a_choice_and_only_auto_mode_sets_the_json_flag() {
    let mut engine = engine();
    let mut session = Session::new(&mut engine, Mode::Mixed);
    let first = type_code(&mut engine, &mut session, "nihongo", "Hello ");
    assert_eq!(first.punctuation, Punctuation::Full);
    assert!(first.to_json().contains(r#""auto_punctuation":true"#));
    let mut switch = KeyEvent::new(Key::Character('.'), 200, Some("Hello "));
    switch.control = true;
    let manual = session.key(&mut engine, &switch);
    assert_eq!(manual.punctuation, Punctuation::Half);
    assert!(!manual.to_json().contains("auto_punctuation"));
    assert!(!engine.settings().auto_punctuation);
}

#[test]
fn international_personal_phrases_retain_their_own_spelling_and_spacing() {
    let mut engine = engine();
    let mut session = Session::new(&mut engine, Mode::Mixed);
    let mut field = String::new();
    for (code, word) in [
        ("als", "A. Lange & Söhne"),
        ("ec", "École"),
        ("kr", "서울"),
        ("bk", "부산"),
    ] {
        engine.set_preference(code, word, "always").unwrap();
        for c in code.chars() {
            let reply = session.key(
                &mut engine,
                &KeyEvent::new(Key::Character(c), 100, Some(&field)),
            );
            for _ in 0..reply.delete_before {
                field.pop();
            }
            assert!(reply.commit.is_empty());
        }
        let chosen = session.key(&mut engine, &KeyEvent::new(Key::Space, 200, Some(&field)));
        field.push_str(&chosen.commit);
        assert!(field.ends_with(&format!("{word} ")));
        assert!(engine.learning().after("^", code).is_empty());
    }
    let mark = type_code(&mut engine, &mut session, ",", &field);
    assert_eq!(mark.delete_before, 1);
    field.pop();
    field.push_str(&mark.commit);
    assert_eq!(field, "A. Lange & Söhne École 서울 부산,");
}

#[test]
fn a_japanese_candidate_does_not_force_full_width_after_the_caret_moves() {
    let mut engine = engine();
    let mut session = Session::new(&mut engine, Mode::Mixed);
    type_code(&mut engine, &mut session, "nihongo", "");
    let chosen = session.key(&mut engine, &KeyEvent::new(Key::Space, 200, Some("")));
    assert_eq!(chosen.commit, "日本語");
    let mark = type_code(&mut engine, &mut session, ",", "Söhne ");
    assert!(!mark.handled);
    assert_eq!(mark.delete_before, 0);
    assert_eq!(mark.punctuation, Punctuation::Half);
}

#[test]
fn raw_han_fallback_respects_the_setting_without_confusing_kana_or_latin() {
    let mut engine = engine();
    let mut session = Session::new(&mut engine, Mode::Mixed);
    assert_eq!(type_code(&mut engine, &mut session, ",", "愛").commit, "，");
    engine
        .set_settings_json(r#"{"prefer_japanese_comma":true}"#)
        .unwrap();
    for (before, mark) in [
        ("愛", "、"),
        ("今日は愛", "、"),
        ("你好，愛", "，"),
        ("Hello", ""),
    ] {
        let answer = type_code(&mut engine, &mut session, ",", before);
        assert_eq!(answer.commit, mark);
    }
    assert!(engine
        .set_settings_json(r#"{"prefer_japanese_comma":"ja"}"#)
        .is_err());
    assert!(engine.settings().prefer_japanese_comma);
}

#[test]
fn a_shared_personal_word_uses_the_caret_context_independently_of_ordering() {
    let mut engine = engine();
    engine
        .set_settings_json(r#"{"context_order":false}"#)
        .unwrap();
    engine.set_preference("custom", "愛", "always").unwrap();
    for (before, mark) in [("これは", "、"), ("我", "，")] {
        let mut session = Session::new(&mut engine, Mode::Mixed);
        type_code(&mut engine, &mut session, "custom", before);
        let reply = type_code(&mut engine, &mut session, ",", before);
        assert_eq!(reply.commit, format!("愛{mark}"));
    }
}
