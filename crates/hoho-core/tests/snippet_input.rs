mod common;

use hoho_core::{Engine, Key, KeyEvent, Mode, Session};

#[test]
fn saved_multiline_shortcuts_work_after_reopen_for_both_semicolons() {
    let folder = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("snippet-input-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let mut engine = Engine::with_lexicon(common::fixture_lexicon(), &folder);
    let longest = "x".repeat(32);
    for key in ["sig", longest.as_str()] {
        assert!(engine.set_snippet(key, "你好\n{date} {time}"));
    }
    drop(engine);

    let mut engine = Engine::with_lexicon(common::fixture_lexicon(), &folder);
    let mut session = Session::new(&mut engine, Mode::Mixed);
    let time = 1_794_577_080_000;
    for mark in [';', '；'] {
        for key in ["SIG", longest.as_str()] {
            for ch in std::iter::once(mark).chain(key.chars()) {
                let reply =
                    session.key(&mut engine, &KeyEvent::new(Key::Character(ch), time, None));
                assert!(reply.handled && reply.commit.is_empty());
                assert_eq!(reply.delete_before, 0);
            }
            let reply = session.key(&mut engine, &KeyEvent::new(Key::Space, time, None));
            assert_eq!(reply.commit, "你好\n2026-11-13 21:38");
            assert_eq!(reply.delete_before, 0);
            assert!(engine
                .learning()
                .picks(&key.to_ascii_lowercase())
                .is_empty());
        }
    }
}

#[test]
fn a_custom_date_shortcut_still_works_with_one_chinese_reading() {
    let mut engine = Engine::new(
        common::fixture_lexicon(),
        hoho_core::Learning::in_memory(),
        hoho_core::Settings::default(),
    );
    assert!(engine.set_snippet("date", "約會 {date}"));
    engine
        .set_settings_json(r#"{"left_shift":"next","shift_cycle":["mixed","quick"]}"#)
        .unwrap();
    let mut session = Session::new(&mut engine, Mode::Mixed);
    let time = 1_794_577_080_000;
    let mut event = KeyEvent::new(Key::LeftShift, time, Some(""));
    event.shift = true;
    session.key(&mut engine, &event);
    event.shift = false;
    event.release = true;
    event.time_ms += 50;
    session.key(&mut engine, &event);
    session.wake(&mut engine, time + 300, Some(""));
    assert_eq!(session.only(&engine), Some(hoho_core::Reading::Quick));
    for ch in ";date".chars() {
        session.key(
            &mut engine,
            &KeyEvent::new(Key::Character(ch), time + 500, Some("")),
        );
    }
    let reply = session.key(
        &mut engine,
        &KeyEvent::new(Key::Space, time + 600, Some("")),
    );
    assert_eq!(reply.commit, "約會 2026-11-13");
}
