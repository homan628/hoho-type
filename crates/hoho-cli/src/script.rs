//! Typing scripts: plain text files that say which keys are pressed and
//! what must be seen. The format is described in `tests/scripts/README.md`.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use hoho_core::{
    Answer, Dict, Engine, Japanese, JapaneseConnection, JapaneseWords, Key, KeyEvent, Lexicon,
    Mode, ModeShown, Punctuation, Reading, Session,
};

/// The clock at the start of every case: 2026-11-13 21:38 in Hong Kong.
pub const START_TIME_MS: u64 = 1_794_577_080_000;
/// How far the clock moves with every key.
const KEY_INTERVAL_MS: u64 = 100;
/// How long after Shift goes up an app passes on a key typed with it late.
const LATE_KEY_MS: u64 = 30;

/// One line of a script that does or checks something.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    /// The line number in the file, from 1.
    pub line: usize,
    /// The line as written.
    pub text: String,
    /// What it does.
    pub action: Action,
}

/// A key named in a script.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Press {
    key: Key,
    shift: bool,
    /// The Shift held is the right one.
    right: bool,
    control: bool,
    command: bool,
    /// The key is held for a second before it is let go.
    long: bool,
    /// The app passes the key on only after Shift went up, still marked
    /// as typed with Shift.
    late: bool,
}

/// What a step does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// 打: type the characters one by one.
    Type(String),
    /// 按着Shift打: Shift goes down, the letters are typed as capitals
    /// with it held, Shift goes up.
    HoldShiftType(String),
    /// 按: press named keys.
    Press(Vec<Press>),
    /// 點: click a candidate of the page.
    Click(usize),
    /// Change one candidate on the current page without committing.
    Preference(usize, String),
    /// 新增詞: add an explicit entry to the case's personal dictionary.
    AddWord(String, String),
    /// 見到: the page starts with these candidates.
    See(Vec<String>),
    /// 第N位: the N-th candidate of the page.
    SeeAt(usize, String),
    /// 第N位來源: the source label of the N-th candidate on this page.
    SourceAt(usize, String),
    /// 第N位碼: visible shape code, or 無 when hidden.
    CodeAt(usize, Option<String>),
    /// 見不到: none of these is on the page.
    NotSee(Vec<String>),
    /// 選單有: these are somewhere in the menu, in this order.
    MenuHas(Vec<String>),
    /// 選單沒有: none of these is anywhere in the menu.
    MenuLacks(Vec<String>),
    /// 只有一個: each of these is in the menu exactly once.
    Once(Vec<String>),
    /// 沒有選單.
    NoMenu,
    /// 輸入碼 / 沒有輸入碼: the text being typed.
    Preedit(Option<String>),
    /// 焦點: the stretch of the text being typed that keys act on.
    Focus(String),
    /// 字母: the letters shown with the menu while the text being typed
    /// shows a candidate.
    Input(String),
    /// 上屏 / 沒有上屏: what the last 打, 按 or 點 committed.
    Commit(Option<String>),
    /// 文字: everything in the text field.
    Text(String),
    /// 上文: put this text before the caret; `None` hides it from the engine.
    Context(Option<String>),
    /// 模式: what the menu bar icon shows.
    ModeIs(ModeShown, Option<Reading>),
    /// 轉到: the system's input menu switched.
    SwitchTo(Mode),
    /// 過: move the clock, in milliseconds.
    Wait(u64),
    /// 設定: change settings.
    Set(String),
    /// 設定值: a value of the settings as JSON reports it.
    SettingIs(String, String),
    /// 新輸入框: another text field.
    NewField,
    /// app 先處理按鍵: the app acts on a key passed on to it before the
    /// deletions of the same answer reach its text (Chrome's own fields).
    LateEdits,
    /// app 是 X: the field is in the app with bundle identifier X.
    App(String),
    /// 離開輸入框: the field loses focus.
    LeaveField,
    /// 重開: quit and start the engine again.
    Reopen,
    /// 當機重開: the process dies without writing, and starts again.
    CrashReopen,
    /// 閒置: nothing is typed for a while, so learning is written.
    Idle,
    /// 清除學習.
    ClearLearning,
    /// 匯出學習: write the learning to a named file.
    Export(String),
    /// 合併學習: add a named file to the learning.
    Merge(String),
    /// 弄壞學習記錄: append garbage to the learning files.
    Damage,
    /// 高亮 / 沒有高亮: the highlighted place of the page, from 1.
    Highlight(Option<usize>),
    /// 標點: the width of punctuation the answer reports now.
    Punctuation(Punctuation),
    /// 頁: the page shown and the number of pages.
    Page(usize, usize),
    /// 重複: do the indented steps N times.
    Repeat(usize, Vec<Step>),
}

/// One case of a script. Every case starts from nothing: no learning, the
/// default settings, an empty text field.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Case {
    /// The name between 【 and 】.
    pub name: String,
    /// The line of the name.
    pub line: usize,
    /// The steps.
    pub steps: Vec<Step>,
}

/// A parsed script file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Script {
    /// The rules of `docs/TYPING.md` the script covers.
    pub rules: Vec<String>,
    /// Whether it needs the full dictionaries instead of the test tables.
    pub full: bool,
    /// Settings every case starts with.
    pub settings: Vec<String>,
    /// The cases.
    pub cases: Vec<Case>,
}

/// A step that did not hold.
#[derive(Clone, Debug)]
pub struct Failure {
    /// The case.
    pub case: String,
    /// The line of the step.
    pub line: usize,
    /// What was expected and what was seen.
    pub message: String,
}

fn unquote(word: &str) -> String {
    word.replace('␣', " ").replace('⏎', "\n").replace('⇥', "\t")
}

fn words(rest: &str) -> Vec<String> {
    rest.split_whitespace().map(unquote).collect()
}

fn parse_press(name: &str) -> Result<Press, String> {
    let mut press = Press {
        key: Key::Space,
        shift: false,
        right: false,
        control: false,
        command: false,
        long: false,
        late: false,
    };
    let mut rest = name;
    loop {
        if let Some(after) = rest.strip_prefix("長按") {
            press.long = true;
            rest = after;
        } else if let Some(after) = rest.strip_prefix("遲到") {
            press.late = true;
            rest = after;
        } else if let Some(after) = rest
            .strip_prefix("Shift+")
            .or_else(|| rest.strip_prefix("左Shift+"))
        {
            press.shift = true;
            rest = after;
        } else if let Some(after) = rest.strip_prefix("右Shift+") {
            press.shift = true;
            press.right = true;
            rest = after;
        } else if let Some(after) = rest.strip_prefix("Control+") {
            press.control = true;
            rest = after;
        } else if let Some(after) = rest.strip_prefix("Command+") {
            press.command = true;
            rest = after;
        } else {
            break;
        }
    }
    press.key = match rest {
        "空格" => Key::Space,
        "Return" => Key::Return,
        "⌫" => Key::Backspace,
        "Esc" => Key::Escape,
        "Tab" => Key::Tab,
        "↑" => Key::Up,
        "↓" => Key::Down,
        "←" => Key::Left,
        "→" => Key::Right,
        "PageUp" => Key::PageUp,
        "PageDown" => Key::PageDown,
        "Home" => Key::Home,
        "End" => Key::End,
        "Delete" => Key::Delete,
        "左Shift" => Key::LeftShift,
        "右Shift" => Key::RightShift,
        "無側Shift" => Key::UnspecifiedShift,
        "CapsLock" => Key::CapsLock,
        "F5" => Key::Other,
        other => {
            let mut chars = other.chars();
            match (chars.next(), chars.next()) {
                (Some(c), None) => Key::Character(c),
                _ => return Err(format!("不認識的鍵「{name}」")),
            }
        }
    };
    if press.late && !press.shift {
        return Err(format!("「遲到」要和 Shift+ 一起寫：{name}"));
    }
    Ok(press)
}

fn parse_count(word: &str) -> Result<usize, String> {
    word.parse::<usize>()
        .ok()
        .filter(|n| *n >= 1)
        .ok_or_else(|| format!("「{word}」不是數目"))
}

fn parse_action(verb: &str, rest: &str) -> Result<Action, String> {
    let rest = rest.trim();
    let need = |what: &str| -> Result<(), String> {
        if rest.is_empty() {
            Err(format!("「{verb}」之後要寫{what}"))
        } else {
            Ok(())
        }
    };
    if let Some(place) = verb
        .strip_prefix('第')
        .and_then(|v| v.strip_suffix("位來源"))
    {
        need("來源")?;
        return Ok(Action::SourceAt(parse_count(place)?, unquote(rest)));
    }
    if let Some(place) = verb.strip_prefix('第').and_then(|v| v.strip_suffix("位碼")) {
        need("碼提示")?;
        return Ok(Action::CodeAt(
            parse_count(place)?,
            (rest != "無").then(|| unquote(rest)),
        ));
    }
    if let Some(place) = verb.strip_prefix('第').and_then(|v| v.strip_suffix('位')) {
        need("候選")?;
        return Ok(Action::SeeAt(parse_count(place)?, unquote(rest)));
    }
    Ok(match verb {
        "打" => {
            need("要打的字母")?;
            Action::Type(rest.split_whitespace().collect())
        }
        "按着Shift打" => {
            need("要打的字母")?;
            Action::HoldShiftType(rest.split_whitespace().collect())
        }
        "按" => {
            need("鍵")?;
            let keys: Result<Vec<Press>, String> =
                rest.split_whitespace().map(parse_press).collect();
            Action::Press(keys?)
        }
        "揀" => {
            let place = parse_count(rest)?;
            let digit = char::from_digit(place as u32, 10)
                .filter(|_| place <= 9)
                .ok_or("只可以揀第 1 至 9 個")?;
            Action::Press(vec![Press {
                key: Key::Character(digit),
                shift: false,
                right: false,
                control: false,
                command: false,
                long: false,
                late: false,
            }])
        }
        "點" => Action::Click(parse_count(rest)?),
        "自訂" => {
            let (place, action) = rest
                .split_once(char::is_whitespace)
                .ok_or("自訂 2 always")?;
            Action::Preference(parse_count(place)?, action.trim().to_owned())
        }
        "新增詞" => {
            let (key, text) = rest
                .split_once(char::is_whitespace)
                .ok_or("新增詞 hi 你好！")?;
            Action::AddWord(key.to_owned(), unquote(text.trim()))
        }
        "見到" => {
            need("候選")?;
            Action::See(words(rest))
        }
        "見不到" => {
            need("候選")?;
            Action::NotSee(words(rest))
        }
        "選單有" => {
            need("候選")?;
            Action::MenuHas(words(rest))
        }
        "選單沒有" => {
            need("候選")?;
            Action::MenuLacks(words(rest))
        }
        "只有一個" => {
            need("候選")?;
            Action::Once(words(rest))
        }
        "沒有選單" => Action::NoMenu,
        "輸入碼" => {
            need("文字")?;
            Action::Preedit(Some(unquote(rest)))
        }
        "沒有輸入碼" => Action::Preedit(None),
        "焦點" => {
            need("文字")?;
            Action::Focus(unquote(rest))
        }
        "字母" => {
            need("字母")?;
            Action::Input(unquote(rest))
        }
        "上屏" => {
            need("文字")?;
            Action::Commit(Some(unquote(rest)))
        }
        "沒有上屏" => Action::Commit(None),
        "文字" => Action::Text(unquote(rest)),
        "上文" => Action::Context(match rest {
            "不提供" => None,
            text => Some(unquote(text)),
        }),
        "模式" => {
            let (shown, only) = match rest {
                "中文" => (ModeShown::Mixed, None),
                "英文" => (ModeShown::English, None),
                "速成" => (ModeShown::Mixed, Some(Reading::Quick)),
                "倉頡" => (ModeShown::Mixed, Some(Reading::Cangjie)),
                "粵拼" => (ModeShown::Mixed, Some(Reading::Jyutping)),
                "拼音" => (ModeShown::Mixed, Some(Reading::Pinyin)),
                _ => {
                    return Err(
                        "模式是「中文」「英文」「速成」「倉頡」「粵拼」或「拼音」".to_owned()
                    )
                }
            };
            Action::ModeIs(shown, only)
        }
        "轉到" => Action::SwitchTo(match rest {
            "中文" => Mode::Mixed,
            "英文" => Mode::English,
            _ => return Err("可以轉到「中文」或「英文」".to_owned()),
        }),
        "過" => {
            let mut parts = rest.split_whitespace();
            let (Some(number), Some(unit)) = (parts.next(), parts.next()) else {
                return Err("寫成「過 3 秒」「過 2 分鐘」「過 1 日」".to_owned());
            };
            let number = parse_count(number)? as u64;
            let unit = match unit {
                "毫秒" => 1,
                "秒" => 1_000,
                "分鐘" => 60_000,
                "小時" => 3_600_000,
                "日" => 86_400_000,
                _ => return Err("時間的單位是毫秒、秒、分鐘、小時或日".to_owned()),
            };
            Action::Wait(number * unit)
        }
        "設定" => {
            need("要改的設定")?;
            settings_json(rest)?;
            Action::Set(rest.to_owned())
        }
        "設定值" => {
            let (name, value) = rest
                .split_once('=')
                .ok_or("寫成「設定值 primary_detected=quick」")?;
            Action::SettingIs(name.trim().to_owned(), value.trim().to_owned())
        }
        "新輸入框" => Action::NewField,
        "app" => match rest.split_once(char::is_whitespace) {
            _ if rest == "先處理按鍵" => Action::LateEdits,
            Some(("是", id)) if !id.trim().is_empty() => Action::App(id.trim().to_owned()),
            _ => return Err("寫成「app 先處理按鍵」或「app 是 com.apple.TextEdit」".to_owned()),
        },
        "離開輸入框" => Action::LeaveField,
        "重開" => Action::Reopen,
        "當機重開" => Action::CrashReopen,
        "閒置" => Action::Idle,
        "清除學習" => Action::ClearLearning,
        "匯出學習" => {
            need("檔名")?;
            Action::Export(rest.to_owned())
        }
        "合併學習" => {
            need("檔名")?;
            Action::Merge(rest.to_owned())
        }
        "弄壞學習記錄" => Action::Damage,
        "高亮" => Action::Highlight(Some(parse_count(rest)?)),
        "沒有高亮" => Action::Highlight(None),
        "標點" => Action::Punctuation(match rest {
            "半形" => Punctuation::Half,
            "全形" => Punctuation::Full,
            _ => return Err("標點是「半形」或「全形」".to_owned()),
        }),
        "頁" => {
            let (page, pages) = rest.split_once('/').ok_or("寫成「頁 1/3」")?;
            Action::Page(parse_count(page.trim())?, parse_count(pages.trim())?)
        }
        _ => return Err(format!("不認識的步驟「{verb}」")),
    })
}

/// Settings written as `name=value name=value` as a JSON object. A name
/// with a dot sets a value inside an object (`readings.pinyin=false`).
pub fn settings_json(text: &str) -> Result<String, String> {
    let mut plain: Vec<String> = Vec::new();
    let mut nested: Vec<(String, Vec<String>)> = Vec::new();
    for pair in text.split_whitespace() {
        let (name, value) = pair
            .split_once('=')
            .ok_or_else(|| format!("設定要寫成「名=值」：{pair}"))?;
        let literal = matches!(value, "true" | "false")
            || value.parse::<i64>().is_ok()
            || value.starts_with('[');
        let value = if literal {
            value.to_owned()
        } else {
            format!("\"{value}\"")
        };
        match name.split_once('.') {
            Some((outer, inner)) => {
                let entry = format!("\"{inner}\":{value}");
                match nested.iter_mut().find(|(name, _)| name == outer) {
                    Some((_, entries)) => entries.push(entry),
                    None => nested.push((outer.to_owned(), vec![entry])),
                }
            }
            None => plain.push(format!("\"{name}\":{value}")),
        }
    }
    for (outer, entries) in nested {
        plain.push(format!("\"{outer}\":{{{}}}", entries.join(",")));
    }
    Ok(format!("{{{}}}", plain.join(",")))
}

/// Parses a script. An error names the line.
pub fn parse(text: &str) -> Result<Script, String> {
    let mut script = Script {
        rules: Vec::new(),
        full: false,
        settings: Vec::new(),
        cases: Vec::new(),
    };
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut repeat: Option<(usize, usize, String, Vec<Step>)> = None;
    for (index, raw) in text.lines().enumerate() {
        let line = index + 1;
        let fail = |message: String| format!("第 {line} 行：{message}");
        let indented = raw.starts_with([' ', '\t', '　']);
        let content = raw.trim_matches([' ', '\t', '　', '\r']);
        if content.is_empty() || content.starts_with('#') {
            continue;
        }
        if !indented {
            if let Some((at, count, text, steps)) = repeat.take() {
                let case = script
                    .cases
                    .last_mut()
                    .ok_or_else(|| fail("沒有個案".into()))?;
                case.steps.push(Step {
                    line: at,
                    text,
                    action: Action::Repeat(count, steps),
                });
            }
        }
        if let Some(name) = content
            .strip_prefix('【')
            .and_then(|c| c.strip_suffix('】'))
        {
            script.cases.push(Case {
                name: name.trim().to_owned(),
                line,
                steps: Vec::new(),
            });
            continue;
        }
        if script.cases.is_empty() {
            let (name, value) = content
                .split_once('：')
                .ok_or_else(|| fail("個案之前只可以寫「規則：」「字典：」「設定：」".into()))?;
            let value = value.trim();
            match name.trim() {
                "規則" => script.rules.push(value.to_owned()),
                "字典" => match value {
                    "完整" => script.full = true,
                    "測試" => script.full = false,
                    _ => return Err(fail("字典是「測試」或「完整」".into())),
                },
                "設定" => {
                    settings_json(value).map_err(fail)?;
                    script.settings.push(value.to_owned());
                }
                other => return Err(fail(format!("不認識的開頭「{other}」"))),
            }
            continue;
        }
        let (verb, rest) = match content.split_once(char::is_whitespace) {
            Some((verb, rest)) => (verb, rest),
            None => (content, ""),
        };
        if verb == "重複" {
            if indented || repeat.is_some() {
                return Err(fail("「重複」裏面不可以再有「重複」".into()));
            }
            let count = rest
                .trim()
                .strip_suffix('次')
                .map(str::trim)
                .ok_or_else(|| fail("寫成「重複 5 次」".into()))?;
            let count = parse_count(count).map_err(fail)?;
            repeat = Some((line, count, content.to_owned(), Vec::new()));
            continue;
        }
        let step = Step {
            line,
            text: content.to_owned(),
            action: parse_action(verb, rest).map_err(fail)?,
        };
        match &mut repeat {
            Some((_, _, _, steps)) if indented => steps.push(step),
            _ => {
                let case = script
                    .cases
                    .last_mut()
                    .ok_or_else(|| fail("沒有個案".into()))?;
                case.steps.push(step);
            }
        }
    }
    if let Some((at, count, text, steps)) = repeat.take() {
        if let Some(case) = script.cases.last_mut() {
            case.steps.push(Step {
                line: at,
                text,
                action: Action::Repeat(count, steps),
            });
        }
    }
    if script.rules.is_empty() {
        return Err("劇本開頭要有「規則：」，寫明它對應 TYPING.md 的哪一條".to_owned());
    }
    if script.cases.is_empty() {
        return Err("劇本沒有個案（【名稱】）".to_owned());
    }
    for case in &script.cases {
        if case.steps.is_empty() {
            return Err(format!(
                "第 {} 行：個案「{}」沒有步驟",
                case.line, case.name
            ));
        }
    }
    Ok(script)
}

/// The dictionaries scripts run on.
pub enum Dictionaries {
    /// Compiled tables, kept in memory.
    Tables {
        /// The compiled Chinese and English dictionaries.
        dicts: Vec<(hoho_core::DictKind, Vec<u8>)>,
        /// The compiled Japanese word and connection files.
        japanese: Option<(Vec<u8>, Vec<u8>)>,
    },
    /// A directory of dictionary files.
    Dir(PathBuf),
}

impl Dictionaries {
    /// Compiles the tables in `tsv_dir`.
    pub fn compile(tsv_dir: &Path) -> Result<Dictionaries, String> {
        let (output, japanese) = hoho_dictc::compile_all(tsv_dir).map_err(|e| e.to_string())?;
        Ok(Dictionaries::Tables {
            dicts: output
                .dicts
                .into_iter()
                .map(|d| (d.kind, d.bytes))
                .collect(),
            japanese: japanese.map(|j| (j.words, j.connection)),
        })
    }

    fn lexicon(&self) -> Result<Lexicon, String> {
        match self {
            Dictionaries::Dir(dir) => Lexicon::open_dir_trusted(dir).map_err(|e| e.to_string()),
            Dictionaries::Tables { dicts, japanese } => {
                let mut lexicon = Lexicon::new();
                for (kind, bytes) in dicts {
                    let dict = Dict::from_bytes(bytes.clone()).map_err(|e| e.to_string())?;
                    lexicon.insert(*kind, dict).map_err(|e| e.to_string())?;
                }
                if let Some((words, connection)) = japanese {
                    let japanese = Japanese::new(
                        JapaneseWords::from_bytes(words.clone()).map_err(|e| e.to_string())?,
                        JapaneseConnection::from_bytes(connection.clone())
                            .map_err(|e| e.to_string())?,
                    )
                    .map_err(|e| e.to_string())?;
                    lexicon.set_japanese(japanese);
                }
                Ok(lexicon)
            }
        }
    }
}

static NEXT_DIR: AtomicUsize = AtomicUsize::new(0);

struct World<'a> {
    dictionaries: &'a Dictionaries,
    user_dir: PathBuf,
    engine: Engine,
    session: Session,
    /// The entry of the system's input menu: the way of typing a new
    /// text field is told it starts in.
    entry: Mode,
    field: String,
    hide_context: bool,
    caps: bool,
    time_ms: u64,
    line_commit: String,
    last: Option<Answer>,
}

impl World<'_> {
    fn before_caret(&self) -> Option<String> {
        if self.hide_context {
            return None;
        }
        let count = self.field.chars().count();
        Some(self.field.chars().skip(count.saturating_sub(64)).collect())
    }

    fn apply(&mut self, answer: Answer, passed: Option<Key>) {
        for _ in 0..answer.delete_before {
            self.field.pop();
        }
        self.field.push_str(&answer.commit);
        self.line_commit.push_str(&answer.commit);
        if !answer.handled {
            match passed {
                Some(Key::Character(c)) => self.field.push(c),
                Some(Key::Space) => self.field.push(' '),
                Some(Key::Return) => self.field.push('\n'),
                Some(Key::Tab) => self.field.push('\t'),
                Some(Key::Backspace) => {
                    self.field.pop();
                }
                _ => {}
            }
        }
        self.last = Some(answer);
    }

    fn send(&mut self, press: &Press, release: bool) {
        self.send_after(KEY_INTERVAL_MS, press, release);
    }

    fn send_after(&mut self, gap_ms: u64, press: &Press, release: bool) {
        self.time_ms += gap_ms;
        let before = self.before_caret();
        let event = KeyEvent {
            key: press.key,
            shift: press.shift,
            control: press.control,
            option: false,
            command: press.command,
            caps_lock: self.caps,
            release,
            time_ms: self.time_ms,
            before_caret: before.as_deref(),
        };
        let answer = self.session.key(&mut self.engine, &event);
        let plain = !(release || press.control || press.command);
        self.apply(answer, plain.then_some(press.key));
    }

    fn press(&mut self, press: &Press) {
        match press.key {
            Key::LeftShift | Key::RightShift | Key::UnspecifiedShift => {
                let down = Press {
                    shift: true,
                    ..press.clone()
                };
                self.send(&down, false);
                if press.long {
                    self.time_ms += 1000;
                }
                self.send(press, true);
            }
            Key::CapsLock => {
                // The system only tells that Caps Lock went on or off: the
                // shell passes "on" as the key going down, "off" as it
                // going up.
                self.caps = !self.caps;
                self.send(press, !self.caps);
            }
            _ if press.shift => {
                // A key with Shift held: Shift goes down, the key is
                // pressed, Shift goes up.
                let shift = |held: bool| Press {
                    key: if press.right {
                        Key::RightShift
                    } else {
                        Key::LeftShift
                    },
                    shift: held,
                    right: press.right,
                    control: false,
                    command: false,
                    long: false,
                    late: false,
                };
                self.send(&shift(true), false);
                if press.late {
                    // The app passes the key on after Shift went up.
                    self.send(&shift(false), true);
                    self.send_after(LATE_KEY_MS, press, false);
                } else {
                    self.send(press, false);
                    self.send(&shift(false), true);
                }
            }
            _ => self.send(press, false),
        }
    }

    /// Shift held while several keys are typed: Shift goes down once, the
    /// letters come as capitals with it held, Shift goes up at the end.
    fn hold_shift_type(&mut self, text: &str) {
        let shift = |held: bool| Press {
            key: Key::LeftShift,
            shift: held,
            right: false,
            control: false,
            command: false,
            long: false,
            late: false,
        };
        self.send(&shift(true), false);
        for c in text.chars() {
            let press = Press {
                key: Key::Character(c.to_ascii_uppercase()),
                shift: true,
                right: false,
                control: false,
                command: false,
                long: false,
                late: false,
            };
            self.send(&press, false);
        }
        self.send(&shift(false), true);
    }

    fn type_char(&mut self, c: char) {
        let plain = |key: Key, shift: bool| Press {
            key,
            shift,
            right: false,
            control: false,
            command: false,
            long: false,
            late: false,
        };
        if self.caps && c.is_ascii_alphabetic() {
            // Caps Lock turns the letter of the key into a capital.
            let swapped = if c.is_ascii_lowercase() {
                c.to_ascii_uppercase()
            } else {
                c.to_ascii_lowercase()
            };
            self.send(
                &plain(Key::Character(swapped), c.is_ascii_uppercase()),
                false,
            );
        } else if c.is_ascii_uppercase() {
            // A capital is typed with Shift held: Shift goes down, the
            // letter is pressed, Shift goes up.
            self.send(&plain(Key::LeftShift, true), false);
            self.send(&plain(Key::Character(c), true), false);
            self.send(&plain(Key::LeftShift, false), true);
        } else {
            self.send(&plain(Key::Character(c), false), false);
        }
    }

    /// The user pauses after a step: when the engine asked to be woken
    /// after a while (a Shift key let go alone), that time passes.
    fn wake_if_asked(&mut self) {
        let Some(wait) = self.last.as_ref().and_then(|a| a.wake_ms) else {
            return;
        };
        self.time_ms += wait;
        let before = self.before_caret();
        let answer = self
            .session
            .wake(&mut self.engine, self.time_ms, before.as_deref());
        self.apply(answer, None);
    }

    fn page(&self) -> Vec<String> {
        self.last
            .as_ref()
            .map(|a| a.candidates.iter().map(|c| c.text.clone()).collect())
            .unwrap_or_default()
    }

    fn describe(&self) -> String {
        let mut out = String::new();
        let Some(answer) = &self.last else {
            return "（未按過鍵）".to_owned();
        };
        match &answer.preedit {
            Some(preedit) => {
                let _ = writeln!(out, "    輸入碼：{}", preedit.text);
            }
            None => out.push_str("    沒有輸入碼\n"),
        }
        if answer.candidates.is_empty() {
            out.push_str("    沒有選單\n");
        } else {
            let _ = writeln!(
                out,
                "    選單（第 {} 頁，共 {} 頁）：",
                answer.page + 1,
                answer.page_count
            );
            for (i, line) in answer.candidates.iter().enumerate() {
                let mark = if Some(i) == answer.highlighted {
                    "›"
                } else {
                    " "
                };
                let _ = writeln!(
                    out,
                    "     {mark}{} {}　{}",
                    line.label, line.text, line.note
                );
            }
            let all = self.session.menu();
            if all.len() > answer.candidates.len() {
                let texts: Vec<&str> = all.iter().map(|l| l.text.as_str()).collect();
                let _ = writeln!(out, "    整個選單：{}", texts.join(" "));
            }
        }
        let _ = writeln!(out, "    這一步上屏：{:?}", self.line_commit);
        let _ = writeln!(out, "    輸入框的文字：{:?}", self.field);
        let _ = writeln!(
            out,
            "    模式：{}　標點：{}",
            mode_name(self.session.mode(&self.engine)),
            width_name(self.session.punctuation_width(&self.engine))
        );
        out
    }

    fn reopen(&mut self) -> Result<(), String> {
        self.engine.flush();
        self.start_again()
    }

    /// Starts the engine again from what is on disk.
    fn start_again(&mut self) -> Result<(), String> {
        let lexicon = self.dictionaries.lexicon()?;
        self.engine = Engine::with_lexicon(lexicon, &self.user_dir);
        self.new_session();
        Ok(())
    }

    fn new_session(&mut self) {
        self.session = Session::new(&mut self.engine, self.entry);
        self.caps = false;
        self.last = None;
    }
}

fn width_name(width: Punctuation) -> &'static str {
    match width {
        Punctuation::Half => "半形",
        Punctuation::Full => "全形",
    }
}

fn mode_name(mode: ModeShown) -> &'static str {
    match mode {
        ModeShown::Mixed => "中文",
        ModeShown::English => "英文",
    }
}

fn run_step(world: &mut World<'_>, step: &Step) -> Result<(), String> {
    let wrong = |expected: String, world: &World<'_>| -> Result<(), String> {
        Err(format!("{expected}\n  實際：\n{}", world.describe()))
    };
    match &step.action {
        Action::Type(text) => {
            world.line_commit.clear();
            for c in text.chars() {
                world.type_char(c);
            }
            world.wake_if_asked();
        }
        Action::HoldShiftType(text) => {
            world.line_commit.clear();
            world.hold_shift_type(text);
            world.wake_if_asked();
        }
        Action::Press(keys) => {
            world.line_commit.clear();
            for press in keys {
                world.press(press);
            }
            world.wake_if_asked();
        }
        Action::Preference(place, action) => {
            world.line_commit.clear();
            let answer = world
                .session
                .set_preference(&mut world.engine, place - 1, action)?;
            world.apply(answer, None);
        }
        Action::AddWord(key, text) => {
            world.engine.set_preference(key, text, "always")?;
        }
        Action::Click(place) => {
            world.line_commit.clear();
            world.time_ms += KEY_INTERVAL_MS;
            let before = world.before_caret();
            let answer = world.session.choose(
                &mut world.engine,
                place - 1,
                world.time_ms,
                before.as_deref(),
            );
            world.apply(answer, None);
            world.wake_if_asked();
        }
        Action::See(expected) => {
            let page = world.page();
            if !page.starts_with(expected) {
                return wrong(format!("選單開頭應該是：{}", expected.join(" ")), world);
            }
        }
        Action::SeeAt(place, expected) => {
            if world.page().get(place - 1) != Some(expected) {
                return wrong(format!("第 {place} 位應該是：{expected}"), world);
            }
        }
        Action::SourceAt(place, expected) => {
            let shown = world
                .last
                .as_ref()
                .and_then(|answer| answer.candidates.get(place - 1));
            if shown.map(|candidate| &candidate.note) != Some(expected) {
                return wrong(format!("第 {place} 位的來源應該是「{expected}」"), world);
            }
        }
        Action::CodeAt(place, expected) => {
            let shown = world
                .last
                .as_ref()
                .and_then(|answer| answer.candidates.get(place - 1));
            if shown.map(|c| &c.code_hint) != Some(expected) {
                return wrong(
                    format!(
                        "第 {place} 位的碼提示應為 {expected:?}，實際為 {:?}",
                        shown.map(|c| &c.code_hint)
                    ),
                    world,
                );
            }
        }
        Action::NotSee(texts) => {
            let page = world.page();
            if let Some(found) = texts.iter().find(|t| page.contains(t)) {
                return wrong(format!("這一頁不應該有：{found}"), world);
            }
        }
        Action::MenuHas(texts) => {
            let menu: Vec<String> = world.session.menu().into_iter().map(|l| l.text).collect();
            let mut from = 0;
            for text in texts {
                match menu[from..].iter().position(|t| t == text) {
                    Some(at) => from += at + 1,
                    None => {
                        let all = menu.join(" ");
                        return wrong(
                            format!("選單應該依次有：{}（整個選單：{all}）", texts.join(" ")),
                            world,
                        );
                    }
                }
            }
        }
        Action::MenuLacks(texts) => {
            let menu: Vec<String> = world.session.menu().into_iter().map(|l| l.text).collect();
            if let Some(found) = texts.iter().find(|t| menu.contains(t)) {
                return wrong(format!("選單不應該有：{found}"), world);
            }
        }
        Action::Once(texts) => {
            let menu: Vec<String> = world.session.menu().into_iter().map(|l| l.text).collect();
            for text in texts {
                let count = menu.iter().filter(|t| *t == text).count();
                if count != 1 {
                    return wrong(
                        format!("選單應該只有一個「{text}」，實際有 {count} 個"),
                        world,
                    );
                }
            }
        }
        Action::NoMenu => {
            if !world.page().is_empty() {
                return wrong("不應該有選單".to_owned(), world);
            }
        }
        Action::Preedit(expected) => {
            let shown = world
                .last
                .as_ref()
                .and_then(|a| a.preedit.as_ref())
                .map(|p| p.text.clone());
            if shown != *expected {
                let expected = expected.as_deref().unwrap_or("（沒有）");
                return wrong(format!("輸入碼應該是：{expected}"), world);
            }
        }
        Action::Input(expected) => {
            let input = world.last.as_ref().and_then(|a| a.input.clone());
            if input.as_deref() != Some(expected.as_str()) {
                return wrong(
                    format!("候選窗口的字母應該是：{expected}（實際：{input:?}）"),
                    world,
                );
            }
        }
        Action::Focus(expected) => {
            let focused = world
                .last
                .as_ref()
                .and_then(|a| a.preedit.as_ref())
                .and_then(|p| {
                    let segment = p.segments.iter().find(|s| s.focused)?;
                    Some(
                        p.text
                            .chars()
                            .skip(segment.start)
                            .take(segment.length)
                            .collect::<String>(),
                    )
                });
            if focused.as_deref() != Some(expected.as_str()) {
                return wrong(
                    format!("焦點應該在：{expected}（實際：{focused:?}）"),
                    world,
                );
            }
        }
        Action::Commit(expected) => {
            let expected = expected.as_deref().unwrap_or("");
            if world.line_commit != expected {
                return wrong(format!("上屏應該是：{expected:?}"), world);
            }
        }
        Action::Text(expected) => {
            if world.field != *expected {
                return wrong(format!("輸入框的文字應該是：{expected:?}"), world);
            }
        }
        Action::Context(text) => match text {
            Some(text) => {
                world.hide_context = false;
                world.field = text.clone();
            }
            None => world.hide_context = true,
        },
        Action::ModeIs(expected, only) => {
            let now = (
                world.session.mode(&world.engine),
                world.session.only(&world.engine),
            );
            if now != (*expected, *only) {
                let name = only.map_or(mode_name(*expected), Reading::name);
                return wrong(format!("模式應該是：{name}"), world);
            }
        }
        Action::SwitchTo(mode) => {
            world.entry = *mode;
            world.line_commit.clear();
            world.time_ms += KEY_INTERVAL_MS;
            let answer = world
                .session
                .set_mode(&mut world.engine, *mode, world.time_ms);
            world.apply(answer, None);
        }
        Action::Wait(ms) => world.time_ms += ms,
        Action::Set(text) => {
            let json = settings_json(text)?;
            world.engine.set_settings_json(&json)?;
        }
        Action::SettingIs(name, expected) => {
            let json: serde_json::Value =
                serde_json::from_str(&world.engine.settings_json()).map_err(|e| e.to_string())?;
            let mut value = &json;
            for part in name.split('.') {
                value = &value[part];
            }
            let shown = match value {
                serde_json::Value::String(text) => text.clone(),
                other => other.to_string(),
            };
            if shown != *expected {
                return Err(format!("設定 {name} 應該是 {expected}，實際是 {shown}"));
            }
        }
        Action::NewField => {
            world.time_ms += KEY_INTERVAL_MS;
            world.session.finish(&mut world.engine, world.time_ms);
            world.new_session();
            world.field.clear();
            world.line_commit.clear();
        }
        Action::LateEdits => world.session.set_late_edits(true),
        Action::App(id) => world.session.set_app(Some(id)),
        Action::LeaveField => {
            world.line_commit.clear();
            world.time_ms += KEY_INTERVAL_MS;
            let answer = world.session.finish(&mut world.engine, world.time_ms);
            world.apply(answer, None);
        }
        Action::Reopen => world.reopen()?,
        Action::CrashReopen => world.start_again()?,
        Action::Idle => world.engine.flush(),
        Action::ClearLearning => world.engine.clear_learning(),
        Action::Export(name) => {
            let path = world.user_dir.join(format!("export-{name}.tsv"));
            world
                .engine
                .export_learning(&path)
                .map_err(|e| e.to_string())?;
        }
        Action::Merge(name) => {
            let path = world.user_dir.join(format!("export-{name}.tsv"));
            world
                .engine
                .merge_learning(&path)
                .map_err(|e| e.to_string())?;
        }
        Action::Damage => {
            world.engine.flush();
            for name in [
                hoho_core::LEARNING_LOG_FILE,
                hoho_core::LEARNING_SNAPSHOT_FILE,
            ] {
                let path = world.user_dir.join(name);
                let mut bytes = std::fs::read(&path).unwrap_or_default();
                bytes.extend_from_slice(
                    b"p\t99\tnot a number\thi\n\xff\xfe\x00garbage\np\t12\t34\thi\t\xe6\x88",
                );
                std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
            }
        }
        Action::Highlight(place) => {
            let shown = world.last.as_ref().and_then(|a| a.highlighted);
            if shown.map(|at| at + 1) != *place {
                return match place {
                    Some(place) => wrong(format!("高亮應該在第 {place} 位"), world),
                    None => wrong("不應該有高亮".to_owned(), world),
                };
            }
        }
        Action::Punctuation(expected) => {
            // The state a field that just got focus is shown.
            let answer = world.session.state(&mut world.engine);
            if answer.punctuation != *expected {
                return wrong(format!("標點應該是：{}", width_name(*expected)), world);
            }
        }
        Action::Page(page, pages) => {
            let shown = world.last.as_ref().map(|a| (a.page + 1, a.page_count));
            if shown != Some((*page, *pages)) {
                return wrong(format!("應該在第 {page} 頁，共 {pages} 頁"), world);
            }
        }
        Action::Repeat(count, steps) => {
            for round in 0..*count {
                for inner in steps {
                    run_step(world, inner).map_err(|message| {
                        format!(
                            "第 {} 行「{}」（第 {} 次）：{message}",
                            inner.line,
                            inner.text,
                            round + 1
                        )
                    })?;
                }
            }
        }
    }
    Ok(())
}

/// Runs every case of a script and returns the steps that did not hold.
/// A case stops at its first failure.
pub fn run(script: &Script, dictionaries: &Dictionaries) -> Vec<Failure> {
    let mut failures = Vec::new();
    for case in &script.cases {
        let fail = |line: usize, message: String| Failure {
            case: case.name.clone(),
            line,
            message,
        };
        let user_dir = std::env::temp_dir().join(format!(
            "hoho-script-{}-{}",
            std::process::id(),
            NEXT_DIR.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&user_dir);
        let lexicon = match dictionaries.lexicon() {
            Ok(lexicon) => lexicon,
            Err(message) => {
                failures.push(fail(case.line, message));
                continue;
            }
        };
        let mut engine = Engine::with_lexicon(lexicon, &user_dir);
        let session = Session::new(&mut engine, Mode::Mixed);
        let mut world = World {
            dictionaries,
            engine,
            user_dir,
            session,
            entry: Mode::Mixed,
            field: String::new(),
            hide_context: false,
            caps: false,
            time_ms: START_TIME_MS,
            line_commit: String::new(),
            last: None,
        };
        world.new_session();
        let mut ready = true;
        for settings in &script.settings {
            let applied =
                settings_json(settings).and_then(|json| world.engine.set_settings_json(&json));
            if let Err(message) = applied {
                failures.push(fail(case.line, format!("設定：{message}")));
                ready = false;
            }
        }
        if ready {
            for step in &case.steps {
                if let Err(message) = run_step(&mut world, step) {
                    let message = if matches!(step.action, Action::Repeat(..)) {
                        message
                    } else {
                        format!("「{}」：{message}", step.text)
                    };
                    failures.push(fail(step.line, message));
                    break;
                }
            }
        }
        world.engine.flush();
        let _ = std::fs::remove_dir_all(&world.user_dir);
    }
    failures
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_script_is_parsed() {
        let script = parse(
            "# 註解\n規則：按鍵：空格\n設定：punctuation=full readings.pinyin=false\n\n\
             【第一個】\n打 hi\n見到 的 我\n按 空格 Control+.\n上屏 的\n\
             重複 3 次\n  打 hi\n  揀 2\n第4位 hi\n文字 的我我我\n過 2 秒\n",
        )
        .unwrap();
        assert_eq!(script.rules, ["按鍵：空格"]);
        assert_eq!(script.cases.len(), 1);
        let steps = &script.cases[0].steps;
        assert_eq!(steps.len(), 8);
        assert_eq!(steps[0].action, Action::Type("hi".to_owned()));
        assert!(matches!(&steps[4].action, Action::Repeat(3, inner) if inner.len() == 2));
        assert_eq!(steps[5].action, Action::SeeAt(4, "hi".to_owned()));
        assert_eq!(steps[7].action, Action::Wait(2000));
        assert_eq!(
            settings_json("punctuation=full readings.pinyin=false pin_after=0").unwrap(),
            r#"{"punctuation":"full","pin_after":0,"readings":{"pinyin":false}}"#
        );
    }

    #[test]
    fn mistakes_name_the_line() {
        for (text, needle) in [
            ("【a】\n打 hi\n", "規則"),
            ("規則：x\n", "沒有個案"),
            ("規則：x\n【a】\n", "沒有步驟"),
            ("規則：x\n【a】\n跳 hi\n", "第 3 行"),
            ("規則：x\n【a】\n按 Banana\n", "不認識的鍵"),
            ("規則：x\n【a】\n揀 0\n", "第 3 行"),
            ("規則：x\n【a】\n第0位來源 速成\n", "第 3 行"),
            ("規則：x\n【a】\n第1位來源\n", "第 3 行"),
            ("規則：x\n【a】\n新增詞 hi\n", "第 3 行"),
            ("規則：x\n字典：大\n【a】\n打 a\n", "第 2 行"),
            ("規則：x\n【a】\n設定 punctuation\n", "名=值"),
        ] {
            let error = parse(text).unwrap_err();
            assert!(error.contains(needle), "{text:?} gave {error}");
        }
    }
}
