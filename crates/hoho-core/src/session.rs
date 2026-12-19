//! The typing state of one text field: every key goes in, and the answer
//! says what to commit and what to show. The rules are in `docs/TYPING.md`.

mod alphanumeric;
mod postal;
mod shortcuts;

use serde_json::{json, Map, Value};

use crate::candidate::Category;
use crate::engine::{Engine, PendingTap};
use crate::kind::{DictKind, Language, Reading};
use crate::learn::{reading_bit, Learning, Pinning, RankGroup, Record, CONTEXT_START};
use crate::rank::{rank, Item, Query, Source};
use crate::settings::{
    EnglishSpace, MenuArrangement, PageKeys, Primary, Punctuation, ShiftAction, Translation,
    TypingMode,
};

/// Most letters of one input; further letters are not taken.
pub(crate) const MAX_LETTERS: usize = 64;
/// How many characters before the caret the session remembers.
const CONTEXT_CHARS: usize = 64;
/// Most commits in a row that are joined into a word of the user's.
const CHAIN_UNITS: usize = 4;
/// Most characters of such a word.
const CHAIN_CHARS: usize = 8;
/// Longest commit used to verify the caret for phrase learning.
const FOLLOW_CHARS: usize = 12;
/// After a Shift key is let go alone, the switch waits this long: a key
/// typed with Shift that the app passes on late (after the release) comes
/// within it and cancels the switch. The answer asks to be woken then.
pub const SHIFT_LATE_KEY_MS: u64 = 150;
/// Time from the first release to the second press on the same side.
const DOUBLE_SHIFT_GAP_MS: u64 = 500;
/// A second tap can actually be Shift+Space dispatched after release.
const HOMOPHONE_LATE_KEY_MS: u64 = 300;

/// A key the shell passes in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// A printing key and the character it types, Shift applied.
    Character(char),
    /// The space bar.
    Space,
    /// Return or Enter.
    Return,
    /// Delete backwards.
    Backspace,
    /// Escape.
    Escape,
    /// Tab.
    Tab,
    /// Arrow up.
    Up,
    /// Arrow down.
    Down,
    /// Arrow left.
    Left,
    /// Arrow right.
    Right,
    /// Page Up.
    PageUp,
    /// Page Down.
    PageDown,
    /// Delete forwards.
    Delete,
    /// Home.
    Home,
    /// End.
    End,
    /// The left Shift key on its own.
    LeftShift,
    /// The right Shift key on its own.
    RightShift,
    /// Shift when the shell could identify neither the left nor the right side.
    UnspecifiedShift,
    /// The Caps Lock key.
    CapsLock,
    /// Any other modifier key on its own.
    OtherModifier,
    /// A key the engine has no use for (a function key, a key of another
    /// keyboard layout). It only tells that Shift was not pressed alone.
    Other,
}

/// One key press, or the press or release of a modifier key.
#[derive(Clone, Copy, Debug)]
pub struct KeyEvent<'a> {
    /// The key.
    pub key: Key,
    /// Shift is held.
    pub shift: bool,
    /// Control is held.
    pub control: bool,
    /// Option is held.
    pub option: bool,
    /// Command is held.
    pub command: bool,
    /// Caps Lock is on.
    pub caps_lock: bool,
    /// The key went up; only modifier keys report this.
    pub release: bool,
    /// Milliseconds since 1970, from the shell's clock.
    pub time_ms: u64,
    /// The text just before the caret in the app, or `None` when the app
    /// does not tell.
    pub before_caret: Option<&'a str>,
}

impl<'a> KeyEvent<'a> {
    /// A press of `key` with no modifier held.
    pub fn new(key: Key, time_ms: u64, before_caret: Option<&'a str>) -> KeyEvent<'a> {
        KeyEvent {
            key,
            shift: false,
            control: false,
            option: false,
            command: false,
            caps_lock: false,
            release: false,
            time_ms,
            before_caret,
        }
    }
}

/// An entry of the system's input menu: the way of typing the shell asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Every reading in one menu.
    Mixed,
    /// Letters go straight to the app, as after Shift pressed alone.
    English,
}

/// What the menu bar icon shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModeShown {
    /// Mixed typing.
    Mixed,
    /// Letters go straight to the app.
    English,
}

impl ModeShown {
    /// The name used in the JSON answer.
    pub fn name(self) -> &'static str {
        match self {
            ModeShown::Mixed => "mixed",
            ModeShown::English => "english",
        }
    }
}

/// A stretch of the text being typed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreeditSegment {
    /// Where it starts, in characters.
    pub start: usize,
    /// How many characters.
    pub length: usize,
    /// Whether it is the stretch the keys act on.
    pub focused: bool,
}

/// The text being typed, shown underlined in the app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preedit {
    /// The text.
    pub text: String,
    /// The caret, in characters from the start.
    pub caret: usize,
    /// The stretches of the text.
    pub segments: Vec<PreeditSegment>,
}

/// One line of the page of the menu that is shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuLine {
    /// The key that chooses it.
    pub label: String,
    /// The candidate.
    pub text: String,
    /// Main source shown next to the candidate.
    pub note: String,
    /// Quick or Cangjie spelling for a candidate from another source.
    pub code_hint: Option<String>,
    /// Full source list when several sources matched, main one first.
    pub sources: Vec<String>,
    /// Whether the user explicitly pinned this candidate.
    pub pinned: bool,
    /// Explicit ranking override, if any.
    pub preference: Option<&'static str>,
    /// Number of picks under this complete input; omitted for private fields.
    pub pick_count: Option<u32>,
    /// The line represents a complete candidate that can be customized.
    pub can_customize: bool,
    /// Original dictionary spelling for looking up codes when display differs.
    pub base: Option<String>,
}

/// What the shell does after a key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer {
    /// Whether the engine used the key; if not, the app gets it.
    pub handled: bool,
    /// Characters to remove before the caret first.
    pub delete_before: usize,
    /// Text to insert.
    pub commit: String,
    /// The text being typed, if any.
    pub preedit: Option<Preedit>,
    /// The page of the menu to show; empty when there is no menu.
    pub candidates: Vec<MenuLine>,
    /// The highlighted line of the page; `None` when there is no menu or
    /// nothing in it is highlighted.
    pub highlighted: Option<usize>,
    /// The page shown, from 0.
    pub page: usize,
    /// How many pages the menu has.
    pub page_count: usize,
    /// What the menu bar icon shows.
    pub mode: ModeShown,
    /// The width punctuation is typed in now.
    pub punctuation: Punctuation,
    /// The width follows the candidate or context, rather than a manual change.
    pub auto_punctuation: bool,
    /// Milliseconds after which the shell calls [`Session::wake`], unless
    /// another call on the session comes first.
    pub wake_ms: Option<u64>,
    /// Mixed typing uses this one reading only (`mode` is mixed then).
    pub only: Option<Reading>,
    /// The letters being typed, when the text being typed shows a
    /// candidate in their place.
    pub input: Option<String>,
}

impl Answer {
    /// The answer as the JSON object described in `include/hoho.h`.
    pub fn to_json(&self) -> String {
        let mut map = Map::new();
        map.insert("handled".into(), Value::Bool(self.handled));
        if self.delete_before > 0 {
            map.insert("delete_before".into(), json!(self.delete_before));
        }
        if !self.commit.is_empty() {
            map.insert("commit".into(), json!(self.commit));
        }
        if let Some(preedit) = &self.preedit {
            let segments: Vec<Value> = preedit
                .segments
                .iter()
                .map(|s| json!({"start": s.start, "length": s.length, "focused": s.focused}))
                .collect();
            map.insert(
                "preedit".into(),
                json!({"text": preedit.text, "caret": preedit.caret, "segments": segments}),
            );
        }
        if !self.candidates.is_empty() {
            let lines: Vec<Value> = self
                .candidates
                .iter()
                .map(|c| {
                    let mut row = json!({
                        "label": c.label, "text": c.text, "note": c.note,
                        "can_customize": c.can_customize
                    });
                    if let Some(hint) = &c.code_hint {
                        row["code_hint"] = json!(hint);
                    }
                    if !c.sources.is_empty() {
                        row["sources"] = json!(c.sources);
                    }
                    if c.pinned {
                        row["pinned"] = json!(true);
                    }
                    if let Some(action) = c.preference {
                        row["preference"] = json!(action);
                    }
                    if let Some(count) = c.pick_count {
                        row["pick_count"] = json!(count);
                    }
                    if let Some(base) = &c.base {
                        row["base"] = json!(base);
                    }
                    row
                })
                .collect();
            map.insert("candidates".into(), Value::Array(lines));
        }
        let highlighted = self.highlighted.map_or(-1, |i| i as i64);
        map.insert("highlighted".into(), json!(highlighted));
        map.insert("page".into(), json!(self.page));
        map.insert("page_count".into(), json!(self.page_count));
        map.insert("mode".into(), json!(self.mode.name()));
        map.insert("punctuation".into(), json!(self.punctuation.name()));
        if self.auto_punctuation {
            map.insert("auto_punctuation".into(), Value::Bool(true));
        }
        if let Some(wake) = self.wake_ms {
            map.insert("wake_ms".into(), json!(wake));
        }
        if let Some(only) = self.only {
            map.insert("only".into(), json!(only.name()));
        }
        if let Some(input) = &self.input {
            map.insert("input".into(), json!(input));
        }
        Value::Object(map).to_string()
    }
}

#[derive(Debug, Default)]
struct Effect {
    handled: bool,
    delete_before: usize,
    commit: String,
    wake_ms: Option<u64>,
}

/// A client can report more than the 64 characters used for ranking.
/// Only our own edits can legitimately shift its window during a tap.
#[derive(Clone, Debug)]
pub(crate) enum ShiftContext {
    Unchanged(String),
    EditedTail(String),
}

impl ShiftContext {
    fn after_press(before: &str, effect: &Effect) -> Self {
        if effect.delete_before == 0 && effect.commit.is_empty() {
            return Self::Unchanged(before.to_owned());
        }
        let mut chars = before.chars();
        for _ in 0..effect.delete_before {
            chars.next_back();
        }
        let mut tail = context_tail(chars.as_str()).to_owned();
        tail.push_str(context_tail(&effect.commit));
        keep_tail(&mut tail);
        Self::EditedTail(tail)
    }

    fn matches(&self, now: &str) -> bool {
        match self {
            Self::Unchanged(before) => before == now,
            Self::EditedTail(tail) => tail == context_tail(now),
        }
    }
}

/// What was true of the text before the caret when the input began.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Flags {
    english_first: bool,
    japanese_first: bool,
    /// Preserved across keystrokes even when ranking by context is off.
    han_context: Option<Marks>,
    capitalize: bool,
    /// An English word is right before: a space goes before the next.
    space: bool,
    /// A Chinese character or kana is right before, and a space goes
    /// between it and an English word (`chinese_english_space`).
    after_chinese: bool,
    /// The start of a sentence or the Chinese character right before;
    /// `None` when it is neither or the app does not tell.
    chinese_before: Option<Before>,
}

/// What is right before Chinese being typed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Before {
    /// The start of the field, a line or a sentence.
    Start,
    /// A Chinese character.
    Char(char),
}

impl Before {
    /// How learning names it.
    fn name(self) -> String {
        match self {
            Before::Start => CONTEXT_START.to_owned(),
            Before::Char(c) => c.to_string(),
        }
    }

    /// The last character of `text` when it is Chinese.
    fn after(text: &str) -> Option<Before> {
        text.chars()
            .next_back()
            .filter(|c| is_ideograph(*c))
            .map(Before::Char)
    }
}

/// What is before Chinese typed after `context`: the start of a sentence
/// (nothing, a line break, or a full stop, question or exclamation mark,
/// semicolon or ellipsis, closing quotes and spaces after it), or a
/// Chinese character.
fn chinese_before(context: &str) -> Option<Before> {
    let text = context
        .trim_end_matches([' ', '\u{3000}'])
        .trim_end_matches(['"', '\'', ')', ']', '”', '’', '」', '』', '）']);
    match text.chars().next_back() {
        None => Some(Before::Start),
        Some('\n' | '。' | '！' | '？' | '!' | '?' | '；' | ';' | '…') => Some(Before::Start),
        Some(c) if is_ideograph(c) => Some(Before::Char(c)),
        _ => None,
    }
}

/// A part of the input the user has already chosen a candidate for.
#[derive(Clone, Debug)]
struct Piece {
    text: String,
    base: String,
    key: String,
    typed: String,
    readings: u8,
    source: Source,
    english: bool,
    chinese: bool,
}

/// What typing again the letters of a commit takes back.
#[derive(Clone, Debug)]
struct Restore {
    typed: String,
    shifted: bool,
}

/// A short-lived correction opportunity in this field. A deletion must
/// follow the choice within three seconds, and a replacement must follow
/// the deletion within another three. The context never leaves the session.
#[derive(Clone, Debug)]
struct RecentChoice {
    key: String,
    text: String,
    before: String,
    time_ms: u64,
}

impl RecentChoice {
    fn recent(&self, now_ms: u64) -> bool {
        now_ms
            .checked_sub(self.time_ms)
            .is_some_and(|age| age <= 3000)
    }
}

#[derive(Clone, Debug)]
struct LastCommit {
    choice: Option<RecentChoice>,
    inserted: String,
    restore: Restore,
    id: Option<u64>,
    english_word: bool,
    /// The last choice was Japanese, even if it ended in shared Han characters.
    japanese: bool,
    /// Separate from Japanese word ranking: a comma preference is not a reading.
    marks: Marks,
    /// A space was committed after the English word (`english_space` auto).
    spaced: bool,
    shifted: bool,
    undoable: bool,
    chained: bool,
    flags: Flags,
}

/// A part of a sentence being chosen part by part (after Tab).
#[derive(Clone, Debug)]
struct Part {
    /// How many letters it covers.
    len: usize,
    /// How it is written now.
    text: String,
    /// The reading of that writing, when one gives it.
    reading: Option<Reading>,
}

impl Part {
    /// An item for the part when the menu of its letters lacks its writing.
    fn item(&self, key: &str) -> Item {
        let source = self.reading.map_or(Source::Letters, Source::Reading);
        Item {
            text: self.text.clone(),
            base: self.text.clone(),
            key: key.to_ascii_lowercase(),
            consumed: key.len(),
            source,
            readings: self.reading.map_or(0, reading_bit),
            category: Category::Exact,
            segments: Vec::new(),
            note: crate::rank::note_of(source, Category::Exact).into(),
            other_sources: Vec::new(),
        }
    }
}

/// Choosing a sentence part by part: the focused part is the first letters
/// of the input, the parts after it follow; the parts before it are chosen.
#[derive(Clone, Debug)]
struct Parts {
    current: Part,
    after: Vec<Part>,
    /// How many pieces were chosen before Tab: Esc goes back to them.
    picked_before: usize,
}

/// The ordinary menu is restored verbatim on cancellation, including the
/// highlighted row on later pages.
#[derive(Debug)]
struct BeforeHomophones {
    items: Vec<Item>,
    page: usize,
    highlight: usize,
    anchor: String,
}

/// A short, automatically selected shape code followed by a period might
/// instead be the first label of an email address. For this field only,
/// remember the spelling and our two-character commit, never its surroundings.
#[derive(Debug)]
struct DottedPrefix {
    letters: String,
    inserted: String,
    learned: Option<u64>,
    at: u64,
}

/// The typing state of one text field.
#[derive(Debug)]
pub struct Session {
    dotted_prefix: Option<DottedPrefix>,
    postal: Option<postal::Postal>,
    pairs: Vec<(char, char)>,
    word_semicolon: bool,
    caps: bool,
    /// A space after an English word, shown in the text being typed and
    /// committed only when another English word follows.
    pending_space: bool,
    /// What was committed with the space after an English word
    /// (`english_space` auto), while that space may still be removed.
    auto_space: Option<String>,
    /// The app told the text before the caret with the last key.
    caret_known: bool,
    /// The app acts on a key passed on to it before the deletions of the
    /// same answer reach its text (Chrome's own fields, such as the address
    /// bar): no space is committed after an English word, since Return could
    /// not take it back in time.
    late_edits: bool,
    /// The bundle identifier of the app the field is in, when known.
    app: Option<String>,
    // Mixed typing.
    letters: String,
    typed: String,
    shifted: bool,
    picked: Vec<Piece>,
    fresh_pick: bool,
    flags: Flags,
    menu: Vec<Item>,
    homophones: Option<BeforeHomophones>,
    page: usize,
    highlight: usize,
    time_ms: u64,
    /// The sentence being chosen part by part, after Tab.
    parts: Option<Parts>,
    /// Candidates on a page, as of the last change of the menu or its page.
    page_len: usize,
    /// The text being typed shows the highlighted candidate in place of the
    /// letters (`inline_candidate`), as of the last change of the menu.
    inline: bool,
    // What the session knows of the text before the caret.
    shadow: Option<String>,
    /// The language of a Han choice remains identifiable through closing marks.
    /// This never extends the lifetime of an undo or correction.
    shadow_marks: Option<Marks>,
    last: Option<LastCommit>,
    correction: Option<RecentChoice>,
    chain: Vec<(String, String)>,
    /// In-memory caret check for the current Chinese phrase only.
    chain_tail: Option<String>,
}

const ABBREVIATIONS: [&str; 30] = [
    "e.g", "i.e", "etc", "vs", "mr", "mrs", "ms", "dr", "st", "no", "jr", "sr", "prof", "inc",
    "ltd", "co", "a.m", "p.m", "approx", "dept", "est", "fig", "gen", "gov", "hon", "mt", "cf",
    "al", "ca", "viz",
];

fn is_kana(c: char) -> bool {
    ('\u{3040}'..='\u{30ff}').contains(&c)
}

fn is_hangul(c: char) -> bool {
    matches!(c as u32, 0x1100..=0x11ff | 0x3130..=0x318f | 0xa960..=0xa97f | 0xac00..=0xd7ff)
}

/// A Chinese character (not a mark).
fn is_ideograph(c: char) -> bool {
    matches!(c, '\u{3400}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{20000}'..='\u{3ffff}')
}

/// A short word suitable for checking the caret between commits.
fn followable(text: &str) -> bool {
    let count = text.chars().count();
    (1..=FOLLOW_CHARS).contains(&count)
        && text
            .chars()
            .all(|c| c.is_ascii_alphabetic() || c == '\'' || is_ideograph(c))
}

fn is_english_word(token: &str) -> bool {
    token.chars().any(|c| c.is_ascii_alphabetic())
        && token.chars().all(|c| c.is_ascii_alphabetic() || c == '\'')
}

/// The word in a token of English text: the half-width punctuation and
/// quotes around it are not part of it (`Hello,`, `you.`, `"yes"`).
fn english_token(token: &str) -> &str {
    token
        .trim_start_matches(['"', '\'', '(', '['])
        .trim_end_matches([',', '.', '!', '?', ';', ':', '"', '\'', ')', ']'])
}

/// Whether the text before the caret ends in two English words. The
/// English punctuation after a word does not break the run (`Thank you.`
/// and `Hello,` both count); a new line does.
fn two_english_words(context: &str) -> bool {
    let text = context.strip_suffix(' ').unwrap_or(context);
    if text.ends_with(char::is_whitespace) {
        return false;
    }
    let mut words = text.rsplit(' ');
    let (Some(last), Some(before)) = (words.next(), words.next()) else {
        return false;
    };
    // The run may start directly after Chinese or Japanese ("我the email").
    // Only trim the older token: in "send 個email" the run has just one word.
    let before = before
        .rsplit(|c| c == '\n' || is_cjk(c))
        .next()
        .unwrap_or(before);
    is_english_word(english_token(last)) && is_english_word(english_token(before))
}

/// Whether an English word typed now starts a sentence.
fn sentence_start(context: &str, line_start: bool) -> bool {
    if context.is_empty() || context.ends_with('\n') {
        return line_start;
    }
    let text = context.trim_end_matches(' ');
    if text.len() == context.len() {
        return false;
    }
    let text = text.trim_end_matches(['"', '\'', ')', ']', '”', '’']);
    let Some(mark) = text.chars().next_back() else {
        return false;
    };
    if !matches!(mark, '.' | '?' | '!') {
        return false;
    }
    if mark == '.' {
        let before = &text[..text.len() - 1];
        let word = before
            .rsplit(|c: char| c.is_whitespace() || c == '(')
            .next()
            .unwrap_or("");
        let lower = word.to_ascii_lowercase();
        let initial = word.len() == 1 && word.chars().all(|c| c.is_ascii_alphabetic());
        if initial || ABBREVIATIONS.contains(&lower.as_str()) {
            return false;
        }
    }
    true
}

/// Chinese, Japanese and Korean characters and their punctuation, the
/// full-width forms among them.
fn is_cjk(c: char) -> bool {
    matches!(
        c as u32,
        0x1100..=0x11FF
            | 0x2E80..=0x2FDF
            | 0x3000..=0x30FF
            | 0x3100..=0x31FF
            | 0x3200..=0x9FFF
            | 0xA960..=0xA97F
            | 0xAC00..=0xD7FF
            | 0xF900..=0xFAFF
            | 0xFE30..=0xFE4F
            | 0xFF00..=0xFFEF
            | 0x20000..=0x3FFFF
    )
}

/// Whether the space after an English word goes when this character comes
/// next: a mark that closes, or Chinese, Japanese and their punctuation.
fn no_space_before(c: char) -> bool {
    matches!(c, '.' | ',' | '?' | '!' | ':' | ';' | ')' | ']' | '}' | '…')
        || (is_cjk(c) && !is_hangul(c))
}

/// A Chinese character or kana, not a mark: with `chinese_english_space`
/// a space goes between it and an English word.
fn is_chinese_letter(c: char) -> bool {
    is_ideograph(c) || is_kana(c)
}

/// Whether no space goes before `c` after an English word: a mark, or
/// Chinese or Japanese unless a space goes between them and English.
fn no_space_after_english(c: char, chinese_english_space: bool) -> bool {
    no_space_before(c) && !(chinese_english_space && is_chinese_letter(c))
}

fn context_tail(text: &str) -> &str {
    text.char_indices()
        .nth_back(CONTEXT_CHARS - 1)
        .map_or(text, |(i, _)| &text[i..])
}

fn keep_tail(text: &mut String) {
    let cut = text.len() - context_tail(text).len();
    if cut > 0 {
        text.drain(..cut);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Marks {
    Half,
    Chinese,
    Japanese,
}

impl Marks {
    fn width(self) -> Punctuation {
        if self == Self::Half {
            Punctuation::Half
        } else {
            Punctuation::Full
        }
    }

    fn fallback(engine: &Engine) -> Self {
        if engine.settings().prefer_japanese_comma {
            Self::Japanese
        } else {
            Self::Chinese
        }
    }

    /// Shape input has no pronunciation. Check for the same spelling in
    /// either direction, including a Japanese kana ending (美 → 美しい).
    fn shared_shape(engine: &Engine, text: &str) -> bool {
        [DictKind::ZhJapanese, DictKind::JapaneseZh]
            .into_iter()
            .any(|kind| {
                engine
                    .lexicon()
                    .table(kind)
                    .and_then(|table| table.get(text.as_bytes()))
                    .is_some_and(|entries| {
                        entries.iter().any(|e| {
                            e.text == text
                                || (kind == DictKind::ZhJapanese
                                    && e.text
                                        .strip_prefix(text)
                                        .is_some_and(|tail| tail.chars().all(is_kana)))
                        })
                    })
            })
    }

    /// Deduplication can leave either reading as the source of the same
    /// text. Shape codes can also enter shared Han words without a reading.
    fn choice(
        engine: &Engine,
        text: &str,
        source: Source,
        readings: u8,
        hint: Option<Self>,
    ) -> Self {
        if let Source::Reading(r) = source {
            let both = readings & reading_bit(Reading::Japanese) != 0
                && Reading::ALL
                    .iter()
                    .any(|&r| r.is_chinese() && readings & reading_bit(r) != 0);
            if text.chars().all(is_ideograph)
                && (both
                    || (matches!(r, Reading::Quick | Reading::Cangjie)
                        && engine.settings().reading_enabled(Reading::Japanese)
                        && Self::shared_shape(engine, text)))
            {
                return hint.unwrap_or_else(|| Self::fallback(engine));
            }
        }
        match source {
            Source::Reading(Reading::Japanese) | Source::Translation(Language::Japanese) => {
                Self::Japanese
            }
            Source::Reading(r) if r.is_chinese() || r == Reading::EnglishZh => Self::Chinese,
            Source::Translation(Language::Chinese) | Source::Homophone(_) => Self::Chinese,
            Source::Own if text.chars().all(is_ideograph) => {
                hint.unwrap_or_else(|| Self::fallback(engine))
            }
            _ => Self::context(engine, text),
        }
    }

    /// The previous clause may give a hint even for a run of pure Han
    /// characters. Stop at sentence, space and line boundaries.
    fn preceding(text: &str) -> Option<Self> {
        let mut chars = text
            .trim_end_matches(['「', '」', '『', '』', '（', '）', '“', '”'])
            .chars()
            .rev();
        let first = chars.next()?;
        match first {
            '、' => Some(Self::Japanese),
            '，' => Some(Self::Chinese),
            c if is_kana(c) => Some(Self::Japanese),
            c if is_ideograph(c) => match chars.find(|c| !is_ideograph(*c)) {
                Some(c) if is_kana(c) || c == '、' => Some(Self::Japanese),
                _ => Some(Self::Chinese),
            },
            _ => None,
        }
    }

    /// Existing text can lack a reading entirely, for example after moving
    /// the caret. Keep the previous full/half-width rules for other scripts.
    fn context(engine: &Engine, text: &str) -> Self {
        let line = text.rsplit(['\n', '\r']).next().unwrap_or_default();
        let mut chars = line.chars().rev();
        match chars.find(|c| c.is_alphanumeric()) {
            Some(c) if is_kana(c) => Self::Japanese,
            Some(c) if is_ideograph(c) => match chars.find(|c| !is_ideograph(*c)) {
                Some(c) if is_kana(c) || c == '、' => Self::Japanese,
                Some('，') => Self::Chinese,
                _ => Self::fallback(engine),
            },
            _ => Self::Half,
        }
    }
}

/// A closing bracket follows its unmatched opener even after switching
/// languages. Limit the search to this line of the available context.
fn paired_mark(text: &str, c: char) -> Option<char> {
    let (start, wide_start, wide_end) = match c {
        ')' => ('(', '（', '）'),
        ']' => ('[', '「', '」'),
        '}' => ('{', '『', '』'),
        '>' => ('<', '《', '》'),
        _ => return None,
    };
    let mut depth = 0;
    for ch in text
        .chars()
        .rev()
        .take_while(|ch| !matches!(ch, '\n' | '\r'))
    {
        if ch == c || ch == wide_end {
            depth += 1;
        } else if ch == start || ch == wide_start {
            if depth == 0 {
                return Some(if ch == start { c } else { wide_end });
            }
            depth -= 1;
        }
    }
    None
}

fn full_width(c: char) -> Option<&'static str> {
    Some(match c {
        ',' => "，",
        '.' => "。",
        '?' => "？",
        '!' => "！",
        ':' => "：",
        ';' => "；",
        '(' => "（",
        ')' => "）",
        '[' => "「",
        ']' => "」",
        '{' => "『",
        '}' => "』",
        '<' => "《",
        '>' => "》",
        '\\' => "、",
        '~' => "～",
        '^' => "……",
        '_' => "——",
        _ => return None,
    })
}

impl Session {
    /// A session for a text field whose entry of the system's input menu
    /// is `mode`. The way of typing is the engine's: it changes only when
    /// `mode` is not the entry the shell told before.
    pub fn new(engine: &mut Engine, mode: Mode) -> Session {
        engine.tell_entry(mode, false);
        engine.shift_mut().first = None;
        Session {
            dotted_prefix: None,
            postal: None,
            pairs: Vec::new(),
            word_semicolon: false,
            caps: false,
            pending_space: false,
            auto_space: None,
            caret_known: false,
            late_edits: false,
            app: None,
            letters: String::new(),
            typed: String::new(),
            shifted: false,
            picked: Vec::new(),
            fresh_pick: false,
            flags: Flags::default(),
            menu: Vec::new(),
            page: 0,
            highlight: 0,
            time_ms: 0,
            parts: None,
            homophones: None,
            page_len: Session::page_size(engine),
            inline: engine.settings().inline_candidate,
            shadow: None,
            shadow_marks: None,
            last: None,
            correction: None,
            chain: Vec::new(),
            chain_tail: None,
        }
    }

    /// What the menu bar icon shows now.
    pub fn mode(&self, engine: &Engine) -> ModeShown {
        let typing = engine.typing();
        if typing.english || self.caps {
            ModeShown::English
        } else {
            ModeShown::Mixed
        }
    }

    /// The one reading mixed typing uses now, when it uses one only.
    pub fn only(&self, engine: &Engine) -> Option<Reading> {
        engine
            .typing()
            .only
            .filter(|_| self.mode(engine) == ModeShown::Mixed)
    }

    /// The width punctuation is typed in now.
    pub fn punctuation_width(&self, engine: &Engine) -> Punctuation {
        self.mark_style(engine, self.shadow.as_deref()).width()
    }

    /// Every candidate of the menu, all pages, in order.
    pub fn menu(&self) -> Vec<MenuLine> {
        if let Some(postal) = &self.postal {
            return postal.lines();
        }
        self.menu
            .iter()
            .map(|item| self.menu_line(item, None, String::new()))
            .collect()
    }

    fn menu_line(&self, item: &Item, engine: Option<&Engine>, label: String) -> MenuLine {
        let can_customize =
            self.can_customize(item) && engine.is_none_or(|e| self.only(e).is_none());
        let whole = engine.filter(|_| can_customize && self.picked.is_empty());
        let priority = whole.and_then(|e| e.learning().preferences.priority(item));
        let pick_count = whole
            .filter(|e| self.learns(e))
            .map(|e| e.learning().count(&item.key, &item.base))
            .filter(|count| *count > 0);
        MenuLine {
            label,
            text: item.text.clone(),
            note: item.note.clone(),
            code_hint: engine.and_then(|e| crate::assist::code_hint(e, item)),
            sources: item.source_details(),
            pinned: priority.is_some_and(|p| p.pinned()),
            preference: priority.map(|p| p.name()),
            pick_count,
            can_customize,
            base: (item.base != item.text).then(|| item.base.clone()),
        }
    }

    fn composing(&self) -> bool {
        !self.letters.is_empty() || !self.picked.is_empty()
    }

    fn page_size(engine: &Engine) -> usize {
        engine.settings().page_size.clamp(1, 9)
    }

    fn clear_input(&mut self) {
        self.correction = None;
        self.letters.clear();
        self.typed.clear();
        self.shifted = false;
        self.picked.clear();
        self.fresh_pick = false;
        self.menu.clear();
        self.homophones = None;
        self.page = 0;
        self.highlight = 0;
        self.flags = Flags::default();
        self.parts = None;
    }

    fn recompute(&mut self, engine: &Engine) {
        self.homophones = None;
        self.page = 0;
        self.highlight = 0;
        self.page_len = Session::page_size(engine);
        self.inline = engine.settings().inline_candidate;
        if self.letters.is_empty() {
            self.menu.clear();
            return;
        }
        if self.recompute_alphanumeric(engine) {
            return;
        }
        let Some(parts) = &self.parts else {
            let menu = self.ranked(engine, &self.letters);
            self.menu = menu;
            return;
        };
        // The candidates of the focused part: its letters or a beginning
        // of them, its writing now highlighted.
        let focus = parts.current.len.min(self.letters.len());
        let key = &self.letters[..focus];
        let mut menu = self.ranked(engine, key);
        menu.retain(|item| item.consumed <= focus);
        let at = match menu.iter().position(|item| item.text == parts.current.text) {
            Some(at) => at,
            None => {
                menu.insert(0, parts.current.item(key));
                0
            }
        };
        let size = Session::page_size(engine);
        self.page = at / size;
        self.highlight = at % size;
        self.menu = menu;
    }

    /// The menu for `input`, which is the letters or their beginning.
    fn ranked(&self, engine: &Engine, input: &str) -> Vec<Item> {
        // Only the first part of an input can follow another word.
        let first = self.picked.is_empty();
        let before = match self.picked.last() {
            None => self.flags.chinese_before,
            Some(piece) => Before::after(&piece.base),
        }
        .map(Before::name);
        let query = Query {
            before: before.as_deref(),
            input,
            english_only: self.shifted,
            english_first: self.flags.english_first && first,
            japanese_first: self.flags.japanese_first && first,
            capitalize: self.flags.capitalize && first,
            time_ms: Some(self.time_ms),
        };
        // A Tab focus, prefix or remaining suffix is still part of
        // the original input, not a new standalone selection.
        let fragment = !first || input.len() != self.letters.len();
        let only = engine.typing().only.map(|reading| {
            // One reading only: its words and nothing else.
            let mut settings = engine.settings().clone();
            for other in Reading::ALL {
                settings.readings[other.index()] = other == reading;
            }
            settings.translation = Translation::Off;
            settings.extra_languages.clear();
            if reading.is_chinese() {
                settings.primary = Primary::Fixed(reading);
            }
            settings
        });
        let query = Query {
            time_ms: if only.is_some() { None } else { query.time_ms },
            ..query
        };
        if fragment {
            let mut settings = only.unwrap_or_else(|| engine.settings().clone());
            if let Some(reading) = crate::rank::primary_now(engine.learning(), &settings) {
                settings.primary = Primary::Fixed(reading);
            }
            let mut items = crate::rank::rank_automatic(
                engine.lexicon(),
                &Learning::in_memory(),
                &settings,
                engine.config(),
                engine.tuning(),
                &query,
            );
            if engine.typing().only.is_none() {
                engine.learning().preferences.arrange(
                    &mut items,
                    &query,
                    &settings,
                    engine.lexicon(),
                    false,
                );
            }
            return items;
        }
        let order = if only.is_some() {
            crate::rank::rank_automatic
        } else {
            rank
        };
        order(
            engine.lexicon(),
            engine.learning(),
            only.as_ref().unwrap_or(engine.settings()),
            engine.config(),
            engine.tuning(),
            &query,
        )
    }

    // ----- Choosing a sentence part by part -----

    /// The parts of `item` when it covers all `len` letters: the pieces of
    /// a sentence, or the whole as one part.
    fn parts_of(item: &Item, len: usize) -> Vec<Part> {
        let mut at = 0;
        let tiled = item.segments.len() >= 2
            && item.segments.iter().all(|s| {
                let fits = s.start == at && s.len > 0;
                at += s.len;
                fits
            })
            && at == len;
        if tiled {
            return item
                .segments
                .iter()
                .map(|s| Part {
                    len: s.len,
                    text: s.text.clone(),
                    reading: Some(s.reading),
                })
                .collect();
        }
        let reading = match item.source {
            Source::Reading(reading) => Some(reading),
            _ => None,
        };
        vec![Part {
            len,
            text: item.text.clone(),
            reading,
        }]
    }

    /// The parts of the likeliest reading of all of `letters`.
    fn plan(&self, engine: &Engine, letters: &str) -> Vec<Part> {
        let menu = self.ranked(engine, letters);
        let len = letters.len();
        let whole = |item: &&Item| item.consumed >= len;
        let best = menu
            .iter()
            .filter(whole)
            .find(|item| item.source != Source::Letters)
            .or_else(|| menu.iter().find(whole));
        match best {
            Some(item) => Session::parts_of(item, len),
            None => vec![Part {
                len,
                text: letters.to_owned(),
                reading: None,
            }],
        }
    }

    /// Tab: the sentence highlighted, or the likeliest one, part by part.
    fn start_parts(&mut self, engine: &Engine) {
        let len = self.letters.len();
        if len == 0 {
            return;
        }
        let size = Session::page_size(engine);
        let highlighted = self.menu.get(self.page * size + self.highlight);
        let mut plan = match highlighted.filter(|item| item.consumed >= len) {
            Some(item) => Session::parts_of(item, len),
            None => self.plan(engine, &self.letters),
        };
        let current = plan.remove(0);
        self.parts = Some(Parts {
            current,
            after: plan,
            picked_before: self.picked.len(),
        });
        self.recompute(engine);
    }

    /// Takes the item at `index` of the menu for the focused part and goes
    /// on to the next part; after the last one the sentence is committed,
    /// then `suffix`.
    fn take_part(
        &mut self,
        engine: &mut Engine,
        index: usize,
        suffix: &str,
        time_ms: u64,
        effect: &mut Effect,
    ) {
        let (Some(item), Some(mut parts)) = (self.menu.get(index).cloned(), self.parts.take())
        else {
            return;
        };
        let focus = parts.current.len.min(self.letters.len());
        let consumed = item.consumed.clamp(1, focus.max(1));
        let typed: String = self.letters.drain(..consumed).collect();
        self.picked.push(Session::piece_of(&item, &typed));
        if self.letters.is_empty() {
            let pieces = std::mem::take(&mut self.picked);
            self.commit_pieces(engine, pieces, suffix, true, time_ms, effect);
            return;
        }
        let mut next = if consumed < focus || parts.after.is_empty() {
            // What is left of the part is read again with the parts after it.
            self.plan(engine, &self.letters)
        } else {
            std::mem::take(&mut parts.after)
        };
        parts.current = next.remove(0);
        parts.after = next;
        self.parts = Some(parts);
        self.recompute(engine);
    }

    /// Commits the sentence as it is shown, then `suffix`.
    fn commit_parts(
        &mut self,
        engine: &mut Engine,
        suffix: &str,
        time_ms: u64,
        effect: &mut Effect,
    ) {
        let size = Session::page_size(engine);
        for _ in 0..=MAX_LETTERS {
            if self.parts.is_none() {
                return;
            }
            let at = self.page * size + self.highlight;
            self.take_part(engine, at, suffix, time_ms, effect);
        }
    }

    /// Shift+Tab: back to the part before, as it is written.
    fn back_part(&mut self, engine: &Engine) {
        let size = Session::page_size(engine);
        let shown = self.menu.get(self.page * size + self.highlight).cloned();
        let Some(parts) = self.parts.as_mut() else {
            return;
        };
        if self.picked.len() <= parts.picked_before {
            return;
        }
        let Some(piece) = self.picked.pop() else {
            return;
        };
        let mut current = parts.current.clone();
        if let Some(item) = shown {
            current.text = item.text;
        }
        parts.after.insert(0, current);
        self.letters.insert_str(0, &piece.typed);
        let reading = match piece.source {
            Source::Reading(reading) => Some(reading),
            _ => None,
        };
        parts.current = Part {
            len: piece.typed.len(),
            text: piece.text,
            reading,
        };
        self.recompute(engine);
    }

    /// Shift+→ or Shift+←: the focused part a letter longer or shorter; the
    /// letters after it are read again.
    fn resize_part(&mut self, engine: &Engine, longer: bool) {
        let Some(parts) = &self.parts else {
            return;
        };
        let len = self.letters.len();
        let focus = parts.current.len;
        let new = if longer {
            focus + 1
        } else {
            focus.saturating_sub(1)
        };
        if new == 0 || new > len || !self.letters.is_char_boundary(new) {
            return;
        }
        let head = self.letters[..new].to_owned();
        let rest = self.letters[new..].to_owned();
        let menu = self.ranked(engine, &head);
        let current = match menu.iter().find(|item| item.consumed >= new) {
            Some(item) => {
                let reading = match item.source {
                    Source::Reading(reading) => Some(reading),
                    _ => None,
                };
                Part {
                    len: new,
                    text: item.text.clone(),
                    reading,
                }
            }
            None => Part {
                len: new,
                text: head.clone(),
                reading: None,
            },
        };
        let after = if rest.is_empty() {
            Vec::new()
        } else {
            self.plan(engine, &rest)
        };
        if let Some(parts) = self.parts.as_mut() {
            parts.current = current;
            parts.after = after;
        }
        self.recompute(engine);
    }

    /// Esc or ⌫: the parts chosen since Tab go back to letters.
    fn leave_parts(&mut self, engine: &Engine) {
        if let Some(parts) = self.parts.take() {
            while self.picked.len() > parts.picked_before {
                if let Some(piece) = self.picked.pop() {
                    self.letters.insert_str(0, &piece.typed);
                }
            }
        }
        self.recompute(engine);
    }

    /// A key while a sentence is chosen part by part. False when the key
    /// is for typing as usual (letters, the arrows, the page keys); letters
    /// end the choosing, keeping the parts chosen.
    fn parts_key(&mut self, engine: &mut Engine, event: &KeyEvent, effect: &mut Effect) -> bool {
        let size = Session::page_size(engine);
        let highlighted = self.page * size + self.highlight;
        let brackets = engine.settings().page_keys == PageKeys::Brackets;
        match event.key {
            Key::Tab if event.shift => self.back_part(engine),
            Key::Tab => {
                if self.parts.as_ref().is_some_and(|p| !p.after.is_empty()) {
                    self.take_part(engine, highlighted, "", event.time_ms, effect);
                }
            }
            Key::Left | Key::Right if event.shift => {
                self.resize_part(engine, event.key == Key::Right);
            }
            Key::Space => self.take_part(engine, highlighted, "", event.time_ms, effect),
            Key::Return => self.commit_parts(engine, "", event.time_ms, effect),
            Key::Escape | Key::Backspace => self.leave_parts(engine),
            Key::Character(c) if c.is_ascii_alphabetic() || (c == '-' && brackets) => {
                self.parts = None;
                return false;
            }
            Key::Character(c @ '1'..='9') => {
                let offset = c as usize - '1' as usize;
                let index = self.page * size + offset;
                if offset < size && index < self.menu.len() {
                    self.take_part(engine, index, "", event.time_ms, effect);
                }
            }
            Key::Character('[' | ']') if brackets => return false,
            Key::Character('-' | '=') if !brackets => return false,
            Key::Character(c) => {
                let mark = self.punctuation(engine, c, self.shadow.as_deref());
                self.commit_parts(engine, &mark, event.time_ms, effect);
            }
            _ => return false,
        }
        effect.handled = true;
        true
    }

    /// The text of the input as it is shown.
    fn shown(&self) -> String {
        let mut text = String::new();
        if self.pending_space {
            text.push(' ');
        }
        text.extend(self.picked.iter().map(|p| p.text.as_str()));
        match self.parts_shown() {
            Some(parts) => {
                for part in parts {
                    // Two English words in a row have a space between them.
                    let english = |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphanumeric());
                    if english(text.chars().next_back()) && english(part.chars().next()) {
                        text.push(' ');
                    }
                    text.push_str(&part);
                }
            }
            None => text.push_str(&self.letters_shown()),
        }
        text
    }

    /// What stands for the letters in the text being typed: the highlighted
    /// candidate, and the letters it does not cover; or the letters.
    fn letters_shown(&self) -> String {
        let highlighted = self.menu.get(self.page * self.page_len + self.highlight);
        match highlighted.filter(|_| self.inline && !self.letters.is_empty()) {
            Some(item) => {
                let rest = self.letters.get(item.consumed..).unwrap_or("");
                format!("{}{rest}", item.text)
            }
            None => self.letters.clone(),
        }
    }

    /// The writing of the focused part (the highlighted candidate) and of
    /// the parts after it, while a sentence is chosen part by part.
    fn parts_shown(&self) -> Option<Vec<String>> {
        let parts = self.parts.as_ref()?;
        let current = self
            .menu
            .get(self.page * self.page_len + self.highlight)
            .map_or_else(|| parts.current.text.clone(), |item| item.text.clone());
        let mut shown = vec![current];
        shown.extend(parts.after.iter().map(|p| p.text.clone()));
        Some(shown)
    }

    fn start_flags(
        &self,
        engine: &Engine,
        context: Option<&str>,
        last: Option<&LastCommit>,
        pending_space: bool,
    ) -> Flags {
        let settings = engine.settings();
        let adjacent = last.filter(|l| context.is_none_or(|c| c.ends_with(l.inserted.as_str())));
        let space = match settings.english_space {
            EnglishSpace::Shown => pending_space,
            EnglishSpace::Delayed => adjacent.is_some_and(|l| l.english_word),
            // The space went with the word, unless the app did not tell what
            // is before the caret: then it comes with the next word.
            // Or it was turned into the space shown, when letters came.
            EnglishSpace::Auto => {
                pending_space || adjacent.is_some_and(|l| l.english_word && !l.spaced)
            }
            EnglishSpace::Off => false,
        };
        // The space waiting in the text being typed is before the caret too.
        let spaced = context.map(|c| {
            let mut text = c.to_owned();
            if pending_space {
                text.push(' ');
            }
            text
        });
        let context = spaced.as_deref();
        let before = match context {
            Some(text) => text.chars().next_back(),
            None => adjacent.and_then(|l| l.inserted.chars().next_back()),
        };
        Flags {
            english_first: settings.english_context_order
                && (adjacent.is_some_and(|l| l.shifted) || context.is_some_and(two_english_words)),
            han_context: context.and_then(|before| {
                let hint = Marks::preceding(before)?;
                Some(
                    self.same_field_marks(before)
                        .filter(|m| *m != Marks::Half)
                        .unwrap_or(hint),
                )
            }),
            japanese_first: settings.japanese_context_order
                && (adjacent.is_some_and(|l| l.japanese && l.undoable)
                    || context.is_some_and(|c| c.chars().next_back().is_some_and(is_kana))),
            capitalize: settings.english_auto_capital
                && context.is_some_and(|c| sentence_start(c, settings.capital_at_line_start)),
            space,
            after_chinese: settings.chinese_english_space && before.is_some_and(is_chinese_letter),
            chinese_before: context.and_then(chinese_before),
        }
    }

    /// What to remember when letters are committed as they are: a choice
    /// of the English word when the dictionary has it, else the letters.
    fn letters_record(engine: &Engine, key: &str, text: &str) -> Record {
        let word = engine
            .lexicon()
            .dict(Reading::English)
            .and_then(|dict| dict.get(key.as_bytes()))
            .and_then(|entries| {
                let exact = entries.iter().find(|e| e.text == text);
                exact.or_else(|| entries.iter().find(|e| e.text.eq_ignore_ascii_case(text)))
            });
        match word {
            Some(entry) => Record::Pick {
                key: key.to_owned(),
                text: entry.text.to_owned(),
                readings: reading_bit(Reading::English),
            },
            None => Record::Raw {
                key: key.to_owned(),
                text: text.to_owned(),
            },
        }
    }

    fn piece_of(item: &Item, typed: &str) -> Piece {
        // Latin names (including accents, initials and spaces) and Korean
        // words use the same spacing policy as English.
        let english = match item.source {
            Source::Latin | Source::Korean => true,
            Source::Own => {
                item.base.chars().any(char::is_alphabetic)
                    && !item.base.chars().any(is_chinese_letter)
            }
            Source::Reading(Reading::English) | Source::Letters | Source::Mixed => {
                (item.source != Source::Mixed
                    || item
                        .segments
                        .first()
                        .is_some_and(|s| s.reading == Reading::English))
                    && item
                        .text
                        .chars()
                        .next()
                        .is_some_and(|c| c.is_ascii_alphanumeric())
            }
            _ => false,
        };
        let chinese = match item.source {
            Source::Reading(reading) => reading.is_chinese(),
            Source::Mixed => item.segments.iter().all(|s| s.reading.is_chinese()),
            Source::Own => item.base.chars().any(is_ideograph) && !item.base.chars().any(is_kana),
            _ => false,
        };
        Piece {
            text: item.text.clone(),
            base: item.base.clone(),
            key: item.key.clone(),
            typed: typed.to_owned(),
            readings: item.readings,
            source: item.source,
            english,
            chinese,
        }
    }

    /// Commits the chosen pieces, then `suffix` (a punctuation mark).
    /// Without `spacing` an English word at the end gets no space after it
    /// and none before the next word: Return commits the letters as typed.
    fn commit_pieces(
        &mut self,
        engine: &mut Engine,
        pieces: Vec<Piece>,
        suffix: &str,
        spacing: bool,
        time_ms: u64,
        effect: &mut Effect,
    ) {
        let text: String = pieces.iter().map(|p| p.text.as_str()).collect();
        let starts_english = pieces.first().is_some_and(|p| p.english);
        let first = text.chars().next().or_else(|| suffix.chars().next());
        let chinese_space = engine.settings().chinese_english_space;
        let no_space = |c: char| no_space_after_english(c, chinese_space);
        // The space committed after the English word before goes when a
        // mark, Chinese or Japanese comes now.
        if self.auto_space.take().is_some() && first.is_some_and(no_space) {
            effect.delete_before += 1;
        }
        // The space waiting before the input goes before an English word.
        // The space committed after the English word before and turned into
        // it goes before anything but a mark, Chinese or Japanese (emoji).
        // With `chinese_english_space`, before Chinese and Japanese too.
        let auto = engine.settings().english_space == EnglishSpace::Auto && self.pending_space;
        let space_before = if auto {
            !first.is_some_and(no_space)
        } else {
            starts_english || (chinese_space && first.is_some_and(is_chinese_letter))
        };
        // After Chinese, an English word chosen (not committed with Return)
        // gets a space before it.
        let after_chinese = self.flags.after_chinese && spacing && starts_english;
        let mut inserted = String::new();
        if (self.flags.space && space_before) || after_chinese {
            inserted.push(' ');
        }
        inserted.push_str(&text);
        inserted.push_str(suffix);

        // Learn one choice under the full code, regardless of whether
        // it was found in the dictionary, composed, or selected in parts.
        let key: String = pieces.iter().map(|p| p.key.as_str()).collect();
        let base: String = pieces.iter().map(|p| p.base.as_str()).collect();
        let plain = !pieces.is_empty()
            && pieces
                .iter()
                .all(|p| !matches!(p.source, Source::Letters | Source::Date));
        let mut records = Vec::new();
        if plain {
            records.push(Record::Pick {
                key: key.clone(),
                text: base.clone(),
                readings: pieces.iter().fold(0, |mask, p| mask | p.readings),
            });
        } else if let [piece] = pieces.as_slice() {
            if piece.source == Source::Letters {
                records.push(Session::letters_record(engine, &piece.key, &piece.base));
            }
        }
        // A private commit cannot seed a later Word record if the
        // user enables learning again without leaving this field.
        let learn = self.learns(engine);
        let chained = learn && plain && pieces.iter().all(|p| p.chinese);
        if chained && key.bytes().all(|b| b.is_ascii_lowercase()) {
            if let Some(before) = self.flags.chinese_before {
                records.push(Record::Context {
                    before: before.name(),
                    key: key.clone(),
                    text: base.clone(),
                });
            }
        }
        // Separate commits can suggest a new phrase, but do not
        // contribute picks, streaks or context to that phrase.
        if chained {
            let mut joined_key = key.clone();
            let mut joined_text = base.clone();
            for (earlier_key, earlier_text) in self.chain.iter().rev() {
                joined_key.insert_str(0, earlier_key);
                joined_text.insert_str(0, earlier_text);
                if joined_text.chars().count() > CHAIN_CHARS || joined_key.len() > MAX_LETTERS {
                    break;
                }
                records.push(Record::Word {
                    key: joined_key.clone(),
                    text: joined_text.clone(),
                });
            }
            self.chain.push((key, base.clone()));
            if self.chain.len() >= CHAIN_UNITS {
                self.chain.remove(0);
            }
        }
        if !chained || !suffix.is_empty() {
            // A mark, or anything that is not Chinese, ends the run.
            self.chain.clear();
        }
        let id = if records.is_empty() || !learn {
            None
        } else {
            let pinning = Pinning {
                after: engine.settings().pin_after,
                lock_after: engine.settings().lock_after,
            };
            Some(engine.learning_mut().commit(time_ms, &records, pinning))
        };
        let ends_english = suffix.is_empty() && pieces.last().is_some_and(|p| p.english);
        let space_follows = ends_english && spacing;
        // The space after an English word goes with it, when the app tells
        // what is before the caret, so that it can be removed again, and
        // removes it before acting on a Return passed on to it.
        let spaced = space_follows
            && self.caret_known
            && !(self.late_edits && engine.settings().browser_space_later)
            && engine.settings().english_space == EnglishSpace::Auto;
        if spaced {
            inserted.push(' ');
        }
        self.last = Some(LastCommit {
            choice: None,
            inserted: inserted.clone(),
            restore: Restore {
                typed: self.typed.clone(),
                shifted: self.shifted,
            },
            id,
            english_word: space_follows,
            marks: pieces.last().map_or(Marks::Half, |piece| {
                Marks::choice(
                    engine,
                    &piece.base,
                    piece.source,
                    piece.readings,
                    self.flags.han_context,
                )
            }),
            japanese: pieces.last().is_some_and(|p| {
                matches!(
                    p.source,
                    Source::Reading(Reading::Japanese) | Source::Translation(Language::Japanese)
                )
            }),
            spaced,
            shifted: self.shifted && ends_english,
            undoable: suffix.is_empty(),
            chained: chained && suffix.is_empty(),
            flags: self.flags,
        });
        self.chain_tail =
            (chained && suffix.is_empty() && followable(&base)).then(|| inserted.clone());
        effect.commit.push_str(&inserted);
        self.clear_input();
        // After an English word the space for the next one is seen at once.
        self.pending_space =
            space_follows && engine.settings().english_space == EnglishSpace::Shown;
        self.auto_space = spaced.then_some(inserted);
    }

    /// Chooses the candidate at `index` of the whole menu: commits when it
    /// covers the rest of the letters, otherwise keeps the rest to go on.
    fn choose_item(
        &mut self,
        engine: &mut Engine,
        index: usize,
        suffix: &str,
        time_ms: u64,
        effect: &mut Effect,
    ) {
        let Some(item) = self.menu.get(index).cloned() else {
            return;
        };
        let correction = self.correction.take();
        let consumed = item.consumed.min(self.letters.len());
        if consumed < self.letters.len() && self.letters.is_char_boundary(consumed) {
            let typed: String = self.letters.drain(..consumed).collect();
            self.picked.push(Session::piece_of(&item, &typed));
            self.fresh_pick = true;
            self.recompute(engine);
            return;
        }
        let typed = std::mem::take(&mut self.letters);
        let mut pieces = std::mem::take(&mut self.picked);
        pieces.push(Session::piece_of(&item, &typed));
        // Only an unambiguous whole-menu choice has a rank for this
        // complete input. Return, dates and partial compositions do not.
        let whole = pieces.len() == 1
            && suffix.is_empty()
            && !matches!(item.source, Source::Letters | Source::Date)
            && item.key.eq_ignore_ascii_case(&self.typed);
        self.commit_pieces(engine, pieces, suffix, true, time_ms, effect);
        let Some(last) = self.last.as_mut().filter(|l| whole && l.id.is_some()) else {
            return;
        };
        let replaced = correction.filter(|c| {
            c.key == item.key
                && c.text != item.base
                && RankGroup::of(&c.text) == RankGroup::of(&item.base)
        });
        let learning = engine.learning_mut();
        // Every selection already earned its ordinary pick. Add only the
        // extra part, never stacking page and correction bonuses.
        let score = if let Some(old) = replaced {
            learning.note_choice(&item.key, &old.text, -2000, time_ms);
            7000
        } else if index >= self.page_len {
            4000
        } else if index > 0 {
            2000
        } else {
            0
        };
        if score != 0 {
            learning.note_choice(&item.key, &item.base, score, time_ms);
        }
        if self.caret_known {
            last.choice = self.shadow.as_ref().map(|before| RecentChoice {
                key: item.key,
                text: item.base,
                before: before.clone(),
                time_ms,
            });
        }
    }

    /// Commits the letters themselves, after whatever was already chosen,
    /// with no space after them (Return).
    fn commit_letters(&mut self, engine: &mut Engine, time_ms: u64, effect: &mut Effect) {
        let mut pieces = std::mem::take(&mut self.picked);
        if !self.letters.is_empty() {
            let typed = std::mem::take(&mut self.letters);
            pieces.push(Piece {
                text: typed.clone(),
                base: typed.clone(),
                key: typed.to_ascii_lowercase(),
                typed: typed.clone(),
                readings: 0,
                source: Source::Letters,
                english: typed
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_ascii_alphanumeric()),
                chinese: false,
            });
        }
        self.commit_pieces(engine, pieces, "", false, time_ms, effect);
    }

    /// Commits what is shown, or with `as_typed` the letters as typed,
    /// without learning from it: the field lost focus, or the way of typing
    /// changed.
    fn commit_shown(&mut self, effect: &mut Effect, as_typed: bool) {
        let text = if as_typed {
            let mut text = String::new();
            if self.pending_space {
                text.push(' ');
            }
            text.extend(self.picked.iter().map(|p| p.text.as_str()));
            text.push_str(&self.letters);
            text
        } else {
            self.shown()
        };
        effect.commit.push_str(&text);
        self.clear_input();
        self.pending_space = false;
        self.auto_space = None;
        self.last = None;
        self.end_run();
    }

    fn turn_page(&mut self, engine: &Engine, forward: bool) {
        let size = Session::page_size(engine);
        self.page_len = size;
        let pages = self.menu.len().div_ceil(size);
        if forward && self.page + 1 < pages {
            self.page += 1;
            self.highlight = 0;
        } else if !forward && self.page > 0 {
            self.page -= 1;
            self.highlight = 0;
        }
    }

    fn move_highlight(&mut self, engine: &Engine, forward: bool) {
        let size = Session::page_size(engine);
        self.page_len = size;
        let index = self.page * size + self.highlight;
        let index = if forward {
            (index + 1).min(self.menu.len().saturating_sub(1))
        } else {
            index.saturating_sub(1)
        };
        self.page = index / size;
        self.highlight = index % size;
    }

    fn same_field_marks(&self, before: &str) -> Option<Marks> {
        self.shadow_marks
            .filter(|_| self.shadow.as_deref() == Some(before))
    }

    fn mark_style(&self, engine: &Engine, context: Option<&str>) -> Marks {
        if self.mode(engine) == ModeShown::English {
            return Marks::Half;
        }
        let settings = engine.settings();
        if !settings.auto_punctuation {
            return match settings.punctuation {
                Punctuation::Full => Marks::Chinese,
                Punctuation::Half => Marks::Half,
            };
        }
        // Tab commits the entire sentence, including parts after the focus.
        if let Some(part) = self.parts.as_ref().and_then(|p| p.after.last()) {
            return Marks::choice(
                engine,
                &part.text,
                part.reading.map_or(Source::Mixed, Source::Reading),
                part.reading.map_or(0, reading_bit),
                self.flags.han_context,
            );
        }
        if let Some(item) = self.menu.get(self.page * self.page_len + self.highlight) {
            let source = item
                .segments
                .last()
                .map_or(item.source, |s| Source::Reading(s.reading));
            return Marks::choice(
                engine,
                &item.base,
                source,
                item.readings,
                self.flags.han_context,
            );
        }
        if let Some(piece) = self.picked.last() {
            return Marks::choice(
                engine,
                &piece.base,
                piece.source,
                piece.readings,
                self.flags.han_context,
            );
        }
        let before = context.unwrap_or_default();
        self.same_field_marks(before)
            .unwrap_or_else(|| Marks::context(engine, before))
    }

    fn punctuation(&self, engine: &Engine, c: char, context: Option<&str>) -> String {
        let Some(mark) = full_width(c) else {
            return c.to_string();
        };
        if engine.settings().auto_punctuation {
            let before = context.unwrap_or_default();
            if let Some(close) = paired_mark(before, c) {
                return close.to_string();
            }
            let token = before
                .rsplit(|c: char| {
                    c.is_whitespace() || matches!(c, '，' | '。' | '、' | '？' | '！' | '）' | '」')
                })
                .next()
                .unwrap_or_default();
            if token.contains("://") || token.contains('@') || token.starts_with("www.") {
                return c.to_string();
            }
            if self.chinese_sentence_mark(engine, c, before) {
                return mark.to_owned();
            }
        }
        match self.mark_style(engine, context) {
            Marks::Half => c.to_string(),
            Marks::Japanese if c == ',' => "、".to_owned(),
            _ => mark.to_owned(),
        }
    }

    fn close_homophones(&mut self) {
        if let Some(saved) = self.homophones.take() {
            self.menu = saved.items;
            self.page = saved.page;
            self.highlight = saved.highlight;
        }
    }

    fn toggle_translations(&mut self, engine: &Engine, time_ms: u64) -> bool {
        if self.homophones.is_some() {
            self.close_homophones();
            return true;
        }
        if self.letters.starts_with([';', '；']) {
            return true;
        }
        if self.letters.is_empty() || self.parts.is_some() || !self.picked.is_empty() {
            return false;
        }
        let index = self.page * Self::page_size(engine) + self.highlight;
        let Some(anchor) = self.menu.get(index) else {
            return false;
        };
        if anchor.consumed != self.letters.len() {
            return false;
        }
        if self.only(engine).is_some() {
            return true;
        }
        let items = crate::rank::look_up_translations(engine, anchor, time_ms);
        if items.is_empty() {
            return true;
        }
        self.homophones = Some(BeforeHomophones {
            anchor: anchor.text.clone(),
            items: std::mem::replace(&mut self.menu, items),
            page: self.page,
            highlight: self.highlight,
        });
        self.page = 0;
        self.highlight = 0;
        true
    }

    fn open_homophones(&mut self, engine: &Engine, index: usize) {
        let Some(anchor) = self.menu.get(index) else {
            return;
        };
        if anchor.consumed != self.letters.len() || !self.picked.is_empty() || self.parts.is_some()
        {
            return;
        }
        let Some(items) = crate::assist::homophones(engine, anchor) else {
            return;
        };
        self.homophones = Some(BeforeHomophones {
            anchor: anchor.text.clone(),
            items: std::mem::replace(&mut self.menu, items),
            page: self.page,
            highlight: self.highlight,
        });
        self.page = 0;
        self.highlight = 0;
    }

    fn mixed_key(
        &mut self,
        engine: &mut Engine,
        event: &KeyEvent,
        context: Option<&str>,
        mut last: Option<LastCommit>,
        effect: &mut Effect,
    ) {
        let mut context = context;
        let composing = self.composing();
        let size = Session::page_size(engine);
        let highlighted = self.page * size + self.highlight;
        let shortcut = event.key == Key::Space
            && event.shift
            && engine.settings().homophones != crate::Homophones::Off
            && engine.lexicon().table(DictKind::InputAssist).is_some();
        if self.homophones.is_some() {
            if shortcut || matches!(event.key, Key::Backspace | Key::Escape) {
                self.close_homophones();
                effect.handled = true;
                return;
            }
            if event.key == Key::Tab
                || matches!(event.key, Key::Character(c) if c.is_ascii_alphabetic())
            {
                self.close_homophones();
            }
        } else if shortcut && composing && !self.shifted && self.parts.is_none() {
            self.open_homophones(engine, highlighted);
            effect.handled = true;
            return;
        }
        let mut pending_backspace = false;
        if self.pending_space && !composing {
            // The caret went elsewhere: the space is not wanted there.
            let moved = last
                .as_ref()
                .is_some_and(|l| context.is_some_and(|c| !c.ends_with(l.inserted.as_str())));
            if moved {
                self.pending_space = false;
            }
        }
        if self.pending_space && !composing {
            match event.key {
                // Letters start the next word after the space.
                Key::Character(c) if c.is_ascii_alphabetic() => {}
                Key::Character(c) if c.is_ascii_digit() => {
                    effect.handled = true;
                    effect.commit.push(' ');
                    effect.commit.push(c);
                    self.pending_space = false;
                    self.end_run();
                    return;
                }
                Key::Space => {
                    // The user's own space: one, not two.
                    effect.handled = true;
                    effect.commit.push(' ');
                    self.pending_space = false;
                    return;
                }
                Key::Escape => {
                    effect.handled = true;
                    self.pending_space = false;
                    return;
                }
                Key::Backspace => {
                    self.pending_space = false;
                    effect.handled = true;
                    if !engine.settings().backspace_takes_back {
                        // Only the space goes; a ⌫ after it deletes into
                        // the word, as the app does.
                        self.last = last.map(|mut l| {
                            l.english_word = false;
                            l
                        });
                        return;
                    }
                    // The space goes, and with it the word just committed.
                    pending_backspace = true;
                    if event.before_caret.is_none() {
                        return;
                    }
                }
                // A mark, Return, Tab, the arrows: the space goes and the
                // key does what it does without it.
                _ => self.pending_space = false,
            }
        }
        if !composing && self.auto_space.take().is_some() {
            match event.key {
                Key::Character(c) if c.is_ascii_alphabetic() => {
                    // Letters start what comes after the space. The
                    // space leaves the text for the start of what is
                    // being typed, in the same answer and before the
                    // app shows any of it, and goes on as the space
                    // shown after an English word: what is committed
                    // decides whether it stays.
                    effect.delete_before = 1;
                    self.pending_space = true;
                    context = context.map(|c| c.strip_suffix(' ').unwrap_or(c));
                    // What was committed no longer ends with the space.
                    if let Some(last) = last.as_mut().filter(|l| l.spaced) {
                        last.inserted.pop();
                        last.spaced = false;
                    }
                }
                Key::Space => {
                    // The user's own space: there is one already, and
                    // now it stays.
                    effect.handled = true;
                    return;
                }
                Key::Character(c) => {
                    let mark = self.punctuation(engine, c, context);
                    let chinese_space = engine.settings().chinese_english_space;
                    if mark
                        .chars()
                        .next()
                        .is_some_and(|c| no_space_after_english(c, chinese_space))
                    {
                        effect.handled = true;
                        effect.delete_before = 1;
                        effect.commit.push_str(&mark);
                        self.end_run();
                        return;
                    }
                }
                Key::Return => {
                    // The end of the line: the space goes, and Return
                    // goes on to the app.
                    effect.delete_before = 1;
                    return;
                }
                // Backspace deletes the space as the app does; other
                // keys leave it.
                _ => {}
            }
        }
        if self.parts.is_some() && self.parts_key(engine, event, effect) {
            return;
        }
        if self.alphanumeric_key(engine, event, context, effect) {
            return;
        }
        match event.key {
            Key::Character(c) if c.is_ascii_alphabetic() => {
                effect.handled = true;
                if self.typed.len() >= MAX_LETTERS {
                    return;
                }
                if !composing {
                    self.flags =
                        self.start_flags(engine, context, last.as_ref(), self.pending_space);
                }
                self.shifted |= c.is_ascii_uppercase();
                self.letters.push(c);
                self.typed.push(c);
                self.fresh_pick = false;
                self.time_ms = event.time_ms;
                self.recompute(engine);
            }
            Key::Character(c) if composing => {
                effect.handled = true;
                let brackets = engine.settings().page_keys == PageKeys::Brackets;
                match c {
                    '-' if brackets => {
                        if !self.letters.is_empty() && self.typed.len() < MAX_LETTERS {
                            self.letters.push('-');
                            self.typed.push('-');
                            self.fresh_pick = false;
                            self.recompute(engine);
                        }
                    }
                    '[' if brackets => self.turn_page(engine, false),
                    ']' if brackets => self.turn_page(engine, true),
                    '-' => self.turn_page(engine, false),
                    '=' if !brackets => self.turn_page(engine, true),
                    '1'..='9' => {
                        let index = self.page * size + (c as usize - '1' as usize);
                        if c as usize - ('1' as usize) < size && index < self.menu.len() {
                            self.choose_item(engine, index, "", event.time_ms, effect);
                        }
                    }
                    _ => {
                        let mark = self.punctuation(engine, c, context);
                        if self.letters.is_empty() {
                            let pieces = std::mem::take(&mut self.picked);
                            self.commit_pieces(engine, pieces, &mark, true, event.time_ms, effect);
                        } else {
                            let whole = self
                                .menu
                                .get(highlighted)
                                .is_some_and(|item| item.consumed >= self.letters.len());
                            let mark = if whole { mark } else { String::new() };
                            let dotted = c == '.'
                                && matches!(mark.as_str(), "。" | ".")
                                && highlighted == 0
                                && self.picked.is_empty()
                                && self.typed.bytes().all(|b| b.is_ascii_alphabetic())
                                && engine.settings().smart_alphanumeric
                                && engine.settings().reading_enabled(Reading::English)
                                && engine.typing().only.is_none()
                                && event.before_caret.is_some_and(|before| {
                                    before.is_empty()
                                        || before.ends_with(char::is_whitespace)
                                        || before.ends_with([':', '：', '<', '(', '（'])
                                });
                            self.choose_item(engine, highlighted, &mark, event.time_ms, effect);
                            if dotted {
                                if let Some(last) = &self.last {
                                    if last.inserted.chars().count() == 2
                                        && last.inserted.starts_with(is_ideograph)
                                        && last.inserted.ends_with(&mark)
                                    {
                                        self.dotted_prefix = Some(DottedPrefix {
                                            letters: last.restore.typed.clone(),
                                            inserted: last.inserted.clone(),
                                            learned: last.id,
                                            at: event.time_ms,
                                        });
                                    }
                                }
                            }
                        }
                        if matches!(c, ';' | '；')
                            && engine.settings().quick_phrases
                            && !alphanumeric::in_address(context)
                        {
                            self.defer_snippet_mark(effect);
                        }
                    }
                }
            }
            Key::Character(c) => {
                // Nothing is being typed: a mark is only ours in full width.
                let mark = self.punctuation(engine, c, context);
                if mark.chars().ne([c]) {
                    effect.handled = true;
                    effect.commit.push_str(&mark);
                    self.end_run();
                }
            }
            Key::Space if composing => {
                effect.handled = true;
                if self.letters.is_empty() {
                    let pieces = std::mem::take(&mut self.picked);
                    self.commit_pieces(engine, pieces, "", true, event.time_ms, effect);
                } else {
                    self.choose_item(engine, highlighted, "", event.time_ms, effect);
                }
            }
            Key::Return if composing => {
                effect.handled = true;
                self.commit_letters(engine, event.time_ms, effect);
            }
            Key::Backspace if composing => {
                effect.handled = true;
                if (self.fresh_pick || self.letters.is_empty()) && !self.picked.is_empty() {
                    if let Some(piece) = self.picked.pop() {
                        self.letters.insert_str(0, &piece.typed);
                    }
                    self.fresh_pick = false;
                } else {
                    self.letters.pop();
                    self.typed.pop();
                    self.shifted = self.typed.chars().any(|c| c.is_ascii_uppercase());
                }
                if self.composing() {
                    self.recompute(engine);
                } else {
                    self.clear_input();
                }
            }
            Key::Backspace => {
                // Right after a commit: what was learned from it is taken
                // back, and with the setting on the text too.
                let taken = last.filter(|l| {
                    // The same last character may occur at another caret.
                    // With a known choice, compare the entire available tail.
                    l.undoable
                        && context.is_none_or(|c| c.ends_with(l.inserted.as_str()))
                        && (l.choice.is_none() || self.shadow.as_deref() == context)
                });
                if let Some(mut last) = taken {
                    let take_back = engine.settings().backspace_takes_back || event.control;
                    if last.spaced && !take_back {
                        // The app deletes the space after the English word;
                        // the word and what was learned from it stay, and a
                        // ⌫ after this one deletes into the word.
                        last.inserted.pop();
                        last.spaced = false;
                        last.english_word = false;
                        self.last = Some(last);
                        return;
                    }
                    let undone = last.id.is_some_and(|id| engine.learning_mut().undo(id));
                    // A normal Backspace deletes one character, so only a
                    // take-back can confirm deletion of a multi-character word.
                    let correction = last
                        .choice
                        .filter(|c| {
                            undone
                                && self.learns(engine)
                                && event.before_caret.is_some()
                                && (take_back || last.inserted.chars().count() == 1)
                                && c.recent(event.time_ms)
                        })
                        .map(|mut c| {
                            c.time_ms = event.time_ms;
                            c
                        });
                    if last.chained {
                        self.chain.pop();
                    }
                    self.chain_tail = None;
                    if !take_back || event.before_caret.is_none() {
                        // The key deletes one character, as it always does.
                        // Without the text before the caret the shell could
                        // not remove the commit for sure anyway.
                        self.correction = correction;
                        return;
                    }
                    effect.handled = true;
                    effect.delete_before = last.inserted.chars().count();
                    let Restore { typed, shifted } = last.restore;
                    self.clear_input();
                    self.correction = correction;
                    self.letters = typed.clone();
                    self.typed = typed;
                    self.shifted = shifted;
                    self.flags = last.flags;
                    self.time_ms = event.time_ms;
                    self.recompute(engine);
                }
            }
            Key::Escape if composing => {
                effect.handled = true;
                self.clear_input();
                self.pending_space = false;
            }
            Key::PageUp | Key::PageDown if composing => {
                effect.handled = true;
                self.turn_page(engine, event.key == Key::PageDown);
            }
            Key::Up | Key::Down | Key::Left | Key::Right if composing => {
                effect.handled = true;
                // The arrows along the menu move the highlight; the other
                // two turn the page.
                let forward = matches!(event.key, Key::Down | Key::Right);
                let along = match engine.settings().menu_arrangement {
                    MenuArrangement::Vertical => matches!(event.key, Key::Up | Key::Down),
                    MenuArrangement::Horizontal => matches!(event.key, Key::Left | Key::Right),
                };
                if along {
                    self.move_highlight(engine, forward);
                } else {
                    self.turn_page(engine, forward);
                }
            }
            Key::Tab if composing => {
                effect.handled = true;
                self.start_parts(engine);
            }
            Key::Home | Key::End | Key::Delete if composing => effect.handled = true,
            _ => {}
        }
        if pending_backspace {
            // Only the space was there to delete when nothing was taken back.
            effect.handled = true;
        }
    }

    // ----- Chinese word learning -----

    /// Anything not Chinese or English typed, or the caret gone elsewhere:
    /// no commit follows the one before any more.
    fn end_run(&mut self) {
        self.chain.clear();
        self.chain_tail = None;
    }

    /// Forgets the commit before, and the run of Chinese it ends, when the
    /// text before the caret no longer ends with it.
    fn check_follow(&mut self, context: Option<&str>) {
        let moved = match (&self.chain_tail, context) {
            (Some(tail), Some(text)) => !text.ends_with(tail.as_str()),
            _ => false,
        };
        if moved {
            self.end_run();
        }
    }

    // ----- Every key -----

    fn context(&self, before_caret: Option<&str>) -> Option<String> {
        match before_caret {
            Some(text) => Some(context_tail(text).to_owned()),
            None => self.shadow.clone(),
        }
    }

    /// Works out the text before the caret after this key: first what the
    /// answer removes and inserts, then, when the key goes on to the app,
    /// what the key itself types there.
    fn remember(&mut self, event: Option<&KeyEvent>, context: Option<String>, effect: &Effect) {
        let same_caret = self.shadow_marks.is_some() && context.is_some() && context == self.shadow;
        let mut text = context;
        if effect.delete_before > 0 {
            text = text.and_then(|mut t| {
                for _ in 0..effect.delete_before {
                    t.pop()?;
                }
                Some(t)
            });
        }
        if !effect.commit.is_empty() {
            text = Some(text.unwrap_or_default() + &effect.commit);
        }
        if !effect.handled {
            text = match event {
                Some(event) => {
                    let plain = !(event.control || event.option || event.command);
                    match event.key {
                        Key::LeftShift
                        | Key::RightShift
                        | Key::UnspecifiedShift
                        | Key::CapsLock
                        | Key::OtherModifier => text,
                        // The app does something with it that is not typing.
                        Key::Other => text,
                        Key::Character(c) if plain => {
                            Some(text.unwrap_or_default() + &c.to_string())
                        }
                        Key::Space if plain => Some(text.unwrap_or_default() + " "),
                        Key::Return if plain => Some(text.unwrap_or_default() + "\n"),
                        Key::Backspace if plain => text.and_then(|mut t| t.pop().map(|_| t)),
                        _ => None,
                    }
                }
                None => None,
            };
        }
        if let Some(text) = &mut text {
            keep_tail(text);
        }
        self.shadow_marks = if let Some(last) = &self.last {
            text.as_ref()
                .filter(|t| t.ends_with(&last.inserted))
                .map(|_| last.marks)
        } else if same_caret
            && self.shadow.as_ref().is_some_and(|old| {
                text.as_ref()
                    .and_then(|t| t.strip_prefix(old))
                    .is_some_and(|suffix| {
                        suffix
                            .chars()
                            .all(|c| !c.is_alphanumeric() && !c.is_whitespace())
                    })
            })
        {
            self.shadow_marks
        } else {
            None
        };
        self.shadow = text;
    }

    fn answer(&self, engine: &Engine, effect: Effect) -> Answer {
        let size = Session::page_size(engine);
        let mut answer = Answer {
            handled: effect.handled,
            delete_before: effect.delete_before,
            commit: effect.commit,
            preedit: None,
            candidates: Vec::new(),
            highlighted: None,
            page: 0,
            page_count: 0,
            mode: self.mode(engine),
            punctuation: self.punctuation_width(engine),
            auto_punctuation: engine.settings().auto_punctuation,
            wake_ms: effect.wake_ms,
            only: self.only(engine),
            input: None,
        };
        if self.composing() || self.pending_space {
            // The space waiting after an English word belongs to the first stretch.
            let space = usize::from(self.pending_space);
            let chosen: usize = self.picked.iter().map(|p| p.text.chars().count()).sum();
            let letters = if self.letters.is_empty() {
                0
            } else {
                self.letters_shown().chars().count()
            };
            if let Some(search) = &self.homophones {
                answer.input = self
                    .menu
                    .get(self.page * size + self.highlight)
                    .and_then(|item| {
                        if matches!(item.source, Source::Translation(_)) {
                            Some(format!("{} · 翻譯", search.anchor))
                        } else {
                            crate::assist::caption(&search.anchor, item)
                        }
                    });
            } else if self.inline && !self.letters.is_empty() {
                answer.input = Some(self.letters.clone());
            }
            let mut segments = Vec::new();
            let text = self.shown();
            if let Some(parts) = self.parts_shown() {
                // Each part a stretch of its own, the focused one marked.
                let total = text.chars().count();
                let mut start = 0;
                for piece in &self.picked {
                    let length = piece.text.chars().count() + if start == 0 { space } else { 0 };
                    segments.push(PreeditSegment {
                        start,
                        length,
                        focused: false,
                    });
                    start += length;
                }
                let mut ends: Vec<usize> = Vec::new();
                let mut end = total;
                for part in parts.iter().rev() {
                    ends.push(end);
                    end -= part.chars().count();
                }
                ends.reverse();
                for (i, part_end) in ends.into_iter().enumerate() {
                    if part_end > start {
                        segments.push(PreeditSegment {
                            start,
                            length: part_end - start,
                            focused: i == 0,
                        });
                    }
                    start = part_end;
                }
                answer.preedit = Some(Preedit {
                    caret: total,
                    text,
                    segments,
                });
            } else {
                if chosen > 0 || letters == 0 {
                    segments.push(PreeditSegment {
                        start: 0,
                        length: space + chosen,
                        focused: letters == 0,
                    });
                }
                if letters > 0 {
                    let start = if chosen > 0 { space + chosen } else { 0 };
                    segments.push(PreeditSegment {
                        start,
                        length: space + chosen + letters - start,
                        focused: true,
                    });
                }
                answer.preedit = Some(Preedit {
                    text,
                    caret: space + chosen + letters,
                    segments,
                });
            }
            answer.page = self.page;
            answer.page_count = self.menu.len().div_ceil(size);
            answer.highlighted = Some(self.highlight).filter(|_| !self.menu.is_empty());
            answer.candidates = self
                .menu
                .iter()
                .skip(self.page * size)
                .take(size)
                .enumerate()
                .map(|(i, item)| self.menu_line(item, Some(engine), (i + 1).to_string()))
                .collect();
        }
        if let Some(postal) = &self.postal {
            postal.show(&mut answer, size);
        }
        self.preview_suffix(engine, &mut answer);
        self.show_pairs(&mut answer);
        answer
    }

    /// Leaves mixed typing for typing straight to the app: what is being
    /// typed is committed as it is shown.
    /// With `as_typed` the letters are committed as typed (another way of
    /// typing comes now); without it, what the text being typed shows (the
    /// field loses focus).
    fn leave_input(&mut self, effect: &mut Effect, as_typed: bool) {
        self.postal = None;
        self.take_domain(self.page * self.page_len + self.highlight, effect);
        self.correction = None;
        if self.composing() {
            self.commit_shown(effect, as_typed);
        }
        self.end_pairs(effect);
        self.word_semicolon = false;
        // A space waiting alone is not wanted any more.
        self.pending_space = false;
        self.auto_space = None;
    }

    /// Follows the way of typing of the engine, which another session may
    /// have changed: what this session was typing is committed first.
    fn follow_engine(&mut self, engine: &Engine, effect: &mut Effect) {
        if self.postal.is_some() && !self.postal_enabled(engine) {
            self.postal = None;
        }
        let typing = engine.typing();
        if typing.english {
            self.leave_input(effect, true);
        }
    }

    /// Changes the way of typing of every session.
    fn switch_typing(engine: &mut Engine, english: bool) {
        engine.set_typing(english);
    }

    // Unidentified keys require matching actions on both sides.
    // It forms its own pair so a known left/right tap cannot complete it.
    fn shift_action(engine: &Engine, key: Key) -> ShiftAction {
        let settings = engine.settings();
        match key {
            Key::LeftShift => settings.left_shift,
            Key::RightShift => settings.right_shift,
            Key::UnspecifiedShift
                if settings.left_shift == settings.right_shift
                    && matches!(
                        settings.left_shift,
                        ShiftAction::DoubleEnglish | ShiftAction::Own
                    ) =>
            {
                settings.left_shift
            }
            _ => ShiftAction::None,
        }
    }

    /// A clean release can complete a tap or a double tap. Never arm a
    /// delayed switch for the first half of a double tap: Space might be
    /// delivered after the release, even after the normal late-key window.
    fn shift_gesture(engine: &mut Engine, event: &KeyEvent) -> bool {
        let first = engine.shift_mut().first.take();
        let Some((key, time, before)) = engine.shift_mut().down.take() else {
            return false;
        };
        let action = Self::shift_action(engine, key);
        // Resolve a missing side from the release, but never enable a
        // single-tap action through a press with an unknown key code.
        let key = if key == Key::UnspecifiedShift && action != ShiftAction::None {
            event.key
        } else {
            key
        };
        let Some(duration) = event.time_ms.checked_sub(time) else {
            return false;
        };
        if key != event.key
            || event.shift
            || event.control
            || event.option
            || event.command
            || event.caps_lock
            || duration > u64::from(engine.settings().shift_tap_ms)
        {
            return false;
        }
        if let (Some(expected), Some(now)) = (before, event.before_caret) {
            if !expected.matches(now) {
                return false;
            }
        }
        if action != ShiftAction::DoubleEnglish {
            return action != ShiftAction::None;
        }
        if duration > 300 {
            return false;
        }
        if first.is_some_and(|(side, released)| {
            side == key
                && time
                    .checked_sub(released)
                    .is_some_and(|gap| (1..=DOUBLE_SHIFT_GAP_MS).contains(&gap))
        }) {
            return true;
        }
        engine.shift_mut().first = Some((key, event.time_ms));
        false
    }

    /// Switches the way of typing for a Shift key pressed alone: what is
    /// being typed is committed as it is shown first.
    fn switch_for_shift(&mut self, engine: &mut Engine, tap: &PendingTap, effect: &mut Effect) {
        if self.caps {
            return;
        }
        self.leave_input(effect, true);
        let typing = engine.typing();
        match Self::shift_action(engine, tap.key) {
            ShiftAction::None => {}
            ShiftAction::Own | ShiftAction::DoubleEnglish => {
                Session::switch_typing(engine, !typing.english)
            }
            ShiftAction::Next => {
                let now = Session::typing_mode(engine);
                let cycle = &engine.settings().shift_cycle;
                let next = match cycle.iter().position(|m| *m == now) {
                    Some(at) => cycle[(at + 1) % cycle.len()],
                    None => cycle.first().copied().unwrap_or(TypingMode::Mixed),
                };
                Session::go_to(engine, next);
            }
        }
    }

    /// The way of typing now, as `shift_cycle` names it.
    fn typing_mode(engine: &Engine) -> TypingMode {
        let typing = engine.typing();
        if typing.english {
            TypingMode::Direct
        } else {
            typing
                .only
                .and_then(TypingMode::of_only)
                .unwrap_or(TypingMode::Mixed)
        }
    }

    /// Goes to the way of typing `mode`.
    fn go_to(engine: &mut Engine, mode: TypingMode) {
        match mode {
            TypingMode::Direct => Session::switch_typing(engine, true),
            TypingMode::Mixed => Session::switch_typing(engine, false),
            other => {
                if let Some(reading) = other.only() {
                    engine.set_only(reading);
                }
            }
        }
    }

    /// The time after a Shift key let go alone has passed with no other
    /// key: the shell calls this when an answer had `wake_ms`. The switch
    /// is made now, unless the text before the caret changed since the
    /// release (the app took a key typed with Shift without passing it on).
    pub fn wake(
        &mut self,
        engine: &mut Engine,
        _time_ms: u64,
        before_caret: Option<&str>,
    ) -> Answer {
        let context = self.context(before_caret);
        let mut effect = Effect::default();
        self.follow_engine(engine, &mut effect);
        if let Some(tap) = engine.shift_mut().pending.take() {
            let changed = matches!(
                (tap.before.as_deref(), before_caret),
                (Some(then), Some(now)) if then != now
            );
            if !changed {
                self.switch_for_shift(engine, &tap, &mut effect);
            }
        }
        self.remember(None, context, &effect);
        self.answer(engine, effect)
    }

    /// Forgets the space after an English word when the text before the
    /// caret no longer ends with it: the caret moved, or the app changed
    /// the text.
    fn check_auto_space(&mut self, before_caret: Option<&str>) {
        self.caret_known = before_caret.is_some();
        let kept = match (&self.auto_space, before_caret) {
            (Some(spaced), Some(text)) => text.ends_with(spaced.as_str()),
            _ => false,
        };
        if !kept {
            self.auto_space = None;
        }
    }

    /// The state as it is, for a field that just got focus: nothing is
    /// pressed. Only when another session changed the way of typing while
    /// this one was typing is that text committed.
    pub fn state(&mut self, engine: &mut Engine) -> Answer {
        let mut effect = Effect::default();
        self.follow_engine(engine, &mut effect);
        if !effect.commit.is_empty() {
            self.shadow_marks = None;
            self.shadow = self.shadow.take().map(|text| {
                let mut text = text + &effect.commit;
                keep_tail(&mut text);
                text
            });
        }
        self.answer(engine, effect)
    }

    fn check_correction(&mut self, engine: &Engine, time_ms: u64, context: Option<&str>) {
        if self.correction.as_ref().is_some_and(|c| {
            !self.caret_known
                || context != Some(c.before.as_str())
                || !c.recent(time_ms)
                || !self.learns(engine)
                || !c.key.starts_with(&self.typed)
        }) {
            self.correction = None;
        }
    }

    /// A key press, or the press or release of a modifier key.
    pub fn key(&mut self, engine: &mut Engine, event: &KeyEvent) -> Answer {
        let context = self.context(event.before_caret);
        // Only uninterrupted ASCII input in the very same field may turn a
        // recent automatic commit back into its literal spelling. A shadow
        // alone must never authorize an edit in a host application.
        if self.dotted_prefix.as_ref().is_some_and(|prefix| {
            event.before_caret.is_none()
                || context != self.shadow
                || event.time_ms.saturating_sub(prefix.at) > 5_000
                || event.command
                || event.control
                || event.option
                || event.caps_lock
                || !matches!(
                    event.key,
                    Key::LeftShift | Key::RightShift | Key::UnspecifiedShift
                ) && !matches!(event.key, Key::Character(c) if c.is_ascii_alphabetic() || c == '@')
        }) {
            self.dotted_prefix = None;
        }
        let mut effect = Effect::default();
        self.follow_engine(engine, &mut effect);
        self.check_auto_space(event.before_caret);
        self.check_follow(context.as_deref());
        if event.command
            || event.option
            || event.control
            || event.shift
            || event.caps_lock
            || matches!(
                event.key,
                Key::Escape | Key::Backspace | Key::Tab | Key::Return | Key::Other
            )
            || (!self.composing()
                && !matches!(event.key, Key::Character(c) if c.is_ascii_lowercase()))
        {
            self.correction = None;
        } else {
            self.check_correction(engine, event.time_ms, context.as_deref());
        }
        let modifier = matches!(
            event.key,
            Key::LeftShift
                | Key::RightShift
                | Key::UnspecifiedShift
                | Key::CapsLock
                | Key::OtherModifier
        );
        if modifier
            || event.key == Key::Other
            || event.command
            || event.option
            || event.control
            || event.caps_lock
            || event.shift
        {
            self.postal = None;
        }
        if let Some(tap) = engine.shift_mut().pending.take() {
            // A Shift key was let go alone just before. A key typed with
            // Shift that comes now was typed with it, passed on late by the
            // app: no switch. Anything else, a modifier key too, comes after
            // the press alone: the switch is made first.
            let late = !modifier
                && event.shift
                && event.time_ms.saturating_sub(tap.released_ms) <= tap.wait_ms;
            if !late {
                self.switch_for_shift(engine, &tap, &mut effect);
            }
        }
        let is_shift = matches!(
            event.key,
            Key::LeftShift | Key::RightShift | Key::UnspecifiedShift
        );
        let shift = engine.shift_mut();
        let was_held = shift.held;
        shift.held = (is_shift && !event.release) || (was_held && event.shift);
        if !is_shift {
            shift.first = None;
        }
        if modifier {
            match event.key {
                Key::LeftShift | Key::RightShift | Key::UnspecifiedShift => {
                    let alone = !(was_held
                        || event.control
                        || event.option
                        || event.command
                        || event.caps_lock);
                    if !event.release {
                        // A tap that waited for this press has just switched
                        // and may have committed what was being typed. That
                        // text is before the caret when the key goes up: it
                        // is not a key the app took.
                        engine.shift_mut().down = alone.then(|| {
                            let before = event
                                .before_caret
                                .map(|text| ShiftContext::after_press(text, &effect));
                            (event.key, event.time_ms, before)
                        });
                    } else if Session::shift_gesture(engine, event) && !self.caps {
                        // Shift pressed and let go with nothing in between:
                        // the switch waits for a key the app passes on late.
                        let wait_ms = if self.composing()
                            && engine.settings().homophones != crate::Homophones::Off
                            && engine.lexicon().table(DictKind::InputAssist).is_some()
                            && matches!(
                                Self::shift_action(engine, event.key),
                                ShiftAction::DoubleEnglish | ShiftAction::Own
                            ) {
                            HOMOPHONE_LATE_KEY_MS
                        } else {
                            SHIFT_LATE_KEY_MS
                        };
                        engine.shift_mut().pending = Some(PendingTap {
                            key: event.key,
                            wait_ms,
                            released_ms: event.time_ms,
                            before: event.before_caret.map(str::to_owned),
                        });
                        effect.wake_ms = Some(wait_ms);
                    }
                }
                _ => engine.shift_mut().down = None,
            }
            // The Caps Lock key itself says what happened: down is on, up
            // is off. Other modifier keys carry the state as a flag.
            let on = match event.key {
                Key::CapsLock => !event.release,
                _ => event.caps_lock,
            };
            if on && !self.caps {
                self.leave_input(&mut effect, true);
                effect.handled |= !effect.commit.is_empty();
            }
            self.caps = on;
            self.remember(Some(event), context, &effect);
            return self.answer(engine, effect);
        }
        // Some clients omit the Shift flag on Space even though the
        // immediately preceding press is still down. Only recover the
        // homophone chord, never ordinary spaces or unrelated shortcuts.
        let down = engine.shift_mut().down.take();
        let recovered;
        let event = if event.key == Key::Space
            && !event.shift
            && self.composing()
            && engine.settings().homophones != crate::Homophones::Off
            && down.is_some_and(|(_, start, _)| {
                event
                    .time_ms
                    .checked_sub(start)
                    .is_some_and(|ms| ms <= 1000)
            }) {
            recovered = KeyEvent {
                shift: true,
                ..*event
            };
            &recovered
        } else {
            event
        };
        if event.key == Key::Other {
            // Not ours: it only ends a press of Shift alone.
            self.last = None;
            self.end_run();
            self.pending_space = false;
            self.auto_space = None;
            self.remember(Some(event), context, &effect);
            return self.answer(engine, effect);
        }
        if event.caps_lock != self.caps {
            if event.caps_lock {
                self.leave_input(&mut effect, true);
            }
            self.caps = event.caps_lock;
        }
        let last = self.last.take();
        if self.caps || engine.typing().english || event.command || event.option || event.control {
            // The space waiting after an English word is not typed on.
            self.pending_space = false;
            self.auto_space = None;
        }
        if self.caps || engine.typing().english {
            // Letters go straight to the app.
            self.end_run();
        } else if event.command || event.option {
            // A shortcut can move the caret or replace the selection. Finish
            // the pending pair before returning the shortcut to the client.
            if event.command && !self.pairs.is_empty() {
                self.leave_input(&mut effect, false);
            }
            self.end_run();
        } else if event.control {
            if event.key == Key::Character('.') {
                effect.handled = true;
                engine.toggle_punctuation();
            } else if event.key == Key::Character('t') && !event.shift {
                effect.handled = self.toggle_translations(engine, event.time_ms);
            } else if event.key == Key::Backspace
                && !event.shift
                && !self.composing()
                && event.before_caret.is_some()
                && last.as_ref().is_some_and(|item| {
                    item.undoable
                        && context
                            .as_deref()
                            .is_some_and(|c| c.ends_with(&item.inserted))
                        && self.shadow.as_deref() == context.as_deref()
                })
            {
                self.mixed_key(engine, event, context.as_deref(), last, &mut effect);
            }
        } else {
            if !self.domain_key(engine, event, &mut effect)
                && !self.postal_key(engine, event, &mut effect)
                && !self.snippet_key(engine, event, context.as_deref(), &mut effect)
                && !self.pair_key(engine, event, context.as_deref(), &mut effect)
            {
                let was_composing = self.composing();
                self.mixed_key(engine, event, context.as_deref(), last, &mut effect);
                if was_composing
                    && !self.composing()
                    && engine.settings().paired_punctuation
                    && matches!(event.key, Key::Character('(' | '<' | '{'))
                    && !alphanumeric::in_address(context.as_deref())
                    && self.pairs.len() < 16
                {
                    if let Some(open) = effect.commit.chars().last() {
                        if let Some(close) = match open {
                            '（' => Some('）'),
                            '(' => Some(')'),
                            '《' => Some('》'),
                            '『' => Some('』'),
                            '{' => Some('}'),
                            _ => None,
                        } {
                            self.pairs.push((open, close));
                        }
                    }
                }
            }
            if !self.pairs.is_empty() && !effect.handled {
                match event.key {
                    Key::Character(c) if !c.is_control() => {
                        effect.commit.push(c);
                        effect.handled = true;
                    }
                    Key::Space => {
                        effect.commit.push(' ');
                        effect.handled = true;
                    }
                    Key::Backspace
                        if event.before_caret.is_some()
                            && context.as_deref().is_some_and(|s| {
                                s.chars()
                                    .next_back()
                                    .is_some_and(|c| c.is_ascii() || crate::rank::is_han(c))
                            }) =>
                    {
                        effect.delete_before = 1;
                        effect.handled = true;
                    }
                    _ => self.end_pairs(&mut effect),
                }
            }
        }
        if !effect.handled {
            self.end_run();
        }
        self.remember(Some(event), context, &effect);
        self.answer(engine, effect)
    }

    /// The user clicked the candidate at `index` of the page shown.
    pub fn choose(
        &mut self,
        engine: &mut Engine,
        index: usize,
        time_ms: u64,
        before_caret: Option<&str>,
    ) -> Answer {
        self.dotted_prefix = None;
        let context = self.context(before_caret);
        let mut effect = Effect {
            handled: true,
            ..Effect::default()
        };
        self.follow_engine(engine, &mut effect);
        self.check_auto_space(before_caret);
        self.check_follow(context.as_deref());
        self.check_correction(engine, time_ms, context.as_deref());
        // A click interrupts a double tap but follows a completed gesture.
        engine.shift_mut().down = None;
        engine.shift_mut().first = None;
        if let Some(tap) = engine.shift_mut().pending.take() {
            self.switch_for_shift(engine, &tap, &mut effect);
        }
        let size = Session::page_size(engine);
        if self.postal.is_some() {
            self.click_postal(engine, before_caret, index, &mut effect);
        } else if self.letters.starts_with([';', '；']) {
            let at = self.page * size + index;
            if index < size && at < self.menu.len() {
                self.commit_snippet(engine, at, time_ms, &mut effect);
            }
        } else if self.composing() && index < size {
            let at = self.page * size + index;
            if at < self.menu.len() && !self.take_domain(at, &mut effect) {
                if self.parts.is_some() {
                    self.take_part(engine, at, "", time_ms, &mut effect);
                } else {
                    self.choose_item(engine, at, "", time_ms, &mut effect);
                }
            }
        }
        self.remember(None, context, &effect);
        self.answer(engine, effect)
    }

    /// Tells whether the app acts on a key passed on to it before the
    /// deletions of the same answer reach its text, as Chrome's own fields
    /// do. Then no space is committed after an English word: it comes with
    /// the next English word, as when the app does not tell what is before
    /// the caret. Off for a new session.
    pub fn set_late_edits(&mut self, on: bool) {
        self.late_edits = on;
    }

    /// The app the field is in, by bundle identifier; `None` when unknown.
    /// Nothing is learned in the apps the settings name.
    pub fn set_app(&mut self, app: Option<&str>) {
        if self.app.as_deref() != app {
            self.app = app.map(str::to_owned);
            self.postal = None;
            // The new field must not inherit an undo, correction or
            // learned phrase from an app that may have learning disabled.
            self.last = None;
            self.correction = None;
            self.shadow_marks = None;
            self.shadow = None;
            self.pending_space = false;
            self.auto_space = None;
            self.end_run();
        }
    }

    /// Whether commits in this field are learned.
    fn learns(&self, engine: &Engine) -> bool {
        let settings = engine.settings();
        settings.learning
            && !self
                .app
                .as_deref()
                .is_some_and(|app| settings.no_learning_apps.iter().any(|a| a == app))
    }

    /// The field lost focus, or the app asks to finish the text being
    /// typed: it is committed as it is shown, and nothing is learned.
    pub fn finish(&mut self, engine: &mut Engine, _time_ms: u64) -> Answer {
        self.finish_input(engine, false)
    }

    /// Ends the input: what is shown is committed, or with `as_typed` the
    /// letters as typed.
    fn finish_input(&mut self, engine: &mut Engine, as_typed: bool) -> Answer {
        self.dotted_prefix = None;
        let mut effect = Effect {
            handled: true,
            ..Effect::default()
        };
        self.leave_input(&mut effect, as_typed);
        self.last = None;
        self.end_run();
        self.shadow_marks = None;
        self.shadow = None;
        // Another field, or another way of typing: a Shift key pressed
        // alone in this one does not switch any more.
        *engine.shift_mut() = Default::default();
        self.answer(engine, effect)
    }

    /// The system switched to another entry of the input menu: every
    /// session goes to that way of typing.
    pub fn set_mode(&mut self, engine: &mut Engine, mode: Mode, _time_ms: u64) -> Answer {
        // Another way of typing: the letters are committed as typed.
        let mut answer = self.finish_input(engine, true);
        engine.tell_entry(mode, true);
        answer.mode = self.mode(engine);
        answer.punctuation = self.punctuation_width(engine);
        answer
    }
}

impl Session {
    fn can_customize(&self, item: &Item) -> bool {
        !self.letters.starts_with([';', '；'])
            && self.parts.is_none()
            && !self.shifted
            && item.source != Source::Date
            && item.consumed == self.letters.len()
            && item.key == self.letters
            && crate::preferences::valid_entry(&item.key, &item.base)
    }

    /// Change the preference for a zero-based position on the displayed
    /// page. Refresh the preedit in place without committing or learning it.
    pub fn set_preference(
        &mut self,
        engine: &mut Engine,
        index: usize,
        action: &str,
    ) -> Result<Answer, String> {
        if self.mode(engine) != ModeShown::Mixed
            || self.only(engine).is_some()
            || self.page_len != Self::page_size(engine)
            || index >= self.page_len
        {
            return Err("candidate is unavailable".into());
        }
        let item = self
            .menu
            .get(self.page * self.page_len + index)
            .filter(|item| self.can_customize(item))
            .ok_or("candidate cannot be customized")?;
        let text = engine.learning().preferences.spelling(item);
        engine
            .learning_mut()
            .set_preference(&item.key, text, &item.base, action)?;
        self.recompute(engine);
        Ok(self.answer(
            engine,
            Effect {
                handled: true,
                ..Effect::default()
            },
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shift_accounts_for_edits_in_unicode_scalars_before_trimming() {
        let prefix = "字".repeat(63);
        let before = format!("A{prefix}𠀋");
        let mut edit = Effect {
            delete_before: 1,
            ..Effect::default()
        };
        let deleted = ShiftContext::after_press(&before, &edit);
        assert!(deleted.matches(&format!("A{prefix}")));
        assert!(!deleted.matches(&before));

        edit.commit = "🌸".into();
        let replaced = ShiftContext::after_press(&before, &edit);
        assert!(replaced.matches(&format!("A{prefix}🌸")));
        assert!(replaced.matches(&format!("{prefix}🌸")));
        assert!(!replaced.matches(&before));
    }

    #[test]
    fn two_english_words_are_seen() {
        assert!(two_english_words("It is"));
        assert!(two_english_words("It is "));
        assert!(two_english_words("我 don't know"));
        assert!(two_english_words("我don't know"));
        assert!(two_english_words("これはthe email "));
        assert!(two_english_words("例：Thank you. "));
        assert!(!two_english_words("send 個email "));
        assert!(!two_english_words("send個 email "));
        assert!(!two_english_words("我email "));
        assert!(!two_english_words("send"));
        assert!(!two_english_words("send 個"));
        assert!(!two_english_words("It is  "));
        assert!(!two_english_words("It\nis"));
        assert!(two_english_words("is, a"));
        assert!(two_english_words("Thank you. "));
        assert!(two_english_words("Oh hello, "));
        assert!(!two_english_words("Hello, "));
        assert!(two_english_words("he said \"yes\""));
        assert!(!two_english_words("Hi. "));
        assert!(!two_english_words("Thank you。"));
        assert!(!two_english_words("send 個, email"));
        assert!(!two_english_words(""));
    }

    #[test]
    fn what_is_before_chinese() {
        assert_eq!(chinese_before(""), Some(Before::Start));
        assert_eq!(chinese_before("好。"), Some(Before::Start));
        assert_eq!(chinese_before("他說：「好。」 "), Some(Before::Start));
        assert_eq!(chinese_before("第一行\n"), Some(Before::Start));
        assert_eq!(chinese_before("我"), Some(Before::Char('我')));
        assert_eq!(chinese_before("我，"), None);
        assert_eq!(chinese_before("hello"), None);
    }

    #[test]
    fn the_answer_names_the_one_reading() {
        let mut answer = Answer {
            handled: true,
            delete_before: 0,
            commit: String::new(),
            preedit: None,
            candidates: Vec::new(),
            highlighted: None,
            page: 0,
            page_count: 0,
            mode: ModeShown::Mixed,
            punctuation: Punctuation::Half,
            auto_punctuation: false,
            wake_ms: None,
            only: Some(Reading::Quick),
            input: Some("hi".to_owned()),
        };
        assert!(answer.to_json().contains(r#""only":"quick""#));
        assert!(answer.to_json().contains(r#""input":"hi""#));
        answer.only = None;
        answer.input = None;
        assert!(!answer.to_json().contains("only"));
        assert!(!answer.to_json().contains("input"));
    }

    #[test]
    fn sentences_start_after_a_mark_and_a_space() {
        assert!(sentence_start("", true));
        assert!(!sentence_start("", false));
        assert!(sentence_start("ok\n", true));
        assert!(sentence_start("Done. ", false));
        assert!(sentence_start("Really?  ", false));
        assert!(sentence_start("He said \"no.\" ", false));
        assert!(!sentence_start("Done.", false));
        assert!(!sentence_start("fruit, e.g. ", false));
        assert!(!sentence_start("apples etc. ", false));
        assert!(!sentence_start("J. ", false));
        assert!(!sentence_start("hello ", false));
        assert!(!sentence_start("你好 ", false));
    }
}
