mod common;

use hoho_core::{Engine, Key, KeyEvent, Learning, Mode, Session, Settings};

fn compose(engine: &mut Engine, input: &str) -> Session {
    let mut session = Session::new(engine, Mode::Mixed);
    for c in input.chars() {
        let event = KeyEvent::new(Key::Character(c), 100, Some(""));
        let answer = session.key(engine, &event);
        assert!(answer.handled && answer.commit.is_empty());
    }
    session
}

#[test]
fn selecting_korean_keeps_a_single_choice_per_code_and_respects_the_language_switch() {
    let mut engine = Engine::new(
        common::japanese_lexicon(),
        Learning::in_memory(),
        Settings::default(),
    );
    for (input, word) in [
        ("dkssudgktpdy", "안녕하세요"),
        ("gamsahamnida", "감사합니다"),
    ] {
        engine
            .set_settings_json(r#"{"extra_languages":["ko"]}"#)
            .unwrap();
        let mut session = compose(&mut engine, input);
        let menu = session.menu();
        assert_eq!(menu.iter().filter(|i| i.text == word).count(), 1);
        let row = menu.iter().position(|i| i.text == word).unwrap();
        assert!(
            row < engine.settings().page_size,
            "the word should be on the first page"
        );
        let selected = session.choose(&mut engine, row, 200, Some(""));
        assert_eq!(selected.commit, format!("{word} "));
        assert_eq!(engine.learning().count(input, word), 1);
        assert_eq!(compose(&mut engine, input).menu()[0].text, word);
        engine
            .set_settings_json(r#"{"extra_languages":[]}"#)
            .unwrap();
        assert!(compose(&mut engine, input)
            .menu()
            .iter()
            .all(|item| item.text != word));
        assert_eq!(engine.learning().count(input, word), 1);
    }
}
