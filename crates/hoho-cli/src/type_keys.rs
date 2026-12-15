//! `hoho type`: try the engine without a shell, from a list of keys or
//! line by line in the terminal.

use std::io::{BufRead, IsTerminal, Write};
use std::path::Path;

use hoho_core::{Answer, Engine, Key, KeyEvent, Mode, Session};

pub(crate) const KEY_HELP: &str = "keys are separated by spaces:
  hello            letters and other characters are typed one by one
  space return backspace esc tab up down left right pageup pagedown
  home end delete other
  lshift rshift    Shift pressed alone
  caps             Caps Lock on or off
  shift+left ctrl+.  a key with Shift, Control or Command (cmd+) held
  wait:500         let 500 ms pass (a Shift pressed alone switches after
                   150 ms with no key; the end of a line counts as a pause)
  click:2          click the second candidate of the page";

struct Typing {
    engine: Engine,
    session: Session,
    field: String,
    time_ms: u64,
    caps: bool,
    json: bool,
    /// When the engine asked to be woken (a Shift key let go alone).
    wake_at: Option<u64>,
}

impl Typing {
    fn show(&self, name: &str, answer: &Answer) {
        if self.json {
            println!(
                "{{\"key\":{},\"answer\":{},\"text\":{}}}",
                serde_json::Value::String(name.to_owned()),
                answer.to_json(),
                serde_json::Value::String(self.field.clone())
            );
            return;
        }
        let mut line = format!("[{name}]");
        if !answer.handled {
            line.push_str(" 交還 app");
        }
        if answer.delete_before > 0 {
            line.push_str(&format!(" 刪 {} 個字", answer.delete_before));
        }
        if !answer.commit.is_empty() {
            line.push_str(&format!(" 上屏「{}」", answer.commit));
        }
        if let Some(preedit) = &answer.preedit {
            line.push_str(&format!(" 輸入碼「{}」", preedit.text));
        }
        println!("{line}");
        if !answer.candidates.is_empty() {
            let page: Vec<String> = answer
                .candidates
                .iter()
                .enumerate()
                .map(|(i, c)| {
                    let mark = if Some(i) == answer.highlighted {
                        "›"
                    } else {
                        ""
                    };
                    format!("{mark}{}.{}{}", c.label, c.text, c.note)
                })
                .collect();
            println!(
                "    {}　（{}/{}）",
                page.join("  "),
                answer.page + 1,
                answer.page_count
            );
        }
        println!("    文字「{}」　模式 {}", self.field, answer.mode.name());
    }

    fn apply(&mut self, answer: &Answer, passed: Option<Key>) {
        for _ in 0..answer.delete_before {
            self.field.pop();
        }
        self.field.push_str(&answer.commit);
        if !answer.handled {
            match passed {
                Some(Key::Character(c)) => self.field.push(c),
                Some(Key::Space) => self.field.push(' '),
                Some(Key::Return) => self.field.push('\n'),
                Some(Key::Backspace) => {
                    self.field.pop();
                }
                _ => {}
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn send(
        &mut self,
        name: &str,
        key: Key,
        shift: bool,
        control: bool,
        command: bool,
        release: bool,
    ) {
        self.time_ms += 100;
        let count = self.field.chars().count();
        let before: String = self.field.chars().skip(count.saturating_sub(64)).collect();
        let event = KeyEvent {
            key,
            shift,
            control,
            option: false,
            command,
            caps_lock: self.caps,
            release,
            time_ms: self.time_ms,
            before_caret: Some(&before),
        };
        let answer = self.session.key(&mut self.engine, &event);
        let plain = !(release || control || command);
        self.wake_at = answer.wake_ms.map(|wait| self.time_ms + wait);
        self.apply(&answer, plain.then_some(key));
        self.show(name, &answer);
    }

    /// Wakes the engine when the time it asked for has come, or at once
    /// with `pause` (the user stopped typing).
    fn wake_if_due(&mut self, pause: bool) {
        let Some(at) = self.wake_at else {
            return;
        };
        if !pause && self.time_ms < at {
            return;
        }
        self.wake_at = None;
        self.time_ms = self.time_ms.max(at);
        let count = self.field.chars().count();
        let before: String = self.field.chars().skip(count.saturating_sub(64)).collect();
        let answer = self
            .session
            .wake(&mut self.engine, self.time_ms, Some(&before));
        self.apply(&answer, None);
        self.show("wake", &answer);
    }

    fn token(&mut self, token: &str) -> Result<(), String> {
        if let Some(ms) = token.strip_prefix("wait:") {
            let ms: u64 = ms.parse().map_err(|_| format!("{token}: not a number"))?;
            self.time_ms += ms;
            self.wake_if_due(false);
            return Ok(());
        }
        if let Some(place) = token.strip_prefix("click:") {
            let place: usize = place
                .parse()
                .ok()
                .filter(|n| *n >= 1)
                .ok_or_else(|| format!("{token}: not a place"))?;
            self.time_ms += 100;
            self.wake_at = None;
            let before = self.field.clone();
            let answer =
                self.session
                    .choose(&mut self.engine, place - 1, self.time_ms, Some(&before));
            self.apply(&answer, None);
            self.show(token, &answer);
            return Ok(());
        }
        let lower = token.to_ascii_lowercase();
        let mut rest = lower.as_str();
        let (mut shift, mut control, mut command) = (false, false, false);
        loop {
            if let Some(after) = rest.strip_prefix("shift+") {
                shift = true;
                rest = after;
            } else if let Some(after) = rest.strip_prefix("ctrl+") {
                control = true;
                rest = after;
            } else if let Some(after) = rest.strip_prefix("cmd+") {
                command = true;
                rest = after;
            } else {
                break;
            }
        }
        let named = match rest {
            "space" => Some(Key::Space),
            "return" | "enter" => Some(Key::Return),
            "backspace" | "bs" => Some(Key::Backspace),
            "esc" => Some(Key::Escape),
            "tab" => Some(Key::Tab),
            "up" => Some(Key::Up),
            "down" => Some(Key::Down),
            "left" => Some(Key::Left),
            "right" => Some(Key::Right),
            "pageup" => Some(Key::PageUp),
            "pagedown" => Some(Key::PageDown),
            "home" => Some(Key::Home),
            "end" => Some(Key::End),
            "delete" => Some(Key::Delete),
            "other" => Some(Key::Other),
            _ => None,
        };
        match (rest, named) {
            ("lshift" | "rshift", _) => {
                let key = if rest == "lshift" {
                    Key::LeftShift
                } else {
                    Key::RightShift
                };
                self.send(&format!("{rest} 按下"), key, true, false, false, false);
                self.send(&format!("{rest} 放開"), key, false, false, false, true);
            }
            ("caps", _) => {
                self.caps = !self.caps;
                let name = if self.caps { "caps 開" } else { "caps 關" };
                self.send(name, Key::CapsLock, false, false, false, !self.caps);
            }
            (_, Some(key)) => {
                if shift {
                    self.send("shift 按下", Key::LeftShift, true, false, false, false);
                }
                self.send(token, key, shift, control, command, false);
                if shift {
                    self.send("shift 放開", Key::LeftShift, false, false, false, true);
                }
            }
            (_, None) if control || command || shift => {
                let mut chars = rest.chars();
                let (Some(c), None) = (chars.next(), chars.next()) else {
                    return Err(format!("{token}: unknown key"));
                };
                self.send(token, Key::Character(c), shift, control, command, false);
            }
            (_, None) => {
                // Text: typed one character at a time, capitals with Shift.
                for c in token.chars() {
                    let name = c.to_string();
                    if self.caps && c.is_ascii_alphabetic() {
                        let swapped = if c.is_ascii_lowercase() {
                            c.to_ascii_uppercase()
                        } else {
                            c.to_ascii_lowercase()
                        };
                        self.send(&name, Key::Character(swapped), false, false, false, false);
                    } else if c.is_ascii_uppercase() {
                        self.send("shift 按下", Key::LeftShift, true, false, false, false);
                        self.send(&name, Key::Character(c), true, false, false, false);
                        self.send("shift 放開", Key::LeftShift, false, false, false, true);
                    } else {
                        self.send(&name, Key::Character(c), false, false, false, false);
                    }
                }
            }
        }
        Ok(())
    }
}

pub(crate) fn run(
    dict: &Path,
    user: Option<&Path>,
    keys: Option<&str>,
    settings: Option<&str>,
) -> Result<(), String> {
    let temporary = std::env::temp_dir().join(format!("hoho-type-{}", std::process::id()));
    let user_dir = user.unwrap_or(&temporary);
    let mut engine = Engine::open(dict, user_dir).map_err(|e| e.to_string())?;
    if let Some(settings) = settings {
        let json = hoho_cli::script::settings_json(settings)?;
        engine.set_settings_json(&json)?;
    }
    let session = Session::new(&mut engine, Mode::Mixed);
    let mut typing = Typing {
        engine,
        session,
        field: String::new(),
        time_ms: hoho_cli::script::START_TIME_MS,
        caps: false,
        json: keys.is_some(),
        wake_at: None,
    };
    let mut result = Ok(());
    match keys {
        Some(keys) => {
            for token in keys.split_whitespace() {
                result = typing.token(token);
                if result.is_err() {
                    break;
                }
            }
            typing.wake_if_due(true);
        }
        None => {
            let stdin = std::io::stdin();
            let prompt = stdin.is_terminal();
            if prompt {
                println!("{KEY_HELP}\nan empty line or Control-D ends");
            }
            loop {
                if prompt {
                    print!("> ");
                    let _ = std::io::stdout().flush();
                }
                let mut line = String::new();
                match stdin.lock().read_line(&mut line) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {}
                }
                if line.trim().is_empty() {
                    if prompt {
                        break;
                    }
                    continue;
                }
                for token in line.split_whitespace() {
                    if let Err(message) = typing.token(token) {
                        eprintln!("hoho: {message}");
                        break;
                    }
                }
                typing.wake_if_due(true);
            }
        }
    }
    typing.engine.flush();
    drop(typing);
    if user.is_none() {
        let _ = std::fs::remove_dir_all(&temporary);
    }
    result
}
