//! What the engine learns from the user: how often each candidate was
//! chosen under each run of letters, the user's own words, Chinese
//! character context and which way of typing Chinese the user mainly uses.
//!
//! What is learned stays in memory until [`Learning::flush`] writes it to
//! `learning.tsv` in the user's directory: totals only, in a fixed order,
//! with times cut down to the day, so the file never tells what was typed
//! in which order. The file is written through a temporary one and never
//! locked; a damaged line is skipped, never an error. An older version
//! kept a line for every commit in `learning.log`; that file is folded in
//! once and removed.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::kind::Reading;

/// The file in which an older version kept a line for every commit.
pub const LEARNING_LOG_FILE: &str = "learning.log";
/// The file with the totals.
pub const LEARNING_SNAPSHOT_FILE: &str = "learning.tsv";
const LEARNING_TEMP_FILE: &str = "learning.tsv.tmp";

const SNAPSHOT_HEADER: &str = "hoho-learning\t1";
/// Times are written to the file cut down to the start of their day (UTC).
const DAY_MS: u64 = 86_400_000;
/// How many commits the windows of recent commits hold.
const WINDOW: usize = 200;
/// Fewest Chinese commits before a main way of typing is named.
const PRIMARY_MIN_COMMITS: usize = 20;
/// The share of the recent Chinese commits the main way of typing needs,
/// in percent.
const PRIMARY_SHARE_PERCENT: usize = 60;
/// Letters committed as they are become a word of the user's after this
/// many times.
pub const RAW_WORD_AFTER: u32 = 3;
/// Most words of the user's that were seen only once.
const MAX_SINGLE_WORDS: usize = 20_000;
/// Most pairs of commits in a row that were seen only once.
const MAX_SINGLE_FOLLOWS: usize = 20_000;
/// Most texts after a character, or before one, that were seen only once.
const MAX_SINGLE_CONTEXTS: usize = 40_000;

/// The bit of a reading in a set of readings.
pub fn reading_bit(reading: Reading) -> u8 {
    1 << reading.index()
}

/// One thing to remember about a commit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Record {
    /// The user chose the candidate `text` for the letters `key`.
    Pick {
        /// The letters, in lower case.
        key: String,
        /// The text of the candidate.
        text: String,
        /// The readings that give this text for these letters, as
        /// [`reading_bit`]s.
        readings: u8,
    },
    /// The user committed the letters themselves.
    Raw {
        /// The letters, in lower case.
        key: String,
        /// The letters as they were committed.
        text: String,
    },
    /// The user made `text` out of smaller pieces; `key` is all their letters.
    Word {
        /// The letters of every piece, joined.
        key: String,
        /// The texts of every piece, joined.
        text: String,
    },
    /// Legacy pair preserved for compatibility. Sessions no longer record
    /// adjacent commits as pairs.
    Follow {
        /// The text committed before.
        first: String,
        /// The text committed right after it.
        then: String,
    },
    /// The user committed `text` for the letters `key` right after the
    /// character `before` ([`CONTEXT_START`] at the start of a sentence).
    Context {
        /// The character before, or [`CONTEXT_START`].
        before: String,
        /// The letters, in lower case.
        key: String,
        /// The text committed for them.
        text: String,
    },
    /// The user committed `text` for the letters `key` right before the
    /// character `next`.
    ContextNext {
        /// The letters, in lower case.
        key: String,
        /// The character after.
        next: String,
        /// The text committed for them.
        text: String,
    },
}

/// What [`Record::Context`] has before a text at the start of a sentence.
pub const CONTEXT_START: &str = "^";

/// A candidate the user chose under some letters.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pick {
    /// The text that was chosen.
    pub text: String,
    /// How many times.
    pub count: u32,
    /// When it was last chosen, in milliseconds since 1970.
    pub time: u64,
    /// Whether the text is the letters themselves, committed as they were.
    pub raw: bool,
}

/// A word the user made out of smaller pieces.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Word {
    /// The text of the word.
    pub text: String,
    /// How many times it was made.
    pub seen: u32,
    /// When it was last made.
    pub time: u64,
}

/// A text the user committed right after another.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Follow {
    /// The text committed after.
    pub text: String,
    /// How many times.
    pub count: u32,
    /// When it last was, in milliseconds since 1970.
    pub time: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct KeyRecord {
    picks: Vec<Pick>,
    // Kept alongside actual picks so that undo restores both atomically.
    signals: BTreeMap<String, ChoiceSignal>,
    // hi → 我, 我們 and Hi each have an independent run and first choice.
    ranks: [RankState; 3],
}

/// Candidates sharing an input code compete within their own group.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(usize)]
pub enum RankGroup {
    /// One Han ideograph.
    Character,
    /// A longer expression containing Han but no kana, including 0傾.
    Phrase,
    /// Other text such as Hi or 買う.
    Other,
}

impl RankGroup {
    /// Infer from the stored text so older snapshots need no rewrite.
    pub fn of(text: &str) -> Self {
        let mut han = false;
        let mut count = 0;
        for c in text.chars() {
            match c {
                '\u{3040}'..='\u{30ff}' | '\u{31f0}'..='\u{31ff}' | '\u{ff66}'..='\u{ff9f}' => {
                    return Self::Other
                }
                '\u{3400}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{20000}'..='\u{3ffff}' => {
                    han = true
                }
                _ => {}
            }
            count += 1;
        }
        match (han, count) {
            (true, 1) => Self::Character,
            (true, _) => Self::Phrase,
            _ => Self::Other,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct RankState {
    pin: Option<String>,
    pin_time: u64,
    /// The pin is locked: a run of another text as long as the one that
    /// pinned it does not take its place.
    locked: bool,
    /// Learned by typing the same choice back to back, not by incidental
    /// uses of a common code scattered through unrelated text.
    reinforced: bool,
    streak_text: String,
    streak: u32,
}

/// A bounded extra score, in thousandths of a pick, as of a UTC day.
/// Only aggregates are persisted, never a link between the two choices.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
struct ChoiceSignal {
    score: i32,
    day: u64,
}

impl ChoiceSignal {
    const LIMIT: i32 = 16_000;

    fn at(&self, day: u64) -> i32 {
        let age = day.saturating_sub(self.day);
        if age == 0 {
            return self.score;
        }
        (f64::from(self.score) * (-((age as f64) / 30.0)).exp2()).round() as i32
    }

    fn add(&mut self, score: i32, day: u64) {
        let on = self.day.max(day);
        let other = Self { score, day };
        self.score = (self.at(on) + other.at(on)).clamp(-Self::LIMIT, Self::LIMIT);
        self.day = on;
    }
}

/// How many choices in a row fix a text in the first place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pinning {
    /// A text chosen this many times in a row is pushed to the first
    /// place; 0 never.
    pub after: u32,
    /// Chosen this many more times in a row, it is locked there: another
    /// text needs the same run to replace it. Replacing a direct run
    /// with picks interleaved with other codes takes twice as many.
    /// 0 never locks.
    pub lock_after: u32,
}

impl From<u32> for Pinning {
    fn from(after: u32) -> Pinning {
        Pinning {
            after,
            lock_after: 0,
        }
    }
}

/// What a choice did to the first place, as an older version's log wrote it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PinMark {
    None,
    Pin,
    Lock,
}

impl PinMark {
    fn of(field: Option<&str>) -> PinMark {
        match field {
            Some("pin") => PinMark::Pin,
            Some("lock") => PinMark::Lock,
            _ => PinMark::None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Recent {
    time: u64,
    readings: u8,
}

/// Only the immediately preceding uninterrupted run, in memory. Its
/// aggregate result is stored on the automatic lock, never as a history.
#[derive(Clone, Debug)]
struct Repeat {
    key: String,
    text: String,
    count: u32,
}

impl Repeat {
    fn next(previous: Option<&Self>, records: &[Record], pinning: Pinning) -> Option<Self> {
        if pinning.after == 0 || pinning.lock_after == 0 {
            return None;
        }
        // A segmented composition is one commit, not a series of deliberate picks.
        let mut choices = records
            .iter()
            .filter(|r| matches!(r, Record::Pick { .. } | Record::Raw { .. }));
        let Record::Pick { key, text, .. } = choices.next()? else {
            return None;
        };
        if choices.next().is_some() || !valid_key(key) || !valid_text(text) {
            return None;
        }
        let count = previous
            .filter(|r| r.key == *key && r.text == *text)
            .map_or(1, |r| r.count.saturating_add(1));
        Some(Self {
            key: key.clone(),
            text: text.clone(),
            count,
        })
    }
}

/// What the last commit changed, to take it back.
#[derive(Clone, Debug)]
struct Before {
    id: u64,
    repeat: Option<Repeat>,
    keys: Vec<(String, Option<KeyRecord>)>,
    words: Vec<(String, Option<Vec<Word>>)>,
    follows: Vec<(String, Option<Vec<Follow>>)>,
    contexts: Vec<(String, Option<Vec<Follow>>)>,
    recent_zh: VecDeque<Recent>,
    recent_all: VecDeque<Recent>,
}

/// The learning store.
#[derive(Clone, Debug, Default)]
pub struct Learning {
    pub(crate) preferences: crate::preferences::Preferences,
    dir: Option<PathBuf>,
    // A partial load must never overwrite files that could not be read.
    read_error: Option<io::ErrorKind>,
    keys: HashMap<String, KeyRecord>,
    pub(crate) parents: crate::phrase_recall::Parents,
    words: HashMap<String, Vec<Word>>,
    follows: HashMap<String, Vec<Follow>>,
    /// What was committed for some letters after a character, and before
    /// one: the key is [`context_key`] or [`next_key`] of the two.
    contexts: HashMap<String, Vec<Follow>>,
    recent_zh: VecDeque<Recent>,
    recent_all: VecDeque<Recent>,
    next_id: u64,
    /// Something was learned since the file was last written.
    dirty: bool,
    before: Option<Before>,
    repeat: Option<Repeat>,
}

fn escape(field: &str, out: &mut String) {
    for c in field.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            _ => out.push(c),
        }
    }
}

fn unescape(field: &str) -> Option<String> {
    let mut out = String::with_capacity(field.len());
    let mut chars = field.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        out.push(match chars.next()? {
            '\\' => '\\',
            't' => '\t',
            'n' => '\n',
            'r' => '\r',
            _ => return None,
        });
    }
    Some(out)
}

fn line(fields: &[&str]) -> String {
    let mut out = String::new();
    for (i, field) in fields.iter().enumerate() {
        if i > 0 {
            out.push('\t');
        }
        escape(field, &mut out);
    }
    out.push('\n');
    out
}

/// The valid UTF-8 lines of a file; a line that is not UTF-8 is left out.
fn lines_of(bytes: &[u8]) -> impl Iterator<Item = &str> {
    bytes
        .split(|b| *b == b'\n')
        .filter_map(|line| std::str::from_utf8(line).ok())
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        .filter(|line| !line.is_empty())
}

/// The fields of a line, unescaped. `None` when an escape is broken.
fn fields_of(line: &str) -> Option<Vec<String>> {
    line.split('\t').map(unescape).collect()
}

fn valid_key(key: &str) -> bool {
    !key.is_empty() && key.len() <= 512 && !key.contains('\0')
}

/// A character, or [`CONTEXT_START`].
fn valid_before(before: &str) -> bool {
    before.chars().count() == 1
}

fn valid_text(text: &str) -> bool {
    !text.is_empty() && text.len() <= 4096 && !text.contains('\0')
}

/// The key of [`Learning::contexts`]: the character before, a separator no
/// key or text has, and the letters.
fn context_key(before: &str, key: &str) -> String {
    format!("{before}\u{1}{key}")
}

/// The key of [`Learning::contexts`] for the letters before a character:
/// the letters, another separator, and the character.
fn next_key(key: &str, next: &str) -> String {
    format!("{key}\u{2}{next}")
}

fn push_recent(window: &mut VecDeque<Recent>, recent: Recent) {
    window.push_back(recent);
    while window.len() > WINDOW {
        window.pop_front();
    }
}

const CHINESE_BITS: u8 = 0b1111;

fn remove_if_present(path: &Path) -> io::Result<()> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

impl Learning {
    /// A store that lives in memory only.
    pub fn in_memory() -> Learning {
        Learning {
            next_id: 1,
            ..Learning::default()
        }
    }

    /// Opens the store in `dir`, creating the directory if needed.
    ///
    /// Never fails: when the directory cannot be made or a file cannot be
    /// read, learning goes on in memory with what could be read.
    pub fn open(dir: &Path) -> Learning {
        let mut learning = Learning::in_memory();
        learning.dir = Some(dir.to_path_buf());
        if let Err(e) = std::fs::create_dir_all(dir) {
            learning.read_error = Some(e.kind());
            learning.preferences = crate::preferences::Preferences::unavailable();
            return learning;
        }
        learning.preferences = crate::preferences::Preferences::load(dir);
        let mut folded = 0;
        match std::fs::read(dir.join(LEARNING_SNAPSHOT_FILE)) {
            Ok(bytes) => folded = learning.read_snapshot(&bytes, false),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => learning.read_error = Some(e.kind()),
        }
        let mut highest = folded;
        match std::fs::read(dir.join(LEARNING_LOG_FILE)) {
            Ok(bytes) => {
                highest = highest.max(learning.replay_log(&bytes, folded));
                learning.dirty = true;
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => learning.read_error = Some(e.kind()),
        }
        learning.next_id = highest + 1;
        // Fold in an older version's log only after both files were read.
        learning.flush();
        learning
    }

    /// Adds the totals of a snapshot. With `add` counts are added to what
    /// is there (merging another device); without it the snapshot is read
    /// into an empty store. Returns the id the snapshot was folded up to.
    fn read_snapshot(&mut self, bytes: &[u8], add: bool) -> u64 {
        let mut folded = 0;
        let mut recent_zh: Vec<Recent> = Vec::new();
        let mut recent_all: Vec<Recent> = Vec::new();
        for text in lines_of(bytes) {
            let Some(fields) = fields_of(text) else {
                continue;
            };
            let field = |i: usize| fields.get(i).map(String::as_str);
            let number = |i: usize| field(i).and_then(|f| f.parse::<u64>().ok());
            match field(0) {
                Some("folded") => {
                    if let Some(id) = number(1) {
                        folded = id;
                    }
                }
                Some("p") => {
                    let (Some(key), Some(text), Some(count), Some(time)) =
                        (field(1), field(2), number(3), number(4))
                    else {
                        continue;
                    };
                    if !valid_key(key) || !valid_text(text) || count == 0 {
                        continue;
                    }
                    let raw = field(5) == Some("1");
                    if !raw {
                        self.parents.add(key, text);
                    }
                    let count = u32::try_from(count).unwrap_or(u32::MAX);
                    let record = self.keys.entry(key.to_owned()).or_default();
                    match record.picks.iter_mut().find(|p| p.text == text) {
                        Some(pick) => {
                            pick.count = pick.count.saturating_add(count);
                            pick.time = pick.time.max(time);
                            pick.raw &= raw;
                        }
                        None => record.picks.push(Pick {
                            text: text.to_owned(),
                            count,
                            time,
                            raw,
                        }),
                    }
                }
                Some("b") => {
                    let (Some(key), Some(text), Some(score), Some(time)) = (
                        field(1),
                        field(2),
                        field(3).and_then(|f| f.parse::<i32>().ok()),
                        number(4),
                    ) else {
                        continue;
                    };
                    if !valid_key(key)
                        || !valid_text(text)
                        || !(-ChoiceSignal::LIMIT..=ChoiceSignal::LIMIT).contains(&score)
                        || score == 0
                    {
                        continue;
                    }
                    self.keys
                        .entry(key.to_owned())
                        .or_default()
                        .signals
                        .entry(text.to_owned())
                        .or_default()
                        .add(score, time / DAY_MS);
                }
                Some("n") => {
                    let (Some(key), Some(text), Some(time)) = (field(1), field(2), number(3))
                    else {
                        continue;
                    };
                    if !valid_key(key) || !valid_text(text) {
                        continue;
                    }
                    let record = self.keys.entry(key.to_owned()).or_default();
                    let record = &mut record.ranks[RankGroup::of(text) as usize];
                    if record.pin.is_none() || time > record.pin_time {
                        record.pin = Some(text.to_owned());
                        record.pin_time = time;
                        record.locked = field(4) == Some("lock");
                        record.reinforced = record.locked && field(5) == Some("repeat");
                    }
                }
                Some("s") if !add => {
                    let (Some(key), Some(text), Some(n)) = (field(1), field(2), number(3)) else {
                        continue;
                    };
                    if !valid_key(key) || !valid_text(text) {
                        continue;
                    }
                    let record = self.keys.entry(key.to_owned()).or_default();
                    let record = &mut record.ranks[RankGroup::of(text) as usize];
                    record.streak_text = text.to_owned();
                    record.streak = u32::try_from(n).unwrap_or(u32::MAX);
                }
                Some("w") => {
                    let (Some(key), Some(text), Some(seen), Some(time)) =
                        (field(1), field(2), number(3), number(4))
                    else {
                        continue;
                    };
                    if !valid_key(key) || !valid_text(text) || seen == 0 {
                        continue;
                    }
                    let seen = u32::try_from(seen).unwrap_or(u32::MAX);
                    self.add_word(key, text, seen, time);
                }
                Some("f") => {
                    let (Some(first), Some(then), Some(count), Some(time)) =
                        (field(1), field(2), number(3), number(4))
                    else {
                        continue;
                    };
                    if !valid_key(first) || !valid_text(then) || count == 0 {
                        continue;
                    }
                    let count = u32::try_from(count).unwrap_or(u32::MAX);
                    self.add_follow(first, then, count, time);
                }
                Some("c") => {
                    let (Some(before), Some(key), Some(text), Some(count), Some(time)) =
                        (field(1), field(2), field(3), number(4), number(5))
                    else {
                        continue;
                    };
                    if !valid_before(before) || !valid_key(key) || !valid_text(text) || count == 0 {
                        continue;
                    }
                    let count = u32::try_from(count).unwrap_or(u32::MAX);
                    self.add_context(&context_key(before, key), text, count, time);
                }
                Some("d") => {
                    let (Some(key), Some(next), Some(text), Some(count), Some(time)) =
                        (field(1), field(2), field(3), number(4), number(5))
                    else {
                        continue;
                    };
                    if !valid_before(next) || !valid_key(key) || !valid_text(text) || count == 0 {
                        continue;
                    }
                    let count = u32::try_from(count).unwrap_or(u32::MAX);
                    self.add_context(&next_key(key, next), text, count, time);
                }
                Some(kind @ ("z" | "a")) => {
                    let (Some(time), Some(readings)) = (number(1), number(2)) else {
                        continue;
                    };
                    let Ok(readings) = u8::try_from(readings) else {
                        continue;
                    };
                    let recent = Recent { time, readings };
                    if kind == "z" {
                        recent_zh.push(recent);
                    } else {
                        recent_all.push(recent);
                    }
                }
                _ => {}
            }
        }
        for (window, read) in [
            (&mut self.recent_zh, recent_zh),
            (&mut self.recent_all, recent_all),
        ] {
            let mut all: Vec<Recent> = window.iter().copied().chain(read).collect();
            all.sort_by_key(|r| r.time);
            let skip = all.len().saturating_sub(WINDOW);
            *window = all.into_iter().skip(skip).collect();
        }
        folded
    }

    /// Applies the lines of an older version's log whose id is above
    /// `folded` and that were not taken back. Returns the highest id seen.
    fn replay_log(&mut self, bytes: &[u8], folded: u64) -> u64 {
        let parsed: Vec<Vec<String>> = lines_of(bytes).filter_map(fields_of).collect();
        let id_of = |fields: &[String]| fields.get(1).and_then(|f| f.parse::<u64>().ok());
        let undone: HashSet<u64> = parsed
            .iter()
            .filter(|f| f.first().map(String::as_str) == Some("u"))
            .filter_map(|f| id_of(f))
            .collect();
        let mut highest = 0;
        for fields in &parsed {
            let Some(id) = id_of(fields) else {
                continue;
            };
            highest = highest.max(id);
            if id <= folded || undone.contains(&id) {
                continue;
            }
            let field = |i: usize| fields.get(i).map(String::as_str);
            let Some(time) = field(2).and_then(|f| f.parse::<u64>().ok()) else {
                continue;
            };
            let (Some(key), Some(text)) = (field(3), field(4)) else {
                continue;
            };
            if !valid_key(key) || !valid_text(text) {
                continue;
            }
            match field(0) {
                Some("p") => {
                    let readings = field(5).and_then(|f| f.parse::<u8>().ok()).unwrap_or(0);
                    let mark = PinMark::of(field(6));
                    self.apply_pick(time, key, text, readings, false, Some(mark), 0.into());
                }
                Some("r") => {
                    let mark = PinMark::of(field(5));
                    self.apply_pick(time, key, text, 0, true, Some(mark), 0.into());
                }
                Some("w") => self.add_word(key, text, 1, time),
                Some("f") => self.add_follow(key, text, 1, time),
                _ => {}
            }
        }
        highest
    }

    /// Counts one choice. `mark` tells what this choice did to the first
    /// place (the log); `None` works it out from the run of equal choices
    /// and `pinning`. Returns what it did.
    #[allow(clippy::too_many_arguments)]
    fn apply_pick(
        &mut self,
        time: u64,
        key: &str,
        text: &str,
        readings: u8,
        raw: bool,
        mark: Option<PinMark>,
        pinning: Pinning,
    ) -> PinMark {
        if !raw {
            self.parents.add(key, text);
        }
        let record = self.keys.entry(key.to_owned()).or_default();
        match record.picks.iter_mut().find(|p| p.text == text) {
            Some(pick) => {
                pick.count = pick.count.saturating_add(1);
                pick.time = pick.time.max(time);
                pick.raw &= raw;
            }
            None => record.picks.push(Pick {
                text: text.to_owned(),
                count: 1,
                time,
                raw,
            }),
        }
        let hidden = raw_hidden(record, text);
        let record = &mut record.ranks[RankGroup::of(text) as usize];
        if record.streak_text == text {
            record.streak = record.streak.saturating_add(1);
        } else {
            record.streak_text = text.to_owned();
            record.streak = 1;
        }
        let threshold = pinning.after.saturating_add(pinning.lock_after);
        let repeated = self
            .repeat
            .as_ref()
            .is_some_and(|run| run.key == key && run.text == text && run.count >= threshold);
        let same = record.pin.as_deref() == Some(text);
        let mark = mark.unwrap_or_else(|| {
            let after = pinning.after;
            let locks = after > 0 && pinning.lock_after > 0 && record.streak >= threshold;
            let held = pinning.lock_after > 0 && record.locked && !same;
            // A per-code streak can span many sentences. Require twice
            // as many picks to replace a deliberate run in ordinary typing.
            if held && record.reinforced && !repeated && record.streak < threshold.saturating_mul(2)
            {
                PinMark::None
            } else if locks {
                PinMark::Lock
            } else if after > 0 && record.streak >= after && !held {
                PinMark::Pin
            } else {
                PinMark::None
            }
        });
        let mark = if hidden { PinMark::None } else { mark };
        if mark != PinMark::None {
            record.pin = Some(text.to_owned());
            record.pin_time = time;
            record.locked = mark == PinMark::Lock || (same && record.locked);
            record.reinforced = (same && record.reinforced) || (mark == PinMark::Lock && repeated);
        }
        // A homophone pick ranks only within its own reading. Even an
        // empty reading mask would evict a real method from the usage window.
        if !raw && !key.starts_with("@J:") && !key.starts_with("@P:") {
            let recent = Recent { time, readings };
            push_recent(&mut self.recent_all, recent);
            if readings & CHINESE_BITS != 0 {
                push_recent(&mut self.recent_zh, recent);
            }
        }
        mark
    }

    fn add_word(&mut self, key: &str, text: &str, seen: u32, time: u64) {
        let words = self.words.entry(key.to_owned()).or_default();
        match words.iter_mut().find(|w| w.text == text) {
            Some(word) => {
                word.seen = word.seen.saturating_add(seen);
                word.time = word.time.max(time);
            }
            None => words.push(Word {
                text: text.to_owned(),
                seen,
                time,
            }),
        }
        // Seen more often first, then the newer one; equal ones keep their order.
        words.sort_by(|a, b| b.seen.cmp(&a.seen).then(b.time.cmp(&a.time)));
    }

    fn add_follow(&mut self, first: &str, then: &str, count: u32, time: u64) {
        let follows = self.follows.entry(first.to_owned()).or_default();
        match follows.iter_mut().find(|f| f.text == then) {
            Some(follow) => {
                follow.count = follow.count.saturating_add(count);
                follow.time = follow.time.max(time);
            }
            None => follows.push(Follow {
                text: then.to_owned(),
                count,
                time,
            }),
        }
        // More often first, then the newer one; equal ones keep their order.
        follows.sort_by(|a, b| b.count.cmp(&a.count).then(b.time.cmp(&a.time)));
    }

    fn add_context(&mut self, joined: &str, text: &str, count: u32, time: u64) {
        let texts = self.contexts.entry(joined.to_owned()).or_default();
        match texts.iter_mut().find(|f| f.text == text) {
            Some(seen) => {
                seen.count = seen.count.saturating_add(count);
                seen.time = seen.time.max(time);
            }
            None => texts.push(Follow {
                text: text.to_owned(),
                count,
                time,
            }),
        }
        texts.sort_by(|a, b| b.count.cmp(&a.count).then(b.time.cmp(&a.time)));
    }

    /// Remembers one commit. Returns the id to take it back with
    /// [`Learning::undo`].
    ///
    /// `pinning` is the settings: a text chosen that many times in a row
    /// under the same letters is pushed to the first place, then locked
    /// there (a bare number pushes up and never locks).
    pub fn commit(&mut self, time_ms: u64, records: &[Record], pinning: impl Into<Pinning>) -> u64 {
        let pinning = pinning.into();
        let id = self.next_id;
        self.next_id += 1;
        let mut before = Before {
            id,
            repeat: self.repeat.take(),
            keys: Vec::new(),
            words: Vec::new(),
            follows: Vec::new(),
            contexts: Vec::new(),
            recent_zh: self.recent_zh.clone(),
            recent_all: self.recent_all.clone(),
        };
        self.repeat = Repeat::next(before.repeat.as_ref(), records, pinning);
        for record in records {
            match record {
                Record::Pick {
                    key,
                    text,
                    readings,
                } => {
                    if !valid_key(key) || !valid_text(text) {
                        continue;
                    }
                    if !before.keys.iter().any(|(k, _)| k == key) {
                        before.keys.push((key.clone(), self.keys.get(key).cloned()));
                    }
                    self.apply_pick(time_ms, key, text, *readings, false, None, pinning);
                }
                Record::Raw { key, text } => {
                    if !valid_key(key) || !valid_text(text) {
                        continue;
                    }
                    if !before.keys.iter().any(|(k, _)| k == key) {
                        before.keys.push((key.clone(), self.keys.get(key).cloned()));
                    }
                    self.apply_pick(time_ms, key, text, 0, true, None, pinning);
                }
                Record::Word { key, text } => {
                    if !valid_key(key) || !valid_text(text) {
                        continue;
                    }
                    if !before.words.iter().any(|(k, _)| k == key) {
                        before
                            .words
                            .push((key.clone(), self.words.get(key).cloned()));
                    }
                    self.add_word(key, text, 1, time_ms);
                }
                Record::Follow { first, then } => {
                    if !valid_key(first) || !valid_text(then) {
                        continue;
                    }
                    if !before.follows.iter().any(|(k, _)| k == first) {
                        before
                            .follows
                            .push((first.clone(), self.follows.get(first).cloned()));
                    }
                    self.add_follow(first, then, 1, time_ms);
                }
                Record::Context {
                    before: char_before,
                    key,
                    text,
                } => {
                    if !valid_before(char_before) || !valid_key(key) || !valid_text(text) {
                        continue;
                    }
                    let joined = context_key(char_before, key);
                    if !before.contexts.iter().any(|(k, _)| *k == joined) {
                        let old = self.contexts.get(&joined).cloned();
                        before.contexts.push((joined.clone(), old));
                    }
                    self.add_context(&joined, text, 1, time_ms);
                }
                Record::ContextNext { key, next, text } => {
                    if !valid_before(next) || !valid_key(key) || !valid_text(text) {
                        continue;
                    }
                    let joined = next_key(key, next);
                    if !before.contexts.iter().any(|(k, _)| *k == joined) {
                        let old = self.contexts.get(&joined).cloned();
                        before.contexts.push((joined.clone(), old));
                    }
                    self.add_context(&joined, text, 1, time_ms);
                }
            }
        }
        self.dirty |= !(before.keys.is_empty()
            && before.words.is_empty()
            && before.follows.is_empty()
            && before.contexts.is_empty());
        self.before = Some(before);
        id
    }

    /// Takes back the commit `id` if it is the last one. Returns whether it was.
    pub fn undo(&mut self, id: u64) -> bool {
        let Some(before) = self.before.take_if(|b| b.id == id) else {
            return false;
        };
        self.repeat = before.repeat;
        for (key, record) in before.keys {
            match record {
                Some(record) => self.keys.insert(key, record),
                None => {
                    self.parents.remove(&key);
                    self.keys.remove(&key)
                }
            };
        }
        for (key, words) in before.words {
            match words {
                Some(words) => self.words.insert(key, words),
                None => self.words.remove(&key),
            };
        }
        for (first, follows) in before.follows {
            match follows {
                Some(follows) => self.follows.insert(first, follows),
                None => self.follows.remove(&first),
            };
        }
        for (joined, texts) in before.contexts {
            match texts {
                Some(texts) => self.contexts.insert(joined, texts),
                None => self.contexts.remove(&joined),
            };
        }
        self.recent_zh = before.recent_zh;
        self.recent_all = before.recent_all;
        self.dirty = true;
        true
    }

    /// The candidates chosen under `key`, in the order they were first
    /// chosen. Letters committed as they are show up here too, marked
    /// [`Pick::raw`]; they count as a word of the user's from
    /// [`RAW_WORD_AFTER`] times.
    pub fn picks(&self, key: &str) -> &[Pick] {
        self.keys.get(key).map_or(&[], |r| r.picks.as_slice())
    }

    /// How many times `text` was chosen under `key`.
    pub fn count(&self, key: &str, text: &str) -> u32 {
        self.picks(key)
            .iter()
            .find(|p| p.text == text)
            .map_or(0, |p| p.count)
    }

    /// Extra score in thousandths of a choice. No time supplied means the
    /// last stored value. The day boundary is shared with snapshot writes.
    pub fn choice_bonus(&self, key: &str, text: &str, now_ms: Option<u64>) -> i32 {
        self.keys
            .get(key)
            .and_then(|record| record.signals.get(text))
            .map_or(0, |s| now_ms.map_or(s.score, |now| s.at(now / DAY_MS)))
    }

    /// Called immediately after a learned choice, before its undo expires.
    /// A rejected choice with no earlier picks does not need a penalty:
    /// retaining it would reintroduce a word that was just erased.
    pub(crate) fn note_choice(&mut self, key: &str, text: &str, score: i32, time_ms: u64) {
        let Some(record) = self.keys.get_mut(key) else {
            return;
        };
        if !record
            .picks
            .iter()
            .any(|pick| pick.text == text && !pick.raw)
        {
            return;
        }
        record
            .signals
            .entry(text.to_owned())
            .or_default()
            .add(score, time_ms / DAY_MS);
        self.dirty = true;
    }

    pub(crate) fn forget_choice_bonus(&mut self, key: &str, text: &str) {
        if let Some(record) = self.keys.get_mut(key) {
            self.dirty |= record.signals.remove(text).is_some();
        }
    }

    fn rank_for(&self, key: &str, group: RankGroup) -> Option<&RankState> {
        Some(&self.keys.get(key)?.ranks[group as usize])
    }

    /// The current run in one group. Only actual picks are counted on disk.
    pub(crate) fn streak_for(&self, key: &str, group: RankGroup) -> Option<(&str, u32)> {
        let rank = self.rank_for(key, group)?;
        (rank.streak > 1).then_some((rank.streak_text.as_str(), rank.streak))
    }

    /// The text fixed in first place in one group of candidates.
    pub fn pinned_for(&self, key: &str, group: RankGroup) -> Option<&str> {
        self.rank_for(key, group)?.pin.as_deref()
    }

    /// Whether the first choice is locked in this group.
    pub fn locked_for(&self, key: &str, group: RankGroup) -> bool {
        self.rank_for(key, group)
            .is_some_and(|r| r.pin.is_some() && r.locked)
    }

    pub(crate) fn reinforced_for(&self, key: &str, group: RankGroup) -> bool {
        self.rank_for(key, group)
            .is_some_and(|r| r.reinforced && r.locked && r.pin.is_some())
    }

    fn first_pinned_rank(&self, key: &str) -> Option<&RankState> {
        self.keys
            .get(key)?
            .ranks
            .iter()
            .find(|rank| rank.pin.is_some())
    }

    /// The first choice under this key. When several groups have a pin,
    /// prefer a character, then a phrase, then other text.
    pub fn pinned(&self, key: &str) -> Option<&str> {
        self.first_pinned_rank(key)?.pin.as_deref()
    }

    /// Whether the choice returned by [Self::pinned] is locked.
    pub fn locked(&self, key: &str) -> bool {
        self.first_pinned_rank(key).is_some_and(|rank| rank.locked)
    }

    /// The user's own words for `key`, the one made most often first.
    pub fn words(&self, key: &str) -> &[Word] {
        self.words.get(key).map_or(&[], Vec::as_slice)
    }

    /// What the user committed right after `first`, the most often first.
    pub fn follows(&self, first: &str) -> &[Follow] {
        self.follows.get(first).map_or(&[], Vec::as_slice)
    }

    /// What was committed for `key` right after the character `before`
    /// ([`CONTEXT_START`] at the start of a sentence), most often first.
    pub fn after(&self, before: &str, key: &str) -> &[Follow] {
        self.contexts
            .get(&context_key(before, key))
            .map_or(&[], Vec::as_slice)
    }

    /// What was committed for `key` right before the character `next`,
    /// most often first.
    pub fn ahead_of(&self, key: &str, next: &str) -> &[Follow] {
        self.contexts
            .get(&next_key(key, next))
            .map_or(&[], Vec::as_slice)
    }

    /// The user's main way of typing Chinese: the reading that gave at
    /// least six in ten of the last 200 Chinese commits. `None` before 20
    /// such commits, and when no reading or more than one reaches that.
    pub fn primary(&self) -> Option<Reading> {
        let total = self.recent_zh.len();
        if total < PRIMARY_MIN_COMMITS {
            return None;
        }
        let mut best: Option<(usize, Reading)> = None;
        let mut tied = false;
        for reading in Reading::CHINESE_METHODS {
            let bit = reading_bit(reading);
            let count = self
                .recent_zh
                .iter()
                .filter(|r| r.readings & bit != 0)
                .count();
            if count * 100 < total * PRIMARY_SHARE_PERCENT {
                continue;
            }
            match best {
                Some((most, _)) if count < most => {}
                Some((most, _)) if count == most => tied = true,
                _ => {
                    best = Some((count, reading));
                    tied = false;
                }
            }
        }
        best.filter(|_| !tied).map(|(_, reading)| reading)
    }

    /// How many of the last 200 commits each reading gave, by
    /// [`Reading::index`], and how many commits that is in all.
    pub fn usage(&self) -> ([u32; Reading::ALL.len()], u32) {
        let mut counts = [0u32; Reading::ALL.len()];
        for recent in &self.recent_all {
            for reading in Reading::ALL {
                if recent.readings & reading_bit(reading) != 0 {
                    counts[reading.index()] += 1;
                }
            }
        }
        (counts, self.recent_all.len() as u32)
    }

    /// Whether nothing was learned yet.
    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
            && self.words.is_empty()
            && self.follows.is_empty()
            && self.contexts.is_empty()
            && self.recent_all.is_empty()
    }

    /// The snapshot as text: every total, in a fixed order, times cut down
    /// to the day.
    pub fn snapshot_text(&self) -> String {
        let day = |time: u64| (time - time % DAY_MS).to_string();
        let mut out = String::new();
        out.push_str(SNAPSHOT_HEADER);
        out.push('\n');
        out.push_str(&line(&["folded", &(self.next_id - 1).to_string()]));
        let mut keys: Vec<&String> = self.keys.keys().collect();
        keys.sort();
        for key in keys {
            let record = &self.keys[key];
            for pick in &record.picks {
                out.push_str(&line(&[
                    "p",
                    key,
                    &pick.text,
                    &pick.count.to_string(),
                    &day(pick.time),
                    if pick.raw { "1" } else { "0" },
                ]));
            }
            for (text, signal) in &record.signals {
                if signal.score != 0 {
                    out.push_str(&line(&[
                        "b",
                        key,
                        text,
                        &signal.score.to_string(),
                        &(signal.day * DAY_MS).to_string(),
                    ]));
                }
            }
            // Each n/s row is self-describing via its text. A v1 file with
            // only one pair of rows restores the corresponding group.
            for record in &record.ranks {
                if let Some(pin) = &record.pin {
                    let time = day(record.pin_time);
                    if record.reinforced {
                        out.push_str(&line(&["n", key, pin, &time, "lock", "repeat"]));
                    } else if record.locked {
                        out.push_str(&line(&["n", key, pin, &time, "lock"]));
                    } else {
                        out.push_str(&line(&["n", key, pin, &time]));
                    }
                }
                if record.streak > 0 {
                    out.push_str(&line(&[
                        "s",
                        key,
                        &record.streak_text,
                        &record.streak.to_string(),
                    ]));
                }
            }
        }
        let mut keys: Vec<&String> = self.words.keys().collect();
        keys.sort();
        for key in keys {
            for word in &self.words[key] {
                out.push_str(&line(&[
                    "w",
                    key,
                    &word.text,
                    &word.seen.to_string(),
                    &day(word.time),
                ]));
            }
        }
        let mut firsts: Vec<&String> = self.follows.keys().collect();
        firsts.sort();
        for first in firsts {
            for follow in &self.follows[first] {
                out.push_str(&line(&[
                    "f",
                    first,
                    &follow.text,
                    &follow.count.to_string(),
                    &day(follow.time),
                ]));
            }
        }
        let mut joined: Vec<&String> = self.contexts.keys().collect();
        joined.sort();
        for both in joined {
            let (kind, first, second) = if let Some((before, key)) = both.split_once('\u{1}') {
                ("c", before, key)
            } else if let Some((key, next)) = both.split_once('\u{2}') {
                ("d", key, next)
            } else {
                continue;
            };
            for seen in &self.contexts[both] {
                out.push_str(&line(&[
                    kind,
                    first,
                    second,
                    &seen.text,
                    &seen.count.to_string(),
                    &day(seen.time),
                ]));
            }
        }
        for (kind, window) in [("z", &self.recent_zh), ("a", &self.recent_all)] {
            for recent in window {
                out.push_str(&line(&[
                    kind,
                    &day(recent.time),
                    &recent.readings.to_string(),
                ]));
            }
        }
        out
    }

    /// Drops the oldest of the words that were made only once when there
    /// are too many of them.
    fn prune_words(&mut self) {
        let mut singles: Vec<(u64, String, String)> = Vec::new();
        for (key, words) in &self.words {
            for word in words.iter().filter(|w| w.seen <= 1) {
                singles.push((word.time, key.clone(), word.text.clone()));
            }
        }
        if singles.len() <= MAX_SINGLE_WORDS {
            return;
        }
        singles.sort();
        let drop = singles.len() - MAX_SINGLE_WORDS;
        for (_, key, text) in singles.into_iter().take(drop) {
            if let Some(words) = self.words.get_mut(&key) {
                words.retain(|w| w.text != text);
                if words.is_empty() {
                    self.words.remove(&key);
                }
            }
        }
    }

    /// Drops the oldest of the pairs of commits, and of the texts after or
    /// before a character, that were seen only once when there are too many
    /// of them.
    fn prune_follows(&mut self) {
        prune_singles(&mut self.follows, MAX_SINGLE_FOLLOWS);
        prune_singles(&mut self.contexts, MAX_SINGLE_CONTEXTS);
    }

    /// Writes the snapshot through a temporary file, then removes an older
    /// version's log. A crash in between is safe, because the snapshot says
    /// which log lines it already holds.
    fn compact(&mut self) -> io::Result<()> {
        if let Some(error) = self.read_error {
            return Err(error.into());
        }
        let Some(dir) = self.dir.clone() else {
            return Ok(());
        };
        self.prune_words();
        self.prune_follows();
        let path = dir.join(LEARNING_SNAPSHOT_FILE);
        let temp = dir.join(LEARNING_TEMP_FILE);
        remove_if_present(&temp)?;
        let snapshot = self.snapshot_text();
        let mut file = std::fs::File::create_new(&temp)?;
        let written = file.write_all(snapshot.as_bytes());
        drop(file);
        if let Err(error) = written.and_then(|()| std::fs::rename(&temp, &path)) {
            let _ = remove_if_present(&temp);
            return Err(error);
        }
        self.dirty = false;
        // The snapshot is committed. A leftover log is skipped up to
        // its folded id, so a caller must not retry a successful merge.
        let _ = std::fs::remove_file(dir.join(LEARNING_LOG_FILE));
        Ok(())
    }

    /// Writes what was learned since the last time to disk.
    pub fn flush(&mut self) {
        if self.dirty {
            let _ = self.compact();
        }
    }

    /// Writes everything learned to one text file at `path`.
    pub fn export(&mut self, path: &Path) -> std::io::Result<()> {
        self.flush();
        std::fs::write(path, self.snapshot_text())
    }

    /// Adds what another device exported: counts are added up, and a text
    /// fixed in the first place more recently wins.
    pub fn merge(&mut self, path: &Path) -> std::io::Result<()> {
        let bytes = std::fs::read(path)?;
        if !lines_of(&bytes).any(|l| l == SNAPSHOT_HEADER) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "not a hoho type learning file",
            ));
        }
        self.update_and_save(|next| {
            next.read_snapshot(&bytes, true);
        })
    }

    // Stage explicit changes so a failed save preserves pending edits,
    // undo and counts. Retrying an import will add the file exactly once.
    fn update_and_save(&mut self, edit: impl FnOnce(&mut Self)) -> io::Result<()> {
        let mut next = self.clone();
        next.before = None;
        next.repeat = None;
        edit(&mut next);
        next.dirty = true;
        next.compact()?;
        *self = next;
        Ok(())
    }

    /// Compatibility entry point. Use try_clear to report a failed deletion.
    pub fn clear(&mut self) {
        let _ = self.try_clear();
    }

    /// Clear the in-memory store only once all learning files are gone.
    pub fn try_clear(&mut self) -> io::Result<()> {
        if let Some(dir) = self.dir.clone() {
            remove_if_present(&dir.join(LEARNING_TEMP_FILE))?;
            let log = dir.join(LEARNING_LOG_FILE);
            // If a legacy migration failed, preserve its counts in the
            // snapshot before attempting to remove either original.
            if log.is_file() && self.dirty {
                self.compact()?;
            }
            remove_if_present(&log)?;
            remove_if_present(&dir.join(LEARNING_SNAPSHOT_FILE))?;
        }
        *self = Self {
            dir: self.dir.take(),
            next_id: self.next_id,
            preferences: std::mem::take(&mut self.preferences),
            ..Self::in_memory()
        };
        Ok(())
    }
}

impl Learning {
    pub(crate) fn set_preference(
        &mut self,
        key: &str,
        text: &str,
        learned_text: &str,
        action: &str,
    ) -> Result<(), String> {
        let mut updated = self.preferences.clone();
        updated.edit(key, text, action)?;
        if let Some(dir) = &self.dir {
            updated
                .save(dir)
                .map_err(|_| "cannot save personal dictionary")?;
        }
        self.preferences = updated;
        if action == "forget" {
            self.forget_candidate(key, learned_text);
            self.flush();
            if self.dirty && self.dir.is_some() {
                return Err("cannot save learning".into());
            }
        }
        Ok(())
    }

    pub(crate) fn info(
        &self,
        key: &str,
        settings: &crate::Settings,
        now: u64,
    ) -> serde_json::Value {
        // Manual lookup stores one independent ranking per source word.
        // Include the trailing separator so input does not match inputx.
        let prefix = format!("tr:{key}:");
        let mut translations: Vec<_> = self
            .keys
            .keys()
            .map(String::as_str)
            .filter(|code| code.starts_with(&prefix))
            .collect();
        translations.sort_unstable();
        let mut rows = Vec::new();
        for key in std::iter::once(key).chain(translations) {
            for pick in self.picks(key) {
                let group = RankGroup::of(&pick.text);
                let rank = self.rank_for(key, group);
                let streak = rank
                    .filter(|r| r.streak_text == pick.text)
                    .map_or(0, |r| r.streak);
                let preferred =
                    self.pinned_for(key, group) == Some(&pick.text) && settings.pin_after > 0;
                let bonus = self.choice_bonus(key, &pick.text, Some(now));
                let reason = if preferred && self.locked_for(key, group) && settings.lock_after > 0
                {
                    "locked"
                } else if preferred {
                    "leader"
                } else if streak >= 2 {
                    "streak"
                } else if bonus < 0 {
                    "correction"
                } else if bonus > 0 {
                    "recent"
                } else {
                    "frequency"
                };
                let score = u64::from(pick.count)
                    .saturating_mul(u64::from(streak.max(1)))
                    .min(i64::MAX as u64);
                let day = if pick.time == 0 {
                    String::new()
                } else {
                    crate::datetime::forms("date", pick.time, settings.utc_offset_minutes)[1]
                        .clone()
                };
                let mut row = serde_json::json!({
                    "text": pick.text, "day": day, "count": pick.count,
                    "streak": streak, "reason": reason, "score": score
                });
                if let Some(source) = key.strip_prefix(&prefix) {
                    row["translationSource"] = source.into();
                }
                rows.push(row);
            }
        }
        for word in self.words(key) {
            if rows
                .iter()
                .any(|r| r.get("translationSource").is_none() && r["text"] == word.text)
            {
                continue;
            }
            let day =
                crate::datetime::forms("date", word.time, settings.utc_offset_minutes)[1].clone();
            rows.push(serde_json::json!({"text":word.text,"day":day,"count":word.seen,"streak":0,"reason":"learned","score":word.seen}));
        }
        rows.sort_by_key(|v| {
            std::cmp::Reverse((
                v["day"].as_str().unwrap_or_default().to_owned(),
                v["score"].as_u64().unwrap_or_default(),
            ))
        });
        serde_json::Value::Array(rows)
    }

    pub(crate) fn reset_code(&mut self, key: &str) -> bool {
        let prefix = format!("tr:{key}:");
        let matches = |code: &str| code == key || code.starts_with(&prefix);
        self.update_and_save(|next| {
            next.keys.retain(|k, _| !matches(k));
            next.parents.remove(key);
            next.words.retain(|k, _| !matches(k));
            next.contexts.retain(|joined, _| {
                joined.split_once('\u{1}').is_none_or(|(_, k)| !matches(k))
                    && joined.split_once('\u{2}').is_none_or(|(k, _)| !matches(k))
            });
        })
        .is_ok()
    }

    /// Remove this association only. Other codes for the same text and
    /// unrelated choices under this code keep their own learning.
    fn forget_candidate(&mut self, key: &str, text: &str) {
        self.before = None;
        self.repeat = None;
        self.forget_choice_bonus(key, text);
        if let Some(record) = self.keys.get_mut(key) {
            record.picks.retain(|p| p.text != text);
            let rank = &mut record.ranks[RankGroup::of(text) as usize];
            if rank.pin.as_deref() == Some(text) {
                rank.pin = None;
                rank.pin_time = 0;
                rank.locked = false;
                rank.reinforced = false;
            }
            if rank.streak_text == text {
                rank.streak_text.clear();
                rank.streak = 0;
            }
            if record.picks.is_empty() && record.signals.is_empty() {
                self.parents.remove(key);
                self.keys.remove(key);
            }
        }
        if let Some(words) = self.words.get_mut(key) {
            words.retain(|w| w.text != text);
            if words.is_empty() {
                self.words.remove(key);
            }
        }
        self.contexts.retain(|joined, seen| {
            if joined.split_once('\u{1}').is_some_and(|(_, k)| k == key)
                || joined.split_once('\u{2}').is_some_and(|(k, _)| k == key)
            {
                seen.retain(|item| item.text != text);
            }
            !seen.is_empty()
        });
        self.dirty = true;
    }
}

/// Drops the oldest entries seen only once beyond the first `max` of them.
fn prune_singles(map: &mut HashMap<String, Vec<Follow>>, max: usize) {
    let mut singles: Vec<(u64, String, String)> = Vec::new();
    for (first, follows) in map.iter() {
        for follow in follows.iter().filter(|f| f.count <= 1) {
            singles.push((follow.time, first.clone(), follow.text.clone()));
        }
    }
    if singles.len() <= max {
        return;
    }
    singles.sort();
    let drop = singles.len() - max;
    for (_, first, text) in singles.into_iter().take(drop) {
        if let Some(follows) = map.get_mut(&first) {
            follows.retain(|f| f.text != text);
            if follows.is_empty() {
                map.remove(&first);
            }
        }
    }
}

/// Whether `text` under this key is letters committed as they are that
/// have not yet become a word.
fn raw_hidden(record: &KeyRecord, text: &str) -> bool {
    record
        .picks
        .iter()
        .any(|p| p.text == text && p.raw && p.count < RAW_WORD_AFTER)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pick(key: &str, text: &str) -> Record {
        Record::Pick {
            key: key.to_owned(),
            text: text.to_owned(),
            readings: reading_bit(Reading::Quick),
        }
    }

    #[test]
    fn rank_groups_are_inferred_from_legacy_text() {
        for text in ["我", "的", "𠮷"] {
            assert_eq!(RankGroup::of(text), RankGroup::Character, "{text}");
        }
        for text in ["我們", "0傾", "𠮷野", "A型"] {
            assert_eq!(RankGroup::of(text), RankGroup::Phrase, "{text}");
        }
        for text in ["", "hi", "Hi", "食べる", "カメラ", "ﾃｽﾄ用", "한국어"] {
            assert_eq!(RankGroup::of(text), RankGroup::Other, "{text}");
        }
        let mut learning = Learning::in_memory();
        learning.read_snapshot(
            "hoho-learning\t1\np\thi\t我們\t5\t0\t0\nn\thi\t我們\t0\tlock\ns\thi\t我們\t5\n"
                .as_bytes(),
            false,
        );
        assert!(learning.locked("hi"));
        assert_eq!(learning.pinned_for("hi", RankGroup::Phrase), Some("我們"));
        assert_eq!(learning.pinned_for("hi", RankGroup::Character), None);
        assert_eq!(
            learning.streak_for("hi", RankGroup::Phrase),
            Some(("我們", 5))
        );
        assert_eq!(learning.streak_for("hi", RankGroup::Character), None);
    }

    #[test]
    fn english_and_kana_runs_preserve_the_han_streak_and_reinforced_lock() {
        let mut learning = Learning::in_memory();
        let pin = Pinning {
            after: 2,
            lock_after: 1,
        };
        for text in ["我", "我們", "Hi", "買う"] {
            for _ in 0..3 {
                learning.commit(1, &[pick("hi", text)], pin);
            }
            let group = RankGroup::of(text);
            assert_eq!(learning.pinned_for("hi", group), Some(text));
            assert!(learning.reinforced_for("hi", group));
            assert_eq!(
                learning.streak_for("hi", RankGroup::Character),
                Some(("我", 3))
            );
            assert!(learning.reinforced_for("hi", RankGroup::Character));
            assert_eq!(learning.pinned("hi"), Some("我"));
        }
        let mut copy = Learning::in_memory();
        copy.read_snapshot(learning.snapshot_text().as_bytes(), false);
        for (group, text) in [
            (RankGroup::Character, "我"),
            (RankGroup::Phrase, "我們"),
            (RankGroup::Other, "買う"),
        ] {
            assert_eq!(copy.streak_for("hi", group), Some((text, 3)));
            assert!(copy.reinforced_for("hi", group));
        }
    }

    #[test]
    fn forgetting_a_phrase_keeps_the_single_character_lock_and_bonus() {
        let mut learning = Learning::in_memory();
        let pin = Pinning {
            after: 1,
            lock_after: 1,
        };
        for text in ["我", "我們"] {
            for _ in 0..2 {
                learning.commit(1, &[pick("hi", text)], pin);
            }
            learning.note_choice("hi", text, 2000, 1);
        }
        let mut copy = Learning::in_memory();
        copy.read_snapshot(learning.snapshot_text().as_bytes(), false);
        for group in [RankGroup::Character, RankGroup::Phrase] {
            assert!(copy.reinforced_for("hi", group));
        }
        assert_eq!(copy.streak_for("hi", RankGroup::Character), Some(("我", 2)));
        assert_eq!(copy.streak_for("hi", RankGroup::Phrase), Some(("我們", 2)));
        copy.forget_candidate("hi", "我們");
        assert!(copy.reinforced_for("hi", RankGroup::Character));
        assert_eq!(copy.streak_for("hi", RankGroup::Character), Some(("我", 2)));
        assert_eq!(copy.choice_bonus("hi", "我", None), 2000);
        assert!(!copy.locked_for("hi", RankGroup::Phrase));
        assert_eq!(copy.streak_for("hi", RankGroup::Phrase), None);
        assert_eq!(copy.choice_bonus("hi", "我們", None), 0);
        assert_eq!(copy.count("hi", "我們"), 0);
    }

    #[test]
    fn direct_repetition_respects_threshold_undo_and_forget() {
        let mut l = Learning::in_memory();
        let pin = Pinning {
            after: 2,
            lock_after: 2,
        };
        for _ in 0..3 {
            l.commit(1, &[pick("vd", "好")], pin);
        }
        let fourth = l.commit(1, &[pick("vd", "好")], pin);
        assert!(l.reinforced_for("vd", RankGroup::Character));
        assert!(l.undo(fourth));
        assert!(!l.reinforced_for("vd", RankGroup::Character));
        assert_eq!(l.count("vd", "好"), 3);
        l.commit(1, &[pick("vd", "好")], pin);
        assert!(l.reinforced_for("vd", RankGroup::Character));
        l.forget_candidate("vd", "好");
        assert!(!l.reinforced_for("vd", RankGroup::Character));
        assert_eq!(l.pinned("vd"), None);
        assert!(l.repeat.is_none());
    }

    #[test]
    fn only_uninterrupted_single_picks_reinforce_a_lock() {
        let pin = Pinning {
            after: 2,
            lock_after: 1,
        };
        for interruption in [
            vec![pick("vd", "好")],
            vec![pick("hi", "我"), pick("hi", "我")],
            vec![Record::Raw {
                key: "a".into(),
                text: "a".into(),
            }],
        ] {
            let mut l = Learning::in_memory();
            for _ in 0..2 {
                l.commit(1, &[pick("hi", "我")], pin);
            }
            l.commit(1, &interruption, pin);
            l.commit(1, &[pick("hi", "我")], pin);
            assert!(l.locked("hi"));
            assert!(!l.reinforced_for("hi", RankGroup::Character));
            l.commit(1, &[pick("hi", "我")], 2);
            for _ in 0..2 {
                l.commit(1, &[pick("hi", "我")], pin);
            }
            assert!(!l.reinforced_for("hi", RankGroup::Character));
            l.commit(1, &[pick("hi", "我")], pin);
            assert!(l.reinforced_for("hi", RankGroup::Character));
            l.clear();
            assert!(!l.reinforced_for("hi", RankGroup::Character));
            assert!(l.repeat.is_none());
        }
    }

    #[test]
    fn snapshots_keep_completed_repetitions_only_and_read_old_locks() {
        let pin = Pinning {
            after: 1,
            lock_after: 1,
        };
        let mut l = Learning::in_memory();
        for _ in 0..2 {
            l.commit(DAY_MS, &[pick("hi", "我")], pin);
        }
        l.commit(DAY_MS, &[pick("vd", "好")], pin);
        let data = l.snapshot_text();
        for merge in [false, true] {
            let mut copy = Learning::in_memory();
            copy.read_snapshot(data.as_bytes(), merge);
            assert!(copy.reinforced_for("hi", RankGroup::Character));
            assert_eq!(copy.count("hi", "我"), 2);
            copy.commit(DAY_MS, &[pick("vd", "好")], pin);
            assert!(!copy.reinforced_for("vd", RankGroup::Character));
        }
        let mut legacy = Learning::in_memory();
        legacy.read_snapshot(data.replace("\tlock\trepeat", "\tlock").as_bytes(), false);
        assert!(legacy.locked("hi"));
        assert!(!legacy.reinforced_for("hi", RankGroup::Character));
    }

    #[test]
    fn fields_escape_and_unescape() {
        let text = line(&["a\tb", "c\\d\ne", "\r"]);
        assert_eq!(text, "a\\tb\tc\\\\d\\ne\t\\r\n");
        let fields = fields_of(text.trim_end_matches('\n')).unwrap();
        assert_eq!(fields, ["a\tb", "c\\d\ne", "\r"]);
        assert!(fields_of("bad\\x").is_none());
        assert!(fields_of("bad\\").is_none());
    }

    #[test]
    fn three_in_a_row_fix_the_first_place() {
        let mut learning = Learning::in_memory();
        for _ in 0..2 {
            learning.commit(1, &[pick("hi", "我")], 3);
        }
        assert_eq!(learning.pinned("hi"), None);
        learning.commit(1, &[pick("hi", "我")], 3);
        assert_eq!(learning.pinned("hi"), Some("我"));
        for _ in 0..2 {
            learning.commit(1, &[pick("hi", "的")], 3);
        }
        assert_eq!(learning.pinned("hi"), Some("我"));
        learning.commit(1, &[pick("hi", "我")], 3);
        for _ in 0..3 {
            learning.commit(1, &[pick("hi", "的")], 3);
        }
        assert_eq!(learning.pinned("hi"), Some("的"));
        assert_eq!(learning.count("hi", "我"), 4);
        assert_eq!(learning.count("hi", "的"), 5);
    }

    /// Three more in a row lock the first place: another text then needs
    /// six in a row, and a word under its own letters is counted the same.
    #[test]
    fn three_more_in_a_row_lock_the_first_place() {
        let pinning = Pinning {
            after: 3,
            lock_after: 3,
        };
        let mut learning = Learning::in_memory();
        for _ in 0..5 {
            learning.commit(1, &[pick("hi", "我")], pinning);
        }
        assert_eq!(learning.pinned("hi"), Some("我"));
        assert!(!learning.locked("hi"));
        learning.commit(1, &[pick("hi", "我")], pinning);
        assert!(learning.locked("hi"));
        // Three of another text would have pushed it up; locked, it stays.
        for _ in 0..5 {
            learning.commit(1, &[pick("hi", "的")], pinning);
        }
        assert_eq!(learning.pinned("hi"), Some("我"));
        assert!(learning.locked("hi"));
        learning.commit(1, &[pick("hi", "的")], pinning);
        assert_eq!(learning.pinned("hi"), Some("的"));
        assert!(learning.locked("hi"));
        // A word is pinned and locked under its letters the same way.
        for _ in 0..6 {
            learning.commit(1, &[pick("hivd", "我好")], pinning);
        }
        assert_eq!(learning.pinned("hivd"), Some("我好"));
        assert!(learning.locked("hivd"));
    }

    #[test]
    fn the_last_commit_can_be_taken_back() {
        let mut learning = Learning::in_memory();
        let first = learning.commit(1, &[pick("hi", "我")], 5);
        let second = learning.commit(
            2,
            &[
                pick("hi", "我"),
                Record::Word {
                    key: "hivd".to_owned(),
                    text: "我好".to_owned(),
                },
            ],
            5,
        );
        assert!(!learning.undo(first));
        assert_eq!(learning.count("hi", "我"), 2);
        assert!(learning.undo(second));
        assert_eq!(learning.count("hi", "我"), 1);
        assert!(learning.words("hivd").is_empty());
        assert!(!learning.undo(second));
        assert_eq!(learning.usage().1, 1);
    }

    #[test]
    fn what_follows_what_is_counted_taken_back_and_kept() {
        let follow = |first: &str, then: &str| Record::Follow {
            first: first.to_owned(),
            then: then.to_owned(),
        };
        let dir = std::env::temp_dir().join(format!("hoho-follow-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut learning = Learning::open(&dir);
        learning.commit(1, &[follow("thank", "you")], 5);
        learning.commit(2, &[follow("thank", "you")], 5);
        let third = learning.commit(3, &[follow("thank", "you"), pick("you", "you")], 5);
        assert_eq!(learning.follows("thank")[0].count, 3);
        assert!(learning.undo(third));
        assert_eq!(learning.follows("thank")[0].count, 2);
        learning.commit(4, &[follow("thank", "goodness")], 5);
        let texts: Vec<&str> = learning
            .follows("thank")
            .iter()
            .map(|f| f.text.as_str())
            .collect();
        assert_eq!(texts, ["you", "goodness"]);
        // Written and read again, it gives the same; the undone one stays undone.
        learning.flush();
        drop(learning);
        let mut again = Learning::open(&dir);
        assert_eq!(again.follows("thank")[0].count, 2);
        assert!(again.snapshot_text().contains("f\tthank\tyou\t2\t0\n"));
        // Exported and added to another store, counts add up.
        let path = dir.join("export.tsv");
        again.export(&path).unwrap();
        again.merge(&path).unwrap();
        assert_eq!(again.follows("thank")[0].count, 4);
        again.clear();
        assert!(again.follows("thank").is_empty());
        assert!(again.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_main_way_of_typing_needs_twenty_commits_and_six_in_ten() {
        let mut learning = Learning::in_memory();
        let by = |reading: Reading| Record::Pick {
            key: "k".to_owned(),
            text: "字".to_owned(),
            readings: reading_bit(reading),
        };
        for _ in 0..19 {
            learning.commit(1, &[by(Reading::Quick)], 0);
        }
        assert_eq!(learning.primary(), None);
        learning.commit(1, &[by(Reading::Quick)], 0);
        assert_eq!(learning.primary(), Some(Reading::Quick));
        // English and Japanese do not count.
        for _ in 0..300 {
            learning.commit(1, &[by(Reading::English)], 0);
        }
        assert_eq!(learning.primary(), Some(Reading::Quick));
        for _ in 0..14 {
            learning.commit(1, &[by(Reading::Jyutping)], 0);
        }
        // 20 of 34 is not six in ten.
        assert_eq!(learning.primary(), None);
        for _ in 0..200 {
            learning.commit(1, &[by(Reading::Jyutping)], 0);
        }
        assert_eq!(learning.primary(), Some(Reading::Jyutping));
    }
}
