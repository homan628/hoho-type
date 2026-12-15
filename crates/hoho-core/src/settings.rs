//! The user's settings: one JSON object, kept in the user's directory.

use std::io;
use std::path::Path;

use serde_json::{Map, Value};

use crate::kind::{Language, Reading};

/// The version of the settings file `save` writes.
pub const FILE_VERSION: u64 = 2;
/// The key in the settings file that holds its version.
const VERSION_KEY: &str = "version";

/// Supplemental language and proper-name lists in display order.
pub const EXTRA_LANGUAGES: [&str; 8] = ["de", "fr", "es", "it", "ko", "brands", "people", "places"];

/// Whether punctuation is typed half-width or full-width.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Punctuation {
    /// `,` and `.` as typed.
    Half,
    /// `，` and `。`.
    Full,
}

impl Punctuation {
    /// The name used in JSON: `"half"` or `"full"`.
    pub fn name(self) -> &'static str {
        match self {
            Punctuation::Half => "half",
            Punctuation::Full => "full",
        }
    }

    /// The width named `name` in JSON.
    pub fn from_name(name: &str) -> Option<Punctuation> {
        match name {
            "half" => Some(Punctuation::Half),
            "full" => Some(Punctuation::Full),
            _ => None,
        }
    }

    /// The other width.
    pub fn toggled(self) -> Punctuation {
        match self {
            Punctuation::Half => Punctuation::Full,
            Punctuation::Full => Punctuation::Half,
        }
    }
}

/// The character forms of Chinese output.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Script {
    /// Traditional characters as Hong Kong writes them.
    Traditional,
    /// Traditional Chinese with Taiwan vocabulary.
    Taiwan,
    /// Simplified characters.
    Simplified,
}

/// Which keys turn the pages of the menu, besides two of the arrows and
/// Page Up and Page Down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageKeys {
    /// `[` and `]`; `-` after letters is the Japanese long vowel `ー`.
    Brackets,
    /// `-` and `=`; the long vowel cannot be typed.
    MinusEqual,
}

/// How the menu is laid out, which decides what the arrows do in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuArrangement {
    /// One candidate under another: ↑ and ↓ move the highlight, ← and →
    /// turn the page.
    Vertical,
    /// Candidates side by side: ← and → move the highlight, ↑ and ↓ turn
    /// the page.
    Horizontal,
}

/// How a space between two English words is added in mixed typing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnglishSpace {
    /// The space is committed with the English word; it is removed again
    /// when a mark, Chinese, Japanese or Return comes next.
    Auto,
    /// After an English word a space waits in the text being typed, seen at
    /// once; it is committed when another English word follows.
    Shown,
    /// The space is committed when the next English word is.
    Delayed,
    /// No space is added.
    Off,
}

/// How the user's main way of typing Chinese is found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Primary {
    /// From what the user commits.
    Auto,
    /// Always this one.
    Fixed(Reading),
}

/// Where translations of a candidate are shown. Chinese translations of
/// Japanese words are shown whenever translations are: Chinese is what
/// the user writes most.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Translation {
    /// Only targets enabled for input.
    Follow,
    /// Explicit lookup only.
    Manual,
    /// Into every other language, after the other candidates.
    Auto,
    /// Not into Japanese: English (and Chinese), after the other candidates.
    English,
    /// Not into English: Japanese (and Chinese), after the other candidates.
    Japanese,
    /// Never.
    Off,
}

impl Translation {
    /// Whether translations into `language` are shown.
    pub fn shows(self, language: Language) -> bool {
        match self {
            Translation::Auto | Translation::Follow => true,
            Translation::Manual => false,
            Translation::English => matches!(language, Language::Chinese | Language::English),
            Translation::Japanese => matches!(language, Language::Chinese | Language::Japanese),
            Translation::Off => false,
        }
    }
}

/// Tone-sensitive language used when Shift+Space opens a single character.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Homophones {
    /// Leave Shift+Space unchanged.
    Off,
    /// Cantonese, matching Jyutping with tone.
    Jyutping,
    /// Mandarin, matching Pinyin with tone.
    Pinyin,
}

/// Shape codes beside candidates obtained using other methods.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CodeHint {
    /// Hide shape codes.
    Off,
    /// Quick only.
    Quick,
    /// Cangjie only.
    Cangjie,
    /// Show both when applicable.
    Both,
}

/// Everything the user can set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    /// Recognize identifiers, model numbers and times.
    pub smart_alphanumeric: bool,
    /// Keep low-confidence alternatives off the first page.
    pub compact_candidates: bool,
    /// Offer conservative corrections for typing errors.
    pub typo_correction: bool,
    /// Accept alternate Cantonese spellings.
    pub fuzzy_jyutping: bool,
    /// Accept alternate Mandarin spellings.
    pub fuzzy_pinyin: bool,
    /// Pair opening brackets and quotation marks.
    pub paired_punctuation: bool,
    /// Expand semicolon shortcuts in mixed typing.
    pub quick_phrases: bool,

    /// Homophone search shortcut; independent of the enabled input methods.
    pub homophones: Homophones,
    /// Code hints in visible candidate rows.
    pub code_hint: CodeHint,
    /// Half-width or full-width punctuation in mixed typing. Default: half.
    pub punctuation: Punctuation,
    /// Choose punctuation according to the current word or preceding text.
    pub auto_punctuation: bool,
    /// Use 、 instead of ， for Han text with no language evidence.
    pub prefer_japanese_comma: bool,
    /// Optional supplementary dictionaries and Korean composition.
    pub extra_languages: Vec<String>,
    /// Character forms of Chinese output. Default: traditional.
    pub script: Script,
    /// A candidate chosen this many times in a row under the same letters
    /// is fixed in the first place; 0 turns this off. Default: 3.
    pub pin_after: u32,
    /// Chosen this many more times in a row after `pin_after`, a candidate
    /// is locked in the first place: another then needs as long a run to
    /// take its place. 0 to 1000; 0 never locks. Default: 3.
    pub lock_after: u32,
    /// The keys that turn pages. Default: brackets.
    pub page_keys: PageKeys,
    /// How the shell lays out the menu; the arrows follow it. The shell
    /// keeps this in step with its own setting. Default: vertical.
    pub menu_arrangement: MenuArrangement,
    /// Whether the text being typed shows the highlighted candidate in
    /// place of the letters, which the menu then shows. Default: on.
    pub inline_candidate: bool,
    /// Prefer English after two English words or a word typed with Shift.
    pub english_context_order: bool,
    /// Prefer Japanese after kana or a recent Japanese selection.
    pub japanese_context_order: bool,
    /// Whether the first English word of a sentence gets a capital.
    /// Default: on.
    pub english_auto_capital: bool,
    /// Whether the start of a line counts as the start of a sentence.
    /// Default: on.
    pub capital_at_line_start: bool,
    /// How the space between two English words is added. Default: auto.
    pub english_space: EnglishSpace,
    /// Whether, in apps that act on a key before the text changes asked
    /// for with it (Chrome and other Chromium browsers), the space after an
    /// English word waits for the next English word whatever
    /// `english_space` says, so that Return never sends it. Default: on.
    pub browser_space_later: bool,
    /// Whether a space also goes between Chinese or Japanese and an English
    /// word. Default: off.
    pub chinese_english_space: bool,
    /// Whether Backspace right after a commit takes it back and brings the
    /// letters and the menu back. Default: off (Backspace deletes as usual).
    pub backspace_takes_back: bool,
    /// The main way of typing Chinese. Default: found automatically.
    pub primary: Primary,
    /// Which readings take part in mixed typing, by [`Reading::index`].
    /// Default: all.
    pub readings: [bool; Reading::ALL.len()],
    /// Where translations are shown. Default: after the other candidates.
    pub translation: Translation,
    /// Candidates per page, 1 to 9. Default: 9.
    pub page_size: usize,
    /// Minutes east of UTC, for `date` and `now`. Default: 480 (Hong Kong).
    pub utc_offset_minutes: i32,
    /// Whether a Japanese number read from kana is written in kanji first.
    /// Default: on.
    pub japanese_kanji_numbers: bool,
    /// A left Shift gesture. Nothing by default. Can toggle English on
    /// one or two taps, or advance the cycle on one tap.
    pub left_shift: ShiftAction,
    /// A right Shift gesture. Nothing by default. Can toggle English on
    /// two taps or advance the cycle on one tap.
    pub right_shift: ShiftAction,
    /// The ways of typing a Shift key set to `Next` goes through, in order:
    /// two or more, none twice. Default: mixed, straight.
    pub shift_cycle: Vec<TypingMode>,
    /// The longest a Shift key may stay down, in milliseconds, for the
    /// press to count as Shift pressed alone. Default: 300.
    pub shift_tap_ms: u32,
    /// A whole English word or Japanese word goes before the words of the
    /// main way of typing when it is this many nats more likely than the
    /// best of them. 0 to 100; costs never differ by 100. Default: 1.
    pub overtake_margin: u32,
    /// With a whole Japanese word for the letters, Japanese sentences
    /// composed from them are left out when they are this many nats less
    /// likely than the word. 0 to 100. Default: 5.
    pub japanese_sentence_margin: u32,
    /// Japanese completions are left out when they are this many nats less
    /// likely than the best whole Japanese word, or without one than the
    /// best completion. 0 to 100. Default: 5.
    pub japanese_completion_margin: u32,
    /// Whether commits are learned. Off keeps what was learned and uses it,
    /// but adds nothing. Default: on.
    pub learning: bool,
    /// Bundle identifiers of the apps in which nothing is learned, at most
    /// [`MAX_NO_LEARNING_APPS`]. Default: [`DEFAULT_NO_LEARNING_APPS`], the
    /// password managers.
    pub no_learning_apps: Vec<String>,
}

/// What a Shift key pressed alone does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShiftAction {
    /// Nothing of its own.
    None,
    /// Toggle between mixed input and direct English on release.
    Own,
    /// Two consecutive taps on this side toggle English.
    DoubleEnglish,
    /// The next way of typing of `shift_cycle`.
    Next,
}

impl ShiftAction {
    /// The name in JSON. Both Shift keys support "english".
    pub fn name(self, own: &'static str) -> &'static str {
        match self {
            ShiftAction::None => "none",
            ShiftAction::Own => own,
            ShiftAction::DoubleEnglish => "double_english",
            ShiftAction::Next => "next",
        }
    }

    fn from_name(name: &str, own: Option<&str>) -> Option<ShiftAction> {
        match name {
            "none" => Some(ShiftAction::None),
            "next" => Some(ShiftAction::Next),
            "double_english" => Some(ShiftAction::DoubleEnglish),
            _ if own == Some(name) => Some(ShiftAction::Own),
            _ => None,
        }
    }
}

/// A way of typing a Shift key pressed alone can go to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TypingMode {
    /// Every reading in one menu.
    Mixed,
    /// One reading only.
    Quick,
    Cangjie,
    Jyutping,
    Pinyin,
    /// Letters straight to the app.
    Direct,
}

impl TypingMode {
    pub const ALL: [TypingMode; 6] = [
        TypingMode::Mixed,
        TypingMode::Quick,
        TypingMode::Cangjie,
        TypingMode::Jyutping,
        TypingMode::Pinyin,
        TypingMode::Direct,
    ];

    pub fn name(self) -> &'static str {
        match self {
            TypingMode::Mixed => "mixed",
            TypingMode::Quick => "quick",
            TypingMode::Cangjie => "cangjie",
            TypingMode::Jyutping => "jyutping",
            TypingMode::Pinyin => "pinyin",
            TypingMode::Direct => "direct",
        }
    }

    pub fn from_name(name: &str) -> Option<TypingMode> {
        TypingMode::ALL.into_iter().find(|m| m.name() == name)
    }

    /// The one reading this way of typing uses, when it uses one only.
    pub fn only(self) -> Option<Reading> {
        match self {
            TypingMode::Quick => Some(Reading::Quick),
            TypingMode::Cangjie => Some(Reading::Cangjie),
            TypingMode::Jyutping => Some(Reading::Jyutping),
            TypingMode::Pinyin => Some(Reading::Pinyin),
            _ => None,
        }
    }

    /// The way of typing that uses only `reading`.
    pub fn of_only(reading: Reading) -> Option<TypingMode> {
        TypingMode::ALL
            .into_iter()
            .find(|m| m.only() == Some(reading))
    }
}

/// The apps in which nothing is learned unless the user changes it:
/// password managers.
pub const DEFAULT_NO_LEARNING_APPS: [&str; 5] = [
    "com.1password.1password",
    "com.agilebits.onepassword7",
    "com.bitwarden.desktop",
    "com.apple.Passwords",
    "com.apple.keychainaccess",
];

/// The most apps `no_learning_apps` takes.
pub const MAX_NO_LEARNING_APPS: usize = 200;

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            smart_alphanumeric: true,
            compact_candidates: true,
            typo_correction: true,
            fuzzy_jyutping: false,
            fuzzy_pinyin: false,
            paired_punctuation: false,
            quick_phrases: true,
            punctuation: Punctuation::Half,
            auto_punctuation: false,
            prefer_japanese_comma: false,
            homophones: Homophones::Jyutping,
            code_hint: CodeHint::Quick,
            extra_languages: ["brands", "people", "places"].map(String::from).into(),
            script: Script::Traditional,
            pin_after: 3,
            lock_after: 3,
            page_keys: PageKeys::Brackets,
            menu_arrangement: MenuArrangement::Vertical,
            inline_candidate: true,
            english_context_order: true,
            japanese_context_order: true,
            english_auto_capital: true,
            capital_at_line_start: true,
            english_space: EnglishSpace::Auto,
            browser_space_later: true,
            chinese_english_space: false,
            backspace_takes_back: false,
            primary: Primary::Auto,
            readings: [true; Reading::ALL.len()],
            translation: Translation::Follow,
            page_size: 9,
            utc_offset_minutes: 480,
            japanese_kanji_numbers: true,
            left_shift: ShiftAction::None,
            right_shift: ShiftAction::None,
            shift_cycle: vec![TypingMode::Mixed, TypingMode::Direct],
            shift_tap_ms: 300,
            overtake_margin: 1,
            japanese_sentence_margin: 5,
            japanese_completion_margin: 5,
            learning: true,
            no_learning_apps: DEFAULT_NO_LEARNING_APPS.map(str::to_owned).to_vec(),
        }
    }
}

fn primary_name(primary: Primary) -> &'static str {
    match primary {
        Primary::Auto => "auto",
        Primary::Fixed(reading) => reading.name(),
    }
}

impl Settings {
    /// Whether a reading takes part in mixed typing.
    pub fn reading_enabled(&self, reading: Reading) -> bool {
        self.readings[reading.index()]
    }

    /// The settings as a JSON object.
    pub fn to_json(&self) -> Value {
        let mut readings = Map::new();
        for reading in Reading::ALL {
            readings.insert(
                reading.name().to_owned(),
                Value::Bool(self.reading_enabled(reading)),
            );
        }
        let mut map = Map::new();
        map.insert(
            "smart_alphanumeric".into(),
            Value::Bool(self.smart_alphanumeric),
        );
        map.insert(
            "compact_candidates".into(),
            Value::Bool(self.compact_candidates),
        );
        map.insert("typo_correction".into(), Value::Bool(self.typo_correction));
        map.insert("fuzzy_jyutping".into(), Value::Bool(self.fuzzy_jyutping));
        map.insert("fuzzy_pinyin".into(), Value::Bool(self.fuzzy_pinyin));
        map.insert(
            "paired_punctuation".into(),
            Value::Bool(self.paired_punctuation),
        );
        map.insert("quick_phrases".into(), Value::Bool(self.quick_phrases));

        let text = |s: &str| Value::String(s.to_owned());
        map.insert(
            "homophones".into(),
            text(match self.homophones {
                Homophones::Off => "off",
                Homophones::Jyutping => "jyutping",
                Homophones::Pinyin => "pinyin",
            }),
        );
        map.insert(
            "code_hint".into(),
            text(match self.code_hint {
                CodeHint::Off => "off",
                CodeHint::Quick => "quick",
                CodeHint::Cangjie => "cangjie",
                CodeHint::Both => "both",
            }),
        );
        map.insert("punctuation".into(), text(self.punctuation.name()));
        map.insert(
            "auto_punctuation".into(),
            Value::Bool(self.auto_punctuation),
        );
        map.insert(
            "prefer_japanese_comma".into(),
            Value::Bool(self.prefer_japanese_comma),
        );
        map.insert(
            "extra_languages".into(),
            Value::Array(self.extra_languages.iter().map(|s| text(s)).collect()),
        );
        map.insert(
            "script".into(),
            text(match self.script {
                Script::Traditional => "traditional",
                Script::Taiwan => "taiwan",
                Script::Simplified => "simplified",
            }),
        );
        map.insert("pin_after".into(), Value::from(self.pin_after));
        map.insert("lock_after".into(), Value::from(self.lock_after));
        map.insert(
            "page_keys".into(),
            text(match self.page_keys {
                PageKeys::Brackets => "brackets",
                PageKeys::MinusEqual => "minus_equal",
            }),
        );
        map.insert(
            "menu_arrangement".into(),
            text(match self.menu_arrangement {
                MenuArrangement::Vertical => "vertical",
                MenuArrangement::Horizontal => "horizontal",
            }),
        );
        map.insert(
            "inline_candidate".into(),
            Value::Bool(self.inline_candidate),
        );
        map.insert(
            "english_context_order".into(),
            Value::Bool(self.english_context_order),
        );
        map.insert(
            "japanese_context_order".into(),
            Value::Bool(self.japanese_context_order),
        );
        map.insert(
            "english_auto_capital".into(),
            Value::Bool(self.english_auto_capital),
        );
        map.insert(
            "capital_at_line_start".into(),
            Value::Bool(self.capital_at_line_start),
        );
        map.insert(
            "english_space".into(),
            text(match self.english_space {
                EnglishSpace::Auto => "auto",
                EnglishSpace::Shown => "shown",
                EnglishSpace::Delayed => "delayed",
                EnglishSpace::Off => "off",
            }),
        );
        map.insert(
            "browser_space_later".into(),
            Value::Bool(self.browser_space_later),
        );
        map.insert(
            "chinese_english_space".into(),
            Value::Bool(self.chinese_english_space),
        );
        map.insert(
            "backspace_takes_back".into(),
            Value::Bool(self.backspace_takes_back),
        );
        map.insert("primary".into(), text(primary_name(self.primary)));
        map.insert("readings".into(), Value::Object(readings));
        map.insert(
            "translation".into(),
            text(match self.translation {
                Translation::Auto => "auto",
                Translation::Follow => "follow",
                Translation::Manual => "manual",
                Translation::English => "english",
                Translation::Japanese => "japanese",
                Translation::Off => "off",
            }),
        );
        map.insert("page_size".into(), Value::from(self.page_size as u64));
        map.insert(
            "utc_offset_minutes".into(),
            Value::from(self.utc_offset_minutes),
        );
        map.insert(
            "japanese_numbers".into(),
            text(if self.japanese_kanji_numbers {
                "kanji"
            } else {
                "digits"
            }),
        );
        map.insert("left_shift".into(), text(self.left_shift.name("english")));
        map.insert("right_shift".into(), text(self.right_shift.name("english")));
        map.insert(
            "shift_cycle".into(),
            Value::Array(self.shift_cycle.iter().map(|m| text(m.name())).collect()),
        );
        map.insert("shift_tap_ms".into(), Value::from(self.shift_tap_ms));
        map.insert("overtake_margin".into(), Value::from(self.overtake_margin));
        map.insert(
            "japanese_sentence_margin".into(),
            Value::from(self.japanese_sentence_margin),
        );
        map.insert(
            "japanese_completion_margin".into(),
            Value::from(self.japanese_completion_margin),
        );
        map.insert("learning".into(), Value::Bool(self.learning));
        map.insert(
            "no_learning_apps".into(),
            Value::Array(self.no_learning_apps.iter().map(|id| text(id)).collect()),
        );
        Value::Object(map)
    }

    /// Changes the settings named in `json`, an object. Nothing changes
    /// when a key is unknown or a value is not accepted; the error names it.
    /// Keys that only report (`primary_detected`) are ignored.
    pub fn apply_json(&mut self, json: &Value) -> Result<(), String> {
        let Value::Object(map) = json else {
            return Err("settings must be a JSON object".to_owned());
        };
        let mut next = self.clone();
        for (key, value) in map {
            let bad = || format!("{key}: value not accepted");
            let flag = || value.as_bool().ok_or_else(bad);
            let word = || value.as_str().ok_or_else(bad);
            match key.as_str() {
                "smart_alphanumeric" => next.smart_alphanumeric = flag()?,
                "compact_candidates" => next.compact_candidates = flag()?,
                "typo_correction" => next.typo_correction = flag()?,
                "fuzzy_jyutping" => next.fuzzy_jyutping = flag()?,
                "fuzzy_pinyin" => next.fuzzy_pinyin = flag()?,
                "paired_punctuation" => next.paired_punctuation = flag()?,
                "quick_phrases" => next.quick_phrases = flag()?,

                "homophones" => {
                    next.homophones = match word()? {
                        "off" => Homophones::Off,
                        "jyutping" => Homophones::Jyutping,
                        "pinyin" => Homophones::Pinyin,
                        _ => return Err(bad()),
                    }
                }
                "code_hint" => {
                    next.code_hint = match word()? {
                        "off" => CodeHint::Off,
                        "quick" => CodeHint::Quick,
                        "cangjie" => CodeHint::Cangjie,
                        "both" => CodeHint::Both,
                        _ => return Err(bad()),
                    }
                }
                "auto_punctuation" => next.auto_punctuation = flag()?,
                "prefer_japanese_comma" => next.prefer_japanese_comma = flag()?,
                "extra_languages" => {
                    let names = value.as_array().ok_or_else(bad)?;
                    next.extra_languages.clear();
                    for name in names {
                        let name = name
                            .as_str()
                            .filter(|n| EXTRA_LANGUAGES.contains(n))
                            .ok_or_else(bad)?;
                        if !next.extra_languages.iter().any(|n| n == name) {
                            next.extra_languages.push(name.to_owned());
                        }
                    }
                }
                "punctuation" => {
                    next.punctuation = Punctuation::from_name(word()?).ok_or_else(bad)?;
                }
                "script" => {
                    next.script = match word()? {
                        "traditional" => Script::Traditional,
                        "taiwan" => Script::Taiwan,
                        "simplified" => Script::Simplified,
                        _ => return Err(bad()),
                    }
                }
                "pin_after" => {
                    let n = value.as_u64().filter(|n| *n <= 1000).ok_or_else(bad)?;
                    next.pin_after = n as u32;
                }
                "lock_after" => {
                    let n = value.as_u64().filter(|n| *n <= 1000).ok_or_else(bad)?;
                    next.lock_after = n as u32;
                }
                "page_keys" => {
                    next.page_keys = match word()? {
                        "brackets" => PageKeys::Brackets,
                        "minus_equal" => PageKeys::MinusEqual,
                        _ => return Err(bad()),
                    }
                }
                "menu_arrangement" => {
                    next.menu_arrangement = match word()? {
                        "vertical" => MenuArrangement::Vertical,
                        "horizontal" => MenuArrangement::Horizontal,
                        _ => return Err(bad()),
                    }
                }
                "inline_candidate" => next.inline_candidate = flag()?,
                // Older profiles have a single switch. Explicit language
                // choices win even if the JSON keys are reordered.
                "context_order" => {
                    let enabled = flag()?;
                    if !map.contains_key("english_context_order") {
                        next.english_context_order = enabled;
                    }
                    if !map.contains_key("japanese_context_order") {
                        next.japanese_context_order = enabled;
                    }
                }
                "english_context_order" => next.english_context_order = flag()?,
                "japanese_context_order" => next.japanese_context_order = flag()?,
                "english_auto_capital" => next.english_auto_capital = flag()?,
                "capital_at_line_start" => next.capital_at_line_start = flag()?,
                "english_space" => {
                    next.english_space = match word()? {
                        "auto" => EnglishSpace::Auto,
                        "shown" => EnglishSpace::Shown,
                        "delayed" => EnglishSpace::Delayed,
                        "off" => EnglishSpace::Off,
                        _ => return Err(bad()),
                    }
                }
                // The older name, still read from settings files.
                "english_auto_space" => {
                    next.english_space = if flag()? {
                        EnglishSpace::Shown
                    } else {
                        EnglishSpace::Off
                    };
                }
                "browser_space_later" => next.browser_space_later = flag()?,
                "chinese_english_space" => next.chinese_english_space = flag()?,
                "backspace_takes_back" => next.backspace_takes_back = flag()?,
                "learning" => next.learning = flag()?,
                "no_learning_apps" => {
                    let list = value.as_array().ok_or_else(bad)?;
                    if list.len() > MAX_NO_LEARNING_APPS {
                        return Err(bad());
                    }
                    let mut apps: Vec<String> = Vec::new();
                    for id in list {
                        let id = id.as_str().map(str::trim).ok_or_else(bad)?;
                        if id.is_empty() || id.len() > 255 {
                            return Err(bad());
                        }
                        if !apps.iter().any(|a| a == id) {
                            apps.push(id.to_owned());
                        }
                    }
                    next.no_learning_apps = apps;
                }
                "left_shift" => {
                    next.left_shift =
                        ShiftAction::from_name(word()?, Some("english")).ok_or_else(bad)?;
                }
                "right_shift" => {
                    next.right_shift =
                        ShiftAction::from_name(word()?, Some("english")).ok_or_else(bad)?;
                }
                "shift_cycle" => {
                    let list = value.as_array().ok_or_else(bad)?;
                    let mut modes: Vec<TypingMode> = Vec::new();
                    for name in list {
                        let mode = name
                            .as_str()
                            .and_then(TypingMode::from_name)
                            .ok_or_else(bad)?;
                        if modes.contains(&mode) {
                            return Err(bad());
                        }
                        modes.push(mode);
                    }
                    if modes.len() < 2 {
                        return Err(bad());
                    }
                    next.shift_cycle = modes;
                }
                "primary" => {
                    let name = word()?;
                    next.primary = if name == "auto" {
                        Primary::Auto
                    } else {
                        let reading = Reading::from_name(name)
                            .filter(|r| Reading::CHINESE_METHODS.contains(r))
                            .ok_or_else(bad)?;
                        Primary::Fixed(reading)
                    };
                }
                "readings" => {
                    let Value::Object(readings) = value else {
                        return Err(bad());
                    };
                    for (name, on) in readings {
                        let reading =
                            Reading::from_name(name).ok_or_else(|| format!("readings.{name}"))?;
                        next.readings[reading.index()] =
                            on.as_bool().ok_or_else(|| format!("readings.{name}"))?;
                    }
                }
                "translation" => {
                    next.translation = match word()? {
                        "auto" => Translation::Auto,
                        "follow" => Translation::Follow,
                        "manual" => Translation::Manual,
                        "english" => Translation::English,
                        "japanese" => Translation::Japanese,
                        "off" => Translation::Off,
                        _ => return Err(bad()),
                    }
                }
                "page_size" => {
                    let n = value
                        .as_u64()
                        .filter(|n| (1..=9).contains(n))
                        .ok_or_else(bad)?;
                    next.page_size = n as usize;
                }
                "utc_offset_minutes" => {
                    let n = value
                        .as_i64()
                        .filter(|n| (-1440..=1440).contains(n))
                        .ok_or_else(bad)?;
                    next.utc_offset_minutes = n as i32;
                }
                "japanese_numbers" => {
                    next.japanese_kanji_numbers = match word()? {
                        "kanji" => true,
                        "digits" => false,
                        _ => return Err(bad()),
                    }
                }
                "shift_tap_ms" => {
                    let n = value
                        .as_u64()
                        .filter(|n| (50..=5000).contains(n))
                        .ok_or_else(bad)?;
                    next.shift_tap_ms = n as u32;
                }
                "overtake_margin" => {
                    let n = value.as_u64().filter(|n| *n <= 100).ok_or_else(bad)?;
                    next.overtake_margin = n as u32;
                }
                "japanese_sentence_margin" => {
                    let n = value.as_u64().filter(|n| *n <= 100).ok_or_else(bad)?;
                    next.japanese_sentence_margin = n as u32;
                }
                "japanese_completion_margin" => {
                    let n = value.as_u64().filter(|n| *n <= 100).ok_or_else(bad)?;
                    next.japanese_completion_margin = n as u32;
                }
                // Reported only; and the guesses after the caret, which are gone.
                "primary_detected" | "prediction" | "prediction_while_typing" => {}
                _ => return Err(format!("{key}: unknown setting")),
            }
        }
        *self = next;
        Ok(())
    }

    /// A missing file gives the defaults. If an existing file or its privacy
    /// settings cannot be read, keep usable settings but disable new learning.
    ///
    /// Files before [`FILE_VERSION`] 2 held every value, defaults too, so a
    /// value equal to the default of that time is taken as never chosen:
    /// `english_space` "shown" (or `english_auto_space` true) and
    /// `shift_tap_ms` 500 give the new defaults.
    pub fn load(path: &Path) -> Settings {
        Self::load_with_status(path).0
    }

    /// The engine must not save a partial profile over the original, even
    /// if a transient read error clears before the first automatic update.
    pub(crate) fn load_with_status(path: &Path) -> (Settings, bool) {
        let mut settings = Settings::default();
        let readable = settings.read_file(path).is_ok();
        if !readable {
            settings.learning = false;
        }
        (settings, readable)
    }

    fn read_file(&mut self, path: &Path) -> io::Result<()> {
        let bytes = match std::fs::read(path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound && !path.is_symlink() => return Ok(()),
            result => result?,
        };
        let Value::Object(mut map) = serde_json::from_slice::<Value>(&bytes)? else {
            return Err(io::ErrorKind::InvalidData.into());
        };
        let version = map
            .remove(VERSION_KEY)
            .and_then(|v| v.as_u64())
            .unwrap_or(1);
        if version < 2 {
            let old_defaults = [
                ("english_space", Value::from("shown")),
                ("english_auto_space", Value::Bool(true)),
                ("shift_tap_ms", Value::from(500)),
            ];
            for (key, value) in old_defaults {
                if map.get(key) == Some(&value) {
                    map.remove(key);
                }
            }
        }
        Settings::drop_removed_ways_of_typing(&mut map);
        // Apply legacy values before the regular per-key loading below.
        if let Some(Value::Bool(enabled)) = map.remove("context_order") {
            self.english_context_order = enabled;
            self.japanese_context_order = enabled;
        }
        let mut status = Ok(());
        for (key, value) in map {
            let privacy = matches!(key.as_str(), "learning" | "no_learning_apps");
            let mut one = Map::new();
            one.insert(key, value);
            if self.apply_json(&Value::Object(one)).is_err() && privacy {
                status = Err(io::ErrorKind::InvalidData.into());
            }
        }
        status
    }

    /// Typing Japanese only and typing English words only are gone: the key
    /// of the first is ignored, the right Shift that switched to it does
    /// nothing, and neither is left in the list `shift_cycle` goes through
    /// (with fewer than two ways left, the default list is used).
    fn drop_removed_ways_of_typing(map: &mut Map<String, Value>) {
        map.remove("japanese_punctuation");
        // Tab chooses a sentence part by part: translations shown only
        // after Tab are shown at the end of the menu.
        if map.get("translation").and_then(Value::as_str) == Some("tab") {
            map.insert("translation".to_owned(), Value::from("auto"));
        }
        if map.get("right_shift").and_then(Value::as_str) == Some("japanese") {
            map.insert("right_shift".to_owned(), Value::from("none"));
        }
        if let Some(Value::Array(list)) = map.get_mut("shift_cycle") {
            list.retain(|way| !matches!(way.as_str(), Some("english" | "japanese")));
            if list.len() < 2 {
                map.remove("shift_cycle");
            }
        }
    }

    /// Writes the settings file, by way of a temporary file. Only values
    /// that differ from the defaults are written, so that a default changed
    /// in a later version reaches users who never chose that value.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        // Refuse to replace a file that became unreadable after startup.
        Self::default().read_file(path)?;
        let mut changed = Map::new();
        changed.insert(VERSION_KEY.to_owned(), Value::from(FILE_VERSION));
        let defaults = Settings::default().to_json();
        if let Value::Object(map) = self.to_json() {
            for (key, value) in map {
                if defaults.get(&key) != Some(&value) {
                    changed.insert(key, value);
                }
            }
        }
        let mut text = serde_json::to_string_pretty(&Value::Object(changed))
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        text.push('\n');
        let temp = path.with_extension("json.tmp");
        std::fs::write(&temp, text)?;
        std::fs::rename(&temp, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_round_trips() {
        let mut settings = Settings::default();
        let json: Value = serde_json::from_str(
            r#"{"punctuation":"full",
                "script":"simplified","pin_after":0,"lock_after":3,
                "page_keys":"minus_equal","menu_arrangement":"horizontal","context_order":false,"inline_candidate":false,
                "english_auto_capital":false,"primary":"cangjie",
                "readings":{"pinyin":false,"japanese":false},
                "translation":"japanese","page_size":5,"utc_offset_minutes":540,
                "japanese_numbers":"digits","primary_detected":"quick",
                "overtake_margin":7,"japanese_sentence_margin":100,
                "japanese_completion_margin":0,"english_space":"delayed",
                "backspace_takes_back":true,"left_shift":"english",
                "right_shift":"next","shift_tap_ms":250,"shift_cycle":["quick","direct"],
                "prediction":false,"prediction_while_typing":true,"browser_space_later":false,
                "chinese_english_space":true,"learning":false,
                "no_learning_apps":["com.apple.Terminal"," com.apple.Terminal ","a.b"]}"#,
        )
        .unwrap();
        settings.apply_json(&json).unwrap();
        assert_eq!(settings.punctuation, Punctuation::Full);
        assert_eq!(settings.primary, Primary::Fixed(Reading::Cangjie));
        assert_eq!(settings.menu_arrangement, MenuArrangement::Horizontal);
        assert!(!settings.inline_candidate);
        assert!(!settings.reading_enabled(Reading::Pinyin));
        assert!(settings.reading_enabled(Reading::Quick));
        assert!(settings.backspace_takes_back);
        assert_eq!(settings.left_shift, ShiftAction::Own);
        assert_eq!(settings.right_shift, ShiftAction::Next);
        assert_eq!(
            settings.shift_cycle,
            [TypingMode::Quick, TypingMode::Direct]
        );
        assert!(!settings.browser_space_later && settings.chinese_english_space);
        assert!(!settings.learning);
        assert_eq!(settings.no_learning_apps, ["com.apple.Terminal", "a.b"]);
        let mut wrong = settings.clone();
        for bad in [
            r#"{"no_learning_apps":"a.b"}"#,
            r#"{"no_learning_apps":[""]}"#,
            r#"{"no_learning_apps":[1]}"#,
        ] {
            assert!(
                wrong
                    .apply_json(&serde_json::from_str(bad).unwrap())
                    .is_err(),
                "{bad}"
            );
        }
        assert_eq!(wrong, settings);
        let mut again = Settings::default();
        again.apply_json(&settings.to_json()).unwrap();
        assert_eq!(again, settings);
    }

    #[test]
    fn missing_settings_keep_defaults_but_unreadable_files_disable_learning() {
        let dir = std::env::temp_dir().join(format!("hoho-read-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        assert_eq!(Settings::load(&path), Settings::default());
        std::fs::create_dir(&path).unwrap();
        assert!(!Settings::load(&path).learning);
        std::fs::remove_dir(&path).unwrap();
        for bytes in [b"{".as_slice(), b"[]", b"null", b"\xff"] {
            std::fs::write(&path, bytes).unwrap();
            let settings = Settings::load(&path);
            assert!(!settings.learning);
            assert!(settings.save(&path).is_err());
            assert_eq!(std::fs::read(&path).unwrap(), bytes);
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn invalid_privacy_values_keep_valid_language_and_script_settings() {
        let dir = std::env::temp_dir().join(format!("hoho-privacy-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        for privacy in [
            r#""learning":"false""#,
            r#""learning":true,"no_learning_apps":[null]"#,
        ] {
            let text = format!(r#"{{"version":2,"script":"taiwan","primary":"quick",{privacy}}}"#);
            std::fs::write(&path, &text).unwrap();
            let settings = Settings::load(&path);
            assert!(!settings.learning);
            assert_eq!(settings.script, Script::Taiwan);
            assert_eq!(settings.primary, Primary::Fixed(Reading::Quick));
            assert!(settings.save(&path).is_err());
            assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
        }
        std::fs::write(&path, r#"{"version":2,"unknown":true,"learning":true}"#).unwrap();
        let settings = Settings::load(&path);
        assert!(settings.learning);
        settings.save(&path).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn only_changed_values_are_saved_and_old_defaults_give_way() {
        let dir = std::env::temp_dir().join(format!("hoho-settings-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        // A file of the first version held every value, the defaults of
        // that time too.
        std::fs::write(
            &path,
            r#"{"english_space":"shown","shift_tap_ms":500,"punctuation":"full"}"#,
        )
        .unwrap();
        let settings = Settings::load(&path);
        assert_eq!(settings.english_space, EnglishSpace::Auto);
        assert_eq!(settings.shift_tap_ms, 300);
        assert_eq!(settings.punctuation, Punctuation::Full);
        settings.save(&path).unwrap();
        let saved: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(
            saved,
            serde_json::json!({"version": 2, "punctuation": "full"})
        );
        // From version 2 a value written is one the user chose.
        let mut chosen = settings.clone();
        chosen.english_space = EnglishSpace::Shown;
        chosen.shift_tap_ms = 500;
        chosen.save(&path).unwrap();
        assert_eq!(Settings::load(&path), chosen);
        // Other values of an old file are kept.
        std::fs::write(&path, r#"{"english_space":"delayed","shift_tap_ms":800}"#).unwrap();
        let settings = Settings::load(&path);
        assert_eq!(settings.english_space, EnglishSpace::Delayed);
        assert_eq!(settings.shift_tap_ms, 800);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn context_preferences_migrate_and_save_independently() {
        let dir = std::env::temp_dir().join(format!("hoho-context-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        std::fs::write(&path, r#"{"context_order":false,"version":2}"#).unwrap();
        let mut settings = Settings::load(&path);
        assert!(!settings.english_context_order && !settings.japanese_context_order);
        settings
            .apply_json(&serde_json::json!({"japanese_context_order":true}))
            .unwrap();
        settings.save(&path).unwrap();
        assert_eq!(Settings::load(&path), settings);
        assert!(!settings.english_context_order && settings.japanese_context_order);
        let mixed = serde_json::json!({"context_order":false, "english_context_order":true});
        settings.apply_json(&mixed).unwrap();
        assert!(settings.english_context_order && !settings.japanese_context_order);
        std::fs::write(&path, mixed.to_string()).unwrap();
        assert_eq!(Settings::load(&path), settings);
        std::fs::remove_file(&path).unwrap();
        std::fs::remove_dir(&dir).unwrap();
    }

    #[test]
    fn the_removed_ways_of_typing_are_dropped_from_an_old_file() {
        let dir = std::env::temp_dir().join(format!("hoho-removed-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        let load = |text: &str| {
            std::fs::write(&path, text).unwrap();
            Settings::load(&path)
        };
        let settings = load(
            r#"{"version":2,"japanese_punctuation":"half","right_shift":"japanese",
                "left_shift":"english","punctuation":"full","translation":"tab",
                "shift_cycle":["mixed","english","quick","japanese","direct"]}"#,
        );
        assert_eq!(settings.right_shift, ShiftAction::None);
        assert_eq!(settings.left_shift, ShiftAction::Own);
        assert_eq!(settings.punctuation, Punctuation::Full);
        assert_eq!(settings.translation, Translation::Auto);
        assert_eq!(
            settings.shift_cycle,
            [TypingMode::Mixed, TypingMode::Quick, TypingMode::Direct]
        );
        // Fewer than two left: the default list.
        for cycle in [
            r#"["english","japanese"]"#,
            r#"["mixed","english"]"#,
            r#"["japanese","direct","english"]"#,
        ] {
            let settings = load(&format!(r#"{{"version":2,"shift_cycle":{cycle}}}"#));
            assert_eq!(
                settings.shift_cycle,
                Settings::default().shift_cycle,
                "{cycle}"
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_older_name_of_the_english_space_is_read() {
        let mut settings = Settings::default();
        let off: Value = serde_json::from_str(r#"{"english_auto_space":false}"#).unwrap();
        settings.apply_json(&off).unwrap();
        assert_eq!(settings.english_space, EnglishSpace::Off);
        let on: Value = serde_json::from_str(r#"{"english_auto_space":true}"#).unwrap();
        settings.apply_json(&on).unwrap();
        assert_eq!(settings.english_space, EnglishSpace::Shown);
    }

    #[test]
    fn a_bad_value_changes_nothing() {
        let mut settings = Settings::default();
        for bad in [
            r#"{"punctuation":"wide"}"#,
            r#"{"japanese_punctuation":"full"}"#,
            r#"{"page_size":0}"#,
            r#"{"page_size":10}"#,
            r#"{"primary":"english"}"#,
            r#"{"readings":{"klingon":true}}"#,
            r#"{"context_order":"yes"}"#,
            r#"{"english_context_order":1}"#,
            r#"{"japanese_context_order":null}"#,
            r#"{"nope":1}"#,
            r#"{"overtake_margin":101}"#,
            r#"{"overtake_margin":-1}"#,
            r#"{"japanese_sentence_margin":2.5}"#,
            r#"{"japanese_completion_margin":101}"#,
            r#"{"english_space":true}"#,
            r#"{"english_space":"now"}"#,
            r#"{"backspace_takes_back":"yes"}"#,
            r#"{"left_shift":"japanese"}"#,
            r#"{"right_shift":"invalid"}"#,
            r#"{"right_shift":"japanese"}"#,
            r#"{"shift_cycle":["mixed","english"]}"#,
            r#"{"shift_cycle":["mixed","japanese"]}"#,
            r#"{"right_shift":true}"#,
            r#"{"shift_cycle":["mixed"]}"#,
            r#"{"shift_cycle":["mixed","mixed"]}"#,
            r#"{"shift_cycle":["mixed","korean"]}"#,
            r#"{"punctuation":"full","page_size":99}"#,
            r#"[1,2]"#,
        ] {
            let json: Value = serde_json::from_str(bad).unwrap();
            assert!(settings.apply_json(&json).is_err(), "{bad}");
            assert_eq!(settings, Settings::default(), "{bad}");
        }
    }
}
