//! Key-by-key regressions for everyday mixed typing: addresses, periods,
//! switching between Chinese and English, the menu, Return and focus.
//!
//! Every key is synthetic and runs on the handwritten tables of
//! `tests/scripts/tables`, so these cases run without the downloaded
//! dictionaries (the scripts in `tests/scripts/full` are skipped then).
//!
//! A step is one line: `key | used | text | typing | mode`.
//!
//! - `key`: a character, or `Space`, `Return`, `S-Return`, `BS`, `Esc`,
//!   `Tab`, `Up`, `Down`, `PgDn`, `Caps`, `Menu:English`, `Menu:Chinese`,
//!   `Wait:800`. A capital or a shifted symbol is sent as on a keyboard:
//!   Shift down, the key with Shift held, Shift up.
//! - `LShift` is the left Shift key pressed alone, and then the pause after
//!   which the engine asks to be woken. `LShift!` is the same with the next
//!   key coming before that pause is over.
//! - `Blur` takes the focus away. `App:B` moves it to a field of another
//!   app, which has a session of its own; `Field:B` to another field of the
//!   same app and session. `App:A` and `Field:A` come back.
//! - `used`: `Y` the input method used the key, `N` the app gets it,
//!   `-` for a step that is not a key.
//! - `text`: the field afterwards (`␣` space, `⏎` a Return the app got).
//!   With two fields: `first‖second`.
//! - `typing`: `Y` when underlined text is still open afterwards.
//! - `mode`: `中` or `英`, what the menu bar shows afterwards.
//!
//! Set `HOHO_KEY_TRACE` to a folder to get one TSV per test with the
//! expected and actual value of every key.

use std::fmt::Write as _;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use hoho_core::{
    Answer, Dict, Engine, Japanese, JapaneseConnection, JapaneseWords, Key, KeyEvent, Lexicon,
    Mode, ModeShown, Session,
};

const START_TIME_MS: u64 = 1_794_577_080_000;
const KEY_INTERVAL_MS: u64 = 100;

static NEXT_DIR: AtomicUsize = AtomicUsize::new(0);

fn lexicon() -> Lexicon {
    let tables = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/scripts/tables");
    let (output, japanese) = hoho_dictc::compile_all(&tables).expect("tables compile");
    let mut lexicon = Lexicon::new();
    for dict in output.dicts {
        let loaded = Dict::from_bytes(dict.bytes).expect("dictionary loads");
        lexicon.insert(dict.kind, loaded).expect("kind matches");
    }
    let japanese = japanese.expect("japanese tables");
    lexicon.set_japanese(
        Japanese::new(
            JapaneseWords::from_bytes(japanese.words).expect("words load"),
            JapaneseConnection::from_bytes(japanese.connection).expect("connection loads"),
        )
        .expect("files belong together"),
    );
    lexicon
}

struct Case {
    name: &'static str,
    /// Settings as JSON; empty for the defaults.
    settings: &'static str,
    /// The text already in the first field.
    before: &'static str,
    /// `false` when the app does not tell what is before the caret.
    tells_context: bool,
    steps: &'static str,
}

struct Field {
    /// Which of `World::sessions` types in it.
    session: usize,
    text: String,
}

struct World {
    engine: Engine,
    sessions: Vec<Session>,
    fields: Vec<Field>,
    focus: usize,
    tells_context: bool,
    caps: bool,
    time_ms: u64,
}

/// What one step did.
struct Outcome {
    used: Option<bool>,
    commit: String,
    delete_before: usize,
    last: Option<Answer>,
}

impl World {
    fn new(case: &Case, user_dir: &std::path::Path) -> World {
        let mut engine = Engine::with_lexicon(lexicon(), user_dir);
        if !case.settings.is_empty() {
            engine
                .set_settings_json(case.settings)
                .unwrap_or_else(|e| panic!("{}: {e}", case.name));
        }
        let session = Session::new(&mut engine, Mode::Mixed);
        World {
            engine,
            sessions: vec![session],
            fields: vec![Field {
                session: 0,
                text: case.before.to_owned(),
            }],
            focus: 0,
            tells_context: case.tells_context,
            caps: false,
            time_ms: START_TIME_MS,
        }
    }

    fn before_caret(&self) -> Option<String> {
        if !self.tells_context {
            return None;
        }
        let text = &self.fields[self.focus].text;
        let count = text.chars().count();
        Some(text.chars().skip(count.saturating_sub(64)).collect())
    }

    /// The app does what the answer says; a key that was not used types
    /// its own character.
    fn apply(&mut self, answer: &Answer, passed: Option<Key>, out: &mut Outcome) {
        let text = &mut self.fields[self.focus].text;
        for _ in 0..answer.delete_before {
            text.pop();
        }
        text.push_str(&answer.commit);
        out.commit.push_str(&answer.commit);
        out.delete_before += answer.delete_before;
        if !answer.handled {
            match passed {
                Some(Key::Character(c)) => text.push(c),
                Some(Key::Space) => text.push(' '),
                Some(Key::Return) => text.push('\n'),
                Some(Key::Tab) => text.push('\t'),
                Some(Key::Backspace) => {
                    text.pop();
                }
                _ => {}
            }
        }
        out.last = Some(answer.clone());
    }

    fn send(&mut self, key: Key, shift: bool, release: bool, out: &mut Outcome) -> Answer {
        self.time_ms += KEY_INTERVAL_MS;
        let before = self.before_caret();
        let event = KeyEvent {
            key,
            shift,
            control: false,
            option: false,
            command: false,
            caps_lock: self.caps,
            release,
            time_ms: self.time_ms,
            before_caret: before.as_deref(),
        };
        let session = &mut self.sessions[self.fields[self.focus].session];
        let answer = session.key(&mut self.engine, &event);
        self.apply(&answer, (!release).then_some(key), out);
        answer
    }

    /// A key with Shift held: Shift goes down, the key, Shift goes up.
    /// The modifier itself never types anything.
    fn send_shifted(&mut self, key: Key, out: &mut Outcome) -> Answer {
        let down = self.send(Key::LeftShift, true, false, out);
        assert!(!down.handled && down.commit.is_empty(), "Shift down typed");
        let answer = self.send(key, true, false, out);
        let up = self.send(Key::LeftShift, false, true, out);
        assert!(!up.handled && up.commit.is_empty(), "Shift up typed");
        assert!(
            up.wake_ms.is_none(),
            "Shift held for a key counted as a tap"
        );
        answer
    }

    fn wake_if_asked(&mut self, out: &mut Outcome) {
        let Some(wait) = out.last.as_ref().and_then(|a| a.wake_ms) else {
            return;
        };
        self.time_ms += wait;
        let before = self.before_caret();
        let session = &mut self.sessions[self.fields[self.focus].session];
        let answer = session.wake(&mut self.engine, self.time_ms, before.as_deref());
        self.apply(&answer, None, out);
    }

    /// The field loses focus: what is being typed is committed into it.
    fn finish(&mut self, out: &mut Outcome) {
        self.time_ms += KEY_INTERVAL_MS;
        let session = &mut self.sessions[self.fields[self.focus].session];
        let answer = session.finish(&mut self.engine, self.time_ms);
        self.apply(&answer, None, out);
    }

    fn step(&mut self, token: &str) -> Outcome {
        let mut out = Outcome {
            used: None,
            commit: String::new(),
            delete_before: 0,
            last: None,
        };
        let plain = |name: &str| match name {
            "Space" => Some(Key::Space),
            "Return" => Some(Key::Return),
            "BS" => Some(Key::Backspace),
            "Esc" => Some(Key::Escape),
            "Tab" => Some(Key::Tab),
            "Up" => Some(Key::Up),
            "Down" => Some(Key::Down),
            "PgUp" => Some(Key::PageUp),
            "PgDn" => Some(Key::PageDown),
            _ => None,
        };
        if let Some(key) = plain(token) {
            out.used = Some(self.send(key, false, false, &mut out).handled);
        } else if let Some(key) = token.strip_prefix("S-").and_then(plain) {
            out.used = Some(self.send_shifted(key, &mut out).handled);
        } else if token == "LShift" || token == "LShift!" {
            // Pressed alone: no answer of its own to report. With `!` the
            // next key comes before the engine is woken.
            self.send(Key::LeftShift, true, false, &mut out);
            self.send(Key::LeftShift, false, true, &mut out);
            if token == "LShift" {
                self.wake_if_asked(&mut out);
            }
        } else if token == "Caps" {
            self.caps = !self.caps;
            let release = !self.caps;
            self.send(Key::CapsLock, false, release, &mut out);
        } else if token == "Blur" {
            self.finish(&mut out);
        } else if let Some((kind, name)) = token.split_once(':').filter(|(kind, _)| {
            // `App:B` is a field of another app, with a session of its own;
            // `Field:B` is another field of the same app and session.
            matches!(*kind, "App" | "Field")
        }) {
            // The field that loses focus finishes first; the other one is
            // only asked for its state, as the shell does on activation.
            self.finish(&mut out);
            let index = usize::from(name == "B");
            if index == self.fields.len() {
                let session = if kind == "App" {
                    self.sessions
                        .push(Session::new(&mut self.engine, Mode::Mixed));
                    self.sessions.len() - 1
                } else {
                    self.fields[self.focus].session
                };
                self.fields.push(Field {
                    session,
                    text: String::new(),
                });
            }
            self.focus = index;
            let session = &mut self.sessions[self.fields[index].session];
            let answer = session.state(&mut self.engine);
            self.apply(&answer, None, &mut out);
        } else if let Some(name) = token.strip_prefix("Menu:") {
            let mode = match name {
                "English" => Mode::English,
                "Chinese" => Mode::Mixed,
                other => panic!("unknown mode {other}"),
            };
            self.time_ms += KEY_INTERVAL_MS;
            let session = &mut self.sessions[self.fields[self.focus].session];
            let answer = session.set_mode(&mut self.engine, mode, self.time_ms);
            self.apply(&answer, None, &mut out);
        } else if let Some(ms) = token.strip_prefix("Wait:") {
            self.time_ms += ms.parse::<u64>().expect("milliseconds");
        } else {
            let mut chars = token.chars();
            let (Some(c), None) = (chars.next(), chars.next()) else {
                panic!("unknown key {token:?}");
            };
            let answer = if self.caps && c.is_ascii_alphabetic() {
                // Caps Lock turns the letter of the key into a capital.
                self.send(
                    Key::Character(c.to_ascii_uppercase()),
                    false,
                    false,
                    &mut out,
                )
            } else if c.is_ascii_uppercase() || "~!@#$%^&*()_+{}|:\"<>?".contains(c) {
                self.send_shifted(Key::Character(c), &mut out)
            } else {
                self.send(Key::Character(c), false, false, &mut out)
            };
            out.used = Some(answer.handled);
        }
        out
    }

    fn shown(&self) -> String {
        let show = |text: &str| text.replace(' ', "␣").replace('\n', "⏎").replace('\t', "⇥");
        self.fields
            .iter()
            .map(|field| show(&field.text))
            .collect::<Vec<_>>()
            .join("‖")
    }
}

fn flag(value: Option<bool>) -> &'static str {
    match value {
        Some(true) => "Y",
        Some(false) => "N",
        None => "-",
    }
}

/// Runs the cases and returns the keys whose result is not the expected one.
fn run(test: &str, cases: &[Case]) -> Vec<String> {
    let mut wrong = Vec::new();
    let mut trace = String::from(
        "case\tstep\tkey\tused_expected\tused_actual\ttext_expected\ttext_actual\t\
         typing_expected\ttyping_actual\tmode_expected\tmode_actual\tcommit\tdelete_before\t\
         preedit\tmenu\tresult\n",
    );
    for case in cases {
        let user_dir = std::env::temp_dir().join(format!(
            "hoho-keys-{}-{}",
            std::process::id(),
            NEXT_DIR.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&user_dir);
        let mut world = World::new(case, &user_dir);
        let lines = case.steps.lines().map(str::trim).filter(|l| !l.is_empty());
        for (index, line) in lines.enumerate() {
            let cells: Vec<&str> = line.split(" | ").map(str::trim).collect();
            let [token, used, text, typing, mode] = cells[..] else {
                panic!("{}: step {} needs five cells: {line}", case.name, index + 1);
            };
            let out = world.step(token);
            let answer = out.last.as_ref();
            let preedit = answer.and_then(|a| a.preedit.as_ref());
            let actual_used = flag(out.used);
            let actual_text = world.shown();
            let actual_typing = flag(Some(preedit.is_some()));
            let actual_mode =
                match world.sessions[world.fields[world.focus].session].mode(&world.engine) {
                    ModeShown::Mixed => "中",
                    ModeShown::English => "英",
                };
            let ok = used == actual_used
                && text == actual_text
                && typing == actual_typing
                && mode == actual_mode;
            let menu = answer.map_or(String::new(), |a| {
                a.candidates
                    .iter()
                    .take(3)
                    .map(|c| c.text.as_str())
                    .collect::<Vec<_>>()
                    .join(" ")
            });
            let _ = writeln!(
                trace,
                "{}\t{}\t{token}\t{used}\t{actual_used}\t{text}\t{actual_text}\t{typing}\t\
                 {actual_typing}\t{mode}\t{actual_mode}\t{:?}\t{}\t{}\t{menu}\t{}",
                case.name,
                index + 1,
                out.commit,
                out.delete_before,
                preedit.map_or("", |p| p.text.as_str()),
                if ok { "ok" } else { "DIFFERENT" },
            );
            if !ok {
                wrong.push(format!(
                    "【{}】第 {} 步 {token}：應該是 used={used} text={text:?} typing={typing} \
                     mode={mode}，實際是 used={actual_used} text={actual_text:?} \
                     typing={actual_typing} mode={actual_mode}\
                     （上屏 {:?}，輸入碼 {:?}，選單 {menu}）",
                    case.name,
                    index + 1,
                    out.commit,
                    preedit.map_or("", |p| p.text.as_str()),
                ));
            }
        }
        world.engine.flush();
        let _ = std::fs::remove_dir_all(&user_dir);
    }
    if let Some(dir) = std::env::var_os("HOHO_KEY_TRACE") {
        let dir = PathBuf::from(dir);
        std::fs::create_dir_all(&dir).expect("trace folder");
        std::fs::write(dir.join(format!("{test}.tsv")), trace).expect("trace written");
    }
    wrong
}

fn check(test: &str, cases: &[Case]) {
    let wrong = run(test, cases);
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

const AUTO: &str = r#"{"primary":"quick","auto_punctuation":true}"#;
const QUICK: &str = r#"{"primary":"quick"}"#;
const FULL: &str = r#"{"primary":"quick","punctuation":"full"}"#;
const LEFT_SHIFT: &str = r#"{"primary":"quick","auto_punctuation":true,"left_shift":"english"}"#;

#[test]
fn addresses_stay_half_width_and_open_no_menu() {
    check(
        "addresses_stay_half_width_and_open_no_menu",
        &[
            Case {
                name: "中文後打電郵",
                settings: AUTO,
                before: "電郵",
                tells_context: true,
                steps: "
                    n | Y | 電郵 | Y | 中
                    a | Y | 電郵 | Y | 中
                    m | Y | 電郵 | Y | 中
                    e | Y | 電郵 | Y | 中
                    @ | Y | 電郵name@ | N | 中
                    e | Y | 電郵name@e | N | 中
                    x | Y | 電郵name@ex | N | 中
                    a | Y | 電郵name@exa | N | 中
                    m | Y | 電郵name@exam | N | 中
                    p | Y | 電郵name@examp | N | 中
                    l | Y | 電郵name@exampl | N | 中
                    e | Y | 電郵name@example | N | 中
                    . | Y | 電郵name@example. | N | 中
                    c | Y | 電郵name@example.c | N | 中
                    o | Y | 電郵name@example.co | N | 中
                    m | Y | 電郵name@example.com | N | 中
                    Return | N | 電郵name@example.com⏎ | N | 中
                ",
            },
            Case {
                name: "預設設定在空欄打電郵",
                settings: QUICK,
                before: "",
                tells_context: true,
                steps: "
                    n | Y |  | Y | 中
                    a | Y |  | Y | 中
                    m | Y |  | Y | 中
                    e | Y |  | Y | 中
                    @ | Y | name@ | N | 中
                    e | Y | name@e | N | 中
                    x | Y | name@ex | N | 中
                    a | Y | name@exa | N | 中
                    m | Y | name@exam | N | 中
                    p | Y | name@examp | N | 中
                    l | Y | name@exampl | N | 中
                    e | Y | name@example | N | 中
                    . | Y | name@example. | N | 中
                    c | Y | name@example.c | N | 中
                    o | Y | name@example.co | N | 中
                    m | Y | name@example.com | N | 中
                    Space | N | name@example.com␣ | N | 中
                ",
            },
            Case {
                name: "固定全形標點時打電郵",
                settings: FULL,
                before: "電郵",
                tells_context: true,
                steps: "
                    n | Y | 電郵 | Y | 中
                    a | Y | 電郵 | Y | 中
                    m | Y | 電郵 | Y | 中
                    e | Y | 電郵 | Y | 中
                    @ | Y | 電郵name@ | N | 中
                    e | Y | 電郵name@e | N | 中
                    x | Y | 電郵name@ex | N | 中
                    a | Y | 電郵name@exa | N | 中
                    m | Y | 電郵name@exam | N | 中
                    p | Y | 電郵name@examp | N | 中
                    l | Y | 電郵name@exampl | N | 中
                    e | Y | 電郵name@example | N | 中
                    . | Y | 電郵name@example. | N | 中
                    c | Y | 電郵name@example.c | N | 中
                    o | Y | 電郵name@example.co | N | 中
                    m | Y | 電郵name@example.com | N | 中
                    Return | N | 電郵name@example.com⏎ | N | 中
                ",
            },
            Case {
                name: "帳號有連字號和底線，網域有兩段尾碼",
                settings: AUTO,
                before: "電郵",
                tells_context: true,
                steps: "
                    m | Y | 電郵 | Y | 中
                    y | Y | 電郵 | Y | 中
                    - | Y | 電郵 | Y | 中
                    n | Y | 電郵 | Y | 中
                    a | Y | 電郵 | Y | 中
                    m | Y | 電郵 | Y | 中
                    e | Y | 電郵 | Y | 中
                    _ | Y | 電郵my-name_ | N | 中
                    o | Y | 電郵my-name_ | Y | 中
                    k | Y | 電郵my-name_ | Y | 中
                    @ | Y | 電郵my-name_ok@ | N | 中
                    e | Y | 電郵my-name_ok@e | N | 中
                    x | Y | 電郵my-name_ok@ex | N | 中
                    a | Y | 電郵my-name_ok@exa | N | 中
                    m | Y | 電郵my-name_ok@exam | N | 中
                    p | Y | 電郵my-name_ok@examp | N | 中
                    l | Y | 電郵my-name_ok@exampl | N | 中
                    e | Y | 電郵my-name_ok@example | N | 中
                    . | Y | 電郵my-name_ok@example. | N | 中
                    c | Y | 電郵my-name_ok@example.c | N | 中
                    o | Y | 電郵my-name_ok@example.co | N | 中
                    . | Y | 電郵my-name_ok@example.co. | N | 中
                    j | Y | 電郵my-name_ok@example.co.j | N | 中
                    p | Y | 電郵my-name_ok@example.co.jp | N | 中
                    Return | N | 電郵my-name_ok@example.co.jp⏎ | N | 中
                ",
            },
            Case {
                name: "app 不告訴前面的文字時打電郵",
                settings: AUTO,
                before: "",
                tells_context: false,
                steps: "
                    n | Y |  | Y | 中
                    a | Y |  | Y | 中
                    m | Y |  | Y | 中
                    e | Y |  | Y | 中
                    @ | Y | name@ | N | 中
                    e | Y | name@e | N | 中
                    x | Y | name@ex | N | 中
                    a | Y | name@exa | N | 中
                    m | Y | name@exam | N | 中
                    p | Y | name@examp | N | 中
                    l | Y | name@exampl | N | 中
                    e | Y | name@example | N | 中
                    . | Y | name@example. | N | 中
                    c | Y | name@example.c | N | 中
                    o | Y | name@example.co | N | 中
                    m | Y | name@example.com | N | 中
                    Return | N | name@example.com⏎ | N | 中
                ",
            },
            Case {
                name: "中文後打完整網址",
                settings: AUTO,
                before: "網址",
                tells_context: true,
                steps: "
                    h | Y | 網址 | Y | 中
                    t | Y | 網址 | Y | 中
                    t | Y | 網址 | Y | 中
                    p | Y | 網址 | Y | 中
                    s | Y | 網址 | Y | 中
                    : | Y | 網址https: | N | 中
                    / | N | 網址https:/ | N | 中
                    / | N | 網址https:// | N | 中
                    e | Y | 網址https://e | N | 中
                    x | Y | 網址https://ex | N | 中
                    a | Y | 網址https://exa | N | 中
                    m | Y | 網址https://exam | N | 中
                    p | Y | 網址https://examp | N | 中
                    l | Y | 網址https://exampl | N | 中
                    e | Y | 網址https://example | N | 中
                    . | Y | 網址https://example. | N | 中
                    c | Y | 網址https://example.c | N | 中
                    o | Y | 網址https://example.co | N | 中
                    m | Y | 網址https://example.com | N | 中
                    / | Y | 網址https://example.com/ | N | 中
                    a | Y | 網址https://example.com/a | N | 中
                    . | Y | 網址https://example.com/a. | N | 中
                    b | Y | 網址https://example.com/a.b | N | 中
                    ? | Y | 網址https://example.com/a.b? | N | 中
                    c | Y | 網址https://example.com/a.b?c | N | 中
                    = | Y | 網址https://example.com/a.b?c= | N | 中
                    d | Y | 網址https://example.com/a.b?c=d | N | 中
                    Return | N | 網址https://example.com/a.b?c=d⏎ | N | 中
                ",
            },
            Case {
                name: "固定全形標點時打完整網址",
                settings: FULL,
                before: "網址",
                tells_context: true,
                steps: "
                    h | Y | 網址 | Y | 中
                    t | Y | 網址 | Y | 中
                    t | Y | 網址 | Y | 中
                    p | Y | 網址 | Y | 中
                    s | Y | 網址 | Y | 中
                    : | Y | 網址https: | N | 中
                    / | N | 網址https:/ | N | 中
                    / | N | 網址https:// | N | 中
                    e | Y | 網址https://e | N | 中
                    x | Y | 網址https://ex | N | 中
                    a | Y | 網址https://exa | N | 中
                    m | Y | 網址https://exam | N | 中
                    p | Y | 網址https://examp | N | 中
                    l | Y | 網址https://exampl | N | 中
                    e | Y | 網址https://example | N | 中
                    . | Y | 網址https://example. | N | 中
                    c | Y | 網址https://example.c | N | 中
                    o | Y | 網址https://example.co | N | 中
                    m | Y | 網址https://example.com | N | 中
                    / | Y | 網址https://example.com/ | N | 中
                    a | Y | 網址https://example.com/a | N | 中
                    . | Y | 網址https://example.com/a. | N | 中
                    b | Y | 網址https://example.com/a.b | N | 中
                    ? | Y | 網址https://example.com/a.b? | N | 中
                    c | Y | 網址https://example.com/a.b?c | N | 中
                    = | Y | 網址https://example.com/a.b?c= | N | 中
                    d | Y | 網址https://example.com/a.b?c=d | N | 中
                    Return | N | 網址https://example.com/a.b?c=d⏎ | N | 中
                ",
            },
            Case {
                name: "app 不告訴前面的文字時打完整網址",
                settings: AUTO,
                before: "",
                tells_context: false,
                steps: "
                    h | Y |  | Y | 中
                    t | Y |  | Y | 中
                    t | Y |  | Y | 中
                    p | Y |  | Y | 中
                    s | Y |  | Y | 中
                    : | Y | https: | N | 中
                    / | N | https:/ | N | 中
                    / | N | https:// | N | 中
                    e | Y | https://e | N | 中
                    x | Y | https://ex | N | 中
                    a | Y | https://exa | N | 中
                    m | Y | https://exam | N | 中
                    p | Y | https://examp | N | 中
                    l | Y | https://exampl | N | 中
                    e | Y | https://example | N | 中
                    . | Y | https://example. | N | 中
                    c | Y | https://example.c | N | 中
                    o | Y | https://example.co | N | 中
                    m | Y | https://example.com | N | 中
                    / | Y | https://example.com/ | N | 中
                    a | Y | https://example.com/a | N | 中
                    . | Y | https://example.com/a. | N | 中
                    b | Y | https://example.com/a.b | N | 中
                    ? | Y | https://example.com/a.b? | N | 中
                    c | Y | https://example.com/a.b?c | N | 中
                    = | Y | https://example.com/a.b?c= | N | 中
                    d | Y | https://example.com/a.b?c=d | N | 中
                    Return | N | https://example.com/a.b?c=d⏎ | N | 中
                ",
            },
            Case {
                name: "英文直打時電郵和網址的鍵全部交給 app",
                settings: AUTO,
                before: "電郵",
                tells_context: true,
                steps: "
                    Menu:English | - | 電郵 | N | 英
                    a | N | 電郵a | N | 英
                    @ | N | 電郵a@ | N | 英
                    b | N | 電郵a@b | N | 英
                    . | N | 電郵a@b. | N | 英
                    c | N | 電郵a@b.c | N | 英
                    o | N | 電郵a@b.co | N | 英
                    Space | N | 電郵a@b.co␣ | N | 英
                    h | N | 電郵a@b.co␣h | N | 英
                    t | N | 電郵a@b.co␣ht | N | 英
                    t | N | 電郵a@b.co␣htt | N | 英
                    p | N | 電郵a@b.co␣http | N | 英
                    s | N | 電郵a@b.co␣https | N | 英
                    : | N | 電郵a@b.co␣https: | N | 英
                    / | N | 電郵a@b.co␣https:/ | N | 英
                    / | N | 電郵a@b.co␣https:// | N | 英
                    b | N | 電郵a@b.co␣https://b | N | 英
                    . | N | 電郵a@b.co␣https://b. | N | 英
                    c | N | 電郵a@b.co␣https://b.c | N | 英
                    o | N | 電郵a@b.co␣https://b.co | N | 英
                    / | N | 電郵a@b.co␣https://b.co/ | N | 英
                    a | N | 電郵a@b.co␣https://b.co/a | N | 英
                    _ | N | 電郵a@b.co␣https://b.co/a_ | N | 英
                    b | N | 電郵a@b.co␣https://b.co/a_b | N | 英
                    - | N | 電郵a@b.co␣https://b.co/a_b- | N | 英
                    c | N | 電郵a@b.co␣https://b.co/a_b-c | N | 英
                ",
            },
        ],
    );
}

#[test]
fn periods_follow_the_candidate_the_mode_and_the_setting() {
    check(
        "periods_follow_the_candidate_the_mode_and_the_setting",
        &[
            Case {
                name: "自動標點：中文用句號，英文字用半形句點，連打兩個",
                settings: AUTO,
                before: "",
                tells_context: true,
                steps: "
                    h | Y |  | Y | 中
                    i | Y |  | Y | 中
                    . | Y | 的。 | N | 中
                    . | Y | 的。。 | N | 中
                    h | Y | 的。。 | Y | 中
                    e | Y | 的。。 | Y | 中
                    l | Y | 的。。 | Y | 中
                    l | Y | 的。。 | Y | 中
                    o | Y | 的。。 | Y | 中
                    . | Y | 的。。hello. | N | 中
                    . | N | 的。。hello.. | N | 中
                ",
            },
            Case {
                name: "預設半形：中文和英文之後都是半形",
                settings: QUICK,
                before: "",
                tells_context: true,
                steps: "
                    h | Y |  | Y | 中
                    i | Y |  | Y | 中
                    . | Y | 的. | N | 中
                    h | Y | 的. | Y | 中
                    e | Y | 的. | Y | 中
                    l | Y | 的. | Y | 中
                    l | Y | 的. | Y | 中
                    o | Y | 的. | Y | 中
                    . | Y | 的.hello. | N | 中
                    . | N | 的.hello.. | N | 中
                ",
            },
            Case {
                name: "固定全形：照設定全形",
                settings: FULL,
                before: "",
                tells_context: true,
                steps: "
                    h | Y |  | Y | 中
                    i | Y |  | Y | 中
                    . | Y | 的。 | N | 中
                    h | Y | 的。 | Y | 中
                    e | Y | 的。 | Y | 中
                    l | Y | 的。 | Y | 中
                    l | Y | 的。 | Y | 中
                    o | Y | 的。 | Y | 中
                    . | Y | 的。hello。 | N | 中
                ",
            },
            Case {
                name: "自動標點：中文句子裏的英文字後面是半形句點",
                settings: AUTO,
                before: "我",
                tells_context: true,
                steps: "
                    h | Y | 我 | Y | 中
                    e | Y | 我 | Y | 中
                    l | Y | 我 | Y | 中
                    l | Y | 我 | Y | 中
                    o | Y | 我 | Y | 中
                    . | Y | 我hello. | N | 中
                ",
            },
            Case {
                name: "自動標點：小數點是半形，之後的中文仍用句號",
                settings: AUTO,
                before: "售價",
                tells_context: true,
                steps: "
                    3 | N | 售價3 | N | 中
                    . | N | 售價3. | N | 中
                    1 | N | 售價3.1 | N | 中
                    4 | N | 售價3.14 | N | 中
                    h | Y | 售價3.14 | Y | 中
                    i | Y | 售價3.14 | Y | 中
                    . | Y | 售價3.14的。 | N | 中
                ",
            },
            Case {
                name: "預設半形：小數點",
                settings: QUICK,
                before: "售價",
                tells_context: true,
                steps: "
                    3 | N | 售價3 | N | 中
                    . | N | 售價3. | N | 中
                    1 | N | 售價3.1 | N | 中
                    4 | N | 售價3.14 | N | 中
                    . | N | 售價3.14. | N | 中
                ",
            },
            Case {
                name: "自動標點：版本號",
                settings: AUTO,
                before: "版本",
                tells_context: true,
                steps: "
                    v | Y | 版本 | Y | 中
                    1 | Y | 版本v1 | N | 中
                    . | N | 版本v1. | N | 中
                    2 | N | 版本v1.2 | N | 中
                    . | N | 版本v1.2. | N | 中
                    3 | N | 版本v1.2.3 | N | 中
                    Space | N | 版本v1.2.3␣ | N | 中
                    1 | N | 版本v1.2.3␣1 | N | 中
                    . | N | 版本v1.2.3␣1. | N | 中
                    2 | N | 版本v1.2.3␣1.2 | N | 中
                    . | N | 版本v1.2.3␣1.2. | N | 中
                    3 | N | 版本v1.2.3␣1.2.3 | N | 中
                ",
            },
            Case {
                name: "自動標點：中文後的省略號",
                settings: AUTO,
                before: "我",
                tells_context: true,
                steps: "
                    h | Y | 我 | Y | 中
                    i | Y | 我 | Y | 中
                    Space | Y | 我的 | N | 中
                    . | Y | 我的。 | N | 中
                    . | Y | 我的。。 | N | 中
                    . | Y | 我的。。。 | N | 中
                ",
            },
            Case {
                name: "自動標點：英文後的省略號，自動空格先刪去",
                settings: AUTO,
                before: "",
                tells_context: true,
                steps: "
                    h | Y |  | Y | 中
                    e | Y |  | Y | 中
                    l | Y |  | Y | 中
                    l | Y |  | Y | 中
                    o | Y |  | Y | 中
                    Space | Y | Hello␣ | N | 中
                    . | Y | Hello. | N | 中
                    . | N | Hello.. | N | 中
                    . | N | Hello... | N | 中
                ",
            },
            Case {
                name: "app 不告訴前面的文字",
                settings: AUTO,
                before: "",
                tells_context: false,
                steps: "
                    h | Y |  | Y | 中
                    i | Y |  | Y | 中
                    . | Y | 的。 | N | 中
                    h | Y | 的。 | Y | 中
                    e | Y | 的。 | Y | 中
                    l | Y | 的。 | Y | 中
                    l | Y | 的。 | Y | 中
                    o | Y | 的。 | Y | 中
                    . | Y | 的。hello. | N | 中
                    3 | N | 的。hello.3 | N | 中
                    . | N | 的。hello.3. | N | 中
                    1 | N | 的。hello.3.1 | N | 中
                ",
            },
            Case {
                name: "單按 Shift 轉英文後句點是半形，轉回來是句號",
                settings: LEFT_SHIFT,
                before: "中文",
                tells_context: true,
                steps: "
                    LShift | - | 中文 | N | 英
                    o | N | 中文o | N | 英
                    k | N | 中文ok | N | 英
                    . | N | 中文ok. | N | 英
                    . | N | 中文ok.. | N | 英
                    3 | N | 中文ok..3 | N | 英
                    . | N | 中文ok..3. | N | 英
                    1 | N | 中文ok..3.1 | N | 英
                    LShift | - | 中文ok..3.1 | N | 中
                    h | Y | 中文ok..3.1 | Y | 中
                    i | Y | 中文ok..3.1 | Y | 中
                    . | Y | 中文ok..3.1的。 | N | 中
                ",
            },
            Case {
                name: "Caps Lock 開着時句點是半形",
                settings: AUTO,
                before: "中文",
                tells_context: true,
                steps: "
                    Caps | - | 中文 | N | 英
                    o | N | 中文O | N | 英
                    k | N | 中文OK | N | 英
                    . | N | 中文OK. | N | 英
                    Caps | - | 中文OK. | N | 中
                    h | Y | 中文OK. | Y | 中
                    i | Y | 中文OK. | Y | 中
                    . | Y | 中文OK.的。 | N | 中
                ",
            },
            Case {
                name: "輸入法選單的英文：句點和逗號是半形",
                settings: FULL,
                before: "中文",
                tells_context: true,
                steps: "
                    Menu:English | - | 中文 | N | 英
                    o | N | 中文o | N | 英
                    k | N | 中文ok | N | 英
                    . | N | 中文ok. | N | 英
                    , | N | 中文ok., | N | 英
                    Menu:Chinese | - | 中文ok., | N | 中
                    h | Y | 中文ok., | Y | 中
                    i | Y | 中文ok., | Y | 中
                    . | Y | 中文ok.,的。 | N | 中
                ",
            },
        ],
    );
}

#[test]
fn switching_commits_what_is_typed_and_keeps_one_mode() {
    check(
        "switching_commits_what_is_typed_and_keeps_one_mode",
        &[
            Case {
                name: "打到一半單按 Shift：字母上屏，之後直打，再按回來",
                settings: LEFT_SHIFT,
                before: "我",
                tells_context: true,
                steps: "
                    h | Y | 我 | Y | 中
                    i | Y | 我 | Y | 中
                    LShift | - | 我hi | N | 英
                    o | N | 我hio | N | 英
                    k | N | 我hiok | N | 英
                    Space | N | 我hiok␣ | N | 英
                    LShift | - | 我hiok␣ | N | 中
                    h | Y | 我hiok␣ | Y | 中
                    i | Y | 我hiok␣ | Y | 中
                    Space | Y | 我hiok␣的 | N | 中
                ",
            },
            Case {
                name: "單按 Shift 後立即打字：先轉再打",
                settings: LEFT_SHIFT,
                before: "我",
                tells_context: true,
                steps: "
                    h | Y | 我 | Y | 中
                    i | Y | 我 | Y | 中
                    LShift! | - | 我 | Y | 中
                    o | N | 我hio | N | 英
                    k | N | 我hiok | N | 英
                    LShift! | - | 我hiok | N | 英
                    h | Y | 我hiok | Y | 中
                    i | Y | 我hiok | Y | 中
                    Space | Y | 我hiok的 | N | 中
                ",
            },
            Case {
                name: "連按四下 Shift，每下之間停一停",
                settings: LEFT_SHIFT,
                before: "我",
                tells_context: true,
                steps: "
                    LShift | - | 我 | N | 英
                    LShift | - | 我 | N | 中
                    LShift | - | 我 | N | 英
                    LShift | - | 我 | N | 中
                    h | Y | 我 | Y | 中
                    i | Y | 我 | Y | 中
                    Space | Y | 我的 | N | 中
                ",
            },
            Case {
                name: "連按四下 Shift，中間不停",
                settings: LEFT_SHIFT,
                before: "我",
                tells_context: true,
                steps: "
                    LShift! | - | 我 | N | 中
                    LShift! | - | 我 | N | 英
                    LShift! | - | 我 | N | 中
                    LShift! | - | 我 | N | 英
                    h | Y | 我 | Y | 中
                    i | Y | 我 | Y | 中
                    Space | Y | 我的 | N | 中
                ",
            },
            Case {
                name: "沒有輸入碼時連按兩下 Shift：回到中文",
                settings: LEFT_SHIFT,
                before: "我",
                tells_context: true,
                steps: "
                    LShift! | - | 我 | N | 中
                    LShift | - | 我 | N | 中
                    h | Y | 我 | Y | 中
                    i | Y | 我 | Y | 中
                    Space | Y | 我的 | N | 中
                ",
            },
            Case {
                name: "app 不告訴前面的文字，打到一半連按兩下 Shift：回到中文",
                settings: LEFT_SHIFT,
                before: "",
                tells_context: false,
                steps: "
                    h | Y |  | Y | 中
                    i | Y |  | Y | 中
                    LShift! | - |  | Y | 中
                    LShift | - | hi | N | 中
                    h | Y | hi | Y | 中
                    i | Y | hi | Y | 中
                    Space | Y | hi的 | N | 中
                ",
            },
            Case {
                name: "按着 Shift 打大楷不算單按",
                settings: LEFT_SHIFT,
                before: "我",
                tells_context: true,
                steps: "
                    H | Y | 我 | Y | 中
                    i | Y | 我 | Y | 中
                    Space | Y | 我Hi␣ | N | 中
                    h | Y | 我Hi | Y | 中
                    i | Y | 我Hi | Y | 中
                    Space | Y | 我Hi␣hi␣ | N | 中
                ",
            },
            Case {
                name: "按着 Shift 打標點不算單按",
                settings: LEFT_SHIFT,
                before: "我",
                tells_context: true,
                steps: "
                    h | Y | 我 | Y | 中
                    i | Y | 我 | Y | 中
                    ? | Y | 我的？ | N | 中
                    h | Y | 我的？ | Y | 中
                    i | Y | 我的？ | Y | 中
                    ! | Y | 我的？的！ | N | 中
                ",
            },
            Case {
                name: "打到一半開 Caps Lock：字母上屏，關掉後回到中文",
                settings: AUTO,
                before: "我",
                tells_context: true,
                steps: "
                    h | Y | 我 | Y | 中
                    i | Y | 我 | Y | 中
                    Caps | - | 我hi | N | 英
                    o | N | 我hiO | N | 英
                    k | N | 我hiOK | N | 英
                    Caps | - | 我hiOK | N | 中
                    h | Y | 我hiOK | Y | 中
                    i | Y | 我hiOK | Y | 中
                    Space | Y | 我hiOK的 | N | 中
                ",
            },
            Case {
                name: "打到一半在輸入法選單轉英文，再轉回中文",
                settings: AUTO,
                before: "我",
                tells_context: true,
                steps: "
                    h | Y | 我 | Y | 中
                    i | Y | 我 | Y | 中
                    Menu:English | - | 我hi | N | 英
                    o | N | 我hio | N | 英
                    k | N | 我hiok | N | 英
                    Return | N | 我hiok⏎ | N | 英
                    Menu:Chinese | - | 我hiok⏎ | N | 中
                    h | Y | 我hiok⏎ | Y | 中
                    i | Y | 我hiok⏎ | Y | 中
                    Space | Y | 我hiok⏎的 | N | 中
                ",
            },
            Case {
                name: "預設設定單按 Shift 甚麼都不做",
                settings: QUICK,
                before: "我",
                tells_context: true,
                steps: "
                    h | Y | 我 | Y | 中
                    i | Y | 我 | Y | 中
                    LShift | - | 我 | Y | 中
                    Space | Y | 我的 | N | 中
                ",
            },
        ],
    );
}

#[test]
fn a_second_shift_tap_while_typing_switches_back() {
    check(
        "a_second_shift_tap_while_typing_switches_back",
        &[
            Case {
                name: "打到一半連按兩下 Shift：字母上屏，回到中文",
                settings: LEFT_SHIFT,
                before: "我",
                tells_context: true,
                steps: "
                    h | Y | 我 | Y | 中
                    i | Y | 我 | Y | 中
                    LShift! | - | 我 | Y | 中
                    LShift | - | 我hi | N | 中
                    h | Y | 我hi | Y | 中
                    i | Y | 我hi | Y | 中
                    Space | Y | 我hi的 | N | 中
                ",
            },
            Case {
                name: "打到一半連按三下 Shift：留在英文",
                settings: LEFT_SHIFT,
                before: "我",
                tells_context: true,
                steps: "
                    h | Y | 我 | Y | 中
                    i | Y | 我 | Y | 中
                    LShift! | - | 我 | Y | 中
                    LShift! | - | 我hi | N | 英
                    LShift | - | 我hi | N | 英
                    o | N | 我hio | N | 英
                    k | N | 我hiok | N | 英
                ",
            },
            Case {
                name: "游標前超過 64 個字，打到一半連按兩下 Shift：回到中文",
                settings: LEFT_SHIFT,
                before: "一二三四五六七八九十一二三四五六七八九十一二三四五六七八九十一二三四五六七八九十一二三四五六七八九十一二三四五六七八九十一二三四五六七八九十",
                tells_context: true,
                steps: "
                    h | Y | 一二三四五六七八九十一二三四五六七八九十一二三四五六七八九十一二三四五六七八九十一二三四五六七八九十一二三四五六七八九十一二三四五六七八九十 | Y | 中
                    i | Y | 一二三四五六七八九十一二三四五六七八九十一二三四五六七八九十一二三四五六七八九十一二三四五六七八九十一二三四五六七八九十一二三四五六七八九十 | Y | 中
                    LShift! | - | 一二三四五六七八九十一二三四五六七八九十一二三四五六七八九十一二三四五六七八九十一二三四五六七八九十一二三四五六七八九十一二三四五六七八九十 | Y | 中
                    LShift | - | 一二三四五六七八九十一二三四五六七八九十一二三四五六七八九十一二三四五六七八九十一二三四五六七八九十一二三四五六七八九十一二三四五六七八九十hi | N | 中
                    h | Y | 一二三四五六七八九十一二三四五六七八九十一二三四五六七八九十一二三四五六七八九十一二三四五六七八九十一二三四五六七八九十一二三四五六七八九十hi | Y | 中
                    i | Y | 一二三四五六七八九十一二三四五六七八九十一二三四五六七八九十一二三四五六七八九十一二三四五六七八九十一二三四五六七八九十一二三四五六七八九十hi | Y | 中
                    Space | Y | 一二三四五六七八九十一二三四五六七八九十一二三四五六七八九十一二三四五六七八九十一二三四五六七八九十一二三四五六七八九十一二三四五六七八九十hi的 | N | 中
                ",
            },
        ],
    );
}

#[test]
fn the_menu_is_chosen_from_by_place() {
    check(
        "the_menu_is_chosen_from_by_place",
        &[
            Case {
                name: "數字鍵揀該位",
                settings: QUICK,
                before: "",
                tells_context: true,
                steps: "
                    h | Y |  | Y | 中
                    i | Y |  | Y | 中
                    2 | Y | 我 | N | 中
                    h | Y | 我 | Y | 中
                    i | Y | 我 | Y | 中
                    1 | Y | 我我 | N | 中
                ",
            },
            Case {
                name: "翻頁後數字揀該頁的候選",
                settings: r#"{"primary":"quick","page_size":2}"#,
                before: "",
                tells_context: true,
                steps: "
                    h | Y |  | Y | 中
                    i | Y |  | Y | 中
                    ] | Y |  | Y | 中
                    1 | Y | 得 | N | 中
                    h | Y | 得 | Y | 中
                    i | Y | 得 | Y | 中
                    ] | Y | 得 | Y | 中
                    ] | Y | 得 | Y | 中
                    [ | Y | 得 | Y | 中
                    2 | Y | 得hi␣ | N | 中
                ",
            },
            Case {
                name: "Page Down 之後揀",
                settings: r#"{"primary":"quick","page_size":2}"#,
                before: "",
                tells_context: true,
                steps: "
                    h | Y |  | Y | 中
                    i | Y |  | Y | 中
                    PgDn | Y |  | Y | 中
                    1 | Y | 得 | N | 中
                ",
            },
            Case {
                name: "空格揀高亮的，高亮可以用方向鍵移動",
                settings: QUICK,
                before: "",
                tells_context: true,
                steps: "
                    h | Y |  | Y | 中
                    i | Y |  | Y | 中
                    Space | Y | 的 | N | 中
                    h | Y | 的 | Y | 中
                    i | Y | 的 | Y | 中
                    Down | Y | 的 | Y | 中
                    Space | Y | 的我 | N | 中
                    h | Y | 的我 | Y | 中
                    i | Y | 的我 | Y | 中
                    Down | Y | 的我 | Y | 中
                    Up | Y | 的我 | Y | 中
                    Space | Y | 的我我 | N | 中
                ",
            },
            Case {
                name: "Esc 取消，之後由零開始",
                settings: QUICK,
                before: "我",
                tells_context: true,
                steps: "
                    h | Y | 我 | Y | 中
                    i | Y | 我 | Y | 中
                    Esc | Y | 我 | N | 中
                    Esc | N | 我 | N | 中
                    h | Y | 我 | Y | 中
                    i | Y | 我 | Y | 中
                    Space | Y | 我的 | N | 中
                ",
            },
            Case {
                name: "⌫ 刪到沒有輸入碼，再按才刪 app 的字",
                settings: QUICK,
                before: "我",
                tells_context: true,
                steps: "
                    h | Y | 我 | Y | 中
                    i | Y | 我 | Y | 中
                    BS | Y | 我 | Y | 中
                    BS | Y | 我 | N | 中
                    BS | N |  | N | 中
                    h | Y |  | Y | 中
                    i | Y |  | Y | 中
                    Space | Y | 的 | N | 中
                ",
            },
            Case {
                name: "自動標點：選單開着時打標點，確認高亮的候選再加標點",
                settings: AUTO,
                before: "",
                tells_context: true,
                steps: "
                    h | Y |  | Y | 中
                    i | Y |  | Y | 中
                    , | Y | 的， | N | 中
                    h | Y | 的， | Y | 中
                    i | Y | 的， | Y | 中
                    Down | Y | 的， | Y | 中
                    , | Y | 的，我， | N | 中
                    h | Y | 的，我， | Y | 中
                    i | Y | 的，我， | Y | 中
                    Down | Y | 的，我， | Y | 中
                    Down | Y | 的，我， | Y | 中
                    ? | Y | 的，我，得？ | N | 中
                ",
            },
            Case {
                name: "預設半形：選單開着時打標點",
                settings: QUICK,
                before: "",
                tells_context: true,
                steps: "
                    h | Y |  | Y | 中
                    i | Y |  | Y | 中
                    , | Y | 的, | N | 中
                    h | Y | 的, | Y | 中
                    i | Y | 的, | Y | 中
                    Down | Y | 的, | Y | 中
                    ! | Y | 的,我! | N | 中
                ",
            },
        ],
    );
}

#[test]
fn return_confirms_once_and_only_then_reaches_the_app() {
    check(
        "return_confirms_once_and_only_then_reaches_the_app",
        &[
            Case {
                name: "有輸入碼時 Return 只確認一次，第二次才交給 app",
                settings: QUICK,
                before: "我",
                tells_context: true,
                steps: "
                    h | Y | 我 | Y | 中
                    i | Y | 我 | Y | 中
                    Return | Y | 我hi | N | 中
                    Return | N | 我hi⏎ | N | 中
                ",
            },
            Case {
                name: "沒有輸入碼時 Return 交給 app",
                settings: QUICK,
                before: "我",
                tells_context: true,
                steps: "
                    Return | N | 我⏎ | N | 中
                    Return | N | 我⏎⏎ | N | 中
                ",
            },
            Case {
                name: "按着 Shift 的 Return 一樣只確認",
                settings: QUICK,
                before: "我",
                tells_context: true,
                steps: "
                    h | Y | 我 | Y | 中
                    i | Y | 我 | Y | 中
                    S-Return | Y | 我hi | N | 中
                    S-Return | N | 我hi⏎ | N | 中
                ",
            },
            Case {
                name: "長輸入碼按 Return：全部字母上屏一次",
                settings: QUICK,
                before: "我",
                tells_context: true,
                steps: "
                    h | Y | 我 | Y | 中
                    i | Y | 我 | Y | 中
                    h | Y | 我 | Y | 中
                    i | Y | 我 | Y | 中
                    Return | Y | 我hihi | N | 中
                    Return | N | 我hihi⏎ | N | 中
                ",
            },
            Case {
                name: "英文字後的自動空格：Return 先刪空格再交給 app",
                settings: QUICK,
                before: "",
                tells_context: true,
                steps: "
                    h | Y |  | Y | 中
                    e | Y |  | Y | 中
                    l | Y |  | Y | 中
                    l | Y |  | Y | 中
                    o | Y |  | Y | 中
                    Space | Y | Hello␣ | N | 中
                    Return | N | Hello⏎ | N | 中
                    Return | N | Hello⏎⏎ | N | 中
                ",
            },
            Case {
                name: "英文直打時 Return 交給 app",
                settings: LEFT_SHIFT,
                before: "我",
                tells_context: true,
                steps: "
                    LShift | - | 我 | N | 英
                    o | N | 我o | N | 英
                    k | N | 我ok | N | 英
                    Return | N | 我ok⏎ | N | 英
                ",
            },
            Case {
                name: "Esc 取消之後 Return 交給 app",
                settings: QUICK,
                before: "我",
                tells_context: true,
                steps: "
                    h | Y | 我 | Y | 中
                    i | Y | 我 | Y | 中
                    Esc | Y | 我 | N | 中
                    Return | N | 我⏎ | N | 中
                ",
            },
            Case {
                name: "⌫ 刪到空之後 Return 交給 app",
                settings: QUICK,
                before: "我",
                tells_context: true,
                steps: "
                    h | Y | 我 | Y | 中
                    BS | Y | 我 | N | 中
                    Return | N | 我⏎ | N | 中
                ",
            },
            Case {
                name: "網址尾碼仍有底線：第一次 Return 只確認尾碼",
                settings: AUTO,
                before: "加入到",
                tells_context: true,
                steps: "
                    h | Y | 加入到 | Y | 中
                    e | Y | 加入到 | Y | 中
                    l | Y | 加入到 | Y | 中
                    l | Y | 加入到 | Y | 中
                    o | Y | 加入到 | Y | 中
                    . | Y | 加入到hello. | N | 中
                    c | Y | 加入到hello. | Y | 中
                    o | Y | 加入到hello. | Y | 中
                    m | Y | 加入到hello. | Y | 中
                    Return | Y | 加入到hello.com | N | 中
                    Return | N | 加入到hello.com⏎ | N | 中
                ",
            },
            Case {
                name: "app 不告訴前面的文字",
                settings: QUICK,
                before: "",
                tells_context: false,
                steps: "
                    h | Y |  | Y | 中
                    i | Y |  | Y | 中
                    Return | Y | hi | N | 中
                    Return | N | hi⏎ | N | 中
                ",
            },
            Case {
                name: "打到一半開 Caps Lock 再按 Return：字母已上屏，Return 交給 app",
                settings: QUICK,
                before: "我",
                tells_context: true,
                steps: "
                    h | Y | 我 | Y | 中
                    i | Y | 我 | Y | 中
                    Caps | - | 我hi | N | 英
                    Return | N | 我hi⏎ | N | 英
                ",
            },
        ],
    );
}

#[test]
fn a_field_that_loses_focus_keeps_its_text_and_passes_nothing_on() {
    check(
        "a_field_that_loses_focus_keeps_its_text_and_passes_nothing_on",
        &[
            Case {
                name: "打到一半去另一個 app 再回來",
                settings: QUICK,
                before: "甲",
                tells_context: true,
                steps: "
                    h | Y | 甲 | Y | 中
                    i | Y | 甲 | Y | 中
                    App:B | - | 甲的‖ | N | 中
                    h | Y | 甲的‖ | Y | 中
                    i | Y | 甲的‖ | Y | 中
                    Space | Y | 甲的‖的 | N | 中
                    App:A | - | 甲的‖的 | N | 中
                    h | Y | 甲的‖的 | Y | 中
                    i | Y | 甲的‖的 | Y | 中
                    Space | Y | 甲的的‖的 | N | 中
                ",
            },
            Case {
                name: "打到一半去同一個 app 的另一欄再回來",
                settings: QUICK,
                before: "甲",
                tells_context: true,
                steps: "
                    h | Y | 甲 | Y | 中
                    i | Y | 甲 | Y | 中
                    Field:B | - | 甲的‖ | N | 中
                    h | Y | 甲的‖ | Y | 中
                    i | Y | 甲的‖ | Y | 中
                    Space | Y | 甲的‖的 | N | 中
                    Field:A | - | 甲的‖的 | N | 中
                    h | Y | 甲的‖的 | Y | 中
                    i | Y | 甲的‖的 | Y | 中
                    Space | Y | 甲的的‖的 | N | 中
                ",
            },
            Case {
                name: "英文字的自動空格不會令另一個 app 的欄位刪字",
                settings: QUICK,
                before: "",
                tells_context: true,
                steps: "
                    h | Y |  | Y | 中
                    e | Y |  | Y | 中
                    l | Y |  | Y | 中
                    l | Y |  | Y | 中
                    o | Y |  | Y | 中
                    Space | Y | Hello␣ | N | 中
                    App:B | - | Hello␣‖ | N | 中
                    . | N | Hello␣‖. | N | 中
                    h | Y | Hello␣‖. | Y | 中
                    i | Y | Hello␣‖. | Y | 中
                    Space | Y | Hello␣‖.的 | N | 中
                ",
            },
            Case {
                name: "英文字的自動空格不會令同一個 app 的另一欄刪字",
                settings: QUICK,
                before: "",
                tells_context: true,
                steps: "
                    h | Y |  | Y | 中
                    e | Y |  | Y | 中
                    l | Y |  | Y | 中
                    l | Y |  | Y | 中
                    o | Y |  | Y | 中
                    Space | Y | Hello␣ | N | 中
                    Field:B | - | Hello␣‖ | N | 中
                    . | N | Hello␣‖. | N | 中
                    h | Y | Hello␣‖. | Y | 中
                    i | Y | Hello␣‖. | Y | 中
                    Space | Y | Hello␣‖.的 | N | 中
                ",
            },
            Case {
                name: "模式是共用的：轉了英文，另一欄也是英文，轉回來兩欄都是中文",
                settings: LEFT_SHIFT,
                before: "",
                tells_context: true,
                steps: "
                    h | Y |  | Y | 中
                    i | Y |  | Y | 中
                    LShift | - | hi | N | 英
                    App:B | - | hi‖ | N | 英
                    o | N | hi‖o | N | 英
                    k | N | hi‖ok | N | 英
                    LShift | - | hi‖ok | N | 中
                    h | Y | hi‖ok | Y | 中
                    i | Y | hi‖ok | Y | 中
                    Space | Y | hi‖ok的 | N | 中
                    App:A | - | hi‖ok的 | N | 中
                    h | Y | hi‖ok的 | Y | 中
                    i | Y | hi‖ok的 | Y | 中
                    Space | Y | hi的‖ok的 | N | 中
                ",
            },
            Case {
                name: "單按 Shift 之後未轉就換欄：不轉，舊欄照顯示的上屏",
                settings: LEFT_SHIFT,
                before: "",
                tells_context: true,
                steps: "
                    h | Y |  | Y | 中
                    i | Y |  | Y | 中
                    LShift! | - |  | Y | 中
                    App:B | - | 的‖ | N | 中
                    h | Y | 的‖ | Y | 中
                    i | Y | 的‖ | Y | 中
                    Space | Y | 的‖的 | N | 中
                ",
            },
            Case {
                name: "失去焦點之後的 Return 交給 app",
                settings: QUICK,
                before: "甲",
                tells_context: true,
                steps: "
                    h | Y | 甲 | Y | 中
                    i | Y | 甲 | Y | 中
                    Blur | - | 甲的 | N | 中
                    Return | N | 甲的⏎ | N | 中
                ",
            },
            Case {
                name: "網址尾碼打到一半換欄：尾碼留在舊欄",
                settings: AUTO,
                before: "加入到",
                tells_context: true,
                steps: "
                    h | Y | 加入到 | Y | 中
                    e | Y | 加入到 | Y | 中
                    l | Y | 加入到 | Y | 中
                    l | Y | 加入到 | Y | 中
                    o | Y | 加入到 | Y | 中
                    . | Y | 加入到hello. | N | 中
                    c | Y | 加入到hello. | Y | 中
                    o | Y | 加入到hello. | Y | 中
                    Field:B | - | 加入到hello.co‖ | N | 中
                    h | Y | 加入到hello.co‖ | Y | 中
                    i | Y | 加入到hello.co‖ | Y | 中
                    Space | Y | 加入到hello.co‖的 | N | 中
                ",
            },
            Case {
                name: "換欄之後 ⌫ 不會收回上一欄的字",
                settings: r#"{"primary":"quick","backspace_takes_back":true}"#,
                before: "",
                tells_context: true,
                steps: "
                    h | Y |  | Y | 中
                    i | Y |  | Y | 中
                    Space | Y | 的 | N | 中
                    Field:B | - | 的‖ | N | 中
                    BS | N | 的‖ | N | 中
                    h | Y | 的‖ | Y | 中
                    i | Y | 的‖ | Y | 中
                    Space | Y | 的‖的 | N | 中
                    BS | Y | 的‖ | Y | 中
                ",
            },
        ],
    );
}
