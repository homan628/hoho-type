mod common;

use common::{japanese_lexicon, Rng};
use hoho_core::{
    Answer, Engine, Key, KeyEvent, Learning, Mode, ModeShown, Primary, Reading, Session, Settings,
};

fn engine(primary: Primary) -> Engine {
    let settings = Settings {
        primary,
        ..Settings::default()
    };
    Engine::new(japanese_lexicon(), Learning::in_memory(), settings)
}

struct Typist {
    engine: Engine,
    session: Session,
    field: String,
    time_ms: u64,
}

impl Typist {
    fn new(primary: Primary) -> Typist {
        let mut engine = engine(primary);
        let session = Session::new(&mut engine, Mode::Mixed);
        Typist {
            engine,
            session,
            field: String::new(),
            time_ms: 1_794_577_080_000,
        }
    }

    fn press(&mut self, key: Key) -> Answer {
        self.time_ms += 100;
        let before = self.field.clone();
        let event = KeyEvent::new(key, self.time_ms, Some(&before));
        let answer = self.session.key(&mut self.engine, &event);
        for _ in 0..answer.delete_before {
            self.field.pop();
        }
        self.field.push_str(&answer.commit);
        if !answer.handled {
            match key {
                Key::Character(c) => self.field.push(c),
                Key::Space => self.field.push(' '),
                Key::Return => self.field.push('\n'),
                Key::Backspace => {
                    self.field.pop();
                }
                _ => {}
            }
        }
        answer
    }

    fn type_text(&mut self, text: &str) -> Answer {
        let mut last = None;
        for c in text.chars() {
            last = Some(self.press(Key::Character(c)));
        }
        last.expect("some text")
    }

    fn page(&mut self, text: &str) -> Vec<String> {
        let answer = self.type_text(text);
        answer.candidates.into_iter().map(|c| c.text).collect()
    }
}

#[test]
fn the_main_way_of_typing_keeps_the_first_places() {
    let mut typist = Typist::new(Primary::Fixed(Reading::Quick));
    typist.field = "我".to_owned();
    let page = typist.page("hi");
    assert_eq!(page[..2], ["的", "我"]);
    assert!(page.contains(&"hi".to_owned()));
    // Without a main way of typing every reading gives its best one first.
    let mut typist = Typist::new(Primary::Auto);
    typist.field = "我".to_owned();
    let page = typist.page("hi");
    assert_eq!(page[0], "的");
    let english = page.iter().position(|t| t == "hi").unwrap();
    let second = page.iter().position(|t| t == "我").unwrap();
    assert!(english < second, "{page:?}");
}

#[test]
fn words_typed_piece_by_piece_are_remembered_joined() {
    let mut typist = Typist::new(Primary::Fixed(Reading::Quick));
    // 你 and 好, each committed on its own, right after each other.
    typist.type_text("of");
    typist.press(Key::Space);
    typist.type_text("vd");
    typist.press(Key::Space);
    assert_eq!(typist.field, "你好");
    assert_eq!(typist.engine.learning().words("ofvd")[0].text, "你好");
    // A mark in between breaks the run.
    typist.type_text("mf");
    typist.press(Key::Character(','));
    typist.type_text("o");
    typist.press(Key::Space);
    assert!(typist.engine.learning().words("mfo").is_empty());
    assert!(typist.engine.learning().words("vdmf").len() == 1);
    // So does a key that goes to the app.
    typist.press(Key::Space);
    typist.type_text("k");
    typist.press(Key::Space);
    assert!(typist.engine.learning().words("ok").is_empty());
    // Three in a row give the pairs and the triple.
    let mut typist = Typist::new(Primary::Fixed(Reading::Quick));
    for code in ["of", "vd", "o"] {
        typist.type_text(code);
        typist.press(Key::Space);
    }
    for key in ["ofvd", "vdo", "ofvdo"] {
        assert_eq!(typist.engine.learning().words(key).len(), 1, "{key}");
    }
}

#[test]
fn typing_keeps_old_pairs_without_saving_new_pairs() {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("legacy-pairs-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let snapshot = dir.join(hoho_core::LEARNING_SNAPSHOT_FILE);
    let old_pair = "f\t你\t好\t3\t0";
    std::fs::write(
        &snapshot,
        format!("hoho-learning\t1\nfolded\t0\n{old_pair}\n"),
    )
    .unwrap();
    let mut t = Typist::new(Primary::Fixed(Reading::Quick));
    *t.engine.learning_mut() = Learning::open(&dir);
    for code in ["of", "vd"] {
        t.type_text(code);
        t.press(Key::Space);
    }
    assert_eq!(t.field, "你好");
    assert_eq!(t.engine.learning().words("ofvd")[0].text, "你好");
    assert_eq!(t.engine.learning().after("你", "vd")[0].text, "好");
    for word in ["hello", "world"] {
        t.type_text(word);
        t.press(Key::Return);
    }
    let export = dir.join("export.tsv");
    t.engine.export_learning(&export).unwrap();
    for file in [&snapshot, &export] {
        let text = std::fs::read_to_string(file).unwrap();
        let pairs: Vec<_> = text
            .lines()
            .filter(|line| line.starts_with("f\t"))
            .collect();
        assert_eq!(pairs, [old_pair]);
    }
    let restored = Learning::open(&dir);
    assert_eq!(restored.follows("你")[0].count, 3);
    assert_eq!(restored.words("ofvd")[0].text, "你好");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn moving_the_caret_still_interrupts_chinese_word_learning() {
    let mut t = Typist::new(Primary::Fixed(Reading::Quick));
    t.type_text("of");
    t.press(Key::Space);
    t.field.clear();
    t.type_text("vd");
    t.press(Key::Space);
    assert_eq!(t.field, "好");
    assert!(t.engine.learning().words("ofvd").is_empty());
    assert!(t.engine.learning().after("你", "vd").is_empty());
}

#[test]
fn letters_are_limited_to_sixty_four() {
    let mut typist = Typist::new(Primary::Auto);
    let mut answer = None;
    for _ in 0..200 {
        answer = Some(typist.press(Key::Character('a')));
    }
    let preedit = answer.unwrap().preedit.unwrap();
    assert_eq!(preedit.text.len(), 64);
    assert_eq!(preedit.caret, 64);
}

fn check(answer: &Answer) {
    assert!(answer.candidates.len() <= 9);
    if answer.candidates.is_empty() {
        assert_eq!(answer.highlighted, None);
    } else {
        assert!(answer
            .highlighted
            .is_none_or(|at| at < answer.candidates.len()));
        assert!(answer.page < answer.page_count);
        for (i, line) in answer.candidates.iter().enumerate() {
            assert_eq!(line.label, (i + 1).to_string());
            assert!(!line.text.is_empty());
        }
    }
    if let Some(preedit) = &answer.preedit {
        let length = preedit.text.chars().count();
        assert!(length > 0);
        assert_eq!(preedit.caret, length);
        let mut at = 0;
        for segment in &preedit.segments {
            assert_eq!(segment.start, at);
            assert!(segment.length > 0);
            at += segment.length;
        }
        assert_eq!(at, length);
        assert!(preedit.segments.iter().filter(|s| s.focused).count() <= 1);
        if preedit.text == " " {
            // A space waiting alone after an English word has no menu.
            assert!(answer.candidates.is_empty());
        }
    }
    let json = answer.to_json();
    assert!(json.starts_with('{') && json.ends_with('}'));
}

fn random_event(rng: &mut Rng) -> (Key, [bool; 6]) {
    const LETTERS: &[u8] = b"hivdofonjnohneihounihongokyouwatashiextTHEaeiounnmkq";
    const MARKS: &[u8] = b",.?!;:'\"-=[]()0123456789/\\~^_@# ";
    let key = match rng.below(40) {
        0..=17 => Key::Character(char::from(LETTERS[rng.below(LETTERS.len())])),
        18..=20 => Key::Character(char::from(MARKS[rng.below(MARKS.len())])),
        21 => Key::Character(['中', 'é', '😀', '\u{feff}', '\0', 'ａ'][rng.below(6)]),
        22..=25 => Key::Space,
        26 => Key::Return,
        27..=28 => Key::Backspace,
        29 => Key::Escape,
        30 => Key::Tab,
        31 => [Key::Up, Key::Down, Key::Left, Key::Right][rng.below(4)],
        32 => [Key::PageUp, Key::PageDown, Key::Home, Key::End, Key::Delete][rng.below(5)],
        33..=34 => Key::LeftShift,
        35..=36 => Key::RightShift,
        37 => Key::CapsLock,
        38 => Key::OtherModifier,
        _ => Key::Other,
    };
    let mut flags = [false; 6];
    for flag in &mut flags {
        *flag = rng.below(12) == 0;
    }
    (key, flags)
}

/// Random keys, clicks, mode switches and focus changes: every answer is
/// well formed, and the same keys give the same answers.
#[test]
fn random_keys_never_panic_and_repeat_exactly() {
    let contexts = [
        Some(""),
        Some("我"),
        Some("It is"),
        Some("Done. "),
        Some("これは"),
        Some("x\n"),
        None,
        None,
    ];
    let run = |seed: u64, mode: Mode| -> Vec<String> {
        let mut rng = Rng(seed);
        let mut engine = engine(Primary::Auto);
        // Two text fields share the way of typing and the settings.
        let mut sessions = [
            Session::new(&mut engine, mode),
            Session::new(&mut engine, Mode::Mixed),
        ];
        let mut time_ms = 1_794_577_080_000u64;
        let mut seen = Vec::new();
        for step in 0..4000 {
            time_ms += rng.below(1200) as u64;
            let before = contexts[rng.below(contexts.len())];
            // Now and then the other field gets focus.
            let field = usize::from(rng.below(50) == 0);
            if field == 1 {
                let answer = sessions[0].finish(&mut engine, time_ms);
                check(&answer);
                sessions.swap(0, 1);
                let answer = sessions[0].state(&mut engine);
                check(&answer);
                assert_eq!(sessions[0].mode(&engine), answer.mode, "step {step}");
                seen.push(answer.to_json());
            }
            let session = &mut sessions[0];
            let answer = match rng.below(60) {
                0 => session.choose(&mut engine, rng.below(12), time_ms, before),
                1 => session.finish(&mut engine, time_ms),
                4 => session.wake(&mut engine, time_ms, before),
                2 => {
                    let mode = if rng.below(2) == 0 {
                        Mode::Mixed
                    } else {
                        Mode::English
                    };
                    session.set_mode(&mut engine, mode, time_ms)
                }
                3 => {
                    let settings = [
                        r#"{"primary":"quick"}"#,
                        r#"{"primary":"auto","punctuation":"full"}"#,
                        r#"{"script":"simplified","page_size":3}"#,
                        r#"{"script":"traditional","page_size":9,"punctuation":"half"}"#,
                        r#"{"translation":"english","page_keys":"minus_equal"}"#,
                        r#"{"translation":"auto","page_keys":"brackets","pin_after":2}"#,
                        r#"{"readings":{"quick":false}}"#,
                        r#"{"readings":{"quick":true,"japanese":false}}"#,
                        r#"{"readings":{"japanese":true}}"#,
                        r#"{"english_space":"delayed"}"#,
                        r#"{"english_space":"off"}"#,
                        r#"{"english_space":"shown"}"#,
                        r#"{"english_space":"auto","backspace_takes_back":true}"#,
                        r#"{"backspace_takes_back":false,"left_shift":"english"}"#,
                        r#"{"right_shift":"next","shift_tap_ms":2000}"#,
                        r#"{"left_shift":"none","right_shift":"none"}"#,
                        r#"{"left_shift":"next","page_size":2}"#,
                    ];
                    engine
                        .set_settings_json(settings[rng.below(settings.len())])
                        .unwrap();
                    continue;
                }
                _ => {
                    let (key, flags) = random_event(&mut rng);
                    let event = KeyEvent {
                        key,
                        shift: flags[0],
                        control: flags[1],
                        option: flags[2],
                        command: flags[3],
                        caps_lock: flags[4] && rng.below(4) == 0,
                        release: flags[5],
                        time_ms,
                        before_caret: before,
                    };
                    session.key(&mut engine, &event)
                }
            };
            check(&answer);
            assert_eq!(session.mode(&engine), answer.mode, "step {step}");
            assert_eq!(
                session.punctuation_width(&engine),
                answer.punctuation,
                "step {step}"
            );
            seen.push(answer.to_json());
        }
        engine.flush();
        seen.push(engine.learning().snapshot_text());
        seen
    };
    for seed in [1u64, 0x9E37_79B9_7F4A_7C15, 0xDEAD_BEEF] {
        for mode in [Mode::Mixed, Mode::English] {
            let first = run(seed, mode);
            let second = run(seed, mode);
            assert_eq!(first, second, "seed {seed}");
        }
    }
}

/// The way of typing belongs to the engine: a session that was typing when
/// another one changed it commits what it showed as soon as it is asked.
#[test]
fn sessions_share_the_way_of_typing() {
    let mut engine = engine(Primary::Auto);
    let mut first = Session::new(&mut engine, Mode::Mixed);
    let mut second = Session::new(&mut engine, Mode::Mixed);
    let time_ms = 1_794_577_080_000u64;
    for c in "nihon".chars() {
        first.key(
            &mut engine,
            &KeyEvent::new(Key::Character(c), time_ms, None),
        );
    }
    engine
        .set_settings_json(r#"{"right_shift":"next"}"#)
        .unwrap();
    let mut shift = KeyEvent::new(Key::RightShift, time_ms, None);
    second.key(&mut engine, &shift);
    shift.release = true;
    let answer = second.key(&mut engine, &shift);
    assert_eq!(answer.wake_ms, Some(hoho_core::SHIFT_LATE_KEY_MS));
    let answer = second.wake(&mut engine, time_ms + 150, None);
    assert_eq!(answer.mode, ModeShown::English);
    let answer = first.state(&mut engine);
    assert_eq!(answer.mode, ModeShown::English);
    assert_eq!(answer.commit, "nihon");
    assert!(answer.preedit.is_none());
    // Letters go to the app in the first field now.
    let answer = first.key(
        &mut engine,
        &KeyEvent::new(Key::Character('a'), time_ms, None),
    );
    assert!(!answer.handled);
    // A new field whose entry of the input menu is the one told before
    // stays in the engine's way of typing; another entry changes it.
    let third = Session::new(&mut engine, Mode::Mixed);
    assert_eq!(third.mode(&engine), ModeShown::English);
    let fourth = Session::new(&mut engine, Mode::English);
    assert_eq!(fourth.mode(&engine), ModeShown::English);
    let fifth = Session::new(&mut engine, Mode::Mixed);
    assert_eq!(fifth.mode(&engine), ModeShown::Mixed);
    assert_eq!(first.state(&mut engine).mode, ModeShown::Mixed);
}

/// With `english_space` shown, after an English word a space waits in
/// the text being typed: another English word is committed after it,
/// anything else drops it.
#[test]
fn a_space_waits_after_an_english_word() {
    let mut typist = Typist::new(Primary::Auto);
    typist
        .engine
        .set_settings_json(r#"{"english_space":"shown"}"#)
        .unwrap();
    typist.field = "我".to_owned();
    typist.type_text("hello");
    let answer = typist.press(Key::Space);
    assert_eq!(answer.commit, "hello");
    let preedit = answer.preedit.expect("the space is shown");
    assert_eq!(preedit.text, " ");
    assert_eq!(preedit.caret, 1);
    assert_eq!(preedit.segments.len(), 1);
    assert!(answer.candidates.is_empty());
    let answer = typist.type_text("thanks");
    let preedit = answer.preedit.expect("letters after the space");
    assert_eq!(preedit.text, " thanks");
    assert_eq!(preedit.caret, 7);
    let answer = typist.press(Key::Space);
    assert_eq!(answer.commit, " thanks");
    assert_eq!(typist.field, "我hello thanks");
    // Return with only the space: the space goes, Return goes to the app.
    let answer = typist.press(Key::Return);
    assert!(!answer.handled);
    assert!(answer.preedit.is_none());
    assert_eq!(typist.field, "我hello thanks\n");
    // Leaving the field drops the space and commits nothing.
    typist.type_text("thanks");
    typist.press(Key::Space);
    let answer = typist.session.finish(&mut typist.engine, typist.time_ms);
    assert!(answer.commit.is_empty());
    assert!(answer.preedit.is_none());
    // Letters committed with Return have no space waiting after them.
    typist.type_text("ok");
    let answer = typist.press(Key::Return);
    assert_eq!(answer.commit, "ok");
    assert!(answer.preedit.is_none());
}

/// By default the space after an English word is committed with it; a mark,
/// Chinese or Return takes it away again with `delete_before`. Letters
/// committed with Return get none.
#[test]
fn the_space_after_an_english_word_is_committed_and_can_go_again() {
    let mut typist = Typist::new(Primary::Auto);
    typist.field = "我".to_owned();
    typist.type_text("hello");
    let answer = typist.press(Key::Space);
    assert_eq!(answer.commit, "hello ");
    assert!(answer.preedit.is_none());
    // A mark: the space goes first.
    let answer = typist.press(Key::Character('.'));
    assert!(answer.handled);
    assert_eq!(answer.delete_before, 1);
    assert_eq!(answer.commit, ".");
    assert_eq!(typist.field, "我hello.");
    // Return: the space goes, the key goes on to the app.
    typist.type_text("thanks");
    typist.press(Key::Space);
    assert_eq!(typist.field, "我hello.thanks ");
    let answer = typist.press(Key::Return);
    assert!(!answer.handled);
    assert_eq!(answer.delete_before, 1);
    assert_eq!(typist.field, "我hello.thanks\n");
    // The caret moved: the space is not touched.
    typist.type_text("thanks");
    typist.press(Key::Space);
    typist.field.push('x');
    let answer = typist.press(Key::Character('.'));
    assert!(!answer.handled);
    assert_eq!(answer.delete_before, 0);
    assert_eq!(typist.field, "我hello.thanks\nThanks x.");
    // Letters committed with Return: no space after them.
    typist.type_text("ok");
    let answer = typist.press(Key::Return);
    assert_eq!(answer.commit, "ok");
}

/// Shift held while capitals are typed, or held too long, is not a tap:
/// nothing switches, and no wait is asked for.
#[test]
fn a_shift_held_over_letters_or_too_long_does_not_switch() {
    let mut engine = engine(Primary::Auto);
    engine
        .set_settings_json(r#"{"left_shift":"english","right_shift":"next"}"#)
        .unwrap();
    let mut session = Session::new(&mut engine, Mode::Mixed);
    let time_ms = 1_794_577_080_000u64;
    let shift = |key: Key, release: bool, time_ms: u64| {
        let mut event = KeyEvent::new(key, time_ms, Some(""));
        event.shift = !release;
        event.release = release;
        event
    };
    let capital = |c: char, time_ms: u64| {
        let mut event = KeyEvent::new(Key::Character(c), time_ms, Some(""));
        event.shift = true;
        event
    };
    // Left Shift held over three capitals, let go within the tap time.
    session.key(&mut engine, &shift(Key::LeftShift, false, time_ms));
    for (i, c) in ['H', 'K', 'G'].into_iter().enumerate() {
        session.key(&mut engine, &capital(c, time_ms + 40 + 40 * i as u64));
    }
    let answer = session.key(&mut engine, &shift(Key::LeftShift, true, time_ms + 200));
    assert_eq!(answer.wake_ms, None);
    assert_eq!(answer.mode, ModeShown::Mixed);
    let answer = session.wake(&mut engine, time_ms + 400, Some(""));
    assert_eq!(answer.mode, ModeShown::Mixed);
    // Right Shift held over a question mark.
    session.key(&mut engine, &shift(Key::RightShift, false, time_ms + 1000));
    session.key(&mut engine, &capital('?', time_ms + 1050));
    let answer = session.key(&mut engine, &shift(Key::RightShift, true, time_ms + 1100));
    assert_eq!(answer.wake_ms, None);
    assert_eq!(answer.mode, ModeShown::Mixed);
    // Shift held over a key the engine has no name for (an arrow, F5).
    session.key(&mut engine, &shift(Key::LeftShift, false, time_ms + 2000));
    let mut other = KeyEvent::new(Key::Other, time_ms + 2050, Some(""));
    other.shift = true;
    session.key(&mut engine, &other);
    let answer = session.key(&mut engine, &shift(Key::LeftShift, true, time_ms + 2100));
    assert_eq!(answer.wake_ms, None);
    // Held longer than the tap time, nothing in between.
    session.key(&mut engine, &shift(Key::LeftShift, false, time_ms + 3000));
    let answer = session.key(&mut engine, &shift(Key::LeftShift, true, time_ms + 3400));
    assert_eq!(answer.wake_ms, None);
    assert_eq!(answer.mode, ModeShown::Mixed);
    // A tap proper still switches, after the wait.
    session.key(&mut engine, &shift(Key::LeftShift, false, time_ms + 4000));
    let answer = session.key(&mut engine, &shift(Key::LeftShift, true, time_ms + 4080));
    assert_eq!(answer.wake_ms, Some(150));
    let answer = session.wake(&mut engine, time_ms + 4230, Some(""));
    assert_eq!(answer.mode, ModeShown::English);
}

/// A Shift key let go alone switches only once the moment for a late key
/// has passed with the text before the caret unchanged.
#[test]
fn a_shift_tap_waits_for_a_late_key_and_the_text_before_the_caret() {
    let mut engine = engine(Primary::Auto);
    engine
        .set_settings_json(r#"{"left_shift":"english"}"#)
        .unwrap();
    let mut session = Session::new(&mut engine, Mode::Mixed);
    let time_ms = 1_794_577_080_000u64;
    let shift = |release: bool, time_ms: u64, before: Option<&'static str>| {
        let mut event = KeyEvent::new(Key::LeftShift, time_ms, before);
        event.shift = !release;
        event.release = release;
        event
    };
    // The text before the caret changed while Shift was down: the app took
    // a key the engine did not see.
    session.key(&mut engine, &shift(false, time_ms, Some("a")));
    let answer = session.key(&mut engine, &shift(true, time_ms + 80, Some("a?")));
    assert_eq!(answer.wake_ms, None);
    // It changed after the release, before the wake.
    session.key(&mut engine, &shift(false, time_ms + 1000, Some("a?")));
    let answer = session.key(&mut engine, &shift(true, time_ms + 1080, Some("a?")));
    assert_eq!(answer.wake_ms, Some(150));
    let answer = session.wake(&mut engine, time_ms + 1230, Some("a?!"));
    assert_eq!(answer.mode, ModeShown::Mixed);
    // Unchanged: the switch is made.
    session.key(&mut engine, &shift(false, time_ms + 2000, Some("a?!")));
    session.key(&mut engine, &shift(true, time_ms + 2080, Some("a?!")));
    let answer = session.wake(&mut engine, time_ms + 2230, Some("a?!"));
    assert_eq!(answer.mode, ModeShown::English);
    // A key typed with Shift after the moment has passed comes after the
    // switch: back in mixed typing, the letter is typed there.
    session.key(&mut engine, &shift(false, time_ms + 3000, Some("a?!")));
    session.key(&mut engine, &shift(true, time_ms + 3080, Some("a?!")));
    let mut late = KeyEvent::new(Key::Character('A'), time_ms + 3300, Some("a?!"));
    late.shift = true;
    let answer = session.key(&mut engine, &late);
    assert_eq!(answer.mode, ModeShown::Mixed);
    assert!(answer.handled);
}

#[test]
fn manual_choice_and_next_page_get_bonus_without_changing_counts() {
    let mut t = Typist::new(Primary::Fixed(Reading::Quick));
    t.type_text("hi");
    t.press(Key::Space);
    assert_eq!(t.engine.learning().choice_bonus("hi", "的", None), 0);
    t.type_text("hi");
    t.press(Key::Character('2'));
    assert_eq!(t.engine.learning().choice_bonus("hi", "我", None), 2000);
    assert_eq!(t.engine.learning().count("hi", "我"), 1);
    t.press(Key::Backspace);
    assert_eq!(t.engine.learning().choice_bonus("hi", "我", None), 0);
    t.press(Key::Escape);
    t.engine.set_settings_json(r#"{"page_size":1}"#).unwrap();
    t.type_text("hi");
    assert_eq!(t.press(Key::PageDown).candidates[0].text, "我");
    let result = t
        .session
        .choose(&mut t.engine, 0, t.time_ms + 100, Some(&t.field));
    assert_eq!(result.commit, "我");
    assert_eq!(t.engine.learning().choice_bonus("hi", "我", None), 4000);
    assert_eq!(t.engine.learning().count("hi", "我"), 1);
}

#[test]
fn sentence_and_split_picks_learn_only_the_full_input_and_undo_together() {
    for split in [false, true] {
        let mut t = Typist::new(Primary::Fixed(Reading::Quick));
        t.field = "你".into();
        t.type_text("hivd");
        let (first, second, whole) = if split {
            assert!(t.press(Key::Character('3')).commit.is_empty());
            assert_eq!(t.engine.learning().count("hi", "我"), 0);
            assert_eq!(t.press(Key::Character('2')).commit, "我她");
            ("我", "她", "我她")
        } else {
            assert_eq!(t.press(Key::Space).commit, "的好");
            ("的", "好", "的好")
        };
        let learned = t.engine.learning();
        assert_eq!(learned.count("hivd", whole), 1);
        assert_eq!(learned.after("你", "hivd")[0].text, whole);
        assert_eq!(learned.count("hi", first), 0);
        assert_eq!(learned.count("vd", second), 0);
        assert!(learned.after("你", "hi").is_empty());
        assert!(learned.after(first, "vd").is_empty());
        assert!(learned.ahead_of("hi", second).is_empty());
        t.press(Key::Backspace);
        assert_eq!(t.engine.learning().count("hivd", whole), 0);
        assert!(t.engine.learning().after("你", "hivd").is_empty());
    }
}

#[test]
fn replacing_a_single_character_with_a_completion_is_not_a_ranking_correction() {
    let mut t = Typist::new(Primary::Fixed(Reading::Quick));
    for _ in 0..2 {
        t.type_text("hi");
        t.press(Key::Space);
    }
    t.press(Key::Backspace);
    let mut menu = t.type_text("hi");
    while !menu.candidates.iter().any(|item| item.text == "我們") {
        assert!(menu.page + 1 < menu.page_count);
        menu = t.press(Key::PageDown);
    }
    let at = menu
        .candidates
        .iter()
        .position(|item| item.text == "我們")
        .unwrap();
    let answer = t
        .session
        .choose(&mut t.engine, at, t.time_ms + 100, Some(&t.field));
    assert_eq!(answer.commit, "我們");
    let learned = t.engine.learning();
    assert_eq!(learned.count("hi", "的"), 1);
    assert_eq!(learned.choice_bonus("hi", "的", None), 0);
    assert_eq!(learned.count("hi", "我們"), 1);
}

#[test]
fn correction_undoes_the_original_choice_and_can_itself_be_undone() {
    for restore in [false, true] {
        let mut t = Typist::new(Primary::Fixed(Reading::Quick));
        if restore {
            t.engine
                .set_settings_json(r#"{"backspace_takes_back":true}"#)
                .unwrap();
        }
        for _ in 0..2 {
            t.type_text("hi");
            t.press(Key::Space);
        }
        t.press(Key::Backspace);
        assert_eq!(t.field, "的");
        assert_eq!(t.engine.learning().choice_bonus("hi", "的", None), 0);
        if !restore {
            t.type_text("hi");
        }
        t.press(Key::Character('2'));
        assert_eq!(t.field, "的我");
        let learned = t.engine.learning();
        assert_eq!(learned.count("hi", "的"), 1);
        assert_eq!(learned.count("hi", "我"), 1);
        assert_eq!(learned.choice_bonus("hi", "我", None), 7000);
        assert_eq!(learned.choice_bonus("hi", "的", None), -2000);
        t.press(Key::Backspace);
        let learned = t.engine.learning();
        assert_eq!(learned.choice_bonus("hi", "我", None), 0);
        assert_eq!(learned.choice_bonus("hi", "的", None), 0);
        assert_eq!(learned.count("hi", "我"), 0);
    }
}

#[test]
fn unrelated_edits_and_late_replacements_never_count_as_corrections() {
    for case in [
        "late erase",
        "late retype",
        "different caret",
        "different code",
        "no context",
        "edited",
        "lost focus",
        "disabled",
        "excluded",
        "cancelled",
        "same word",
    ] {
        let mut t = Typist::new(Primary::Fixed(Reading::Quick));
        t.type_text("hi");
        t.press(Key::Space);
        if case == "late erase" {
            t.time_ms += 3000;
        }
        if case == "no context" {
            let erase = KeyEvent::new(Key::Backspace, t.time_ms + 50, None);
            t.session.key(&mut t.engine, &erase);
            t.field.clear();
        } else {
            t.press(Key::Backspace);
        }
        match case {
            "late retype" => t.time_ms += 3000,
            "different caret" => t.field.push('你'),
            "different code" => {
                t.type_text("vd");
                t.press(Key::Space);
                t.field.clear();
            }
            "edited" => {
                t.type_text("ho");
                t.press(Key::Backspace);
                t.press(Key::Backspace);
            }
            "lost focus" => {
                t.session.finish(&mut t.engine, t.time_ms);
            }
            "disabled" => {
                t.engine.set_settings_json(r#"{"learning":false}"#).unwrap();
            }
            "excluded" => {
                t.engine
                    .set_settings_json(r#"{"no_learning_apps":["test"]}"#)
                    .unwrap();
                t.session.set_app(Some("test"));
            }
            "cancelled" => {
                t.press(Key::Escape);
            }
            _ => {}
        }
        t.type_text("hi");
        if case == "same word" {
            t.press(Key::Space);
        } else {
            t.press(Key::Character('2'));
        }
        let learned = t.engine.learning();
        assert_eq!(learned.choice_bonus("hi", "的", None), 0, "{case}");
        let expected = if matches!(case, "disabled" | "excluded" | "same word") {
            0
        } else {
            2000
        };
        assert_eq!(learned.choice_bonus("hi", "我", None), expected, "{case}");
    }
}

#[test]
fn a_one_off_mistake_is_absent_from_disk_after_undo_and_correction() {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("correction-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut t = Typist::new(Primary::Fixed(Reading::Quick));
    *t.engine.learning_mut() = Learning::open(&dir);
    t.type_text("hi");
    t.press(Key::Character('2'));
    assert_eq!(t.field, "我");
    // Even if an idle flush happened in between, the next flush removes
    // the mistaken pick, its context and its manual-choice signal.
    t.engine.flush();
    let snapshot = dir.join(hoho_core::LEARNING_SNAPSHOT_FILE);
    assert!(std::fs::read_to_string(&snapshot).unwrap().contains('我'));
    t.press(Key::Backspace);
    t.engine.flush();
    assert!(!std::fs::read_to_string(&snapshot).unwrap().contains('我'));
    t.type_text("hi");
    t.press(Key::Space);
    assert_eq!(t.field, "的");
    let export = dir.join("export.tsv");
    t.engine.export_learning(&export).unwrap();
    for file in [&snapshot, &export] {
        assert!(!std::fs::read_to_string(file).unwrap().contains('我'));
    }
    let reloaded = Learning::open(&dir);
    assert_eq!(reloaded.choice_bonus("hi", "的", None), 7000);
    assert_eq!(reloaded.choice_bonus("hi", "我", None), 0);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn changing_apps_or_moving_to_an_identical_last_character_ends_a_choice() {
    for case in ["before erase", "after erase", "another caret", "same app"] {
        let mut t = Typist::new(Primary::Fixed(Reading::Quick));
        t.session.set_app(Some("one"));
        t.type_text("hi");
        t.press(Key::Space);
        match case {
            "before erase" => t.session.set_app(Some("two")),
            "another caret" => t.field = "他的".to_owned(),
            _ => {}
        }
        t.press(Key::Backspace);
        let untouched = matches!(case, "before erase" | "another caret");
        assert_eq!(
            t.engine.learning().count("hi", "的"),
            u32::from(untouched),
            "{case}"
        );
        match case {
            "after erase" => t.session.set_app(Some("two")),
            "same app" => t.session.set_app(Some("one")),
            _ => {}
        }
        t.field.clear();
        t.type_text("hi");
        t.press(Key::Character('2'));
        let expected = if case == "same app" { 7000 } else { 2000 };
        assert_eq!(
            t.engine.learning().choice_bonus("hi", "我", None),
            expected,
            "{case}"
        );
    }
}

#[test]
fn deleting_an_english_space_alone_is_not_a_correction() {
    let mut t = Typist::new(Primary::Fixed(Reading::Quick));
    let page = t.page("hi");
    let index = page
        .iter()
        .position(|text| text.eq_ignore_ascii_case("hi"))
        .unwrap();
    t.press(Key::Character(
        char::from_digit(index as u32 + 1, 10).unwrap(),
    ));
    assert!(t.field.eq_ignore_ascii_case("hi "));
    t.press(Key::Backspace);
    assert!(t.field.eq_ignore_ascii_case("hi"));
    let learned = t.engine.learning();
    assert_eq!(learned.count("hi", "hi"), 1);
    assert_eq!(learned.choice_bonus("hi", "hi", None), 2000);
    let page = t.page("hi");
    let index = page.iter().position(|text| text == "我").unwrap();
    t.press(Key::Character(
        char::from_digit(index as u32 + 1, 10).unwrap(),
    ));
    let learned = t.engine.learning();
    assert_eq!(learned.choice_bonus("hi", "hi", None), 2000);
    assert_eq!(learned.choice_bonus("hi", "我", None), 2000);
}

#[test]
fn without_an_assist_dictionary_shift_space_keeps_its_normal_behavior() {
    let mut typist = Typist::new(Primary::Fixed(Reading::Quick));
    let answer = typist.type_text("hi");
    assert!(answer
        .candidates
        .iter()
        .all(|item| item.code_hint.is_none()));
    let mut key = KeyEvent::new(Key::Space, typist.time_ms + 100, Some(""));
    key.shift = true;
    let committed = typist.session.key(&mut typist.engine, &key);
    assert_eq!(committed.commit, answer.candidates[0].text);
}

fn shift_event(key: Key, time_ms: u64, release: bool, held: bool) -> KeyEvent<'static> {
    let mut event = KeyEvent::new(key, time_ms, Some(""));
    event.release = release;
    event.shift = held;
    event
}

#[test]
fn repeated_or_overlapping_shift_events_cannot_rearm_a_tap() {
    use Key::{LeftShift as L, RightShift as R};
    let mut engine = engine(Primary::Auto);
    engine
        .set_settings_json(r#"{"left_shift":"english","right_shift":"next"}"#)
        .unwrap();
    let mut session = Session::new(&mut engine, Mode::Mixed);
    for events in [
        vec![
            (L, 0, false, true),
            (L, 710, false, true),
            (L, 800, true, false),
        ],
        vec![
            (R, 0, false, true),
            (Key::Character('A'), 430, false, true),
            (R, 710, false, true),
            (R, 800, true, false),
        ],
        vec![
            (L, 0, false, true),
            (R, 710, false, true),
            (R, 800, true, true),
            (L, 880, true, false),
        ],
        vec![
            (R, 0, false, true),
            (R, 100, true, true),
            (R, 720, true, false),
        ],
        vec![(L, 900, false, true), (L, 800, true, false)],
    ] {
        for &(key, ms, release, held) in &events {
            let answer = session.key(&mut engine, &shift_event(key, ms, release, held));
            assert_eq!(answer.wake_ms, None, "{events:?}");
            assert_eq!(answer.mode, ModeShown::Mixed);
        }
        assert_eq!(
            session.wake(&mut engine, 1300, Some("")).mode,
            ModeShown::Mixed
        );
        session.finish(&mut engine, 1400);
    }
}

#[test]
fn double_shift_requires_two_clean_taps_on_one_side_in_one_field() {
    use Key::{LeftShift as L, RightShift as R};
    let mut engine = engine(Primary::Auto);
    engine
        .set_settings_json(r#"{"left_shift":"double_english","right_shift":"double_english"}"#)
        .unwrap();
    let mut session = Session::new(&mut engine, Mode::Mixed);
    let tap = |s: &mut Session, e: &mut Engine, side, start| {
        s.key(e, &shift_event(side, start, false, true));
        s.key(e, &shift_event(side, start + 70, true, false))
            .wake_ms
    };
    assert_eq!(tap(&mut session, &mut engine, L, 10), None);
    assert_eq!(tap(&mut session, &mut engine, L, 800), None);
    assert_eq!(tap(&mut session, &mut engine, R, 940), None);
    session.finish(&mut engine, 1030);
    assert_eq!(tap(&mut session, &mut engine, R, 1100), None);
    session.key(
        &mut engine,
        &KeyEvent::new(Key::OtherModifier, 1200, Some("")),
    );
    assert_eq!(tap(&mut session, &mut engine, R, 1300), None);
    assert_eq!(tap(&mut session, &mut engine, R, 1480), Some(150));
    // A delayed shifted key belongs to the second press.
    session.key(&mut engine, &shift_event(Key::Space, 1580, false, true));
    assert_eq!(
        session.wake(&mut engine, 1800, Some("")).mode,
        ModeShown::Mixed
    );
    assert_eq!(tap(&mut session, &mut engine, L, 2000), None);
    assert_eq!(tap(&mut session, &mut engine, L, 2150), Some(150));
    assert_eq!(
        session.wake(&mut engine, 2400, Some("")).mode,
        ModeShown::English
    );
    assert_eq!(tap(&mut session, &mut engine, R, 2500), None);
    assert_eq!(tap(&mut session, &mut engine, R, 2700), Some(150));
    assert_eq!(
        session.wake(&mut engine, 2950, Some("")).mode,
        ModeShown::Mixed
    );
}

#[test]
fn double_shift_allows_up_to_half_a_second_between_clean_taps() {
    for side in [Key::LeftShift, Key::RightShift, Key::UnspecifiedShift] {
        for gap in [404, 500, 501] {
            let mut engine = engine(Primary::Auto);
            engine
                .set_settings_json(
                    r#"{"left_shift":"double_english","right_shift":"double_english"}"#,
                )
                .unwrap();
            let mut session = Session::new(&mut engine, Mode::Mixed);
            let mut tap = |start| {
                session.key(&mut engine, &shift_event(side, start, false, true));
                session
                    .key(&mut engine, &shift_event(side, start + 70, true, false))
                    .wake_ms
            };
            assert_eq!(tap(10), None);
            assert_eq!(
                tap(80 + gap),
                (gap <= 500).then_some(150),
                "{side:?} gap {gap}"
            );
        }
    }
}

#[test]
fn unspecified_shift_rejects_mixed_sides_long_holds_and_late_chords() {
    use Key::{LeftShift as L, RightShift as R, UnspecifiedShift as U};
    let mut engine = engine(Primary::Auto);
    engine
        .set_settings_json(r#"{"left_shift":"double_english","right_shift":"double_english"}"#)
        .unwrap();
    let mut session = Session::new(&mut engine, Mode::Mixed);
    let tap = |s: &mut Session, e: &mut Engine, side, start, duration| {
        s.key(e, &shift_event(side, start, false, true));
        s.key(e, &shift_event(side, start + duration, true, false))
            .wake_ms
    };
    for (i, side) in [L, U, R, U, L, U].into_iter().enumerate() {
        assert_eq!(
            tap(&mut session, &mut engine, side, (i as u64) * 140, 70),
            None
        );
    }
    assert_eq!(tap(&mut session, &mut engine, U, 850, 301), None);
    assert_eq!(tap(&mut session, &mut engine, U, 1220, 70), None);
    assert_eq!(tap(&mut session, &mut engine, U, 1370, 70), Some(150));
    session.key(&mut engine, &shift_event(Key::Space, 1500, false, true));
    assert_eq!(
        session.wake(&mut engine, 1800, Some("")).mode,
        ModeShown::Mixed
    );
}
