//! The order of the menu, as `docs/TYPING.md` sets it out.
//!
//! [`Lexicon::candidates`] finds what the letters can be read as; this
//! module decides what comes first.

use std::collections::HashMap;

use crate::candidate::{Candidate, Category, Config, Segment};
use crate::compose::{compose, join_pieces, ComposeOptions};
use crate::datetime;
use crate::format::{COST_PER_NAT, MAX_COST};
use crate::kind::{DictKind, Language, Reading};
use crate::learn::{reading_bit, Learning, RankGroup, CONTEXT_START, RAW_WORD_AFTER};
use crate::lexicon::Lexicon;
use crate::settings::{Primary, Script, Settings, Translation};

/// The letters that open the menu of emoji, and the key of that menu's
/// line in the emoji dictionary (`data/scripts/tables.py` writes it).
pub const EMOJI_MENU: &str = "emoji";

/// The numbers the order depends on. They are set by measuring, see
/// `docs/ARCHITECTURE.md`.
#[derive(Clone, Debug, PartialEq)]
pub struct Tuning {
    /// The cost of supposing the letters are no word of any dictionary
    /// (a name, an abbreviation), before counting the letters.
    pub letters_prior: u32,
    /// The cost of each letter under that supposition.
    pub letter_cost: u32,
    /// The share of the user's commits each reading is given before
    /// anything is known, by [`Reading::index`].
    pub default_share: [f64; Reading::ALL.len()],
    /// How many commits the shares above weigh as much as.
    pub share_strength: f64,
    /// How many commits a main way of typing set by hand weighs as much as.
    pub fixed_primary_commits: f64,
    /// Cost added to a candidate that completes the letters to a longer key.
    pub completion_cost: u32,
    /// Places kept for the main way of typing at the top.
    pub primary_places: usize,
    /// Most English completions.
    pub english_completions: usize,
    /// Most completions of the main way of typing.
    pub primary_completions: usize,
    /// Most translations added to the menu.
    pub translations: usize,
    /// Next to whole words a sentence is offered only when its cost is at
    /// most this much above the best of them.
    pub sentence_margin: u32,
    /// Where another reading has a whole word, a sentence goes before it
    /// only when its cost is lower by this much.
    pub sentence_behind: u32,
    /// A candidate of another reading than the main one whose cost is at
    /// least this is never one of the best of its reading: it has no
    /// frequency of its own.
    pub unknown_cost: u32,
    /// A word goes first when the character before makes a dictionary
    /// word with it (打 and 字 make 打字) and that word is at least this
    /// sure a continuation of the character, as a cost: `-ln` of the
    /// word's count over the character's.
    pub context_word_cost: u32,
}

impl Default for Tuning {
    fn default() -> Tuning {
        Tuning {
            letters_prior: 8 * COST_PER_NAT,
            letter_cost: (3.258 * f64::from(COST_PER_NAT)) as u32,
            // Quick, Cangjie, Jyutping, Pinyin, English, EnglishZh, Emoji, Japanese.
            // Japanese at 0.02: at 0.05 single kana (を for `wo`, に for `ni`)
            // took the first place from Chinese for one pinyin word in
            // seventeen (`hoho hitrate --primary auto`); below 0.02 nothing
            // more is gained.
            default_share: [0.23, 0.08, 0.23, 0.11, 0.28, 0.04, 0.01, 0.02],
            share_strength: 20.0,
            fixed_primary_commits: 100.0,
            completion_cost: 2 * COST_PER_NAT,
            primary_places: 3,
            english_completions: 3,
            primary_completions: 5,
            translations: 4,
            sentence_margin: 8 * COST_PER_NAT,
            sentence_behind: 3 * COST_PER_NAT,
            unknown_cost: 16 * COST_PER_NAT,
            // One in two hundred: 打字 is 1.6% of 打, 我的 0.6% of 我.
            // Measured with `hoho hitrate --sample 4`: at 1 in 100 Quick
            // gains less (78.60% against 78.87%), at 1 in 50 nothing;
            // Pinyin loses 0.2 points at any setting (嘛 after a word that
            // makes 嘛 a word, where 嗎 was meant).
            context_word_cost: (5.298 * f64::from(COST_PER_NAT)) as u32,
        }
    }
}

/// Where an item of the menu comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Source {
    /// One reading of the letters.
    Reading(Reading),
    /// A separate lookup by tone and pronunciation.
    Homophone(Reading),
    /// A sentence whose pieces come from more than one reading.
    Mixed,
    /// A Latin-script word or name, preserving its spelling and punctuation.
    Latin,
    /// Korean composed from the current input.
    Korean,
    /// The letters themselves.
    Letters,
    /// A word of the user's own.
    Own,
    /// The date or the time.
    Date,
    /// A translation of another item, into this language.
    Translation(Language),
}

/// One line of the menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    /// The text shown and committed.
    pub text: String,
    /// The text learning counts: the dictionary's own writing, before a
    /// capital at the start of a sentence and before Simplified forms.
    pub base: String,
    /// The letters this item stands for, in lower case.
    pub key: String,
    /// How many letters of the input it covers, from the start.
    pub consumed: usize,
    /// Where it comes from.
    pub source: Source,
    /// The readings that give this text for these letters, as
    /// [`reading_bit`]s.
    pub readings: u8,
    /// How it relates to the letters.
    pub category: Category,
    /// The pieces of a sentence.
    pub segments: Vec<Segment>,
    /// Primary source shown beside this candidate.
    pub note: String,
    /// Extra word lists that also supplied this exact spelling. Kept
    /// separate from readings so displaying details never affects learning.
    pub other_sources: Vec<&'static str>,
}

/// What the ranking needs to know besides the letters.
#[derive(Clone, Copy, Debug, Default)]
pub struct Query<'a> {
    /// The letters as typed, capitals kept.
    pub input: &'a str,
    /// The word was typed with Shift: only English, the letters first.
    pub english_only: bool,
    /// English is being written: an English word goes first.
    pub english_first: bool,
    /// Japanese is being written: Japanese goes first.
    pub japanese_first: bool,
    /// The word starts a sentence: English gets a capital.
    pub capitalize: bool,
    /// The time, for `date` and `now`.
    pub time_ms: Option<u64>,
    /// What is right before, for the first part of a sentence made of
    /// several: [`CONTEXT_START`] at the start of a sentence, or a Chinese
    /// character; `None` when unknown.
    pub before: Option<&'a str>,
}

fn nats(n: u32) -> u64 {
    u64::from(n) * u64::from(COST_PER_NAT)
}

pub(crate) fn note_of(source: Source, category: Category) -> &'static str {
    match source {
        Source::Homophone(Reading::Jyutping) => "粵同音",
        Source::Homophone(_) => "普同音",
        Source::Reading(Reading::Japanese) => "日文",
        Source::Mixed => "拼句",
        Source::Reading(_) if category == Category::Sentence => "拼句",
        Source::Reading(Reading::Quick) => "速成",
        Source::Reading(Reading::Cangjie) => "倉頡",
        Source::Reading(Reading::Jyutping) => "粵拼",
        Source::Reading(Reading::Pinyin) => "拼音",
        Source::Reading(Reading::English) => "英文",
        Source::Reading(Reading::Emoji) => "符號",
        Source::Reading(Reading::EnglishZh) | Source::Translation(Language::Chinese) => "中譯",
        Source::Translation(Language::Japanese) => "日譯",
        Source::Translation(Language::English) => "英譯",
        Source::Translation(Language::Korean) => "韓譯",
        Source::Translation(Language::German) => "德譯",
        Source::Translation(Language::French) => "法譯",
        Source::Translation(Language::Spanish) => "西譯",
        Source::Translation(Language::Italian) => "意譯",
        Source::Letters => "原文",
        Source::Own => "學習",
        Source::Korean => "韓文",
        Source::Latin => "外語",
        Source::Date => "日期",
    }
}

impl Item {
    /// Collect distinct alternatives only for rows that reach the visible
    /// page. The main reading stays first regardless of dictionary order.
    pub(crate) fn source_details(&self) -> Vec<String> {
        let mut labels = Vec::new();
        let mut add = |label: &str| {
            if label != self.note && !labels.iter().any(|s| s == label) {
                labels.push(label.to_owned());
            }
        };
        for reading in Reading::ALL {
            if self.readings & reading_bit(reading) != 0 {
                add(note_of(Source::Reading(reading), Category::Exact));
            }
        }
        for part in &self.segments {
            add(note_of(Source::Reading(part.reading), Category::Exact));
        }
        for source in &self.other_sources {
            add(source);
        }
        if !labels.is_empty() {
            labels.insert(0, self.note.clone());
        }
        labels
    }
}

fn is_kana(c: char) -> bool {
    ('\u{3040}'..='\u{30ff}').contains(&c)
}

pub(crate) fn is_lower_word(text: &str) -> bool {
    text.chars().any(|c| c.is_ascii_lowercase())
        && text.chars().all(|c| c.is_ascii_lowercase() || c == '\'')
}

pub(crate) fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_ascii_uppercase().to_string() + chars.as_str(),
        None => String::new(),
    }
}

/// Writes an English word with the capitals the user typed: all capitals
/// when every typed letter is one, otherwise a capital wherever the typed
/// letter at that place is one.
fn with_typed_case(word: &str, typed: &str) -> String {
    let letters: Vec<char> = typed.chars().filter(char::is_ascii_alphabetic).collect();
    if letters.len() >= 2 && letters.iter().all(char::is_ascii_uppercase) {
        return word.to_ascii_uppercase();
    }
    let mut out = String::with_capacity(word.len());
    let mut at = 0;
    for c in word.chars() {
        if c.is_ascii_alphabetic() {
            let upper = letters.get(at).is_some_and(char::is_ascii_uppercase);
            out.push(if upper { c.to_ascii_uppercase() } else { c });
            at += 1;
        } else {
            out.push(c);
        }
    }
    out
}

/// The menu being put together: items in order, each text once per number
/// of letters covered.
struct Menu<'a> {
    lexicon: &'a Lexicon,
    items: Vec<Item>,
    seen: HashMap<(String, usize), usize>,
}

impl<'a> Menu<'a> {
    fn push(&mut self, item: Item) {
        use std::collections::hash_map::Entry;
        match self.seen.entry((item.text.clone(), item.consumed)) {
            Entry::Occupied(position) => {
                self.items[*position.get()].readings |= item.readings;
            }
            Entry::Vacant(position) => {
                position.insert(self.items.len());
                self.items.push(item);
            }
        }
    }

    fn item(&self, candidate: &Candidate) -> Item {
        let source = match candidate.reading {
            Some(reading) => Source::Reading(reading),
            None => Source::Mixed,
        };
        let mut readings = 0;
        match candidate.reading {
            Some(reading) => readings |= reading_bit(reading),
            None => {
                // A mixed sentence counts for the reading most of its letters use.
                let mut letters = [0usize; Reading::ALL.len()];
                for segment in &candidate.segments {
                    letters[segment.reading.index()] += segment.len;
                }
                if let Some(most) = Reading::ALL.into_iter().max_by_key(|r| letters[r.index()]) {
                    readings |= reading_bit(most);
                }
            }
        }
        let key = if candidate.category == Category::Prefix {
            candidate.key.clone()
        } else {
            // A completion is learned under the letters typed, not its own key.
            String::new()
        };
        Item {
            text: candidate.text.clone(),
            base: candidate.text.clone(),
            key,
            consumed: candidate.consumed,
            source,
            readings,
            category: candidate.category,
            segments: candidate.segments.clone(),
            note: note_of(source, candidate.category).to_owned(),
            other_sources: Vec::new(),
        }
    }

    fn add(&mut self, candidate: &Candidate) {
        let item = self.item(candidate);
        self.push(item);
    }

    fn plain(&self, text: &str, source: Source, category: Category, consumed: usize) -> Item {
        Item {
            text: text.to_owned(),
            base: text.to_owned(),
            key: String::new(),
            consumed,
            source,
            readings: 0,
            category,
            segments: Vec::new(),
            note: note_of(source, category).to_owned(),
            other_sources: Vec::new(),
        }
    }

    /// The language an item is written in, when it is one a translation
    /// table can translate from.
    fn language_of(item: &Item) -> Option<Language> {
        match item.source {
            Source::Latin => crate::languages::language(&item.note),
            Source::Korean => Some(Language::Korean),
            Source::Reading(Reading::Japanese) => Some(Language::Japanese),
            Source::Reading(Reading::English) => Some(Language::English),
            Source::Reading(reading) if reading.is_chinese() => Some(Language::Chinese),
            Source::Mixed if item.segments.iter().all(|s| s.reading.is_chinese()) => {
                Some(Language::Chinese)
            }
            Source::Own if !item.base.chars().any(is_kana) && item.base.chars().any(is_han) => {
                Some(Language::Chinese)
            }
            _ => None,
        }
    }

    /// Insert exact short forms before applying learning and manual preferences.
    /// The dictionary is optional so an older language pack still works.
    fn add_short_forms(
        &mut self,
        key: &str,
        settings: &Settings,
        tail: &mut Vec<Item>,
        date_key: bool,
    ) -> Vec<&'a str> {
        if key.len() < 3 || !settings.reading_enabled(Reading::English) {
            return Vec::new();
        }
        let Some(dict) = self.lexicon.table(DictKind::Languages) else {
            return Vec::new();
        };
        let mut added = Vec::new();
        let mut keep_case = Vec::new();
        let mut slot = None;
        for (language, value) in crate::languages::short_forms(dict, Language::English, key) {
            let english = language == Language::English;
            if !english
                && (!translation_target(settings, language)
                    || (language == Language::Chinese
                        && !settings.reading_enabled(Reading::EnglishZh)))
            {
                continue;
            }
            if english {
                keep_case.push(value);
            }
            let same = |item: &Item| item.base == value && item.consumed == key.len();
            if added.iter().any(same) {
                continue;
            }
            if let Some(index) = self.items.iter().position(same) {
                slot.get_or_insert(index);
                let existing = self.items.remove(index);
                if existing.source != Source::Letters && existing.category == Category::Exact {
                    added.push(existing);
                    continue;
                }
            }
            tail.retain(|item| !same(item));
            let source = if english {
                Source::Reading(Reading::English)
            } else {
                Source::Translation(language)
            };
            let mut row = self.plain(value, source, Category::Exact, key.len());
            row.key = key.into();
            if english {
                row.readings = reading_bit(Reading::English);
            }
            added.push(row);
        }
        if added.is_empty() {
            return Vec::new();
        }
        // Keep an existing literal first, except for dedicated calendar
        // shortcuts like tmr. Learned choices and user pins still apply later.
        let at = if date_key
            || slot == Some(0)
            || self
                .items
                .first()
                .is_none_or(|i| i.source == Source::Letters || i.category != Category::Exact)
        {
            0
        } else {
            1
        };
        let at = at.min(self.items.len());
        self.items.splice(at..at, added);
        keep_case
    }

    /// The translations of an item into every other language the user
    /// wants, from whichever tables are loaded: each language that can be
    /// typed is translated into each of the others, see
    /// [`DictKind::translation`].
    fn translations_of(
        &self,
        item: &Item,
        wanted: Translation,
        settings: &Settings,
        explicit: bool,
    ) -> Vec<Item> {
        let from = match item.source {
            Source::Translation(to) if explicit => to,
            Source::Reading(Reading::EnglishZh) if explicit => Language::Chinese,
            _ => match Self::language_of(item) {
                Some(from) => from,
                None => return Vec::new(),
            },
        };
        // The key of an English word is its letters in lower case, as in
        // the English dictionary (`dont` for `don't`).
        let key = match from {
            Language::English => letters_key(&item.base),
            _ => item.base.clone(),
        };
        let mut found = Vec::new();
        if explicit {
            if let Some(dict) = self.lexicon.table(DictKind::Languages) {
                for (to, text) in crate::languages::short_forms(dict, from, &item.base) {
                    if to != from {
                        found.push(self.plain(
                            text,
                            Source::Translation(to),
                            Category::Exact,
                            item.consumed,
                        ));
                    }
                }
            }
        }
        let mut missing = false;
        for to in [Language::Chinese, Language::English, Language::Japanese] {
            if to == from || !wanted.shows(to) || (!explicit && !translation_target(settings, to)) {
                continue;
            }
            let kind = match DictKind::translation(from, to) {
                Some(kind) => kind,
                None if from == Language::English && to == Language::Chinese => {
                    if !explicit {
                        // This table is already offered as an independent
                        // reading. Consult the fallback only for missing words.
                        missing |= settings.reading_enabled(Reading::EnglishZh);
                        continue;
                    }
                    DictKind::EnglishZh
                }
                None => continue,
            };
            // Two English words for a Chinese one and two Japanese for an
            // English one; otherwise the best one.
            let most = match (from, to) {
                _ if explicit => 12,
                (Language::Chinese, Language::English)
                | (Language::English, Language::Japanese) => 2,
                _ => 1,
            };
            let Some(entries) = self
                .lexicon
                .table(kind)
                .and_then(|table| table.get(key.as_bytes()))
            else {
                missing = true;
                continue;
            };
            for entry in entries.iter().take(most) {
                found.push(self.plain(
                    entry.text,
                    Source::Translation(to),
                    Category::Exact,
                    item.consumed,
                ));
            }
        }
        // The legacy three-language tables and their limits stay intact.
        // The explicit path is also used to recognise a hidden learned pick.
        if explicit
            || (matches!(item.category, Category::Exact | Category::Sentence)
                && (Language::ADDITIONAL.contains(&from)
                    || (wanted == Translation::Follow
                        && additional_languages(settings).next().is_some())
                    || (missing && item.base.chars().nth(1).is_some())))
        {
            if let Some(dict) = self.lexicon.table(DictKind::Languages) {
                let mut add = |language| {
                    let mut exists = false;
                    for (to, text) in crate::languages::translations(dict, language, &item.base) {
                        exists = true;
                        if !explicit && !translation_target(settings, to) {
                            continue;
                        }
                        if !explicit && from == Language::English && to == Language::Chinese {
                            let built_in = self
                                .lexicon
                                .table(DictKind::EnglishZh)
                                .is_some_and(|table| table.get(key.as_bytes()).is_some());
                            if built_in || !settings.reading_enabled(Reading::EnglishZh) {
                                continue;
                            }
                        }
                        if !found
                            .iter()
                            .any(|row| row.source == Source::Translation(to))
                        {
                            found.push(self.plain(
                                text,
                                Source::Translation(to),
                                Category::Exact,
                                item.consumed,
                            ));
                        }
                    }
                    exists
                };
                if !add(from) {
                    // English and German, for instance, can share a headword.
                    // Fall back to the alternate source of the exact same row.
                    item.other_sources
                        .iter()
                        .filter_map(|s| crate::languages::language(s))
                        .any(add);
                }
            }
        }
        found
    }
}

fn additional_languages(settings: &Settings) -> impl Iterator<Item = &str> {
    settings
        .extra_languages
        .iter()
        .map(String::as_str)
        .filter(|name| matches!(*name, "de" | "fr" | "es" | "it" | "ko"))
}

fn translation_target(settings: &Settings, to: Language) -> bool {
    match settings.translation {
        Translation::Follow => match to {
            Language::English => settings.reading_enabled(Reading::English),
            Language::Japanese => settings.reading_enabled(Reading::Japanese),
            Language::Chinese => Reading::CHINESE_METHODS
                .into_iter()
                .any(|r| settings.reading_enabled(r)),
            _ => settings
                .extra_languages
                .iter()
                .any(|name| name == to.name()),
        },
        Translation::Auto => !Language::ADDITIONAL.contains(&to),
        other => other.shows(to),
    }
}

/// Explicit lookup never changes the enabled languages or the base menu.
pub(crate) fn look_up_translations(engine: &crate::Engine, item: &Item, time_ms: u64) -> Vec<Item> {
    let menu = Menu {
        lexicon: engine.lexicon(),
        items: Vec::new(),
        seen: HashMap::new(),
    };
    let mut rows = menu.translations_of(item, Translation::Auto, engine.settings(), true);
    if let Some(zh) = crate::regional::term_translation(&item.base) {
        rows.insert(
            0,
            menu.plain(
                zh,
                Source::Translation(Language::Chinese),
                Category::Exact,
                item.consumed,
            ),
        );
    }
    let mut seen = std::collections::HashSet::new();
    let key = format!("tr:{}:{}", item.key, item.base);
    for row in &mut rows {
        row.key = key.clone();
        if row.source == Source::Translation(Language::Chinese) {
            row.text = match engine.settings().script {
                Script::Taiwan => crate::regional::localize(&row.text),
                Script::Simplified => engine.lexicon().to_simplified(&row.text),
                Script::Traditional => continue,
            };
        }
    }
    rows.retain(|r| {
        if let Source::Translation(to) = r.source {
            if Language::ADDITIONAL.contains(&to)
                && !engine
                    .settings()
                    .extra_languages
                    .iter()
                    .any(|name| name == to.name())
            {
                return false;
            }
        }
        seen.insert(r.text.clone())
    });
    // Rank only the visible translations of this exact source word.
    // Equal scores retain dictionary order, including on the first lookup.
    let learning = engine.learning();
    if !learning.picks(&key).is_empty() {
        let orders = [RankGroup::Character, RankGroup::Phrase, RankGroup::Other]
            .map(|group| ChoiceOrder::for_key(learning, engine.settings(), &key, group));
        rows.sort_by_key(|row| {
            let order = &orders[RankGroup::of(&row.base) as usize];
            let count = learning.count(&key, &row.base);
            std::cmp::Reverse((
                order.first == Some(row.base.as_str()),
                order.weighted(learning, &key, &row.base, count, Some(time_ms)),
            ))
        });
    }
    rows
}

/// When a complete Chinese spelling is present, keep one plausible
/// Japanese reading and defer its generated variants to later pages.
/// Never demote a learned choice or an established Japanese context.
fn compact_first_page(
    items: &mut Vec<Item>,
    query: &Query,
    settings: &Settings,
    learning: &Learning,
    key: &str,
) {
    if !settings.compact_candidates
        || query.english_only
        || query.japanese_first
        || query.english_first
        || key.len() < 5
    {
        return;
    }
    let is_zh = |item: &Item| {
        item.consumed == key.len()
            && matches!(item.category, Category::Exact | Category::Sentence)
            && Menu::language_of(item) == Some(Language::Chinese)
            && item.source != Source::Reading(Reading::EnglishZh)
            && item.base.chars().filter(|c| is_han(*c)).count() >= 2
    };
    let Some(zh) = items.iter().take(4).position(is_zh) else {
        return;
    };
    let japanese = |item: &Item| item.source == Source::Reading(Reading::Japanese);
    if zh > 0 && japanese(&items[0]) {
        // Prefer complete Mandarin/Cantonese over a mechanically segmented reading.
        if items[0].category != Category::Sentence || learning.count(key, &items[0].base) > 0 {
            return;
        }
        let preferred = items.remove(zh);
        items.insert(0, preferred);
    }
    if !is_zh(&items[0]) {
        return;
    }
    // Preserve a real negative with a polite alternative, even if the same
    // spelling is also a Chinese word (shinai → しない, しません).
    if items
        .iter()
        .take(4)
        .any(|i| japanese(i) && i.base.ends_with("ない"))
        && items
            .iter()
            .take(9)
            .any(|i| i.category == Category::Variant && i.base.ends_with("ません"))
    {
        return;
    }
    let mut one = false;
    let mut later = Vec::new();
    let mut index = 0;
    while index < settings.page_size.min(items.len()) {
        let item = &items[index];
        let weak = japanese(item)
            && (matches!(item.category, Category::Variant | Category::Sentence)
                || std::mem::replace(&mut one, true))
            || item.source == Source::Latin && item.category == Category::Completion;
        if weak && learning.count(key, &item.base) == 0 {
            later.push(items.remove(index));
        } else {
            index += 1;
        }
    }
    items.splice(index..index, later);
}

/// The letters of an English word in lower case: the key of the English
/// dictionary and of the tables that translate English.
fn letters_key(text: &str) -> String {
    text.chars()
        .filter(char::is_ascii_alphabetic)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// Places from the top in which a word the character before makes a
/// dictionary word with is looked for.
const CONTEXT_WORD_PLACES: usize = 9;

/// The cost of a share of the user's commits.
fn share_cost(share: f64) -> u64 {
    let nats = -share.max(1e-9).ln();
    (nats.max(0.0) * f64::from(COST_PER_NAT)) as u64
}

/// How unlikely the user is to type each reading, as a cost: from what
/// they committed lately, and before that from fixed shares.
pub(crate) fn reading_costs(
    learning: &Learning,
    settings: &Settings,
    tuning: &Tuning,
) -> [u64; Reading::ALL.len()] {
    let (usage, total) = learning.usage();
    let mut counts = [0.0f64; Reading::ALL.len()];
    let mut all = f64::from(total) + tuning.share_strength;
    for reading in Reading::ALL {
        counts[reading.index()] = f64::from(usage[reading.index()])
            + tuning.share_strength * tuning.default_share[reading.index()];
    }
    if let Primary::Fixed(reading) = settings.primary {
        counts[reading.index()] += tuning.fixed_primary_commits;
        all += tuning.fixed_primary_commits;
    }
    let mut costs = [0u64; Reading::ALL.len()];
    for reading in Reading::ALL {
        costs[reading.index()] = share_cost(counts[reading.index()] / all);
    }
    costs
}

/// The main way of typing Chinese in use now: the one set by hand, or the
/// one found from the commits. `None` when it is not known or switched off.
pub fn primary_now(learning: &Learning, settings: &Settings) -> Option<Reading> {
    let primary = match settings.primary {
        Primary::Fixed(reading) => Some(reading),
        Primary::Auto => learning.primary(),
    };
    primary.filter(|reading| settings.reading_enabled(*reading))
}

/// English entries of one key with a lower-case spelling before the same
/// word with capitals (`apple`, `Apple`); other spellings keep their order.
fn english_case_order<'a>(entries: &[&'a Candidate]) -> Vec<&'a Candidate> {
    let mut ordered: Vec<&Candidate> = Vec::with_capacity(entries.len());
    for candidate in entries {
        let lower = candidate.text.to_ascii_lowercase();
        let first = ordered
            .iter()
            .position(|c| c.text.to_ascii_lowercase() == lower);
        match first {
            Some(at) if candidate.text == lower => ordered.insert(at, candidate),
            Some(at) => {
                let end = ordered[at..]
                    .iter()
                    .position(|c| c.text.to_ascii_lowercase() != lower)
                    .map_or(ordered.len(), |n| at + n);
                ordered.insert(end, candidate);
            }
            None => ordered.push(candidate),
        }
    }
    ordered
}

/// The menu for letters typed with Shift: the letters themselves, then
/// English words with the capitals the user typed.
fn english_menu(lexicon: &Lexicon, config: &Config, tuning: &Tuning, query: &Query) -> Vec<Item> {
    let lowered = query.input.to_ascii_lowercase();
    let mut menu = Menu {
        lexicon,
        items: Vec::new(),
        seen: HashMap::new(),
    };
    let mut letters = menu.plain(
        query.input,
        Source::Letters,
        Category::Exact,
        query.input.len(),
    );
    letters.key = lowered.clone();
    menu.push(letters);
    let Some(dict) = lexicon.dict(Reading::English) else {
        return menu.items;
    };
    let mut words: Vec<String> = Vec::new();
    if let Some(entries) = dict.get(lowered.as_bytes()) {
        words.extend(entries.iter().take(4).map(|e| e.text.to_owned()));
    }
    if lowered.len() >= config.english_completion_min {
        let mut longer: Vec<(u32, String)> = Vec::new();
        for found in dict.completions(lowered.as_bytes(), tuning.english_completions) {
            if let Some(entry) = found.entries.first() {
                longer.push((entry.cost, entry.text.to_owned()));
            }
        }
        longer.sort();
        words.extend(longer.into_iter().map(|(_, text)| text));
    }
    for word in words {
        let mut item = menu.plain(
            &with_typed_case(&word, query.input),
            Source::Reading(Reading::English),
            Category::Exact,
            query.input.len(),
        );
        item.key = lowered.clone();
        item.readings = reading_bit(Reading::English);
        menu.push(item);
    }
    menu.items
}

/// The menu for `emoji`: the emoji chosen under these letters, the one
/// fixed in the first place and then the most often chosen first; then
/// every emoji in the order of the dictionary's line for these letters
/// (the common ones first). The English word stays at the start of the
/// second page, however often it is chosen. `None` when the dictionary
/// has no such line.
fn emoji_menu(
    lexicon: &Lexicon,
    learning: &Learning,
    settings: &Settings,
    query: &Query,
) -> Option<Vec<Item>> {
    let entries = lexicon
        .dict(Reading::Emoji)?
        .get(EMOJI_MENU.as_bytes())
        .filter(|entries| !entries.is_empty())?;
    let item = |text: &str, reading: Reading| Item {
        text: text.to_owned(),
        base: text.to_owned(),
        key: EMOJI_MENU.to_owned(),
        consumed: query.input.len(),
        source: Source::Reading(reading),
        readings: reading_bit(reading),
        category: Category::Exact,
        segments: Vec::new(),
        note: note_of(Source::Reading(reading), Category::Exact).to_owned(),
        other_sources: Vec::new(),
    };
    let emoji: Vec<Item> = entries
        .iter()
        .map(|e| item(e.text, Reading::Emoji))
        .collect();
    let order = ChoiceOrder::for_key(learning, settings, EMOJI_MENU, RankGroup::Other);
    let pinned = order.first;
    // Equal scores keep the order of the menu.
    let mut chosen: Vec<(bool, u64, usize)> = learning
        .picks(EMOJI_MENU)
        .iter()
        .filter(|pick| pick.count > 0 && !pick.raw)
        .filter_map(|pick| {
            let at = emoji.iter().position(|item| item.base == pick.text)?;
            Some((
                pinned != Some(pick.text.as_str()),
                u64::MAX
                    - order.weighted(learning, EMOJI_MENU, &pick.text, pick.count, query.time_ms),
                at,
            ))
        })
        .collect();
    chosen.sort_unstable();
    let picked: Vec<usize> = chosen.into_iter().map(|(_, _, at)| at).collect();
    let mut items: Vec<Item> = picked.iter().map(|&at| emoji[at].clone()).collect();
    items.extend(
        emoji
            .into_iter()
            .enumerate()
            .filter(|(at, _)| !picked.contains(at))
            .map(|(_, item)| item),
    );
    let word = lexicon
        .dict(Reading::English)
        .filter(|_| settings.reading_enabled(Reading::English))
        .and_then(|dict| dict.get(EMOJI_MENU.as_bytes()))
        .and_then(|entries| entries.first());
    if let Some(word) = word {
        let mut english = item(word.text, Reading::English);
        if query.capitalize && is_lower_word(&english.text) {
            english.text = capitalized(&english.text);
        }
        let at = settings.page_size.clamp(1, 9).min(items.len());
        items.insert(at, english);
    }
    Some(items)
}

/// Puts the menu for `query` in order, including explicit user preferences.
pub fn rank(
    lexicon: &Lexicon,
    learning: &Learning,
    settings: &Settings,
    config: &Config,
    tuning: &Tuning,
    query: &Query,
) -> Vec<Item> {
    let mut items = rank_automatic(lexicon, learning, settings, config, tuning, query);
    learning
        .preferences
        .arrange(&mut items, query, settings, lexicon, true);
    items
}

pub(crate) fn rank_automatic(
    lexicon: &Lexicon,
    learning: &Learning,
    settings: &Settings,
    config: &Config,
    tuning: &Tuning,
    query: &Query,
) -> Vec<Item> {
    if query.input.is_empty() {
        return Vec::new();
    }
    if query.english_only {
        return english_menu(lexicon, config, tuning, query);
    }
    let lowered = query.input.to_ascii_lowercase();
    if lowered == EMOJI_MENU && settings.reading_enabled(Reading::Emoji) {
        if let Some(items) = emoji_menu(lexicon, learning, settings, query) {
            return items;
        }
    }
    let len = lowered.len();
    let primary = primary_now(learning, settings);
    let prior = reading_costs(learning, settings, tuning);
    let letters_cost = u64::from(tuning.letters_prior) + u64::from(tuning.letter_cost) * len as u64;

    let mut config = config.clone();
    config.japanese_kanji_numbers = settings.japanese_kanji_numbers;
    // A learned translation or sentence can be missing from the current
    // menu. Do not reconstruct it as an independent personal word if it
    // is missing because the user explicitly disabled the source.
    let mut hidden = Vec::new();
    let mut hidden_sources = Vec::new();
    let picks = learning.picks(&lowered);
    let check_hidden_sentence = !picks.is_empty()
        && Reading::SEGMENTAL
            .iter()
            .any(|&r| !settings.reading_enabled(r));
    // A prefix can only occupy so many slots for its reading and length.
    let prefix_limit = |reading: Reading| {
        if Some(reading) == primary || reading == Reading::Japanese {
            config.prefix_limit
        } else if primary.is_none() {
            3
        } else {
            2
        }
    };
    let found: Vec<Candidate> = lexicon
        .generate(&lowered, &config, check_hidden_sentence, prefix_limit)
        .into_iter()
        .filter(|c| {
            // Sentences without a reading are composed again below.
            let Some(reading) = c.reading else {
                return false;
            };
            if settings.reading_enabled(reading)
                && (reading != Reading::EnglishZh
                    || translation_target(settings, Language::Chinese))
            {
                return true;
            }
            if c.consumed == len && !picks.is_empty() {
                if c.category == Category::Exact && hidden_sources.len() < 16 {
                    hidden_sources.push(c.clone());
                }
                if let Some(pick) = picks.iter().find(|p| p.text == c.text && !p.raw) {
                    hidden.push(pick.text.as_str());
                }
            }
            false
        })
        .filter(|c| c.category != Category::Sentence || c.reading == Some(Reading::Japanese))
        .collect();

    let cost_of = |c: &Candidate| -> u64 {
        let reading = c.reading.map_or(0, |r| prior[r.index()]);
        let completion = if c.category == Category::Completion {
            u64::from(tuning.completion_cost)
        } else {
            0
        };
        c.cost + reading + completion
    };
    let is_primary = |c: &Candidate| c.reading.is_some() && c.reading == primary;
    let mut exact: [Vec<&Candidate>; Reading::ALL.len()] = Default::default();
    let mut completions: [Vec<&Candidate>; Reading::ALL.len()] = Default::default();
    let mut kana_forms: Vec<&Candidate> = Vec::new();
    let mut japanese_sentences: Vec<&Candidate> = Vec::new();
    let mut variants = Vec::new();
    let mut prefixes: Vec<&Candidate> = Vec::new();
    for candidate in &found {
        let Some(reading) = candidate.reading else {
            continue;
        };
        match candidate.category {
            Category::Exact => {
                let only_kana = reading == Reading::Japanese
                    && candidate.cost >= u64::from(MAX_COST)
                    && candidate.text.chars().all(is_kana);
                if only_kana {
                    kana_forms.push(candidate);
                } else {
                    exact[reading.index()].push(candidate);
                }
            }
            Category::Completion => completions[reading.index()].push(candidate),
            Category::Sentence => japanese_sentences.push(candidate),
            Category::Variant => variants.push(candidate),
            Category::Prefix => prefixes.push(candidate),
        }
    }
    let english = Reading::English.index();
    exact[english] = english_case_order(&exact[english]);

    // Next to a whole Japanese word, sentences composed out of the same
    // letters are noise when they are much less likely than the word.
    let japanese = Reading::Japanese.index();
    // So are longer words much less likely than it (こんにちはいっと6けん
    // for こんにちは), or without one than the likeliest longer word.
    let reference = exact[japanese]
        .iter()
        .map(|c| c.cost)
        .min()
        .or_else(|| completions[japanese].iter().map(|c| c.cost).min());
    if let Some(best) = reference {
        let limit = best + nats(settings.japanese_completion_margin);
        completions[japanese].retain(|c| c.cost <= limit);
    }
    if let Some(word) = exact[japanese].iter().map(|c| cost_of(c)).min() {
        let limit = word + nats(settings.japanese_sentence_margin);
        japanese_sentences.retain(|c| cost_of(c) <= limit);
    }
    // Kana that are no Japanese word, begin none and make no sentence
    // that reads are hardly what the user means: they go to the very end,
    // and the sentences that do not read are left out.
    let kana_last = exact[japanese].is_empty()
        && completions[japanese].is_empty()
        && !japanese_sentences
            .iter()
            .any(|c| cost_of(c) <= letters_cost);
    if kana_last {
        japanese_sentences.clear();
    }

    // Exclude inflections of a discarded sentence, e.g. た + いない
    // when the input is much more likely to mean 体内.
    variants.retain(|v| {
        exact[japanese]
            .iter()
            .chain(&japanese_sentences)
            .any(|c| c.text == v.key)
    });

    // The sentence, read with the user's own readings.
    let mut options = ComposeOptions {
        enabled: [false; Reading::SEGMENTAL.len()],
        piece_cost: [0; Reading::SEGMENTAL.len()],
        completion_cost: tuning.completion_cost,
        completion_min: [1, 1, 1, 1, config.english_completion_min],
        japanese: settings
            .reading_enabled(Reading::Japanese)
            .then(|| u32::try_from(prior[Reading::Japanese.index()]).unwrap_or(u32::MAX)),
    };
    for (i, reading) in Reading::SEGMENTAL.into_iter().enumerate() {
        options.enabled[i] = settings.reading_enabled(reading);
        options.piece_cost[i] = u32::try_from(prior[reading.index()]).unwrap_or(u32::MAX);
    }
    // Two English words are typed with a space between them, never as one
    // run of letters, so a sentence of English words only is not offered;
    // a sentence of Japanese only is the Japanese sentences' to make.
    let mut sentence = compose(lexicon, lowered.as_bytes(), &config, &options).filter(|s| {
        let only = |reading| s.segments.iter().all(|piece| piece.reading == reading);
        !only(Reading::English) && !only(Reading::Japanese)
    });
    // Compose from dictionary scores. A part is not an independent
    // query: applying the part's choices here rewrites unrelated phrases.
    if let Some(composed) = &mut sentence {
        let segments = &mut composed.segments;
        if let Some(first) = segments.first_mut().filter(|s| {
            query.before == Some(CONTEXT_START) && s.reading.is_chinese() && cannot_start(&s.text)
        }) {
            let entries = lowered
                .get(first.start..first.start + first.len)
                .and_then(|key| {
                    lexicon
                        .dict(first.reading)
                        .and_then(|dict| dict.get(key.as_bytes()))
                });
            if let Some(word) =
                entries.and_then(|words| words.iter().find(|w| !cannot_start(w.text)))
            {
                first.text = word.text.to_owned();
                composed.text = join_pieces(segments);
            }
        }
    }
    let mut menu = Menu {
        lexicon,
        items: Vec::new(),
        seen: HashMap::new(),
    };

    // A candidate of another reading than the main one takes a place of
    // its own only when it has a frequency of its own.
    let known = |c: &Candidate| is_primary(c) || c.cost < u64::from(tuning.unknown_cost);
    let primary_has_exact = primary.is_some_and(|p| !exact[p.index()].is_empty());
    let sentence_cost = sentence.as_ref().map(|s| s.cost);
    let sentence_reads = sentence_cost.is_some_and(|cost| cost <= letters_cost);

    // 3. The best of each reading other than the main one, by cost: the
    // candidate's own cost and how unlikely the user is to type that way.
    enum Lead<'c> {
        Words(Reading, Vec<&'c Candidate>),
        EnglishLonger(Vec<&'c Candidate>),
        Sentence,
    }
    let mut leads: Vec<(u64, usize, Lead<'_>)> = Vec::new();
    let mut english_has_exact = false;
    for reading in Reading::ALL {
        if primary_has_exact && Some(reading) == primary {
            continue;
        }
        let words = &exact[reading.index()];
        let mut candidates: Vec<&Candidate> = Vec::new();
        match reading {
            Reading::English => {
                // One word in its ways of writing (miss, Miss): it stands
                // as one, as good as the best known of them.
                if let Some(first) = words.first() {
                    let lower = first.text.to_ascii_lowercase();
                    let same = words
                        .iter()
                        .take_while(|c| c.text.to_ascii_lowercase() == lower);
                    if same.clone().any(|c| known(c)) {
                        candidates.extend(same);
                    }
                }
            }
            Reading::Japanese => {
                let longer = &completions[reading.index()];
                let best = [words.first(), japanese_sentences.first(), longer.first()]
                    .into_iter()
                    .flatten()
                    .find(|c| known(c));
                candidates.extend(best);
            }
            _ => candidates.extend(words.first().filter(|c| known(c))),
        }
        let best = candidates
            .iter()
            .filter(|c| known(c))
            .map(|c| cost_of(c))
            .min();
        if let Some(cost) = best {
            english_has_exact |= reading == Reading::English;
            leads.push((cost, leads.len(), Lead::Words(reading, candidates)));
        }
    }
    let english_longer: Vec<&Candidate> = completions[english]
        .iter()
        .filter(|c| known(c))
        .take(tuning.english_completions)
        .copied()
        .collect();
    if !primary_has_exact {
        // Without a whole word of the main reading, completions and the
        // sentence compete with the other readings for the first place.
        // Longer English words follow the whole English word when there is one.
        if let Some(first) = english_longer.first().filter(|_| !english_has_exact) {
            leads.push((
                cost_of(first),
                leads.len(),
                Lead::EnglishLonger(english_longer.clone()),
            ));
        }
        // The sentence joins them only when it reads nearly as well as
        // the best of them: two letters a character can be read out of
        // almost any letters.
        let best = leads.iter().map(|(cost, _, _)| *cost).min();
        let near =
            |cost: u64| best.is_none_or(|best| cost <= best + u64::from(tuning.sentence_margin));
        if let Some(cost) = sentence_cost.filter(|cost| sentence_reads && near(*cost)) {
            leads.push((cost, leads.len(), Lead::Sentence));
        }
    }
    // A ready-made word is a better guess than words put together: the
    // sentence goes before one only when it is clearly more likely.
    let behind = u64::from(tuning.sentence_behind);
    leads.sort_by_key(|(cost, at, lead)| match lead {
        Lead::Sentence => (*cost + behind, *at),
        _ => (*cost, *at),
    });

    let dates: Vec<Item> = match query.time_ms {
        Some(time) => datetime::forms(&lowered, time, settings.utc_offset_minutes)
            .into_iter()
            .map(|text| {
                let mut item = menu.plain(&text, Source::Date, Category::Exact, len);
                if matches!(lowered.as_str(), "time" | "now") {
                    item.note = "時間".into();
                }
                item
            })
            .collect(),
        None => Vec::new(),
    };

    // 2. The main way of typing: its whole words, the first places.
    let mut held: Vec<&Candidate> = Vec::new();
    if let Some(p) = primary.filter(|_| primary_has_exact) {
        // A whole English or Japanese word that is far more common than
        // the best word of the main way of typing goes before it.
        let best = exact[p.index()].iter().map(|c| cost_of(c)).min();
        let margin = nats(settings.overtake_margin);
        for (cost, _, lead) in &leads {
            let Lead::Words(reading, candidates) = lead else {
                continue;
            };
            let whole = matches!(reading, Reading::English | Reading::Japanese)
                && candidates
                    .first()
                    .is_some_and(|c| c.category == Category::Exact);
            if whole && best.is_some_and(|best| cost + margin <= best) {
                for candidate in candidates {
                    menu.add(candidate);
                }
            }
        }
        for candidate in exact[p.index()].iter().take(tuning.primary_places) {
            menu.add(candidate);
        }
    } else {
        // Nothing reads well: the letters themselves go first.
        let best = leads.iter().map(|(cost, _, _)| *cost).min();
        if best.is_some_and(|cost| cost > letters_cost) {
            let mut letters = menu.plain(query.input, Source::Letters, Category::Exact, len);
            letters.key = lowered.clone();
            menu.push(letters);
        }
    }
    let mut sentence_placed = false;
    for (_, _, lead) in &leads {
        match lead {
            Lead::Words(reading, candidates) => {
                for candidate in candidates {
                    menu.add(candidate);
                }
                if *reading == Reading::English {
                    for item in &dates {
                        menu.push(item.clone());
                    }
                }
            }
            Lead::EnglishLonger(candidates) => {
                for candidate in candidates {
                    menu.add(candidate);
                }
            }
            Lead::Sentence => {
                if let Some(composed) = &sentence {
                    menu.add(composed);
                    sentence_placed = true;
                }
            }
        }
    }
    for candidate in &english_longer {
        menu.add(candidate);
    }
    for item in dates {
        menu.push(item);
    }
    // 4. The other whole words: the main reading's first, then by cost.
    // Characters without a frequency of their own wait at the end.
    let mut best_whole: Option<u64> = None;
    if let Some(p) = primary {
        for candidate in &exact[p.index()] {
            let cost = cost_of(candidate);
            if best_whole.is_none_or(|best| cost < best) {
                best_whole = Some(cost);
            }
            if candidate.cost < u64::from(tuning.unknown_cost) {
                menu.add(candidate);
            } else {
                held.push(candidate);
            }
        }
    }
    let mut rest: Vec<&Candidate> = Vec::new();
    for reading in Reading::ALL {
        if Some(reading) == primary {
            continue;
        }
        for candidate in &exact[reading.index()] {
            if known(candidate) {
                rest.push(candidate);
            } else {
                held.push(candidate);
            }
        }
    }
    rest.sort_by_key(|c| cost_of(c));
    if let Some(cost) = rest.first().map(|c| cost_of(c)) {
        if best_whole.is_none_or(|best| cost < best) {
            best_whole = Some(cost);
        }
    }
    for candidate in rest {
        menu.add(candidate);
    }
    let whole_words = !menu.items.is_empty();

    // 5. Words the letters begin, then the sentence and what else covers
    // all the letters.
    let mut longer: Vec<&Candidate> = Vec::new();
    for reading in Reading::ALL {
        let most = match reading {
            Reading::English => 0,
            _ if Some(reading) == primary => tuning.primary_completions,
            Reading::Japanese => 2,
            _ if primary.is_none() => 2,
            _ => 1,
        };
        // A longer word without a frequency of its own (妖言惑眾 for
        // `vkyr`) is no better a guess than any other: it waits with the
        // unknown words at the end.
        let (common, unknown): (Vec<&Candidate>, Vec<&Candidate>) = completions[reading.index()]
            .iter()
            .partition(|c| c.cost < u64::from(tuning.unknown_cost));
        longer.extend(common.into_iter().take(most));
        held.extend(unknown.into_iter().take(most));
    }
    longer.sort_by_key(|c| (!is_primary(c), cost_of(c)));
    if !whole_words {
        // Nothing covers all the letters yet: whatever reads best goes
        // first, and the letters themselves when nothing reads well.
        let best_longer = longer.iter().map(|c| cost_of(c)).min();
        let best_japanese = japanese_sentences.iter().map(|c| cost_of(c)).min();
        let best = [sentence_cost, best_longer, best_japanese]
            .into_iter()
            .flatten()
            .min();
        let nothing_reads = best.is_none_or(|cost| cost > letters_cost);
        if nothing_reads {
            let mut letters = menu.plain(query.input, Source::Letters, Category::Exact, len);
            letters.key = lowered.clone();
            menu.push(letters);
        }
        let mut order: Vec<(u64, u8)> = Vec::new();
        order.extend(
            sentence_cost
                .filter(|_| sentence_reads || nothing_reads)
                .map(|c| (c, 0)),
        );
        order.extend(best_longer.map(|c| (c, 1)));
        order.extend(best_japanese.map(|c| (c, 2)));
        order.sort();
        for (_, which) in order {
            match which {
                0 => {
                    if let Some(composed) = &sentence {
                        menu.add(composed);
                    }
                }
                1 => {
                    for candidate in &longer {
                        menu.add(candidate);
                    }
                }
                _ => {
                    for candidate in &japanese_sentences {
                        menu.add(candidate);
                    }
                }
            }
        }
    } else {
        for candidate in &longer {
            menu.add(candidate);
        }
        // Next to whole words a sentence is offered only when it reads
        // nearly as well as the best of them.
        let near = sentence_cost.is_some_and(|cost| {
            best_whole.is_none_or(|best| cost <= best + u64::from(tuning.sentence_margin))
        });
        if let Some(composed) = sentence.as_ref().filter(|_| sentence_reads) {
            if near || sentence_placed {
                menu.add(composed);
            }
        }
        for candidate in &japanese_sentences {
            if cost_of(candidate) <= letters_cost {
                menu.add(candidate);
            } else {
                held.push(candidate);
            }
        }
    }

    // Joining separately committed characters creates a suggestion,
    // not a vote. A deliberate pick can promote it below.
    for word in learning.words(&lowered) {
        menu.push(menu.plain(&word.text, Source::Own, Category::Exact, len));
    }

    // What reads badly, and the kana, come after everything that reads well.
    held.sort_by_key(|c| cost_of(c));
    let tail_from = menu.items.len();
    for candidate in held {
        menu.add(candidate);
    }
    if !kana_last {
        for candidate in &kana_forms {
            menu.add(candidate);
        }
    }
    let mut tail: Vec<Item> = menu.items.split_off(tail_from);
    // No more additions to this menu: the prefix stage builds its own index.
    menu.seen.clear();

    for item in &mut menu.items {
        item.key = lowered.clone();
    }
    for item in &mut tail {
        item.key = lowered.clone();
    }

    // Preserve the leading literal spellings. Variants remain ordinary
    // Japanese choices for learning, punctuation and user preferences.
    if !variants.is_empty() && !menu.items.is_empty() {
        let mut at = (if lowered.len() <= 2 { 4 } else { 2 }).min(menu.items.len());
        // A homophone (市内 for shinai) can push the original far
        // down. Keep the source word ahead of its inflections.
        let literal = |i: &Item| {
            i.source == Source::Reading(Reading::Japanese)
                && variants.iter().any(|v| v.key == i.text)
                && matches!(i.category, Category::Exact | Category::Sentence)
        };
        if !menu.items[..at].iter().any(literal) {
            let original = if let Some(i) = menu.items.iter().position(literal) {
                Some(menu.items.remove(i))
            } else {
                tail.iter().position(literal).map(|i| tail.remove(i))
            };
            if let Some(item) = original {
                menu.items.insert(at, item);
                at += 1;
            }
        }
        // Give the most useful four forms room on the first page. Keep
        // translations and other languages ahead of the extended paradigm.
        let mut more = Vec::new();
        let first_page_end = at + 4;
        for candidate in variants {
            if menu
                .items
                .iter()
                .chain(&tail)
                .any(|i| i.text == candidate.text)
            {
                continue;
            }
            let mut item = menu.item(candidate);
            item.key = lowered.clone();
            if at < first_page_end {
                menu.items.insert(at, item);
                at += 1;
            } else {
                more.push(item);
            }
        }
        tail.splice(..0, more);
    }

    crate::languages::add(lexicon, settings, &lowered, &mut menu.items, &mut tail);
    crate::regional::enrich(lexicon, settings, &lowered, &mut menu.items, &mut tail);
    crate::shape_context::add(lexicon, query.before, &mut menu.items, &mut tail);
    crate::phrase_recall::add(
        lexicon,
        learning,
        settings,
        &lowered,
        &mut menu.items,
        &mut tail,
    );

    let local_date = query
        .time_ms
        .and_then(|ms| datetime::local_date(&lowered, ms, settings));
    let keep_case = menu.add_short_forms(
        &lowered,
        settings,
        &mut tail,
        matches!(local_date, Some((Language::English, _))),
    );

    // 1. The current first choice, then the other choices by weighted count.
    // A code may have both a literal character and longer Chinese
    // completions. Preserve the dictionary's slots for the other group.
    // A learned completion of hi must not take the place of a single 我.
    let lead = menu.items.iter().find_map(|item| {
        let group = RankGroup::of(&item.base);
        (matches!(item.category, Category::Exact | Category::Sentence)
            && Menu::language_of(item) == Some(Language::Chinese)
            && group != RankGroup::Other)
            .then_some(group)
    });
    let secondary = |text: &str| {
        matches!(
            (lead, RankGroup::of(text)),
            (Some(RankGroup::Character), RankGroup::Phrase)
                | (Some(RankGroup::Phrase), RankGroup::Character)
        )
    };
    let orders = [RankGroup::Character, RankGroup::Phrase, RankGroup::Other]
        .map(|group| ChoiceOrder::for_key(learning, settings, &lowered, group));
    let order = &orders[lead.unwrap_or(RankGroup::Other) as usize];
    let pinned = order.first;
    // Equal scores keep the order the menu has without them.
    let place_of = |text: &str| {
        let whole = menu.items.iter().position(|item| item.base == text);
        whole.or_else(|| {
            let held = tail.iter().position(|item| item.base == text);
            held.map(|at| menu.items.len() + at)
        })
    };
    let mut chosen: Vec<(bool, u64, usize, usize, &str)> = learning
        .picks(&lowered)
        .iter()
        .enumerate()
        .filter(|(_, pick)| pick.count > 0 && (!pick.raw || pick.count >= RAW_WORD_AFTER))
        .map(|(i, pick)| {
            let order = &orders[RankGroup::of(&pick.text) as usize];
            (
                order.first != Some(pick.text.as_str()),
                u64::MAX
                    - order.weighted(learning, &lowered, &pick.text, pick.count, query.time_ms),
                place_of(&pick.text).unwrap_or(usize::MAX),
                i,
                pick.text.as_str(),
            )
        })
        .collect();
    chosen.sort();
    let mut front: Vec<Item> = Vec::new();
    let mut other = Vec::new();
    let slots: Vec<_> = if lead.is_some()
        && chosen
            .iter()
            .any(|c| RankGroup::of(c.4) != RankGroup::Other)
    {
        menu.items
            .iter()
            .enumerate()
            .filter(|(_, item)| secondary(&item.base))
            .map(|(i, _)| i)
            .collect()
    } else {
        Vec::new()
    };
    // Look up a past translation only when its spelling is absent.
    // Otherwise the fallback below can make a hidden translation reappear
    // as a user word. Retain the source label when re-enabled.
    let mut restored = Vec::new();
    if chosen.iter().any(|entry| entry.2 == usize::MAX) {
        for source in hidden_sources {
            for translated in
                menu.translations_of(&menu.item(&source), Translation::Auto, settings, true)
            {
                if let Some(pick) = picks.iter().find(|p| !p.raw && p.text == translated.base) {
                    hidden.push(&pick.text);
                }
            }
        }
        for source in menu.items.iter().take(12) {
            for row in menu.translations_of(source, Translation::Auto, settings, true) {
                if let Some(pick) = chosen.iter().find(|entry| entry.4 == row.base) {
                    if source.source == Source::Reading(Reading::English)
                        && row.source == Source::Translation(Language::Chinese)
                        && !settings.reading_enabled(Reading::EnglishZh)
                    {
                        hidden.push(pick.4);
                    } else {
                        restored.push(row);
                    }
                }
            }
        }
    }
    for (_, _, _, _, text) in chosen {
        let mut taken = match menu.items.iter().position(|item| item.base == text) {
            Some(at) => Some(menu.items.remove(at)),
            None => tail
                .iter()
                .position(|item| item.base == text)
                .map(|at| tail.remove(at)),
        };
        // A disabled alternate source (e.g. French « cliché ») must not
        // hide the same translation supplied by enabled English « cliche ».
        if taken.is_none() {
            if let Some(at) = restored.iter().position(|r| r.base == text) {
                let mut candidate = restored.remove(at);
                if let Source::Translation(to) = candidate.source {
                    if !translation_target(settings, to) {
                        continue;
                    }
                }
                candidate.key.clone_from(&lowered);
                taken = Some(candidate);
            }
        }
        if taken.is_none()
            && (hidden.contains(&text)
                || crate::languages::disabled(lexicon, settings, &lowered, text)
                || crate::regional::disabled(settings, &lowered, text))
        {
            continue;
        }
        let item = if let Some(item) = taken {
            item
        } else {
            // Chosen before but not found now: a translation, a sentence
            // that ended in an unfinished word, or the letters themselves.
            let source = if text.eq_ignore_ascii_case(&lowered) {
                Source::Letters
            } else {
                Source::Own
            };
            let mut item = menu.plain(text, source, Category::Exact, len);
            item.key = lowered.clone();
            // A custom entry can return here after the first pick.
            // A word suggested by consecutive commits was already in the
            // menu and keeps its learned source even after a manual pin.
            if source == Source::Own && learning.preferences.priority(&item).is_some() {
                item.note = "自訂".into();
            } else if crate::phrase_recall::disabled(lexicon, settings, &lowered, text) {
                continue;
            }
            item
        };
        if secondary(text) {
            other.push(item);
        } else {
            front.push(item);
        }
    }
    // The order of equal texts is kept: what was at the front stays there.
    let mut items = front;
    items.append(&mut menu.items);
    if !slots.is_empty() || !other.is_empty() {
        let (unchosen, rest): (Vec<_>, Vec<_>) =
            items.into_iter().partition(|item| secondary(&item.base));
        other.extend(unchosen);
        let mut secondary_items = other.into_iter();
        let mut remaining = rest.into_iter();
        items = Vec::with_capacity(secondary_items.len() + remaining.len());
        for slot in slots {
            items.extend(remaining.by_ref().take(slot.saturating_sub(items.len())));
            items.extend(secondary_items.next());
        }
        items.extend(remaining);
        items.extend(secondary_items);
    }

    // Before all, unless the user has chosen for these letters after this
    // character already, or fixed a text here: the whole word of the main
    // way of typing that the character before makes a dictionary word
    // with (打 and 字 make 打字), when the word is a sure enough
    // continuation of that character; the surest when several are.
    let fixed_here = pinned.is_some();
    let chosen_after = |before: &str| {
        learning
            .after(before, &lowered)
            .iter()
            .any(|f| !secondary(&f.text))
    };
    if let Some(before) = query
        .before
        .filter(|b| *b != CONTEXT_START && !fixed_here && !chosen_after(b))
    {
        if let Some(continuations) = lexicon.continuations(before) {
            let limit = u64::from(tuning.context_word_cost);
            let sureness = |text: &str| {
                continuations
                    .iter()
                    .find(|e| e.text == text)
                    .map(|e| u64::from(e.cost))
                    .filter(|cost| *cost <= limit)
            };
            let of_primary = |item: &Item| match (item.source, primary) {
                (Source::Reading(r), Some(p)) => r == p || item.readings & reading_bit(p) != 0,
                _ => false,
            };
            let at = items
                .iter()
                .take(CONTEXT_WORD_PLACES)
                .enumerate()
                .filter(|(_, item)| {
                    item.category == Category::Exact && of_primary(item) && !secondary(&item.base)
                })
                .filter_map(|(at, item)| sureness(&item.base).map(|cost| (cost, at)))
                .min()
                .map(|(_, at)| at);
            if let Some(at) = at.filter(|at| *at > 0) {
                let item = items.remove(at);
                items.insert(0, item);
            }
        }
    }

    // After ordinary typing, keep the contextual suggestions. A lock
    // learned by direct repetition changes only on a replacement run.
    let start = query.before == Some(CONTEXT_START);
    let use_context = pinned.is_none() || (!start && order.streak.is_none() && !order.reinforced);
    if let Some(before) = query.before.filter(|_| use_context) {
        let required = if pinned.is_some() { 3 } else { CONTEXT_PICKS };
        // A context bucket has one entry per text, already sorted by
        // count and then recency. Look up only the complete input.
        let preferred = learning
            .after(before, &lowered)
            .iter()
            .take_while(|seen| u64::from(seen.count) >= required)
            .filter(|seen| !(secondary(&seen.text) || start && cannot_start(&seen.text)))
            .find_map(|seen| items.iter().position(|item| item.base == seen.text));
        if let Some(at) = preferred {
            let item = items.remove(at);
            items.insert(0, item);
        }
    }

    // Keep a whole English word already in first place when the Japanese
    // reading is just a completion (team → 手編み), a constructed sentence,
    // or a much rarer transcription (the → てぇ). Common Japanese words
    // still benefit from the previous Japanese input.
    let prefer_english = || {
        items.first().is_some_and(|first| {
            first.source == Source::Reading(Reading::English)
                && first.category == Category::Exact
                && exact[english].iter().any(|en| {
                    en.text == first.base
                        && exact[japanese]
                            .iter()
                            .all(|ja| cost_of(ja) > cost_of(en) + u64::from(tuning.sentence_margin))
                })
        })
    };
    // Switching back to Chinese after a Japanese kanji word is learned
    // only for that preceding character, not for all Japanese text.
    let corrected_here = || {
        query.before.zip(pinned).is_some_and(|(before, text)| {
            learning
                .after(before, &lowered)
                .iter()
                .any(|seen| seen.text == text && u64::from(seen.count) >= CONTEXT_PICKS)
        })
    };
    if query.japanese_first && !prefer_english() && !corrected_here() {
        if let Some(at) = items
            .iter()
            .position(|item| item.source == Source::Reading(Reading::Japanese))
        {
            let item = items.remove(at);
            items.insert(0, item);
        }
    }
    if query.english_first {
        let first = items.iter().position(|item| {
            item.source == Source::Reading(Reading::English) && item.category == Category::Exact
        });
        if let Some(at) = first {
            let lower = items[at].base.to_ascii_lowercase();
            let mut moved: Vec<Item> = Vec::new();
            let mut i = 0;
            while i < items.len() {
                let same = items[i].source == Source::Reading(Reading::English)
                    && items[i].base.to_ascii_lowercase() == lower;
                if same {
                    moved.push(items.remove(i));
                } else {
                    i += 1;
                }
            }
            moved.append(&mut items);
            items = moved;
        }
    }

    // Translations of the first few items, after everything that covers
    // all the letters.
    let wanted = match settings.translation {
        Translation::Off | Translation::Manual => None,
        other => Some(other),
    };
    if let Some(wanted) = wanted {
        menu.items = Vec::new();
        let mut translations: Vec<Item> = Vec::new();
        let limit = tuning.translations
            + if wanted == Translation::Follow {
                additional_languages(settings).count()
            } else {
                0
            };
        for item in items.iter().take(3) {
            for mut translation in menu.translations_of(item, wanted, settings, false) {
                translation.key = lowered.clone();
                let listed = items
                    .iter()
                    .chain(&tail)
                    .chain(&translations)
                    .any(|i| i.text == translation.text);
                if !listed && translations.len() < limit {
                    translations.push(translation);
                }
            }
        }
        // Keep one translation per language near the complete word. A
        // dozen inflections or completions should not bury the first
        // Korean or Japanese result. Do not disturb learned selections.
        if settings.compact_candidates
            && limit > tuning.translations
            && len >= 4
            && items
                .first()
                .is_some_and(|item| item.category == Category::Exact)
            && !translations.is_empty()
            && !items
                .iter()
                .take(9)
                .any(|item| item.category == Category::Variant)
        {
            let at = items
                .iter()
                .position(|item| {
                    item.category != Category::Exact && learning.count(&lowered, &item.base) == 0
                })
                .unwrap_or(items.len());
            let mut sampled = [false; Language::ALL.len()];
            let (first, remaining): (Vec<_>, Vec<_>) = translations.into_iter().partition(|row| {
                let Source::Translation(to) = row.source else {
                    return false;
                };
                !std::mem::replace(&mut sampled[to as usize], true)
            });
            items.splice(at..at, first);
            translations = remaining;
        }
        items.append(&mut translations);
    }
    items.append(&mut tail);

    // 6. Words that cover only the beginning, longest first. The first
    // phrase of each Japanese sentence is one of them, so a sentence that
    // was divided wrongly can be chosen phrase by phrase.
    let mut phrases: Vec<Candidate> = Vec::new();
    for sentence in &japanese_sentences {
        let end = sentence
            .segments
            .iter()
            .skip(1)
            .find(|piece| piece.phrase_start)
            .map(|piece| piece.start);
        let Some(end) = end.filter(|end| *end > 0 && *end < len) else {
            continue;
        };
        let text: String = sentence
            .segments
            .iter()
            .take_while(|piece| piece.start < end)
            .map(|piece| piece.text.as_str())
            .collect();
        if phrases.iter().any(|c| c.text == text && c.consumed == end) {
            continue;
        }
        phrases.push(Candidate {
            text,
            reading: Some(Reading::Japanese),
            category: Category::Prefix,
            consumed: end,
            key: lowered.get(..end).unwrap_or("").to_owned(),
            cost: sentence.cost,
            segments: Vec::new(),
        });
    }
    prefixes.extend(phrases.iter());
    let mut parts: Vec<(usize, &Candidate)> = Vec::new();
    let mut counted: HashMap<(usize, Reading), usize> = HashMap::new();
    for candidate in &prefixes {
        let Some(reading) = candidate.reading else {
            continue;
        };
        let most = prefix_limit(reading);
        let unknown = reading != Reading::Japanese
            && !is_primary(candidate)
            && candidate.cost >= u64::from(tuning.unknown_cost);
        if unknown {
            continue;
        }
        let n = counted.entry((candidate.consumed, reading)).or_insert(0);
        if *n >= most {
            continue;
        }
        *n += 1;
        parts.push((parts.len(), candidate));
    }
    // A partial match is a component of the current input, not a
    // standalone choice of the shorter key.
    parts.sort_by_key(|(at, c)| (usize::MAX - c.consumed, !is_primary(c), cost_of(c), *at));
    let mut menu = Menu {
        lexicon,
        items,
        seen: HashMap::new(),
    };
    for (at, item) in menu.items.iter().enumerate() {
        menu.seen.insert((item.text.clone(), item.consumed), at);
    }
    for (_, candidate) in parts {
        menu.add(candidate);
    }
    if kana_last {
        let from = menu.items.len();
        for candidate in &kana_forms {
            menu.add(candidate);
        }
        for item in &mut menu.items[from..] {
            item.key = lowered.clone();
        }
    }
    let mut items = std::mem::take(&mut menu.items);

    // English at the start of a sentence gets a capital; the lower-case
    // spelling of the first such word stays right after it.
    // Keep the spelling of short forms (tmr, FYI) and their expansions.
    if query.capitalize {
        let mut kept_lower = false;
        let mut i = 0;
        while i < items.len() {
            let english = items[i].source == Source::Reading(Reading::English)
                && items[i].consumed == len
                && is_lower_word(&items[i].text)
                && !keep_case.contains(&items[i].base.as_str());
            if english {
                let lower = items[i].clone();
                items[i].text = capitalized(&lower.text);
                if !kept_lower {
                    kept_lower = true;
                    items.insert(i + 1, lower);
                    i += 1;
                }
            }
            i += 1;
        }
        // A capitalized word can now match a name (neon → Neon). Merge
        // display labels only, keeping the first row's original learning key.
        menu.seen.clear();
        let mut i = 0;
        while i < items.len() {
            let key = (items[i].text.clone(), items[i].consumed);
            let first = *menu.seen.entry(key).or_insert(i);
            if first == i {
                i += 1;
                continue;
            }
            let duplicate = items.remove(i);
            let kept = &mut items[first];
            let label = match duplicate.source {
                Source::Latin => crate::settings::EXTRA_LANGUAGES
                    .into_iter()
                    .map(crate::languages::label)
                    .find(|s| *s == duplicate.note),
                Source::Reading(Reading::English) => {
                    Some(note_of(duplicate.source, duplicate.category))
                }
                _ => None,
            };
            kept.other_sources.extend(label);
            kept.other_sources.extend(duplicate.other_sources);
        }
    }

    compact_first_page(&mut items, query, settings, learning, &lowered);
    if settings.script != Script::Traditional {
        let localize = |s: &str| {
            if settings.script == Script::Taiwan {
                crate::regional::localize(s)
            } else {
                lexicon.to_simplified(s)
            }
        };
        for item in &mut items {
            item.text = match item.source {
                Source::Reading(reading) if reading.is_chinese() => localize(&item.text),
                Source::Mixed => {
                    let mut pieces = item.segments.clone();
                    for piece in &mut pieces {
                        if piece.reading.is_chinese() {
                            piece.text = localize(&piece.text);
                        }
                    }
                    join_pieces(&pieces)
                }
                Source::Own | Source::Translation(Language::Chinese)
                    if !item.text.chars().any(is_kana) && item.text.chars().any(is_han) =>
                {
                    localize(&item.text)
                }
                _ => continue,
            };
        }
        // Localized variants such as 盡快 and 儘快 can now be identical.
        let mut seen = std::collections::HashSet::new();
        items.retain(|i| seen.insert((i.text.clone(), i.consumed)));
    }
    if let Some(ms) = query.time_ms {
        // Transient dates have no learning key. Insert from the end so
        // each spelling retains its own date even when several share a code.
        for (index, value) in calendar_choices(&items, &lowered, ms, settings, local_date)
            .into_iter()
            .rev()
        {
            let date = menu.plain(&value, Source::Date, Category::Exact, len);
            items.insert(index, date);
        }
    }
    items
}

/// A complete source word identifies the date independently of the input method.
/// Never infer a date from a prefix, completion or translation. A spelling-specific
/// rule (e.g. Japanese kyou) takes priority over a homograph in another language.
fn calendar_choices(
    items: &[Item],
    key: &str,
    ms: u64,
    settings: &Settings,
    local_date: Option<(Language, String)>,
) -> Vec<(usize, String)> {
    let full_word = |item: &Item| {
        item.consumed == key.len()
            && matches!(item.category, Category::Exact | Category::Sentence)
            && item.source != Source::Reading(Reading::EnglishZh)
    };
    if let Some((language, date)) = local_date {
        let after = items
            .iter()
            .position(|item| {
                full_word(item)
                    && match language {
                        Language::Chinese | Language::Japanese => {
                            Menu::language_of(item) == Some(language)
                                && datetime::candidate_date(&item.base, language, ms, settings)
                                    .as_ref()
                                    == Some(&date)
                        }
                        Language::Korean => item.source == Source::Korean,
                        Language::English => {
                            item.source == Source::Reading(Reading::English) && item.text == key
                        }
                        _ => {
                            let label = crate::languages::label(language.name());
                            (item.note == label || item.other_sources.contains(&label))
                                && (language != Language::German || item.text == key)
                        }
                    }
            })
            .map_or(1, |i| i + 1);
        let block = items
            .iter()
            .rposition(|item| item.source == Source::Date)
            .map_or(0, |i| i + 1);
        return vec![(after.max(block).min(items.len()), date)];
    }
    let mut dates = Vec::new();
    // Inspect the top nine words even when a short page is configured.
    // A lower-ranked completion or unrelated translated word is not a trigger.
    for (index, item) in items.iter().take(settings.page_size.max(9)).enumerate() {
        if !full_word(item) {
            continue;
        }
        let Some(language @ (Language::Chinese | Language::Japanese)) = Menu::language_of(item)
        else {
            continue;
        };
        if let Some(date) = datetime::candidate_date(&item.base, language, ms, settings) {
            if !dates.iter().any(|(_, existing)| *existing == date) {
                dates.push((index + 1, date));
            }
        }
    }
    dates
}

pub(crate) fn is_han(c: char) -> bool {
    matches!(c, '\u{3400}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{20000}'..='\u{3ffff}')
}

/// How many times a text must have been chosen after the same character
/// (or at the start of a sentence) to go first there.
const CONTEXT_PICKS: u64 = 2;

const NOT_AT_START: &[&str] = &[
    "的", "了", "嗎", "吧", "嘅", "咗", "㗎", "嘞", "喇", "噃", "囉", "喎",
];

fn cannot_start(text: &str) -> bool {
    NOT_AT_START.contains(&text)
}

/// A temporary ranking for one input code, never written to the user's file.
struct ChoiceOrder<'a> {
    first: Option<&'a str>,
    reinforced: bool,
    streak: Option<(&'a str, u32)>,
}

impl<'a> ChoiceOrder<'a> {
    fn for_key(learning: &'a Learning, settings: &Settings, key: &str, group: RankGroup) -> Self {
        let mut order = Self {
            first: learning
                .pinned_for(key, group)
                .filter(|_| settings.pin_after > 0),
            reinforced: settings.pin_after > 0
                && settings.lock_after > 0
                && learning.reinforced_for(key, group),
            streak: learning.streak_for(key, group),
        };
        // Keep the multiplier for the remaining candidates. Do not let
        // two choices multiply years of history past a learned lock.
        if order.reinforced {
            return order;
        }
        // Keep ordinary context-sensitive ranking for incidental runs.
        if let (Some(pin), Some((text, run))) = (order.first, order.streak) {
            if text != pin {
                let prior = settings
                    .pin_after
                    .saturating_add(if learning.locked_for(key, group) {
                        settings.lock_after
                    } else {
                        0
                    });
                let count = learning.count(key, text);
                if count.saturating_sub(run) >= prior
                    && order.score(text, count) > u64::from(learning.count(key, pin))
                {
                    order.first = Some(text);
                }
            }
        }
        order
    }

    // Extra weight fades with time. Automatic pin thresholds still depend
    // on actual picks, so an isolated correction cannot lock a choice.
    fn weighted(
        &self,
        learning: &Learning,
        key: &str,
        text: &str,
        count: u32,
        now_ms: Option<u64>,
    ) -> u64 {
        // Blend a fifth of the extra points into the permanent score.
        // One off-page selection can break a tie, but cannot on its own
        // outweigh a full extra pick. A confirmed correction can.
        const UNITS_PER_PICK: u64 = 5 * 1000;
        self.score(text, count)
            .saturating_mul(UNITS_PER_PICK)
            .saturating_add_signed(i64::from(learning.choice_bonus(key, text, now_ms)))
    }

    fn score(&self, text: &str, count: u32) -> u64 {
        let factor = self
            .streak
            .filter(|(t, _)| *t == text)
            .map_or(1, |(_, n)| n);
        u64::from(count) * u64::from(factor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn consecutive_picks_multiply_only_the_current_choice_without_overflow() {
        for run in [2, 3, u32::MAX] {
            let order = ChoiceOrder {
                first: None,
                reinforced: false,
                streak: Some(("我", run)),
            };
            assert_eq!(
                order.score("我", u32::MAX),
                u64::from(u32::MAX) * u64::from(run)
            );
            assert_eq!(order.score("的", 7), 7);
        }
    }

    #[test]
    fn typed_capitals_are_kept() {
        assert_eq!(with_typed_case("the", "The"), "The");
        assert_eq!(with_typed_case("extraordinary", "EXT"), "EXTRAORDINARY");
        assert_eq!(with_typed_case("extra", "Ext"), "Extra");
        assert_eq!(with_typed_case("iPhone", "ip"), "iPhone");
        assert_eq!(with_typed_case("don't", "DonT"), "Don'T");
        assert_eq!(with_typed_case("a", "A"), "A");
    }

    #[test]
    fn capitals_and_lower_case() {
        assert_eq!(capitalized("hello"), "Hello");
        assert_eq!(capitalized("don't"), "Don't");
        assert!(is_lower_word("don't"));
        assert!(!is_lower_word("iPhone"));
        assert!(!is_lower_word("I"));
        assert!(!is_lower_word("'"));
    }
}
