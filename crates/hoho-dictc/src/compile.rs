use std::collections::HashMap;
use std::path::Path;

use hoho_core::{DictBuilder, DictKind, Language, MAX_KEY_LEN};

use crate::table::Table;
use crate::{CompileError, Compiled, Output};

/// The weight of a character or word that is not in `freq.tsv`, per million.
pub const MISSING_FREQ: f64 = 0.01;

/// The unit of `freq.tsv`: occurrences per this many characters.
pub const FREQ_TOTAL: f64 = 1_000_000.0;

/// The Quick code of a Cangjie code: its first and last letter.
pub fn quick_code(cangjie: &str) -> String {
    let mut letters = cangjie.chars();
    let mut code = String::new();
    if let Some(first) = letters.next() {
        code.push(first);
        if let Some(last) = letters.next_back() {
            code.push(last);
        }
    }
    code
}

/// The key of a romanised reading: lower case, without tone digits and spaces.
///
/// Returns `None` when anything other than ASCII letters is left.
pub fn reading_key(reading: &str) -> Option<String> {
    let key: String = reading
        .chars()
        .filter(|c| !c.is_ascii_digit() && !c.is_whitespace())
        .map(|c| c.to_ascii_lowercase())
        .collect();
    is_letters(&key).then_some(key)
}

/// The ASCII letters of a word in lower case, the key of an English word:
/// `don't` is typed `dont`, `I'm` is typed `im`.
pub fn letters_only(word: &str) -> String {
    word.chars()
        .filter(char::is_ascii_alphabetic)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

fn is_letters(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_lowercase())
}

fn parse_number(field: &str) -> Option<f64> {
    field
        .parse::<f64>()
        .ok()
        .filter(|n| n.is_finite() && *n >= 0.0)
}

fn finish(kind: DictKind, builder: DictBuilder) -> Result<Compiled, CompileError> {
    let keys = builder.key_count();
    let entries = builder.entry_count();
    let bytes = builder.build().map_err(|e| CompileError::Dict(kind, e))?;
    Ok(Compiled {
        kind,
        bytes,
        keys,
        entries,
    })
}

struct Freq {
    of: HashMap<String, f64>,
    order: Vec<String>,
}

impl Freq {
    fn weight(&self, text: &str) -> f64 {
        match self.of.get(text) {
            Some(&freq) if freq > 0.0 => freq,
            _ => MISSING_FREQ,
        }
    }
}

fn read_freq(table: &mut Table) -> Freq {
    let mut freq = Freq {
        of: HashMap::new(),
        order: Vec::new(),
    };
    table.each_row(|fields| {
        let (Some(text), Some(count)) = (fields.first(), fields.get(1)) else {
            return false;
        };
        let Some(count) = parse_number(count) else {
            return false;
        };
        if text.is_empty() {
            return false;
        }
        match freq.of.get_mut(*text) {
            Some(slot) => {
                if count > *slot {
                    *slot = count;
                }
            }
            None => {
                freq.of.insert((*text).to_owned(), count);
                freq.order.push((*text).to_owned());
            }
        }
        true
    });
    freq
}

struct Cangjie {
    codes: HashMap<char, Vec<String>>,
    order: Vec<char>,
}

fn read_cangjie(table: &mut Table) -> Cangjie {
    let mut cangjie = Cangjie {
        codes: HashMap::new(),
        order: Vec::new(),
    };
    table.each_row(|fields| {
        let (Some(text), Some(code)) = (fields.first(), fields.get(1)) else {
            return false;
        };
        let mut chars = text.chars();
        let (Some(ch), None) = (chars.next(), chars.next()) else {
            return false;
        };
        if !is_letters(code) || code.len() > 5 {
            return false;
        }
        let codes = cangjie.codes.entry(ch).or_insert_with(|| {
            cangjie.order.push(ch);
            Vec::new()
        });
        if !codes.iter().any(|c| c == code) {
            codes.push((*code).to_owned());
        }
        true
    });
    cangjie
}

/// The most keys a word is filed under in each of the Quick and Cangjie
/// dictionaries.
pub const MAX_WORD_KEYS: usize = 16;

/// The keys of a word whose characters have the codes `codes` (each list
/// without repeats): every way of joining one code of each character.
/// The ways that use the earliest codes come first (by the sum of the
/// codes' places, then character by character); at most
/// [`MAX_WORD_KEYS`] different keys, none longer than [`MAX_KEY_LEN`].
///
/// Cangjie5 lists a character's codes in the order of the codes, so the
/// first is not always the one people type: 開 is `anmjj`, `anmkj` and
/// `anmt`, and Hong Kong typists type `anmt`. Every key gets the word's
/// whole weight: a lower weight for the later codes would favour codes
/// for coming first in that order.
fn word_keys(codes: &[Vec<String>]) -> Vec<String> {
    let mut search = KeySearch {
        codes,
        room: vec![0; codes.len() + 1],
        shortest: vec![0; codes.len() + 1],
        chosen: vec![0; codes.len()],
        keys: Vec::new(),
    };
    for at in (0..codes.len()).rev() {
        let list = &codes[at];
        search.room[at] = search.room[at + 1] + list.len().saturating_sub(1);
        let shortest = list.iter().map(String::len).min().unwrap_or(0);
        search.shortest[at] = search.shortest[at + 1] + shortest;
    }
    for sum in 0..=search.room[0] {
        search.join(0, sum, 0);
        if search.keys.len() >= MAX_WORD_KEYS {
            break;
        }
    }
    search.keys
}

struct KeySearch<'a> {
    codes: &'a [Vec<String>],
    /// From each character on: how much the places can still add up to.
    room: Vec<usize>,
    /// From each character on: the length of the shortest codes.
    shortest: Vec<usize>,
    chosen: Vec<usize>,
    keys: Vec<String>,
}

impl KeySearch<'_> {
    /// Chooses the codes from character `at` on, whose places add up to
    /// `left`, after `length` letters.
    fn join(&mut self, at: usize, left: usize, length: usize) {
        if self.keys.len() >= MAX_WORD_KEYS || length + self.shortest[at] > MAX_KEY_LEN {
            return;
        }
        if at == self.codes.len() {
            let key: String = self
                .chosen
                .iter()
                .zip(self.codes)
                .map(|(&place, list)| list[place].as_str())
                .collect();
            if !self.keys.contains(&key) {
                self.keys.push(key);
            }
            return;
        }
        for place in 0..self.codes[at].len().min(left + 1) {
            if left - place > self.room[at + 1] {
                continue;
            }
            self.chosen[at] = place;
            let letters = self.codes[at][place].len();
            self.join(at + 1, left - place, length + letters);
        }
    }
}

/// Builds the Quick and Cangjie dictionaries: characters, then words from
/// `freq.tsv` whose characters all have a code, under every way of typing
/// them ([`word_keys`]).
fn shape_dicts(cangjie: &Cangjie, freq: &Freq) -> Result<[Compiled; 2], CompileError> {
    let mut quick = DictBuilder::new(DictKind::Quick);
    let mut full = DictBuilder::new(DictKind::Cangjie);
    quick.weight_total(FREQ_TOTAL);
    full.weight_total(FREQ_TOTAL);
    let quick_err = |e| CompileError::Dict(DictKind::Quick, e);
    let full_err = |e| CompileError::Dict(DictKind::Cangjie, e);

    let mut text = String::new();
    for &ch in &cangjie.order {
        text.clear();
        text.push(ch);
        let weight = freq.weight(&text);
        for code in &cangjie.codes[&ch] {
            quick
                .add(quick_code(code).as_bytes(), &text, weight)
                .map_err(quick_err)?;
            full.add(code.as_bytes(), &text, weight).map_err(full_err)?;
        }
    }

    let mut quick_codes: Vec<Vec<String>> = Vec::new();
    let mut full_codes: Vec<Vec<String>> = Vec::new();
    for word in &freq.order {
        if word.chars().nth(1).is_none() {
            continue;
        }
        quick_codes.clear();
        full_codes.clear();
        let mut complete = true;
        for ch in word.chars() {
            let Some(codes) = cangjie.codes.get(&ch).filter(|c| !c.is_empty()) else {
                complete = false;
                break;
            };
            let mut quicks: Vec<String> = Vec::new();
            for code in codes {
                let short = quick_code(code);
                if !quicks.contains(&short) {
                    quicks.push(short);
                }
            }
            quick_codes.push(quicks);
            full_codes.push(codes.clone());
        }
        if !complete {
            continue;
        }
        let weight = freq.weight(word);
        for key in word_keys(&quick_codes) {
            quick.add(key.as_bytes(), word, weight).map_err(quick_err)?;
        }
        for key in word_keys(&full_codes) {
            full.add(key.as_bytes(), word, weight).map_err(full_err)?;
        }
    }

    Ok([
        finish(DictKind::Quick, quick)?,
        finish(DictKind::Cangjie, full)?,
    ])
}

/// Reverse shape codes use the original Cangjie order. For sound lookup,
/// lowercase keys map one character to syllables by reading share, while
/// uppercase keys map one *toned* syllable to characters by weighted use.
fn input_assist_dict(
    cangjie: &Cangjie,
    tones: &mut Table,
    freq: &Freq,
) -> Result<Compiled, CompileError> {
    let kind = DictKind::InputAssist;
    let mut builder = DictBuilder::new(kind);
    builder.weight_total(FREQ_TOTAL);
    for &ch in cangjie.order.iter().filter(|&&c| is_han(c)) {
        let quick = format!("q:{ch}");
        let full = format!("c:{ch}");
        for (index, code) in cangjie.codes[&ch].iter().enumerate() {
            // A repeated Quick code retains its earliest occurrence.
            let weight = FREQ_TOTAL / (index + 1) as f64;
            builder
                .add(quick.as_bytes(), &quick_code(code), weight)
                .and_then(|()| builder.add(full.as_bytes(), code, weight))
                .map_err(|err| CompileError::Dict(kind, err))?;
        }
    }

    tones.each_row(|fields| {
        let [text, language, syllable, field] = fields else {
            return false;
        };
        let mut chars = text.chars();
        if !chars.next().is_some_and(is_han) || chars.next().is_some() {
            return false;
        }
        let Some((&tone, letters)) = syllable.as_bytes().split_last() else {
            return false;
        };
        let reverse = match (*language, tone) {
            ("j", b'1'..=b'6') => 'J',
            // Keep contextual high-level and high-rising readings out of
            // the citation-tone indexes in both directions.
            ("v", b'1' | b'2') => 'V',
            ("p", b'1'..=b'5') => 'P',
            _ => return false,
        };
        if letters.is_empty()
            || syllable.len() + 2 > MAX_KEY_LEN
            || !letters.iter().all(u8::is_ascii_lowercase)
        {
            return false;
        }
        let Some(share) = parse_number(field).filter(|share| *share <= 1.0) else {
            return false;
        };
        if share == 0.0 {
            return true;
        }
        builder
            .add(
                format!("{language}:{text}").as_bytes(),
                syllable,
                share * FREQ_TOTAL,
            )
            .and_then(|()| {
                builder.add(
                    format!("{reverse}:{syllable}").as_bytes(),
                    text,
                    freq.weight(text) * share,
                )
            })
            .is_ok()
    });
    finish(kind, builder)
}

/// Builds a Jyutping or Pinyin dictionary. The weight of a text under a key
/// is its frequency times the share of the readings that give that key.
fn sound_dict(
    kind: DictKind,
    table: &mut Table,
    freq: &Freq,
    aliases: Option<&mut Table>,
) -> Result<Compiled, CompileError> {
    let mut shares: HashMap<(String, String), f64> = HashMap::new();
    table.each_row(|fields| {
        let (Some(text), Some(reading)) = (fields.first(), fields.get(1)) else {
            return false;
        };
        let Some(key) = reading_key(reading) else {
            return false;
        };
        if text.is_empty() || key.len() > MAX_KEY_LEN {
            return false;
        }
        let share = match fields.get(2) {
            Some(field) if !field.is_empty() => match parse_number(field) {
                Some(share) => share.min(1.0),
                None => return false,
            },
            _ => 1.0,
        };
        *shares.entry((key, (*text).to_owned())).or_insert(0.0) += share;
        true
    });

    // Informal keyboard spellings are additional lookup keys, not readings.
    // Never let an alias replace a real reading or dilute its share.
    if let Some(aliases) = aliases {
        aliases.each_row(|fields| {
            let [key, text] = fields else { return false };
            if !is_letters(key) || key.len() > MAX_KEY_LEN || !freq.of.contains_key(*text) {
                return false;
            }
            let entry = shares.entry(((*key).to_owned(), (*text).to_owned()));
            if let std::collections::hash_map::Entry::Vacant(slot) = entry {
                slot.insert(1.0);
                true
            } else {
                false
            }
        });
    }

    let mut builder = DictBuilder::new(kind);
    builder.weight_total(FREQ_TOTAL);
    for ((key, text), share) in &shares {
        builder
            .add(key.as_bytes(), text, freq.weight(text) * share.min(1.0))
            .map_err(|e| CompileError::Dict(kind, e))?;
    }
    finish(kind, builder)
}

struct English {
    /// The most common spelling of a key among those that are letters only.
    spelling: HashMap<String, String>,
    count: HashMap<String, f64>,
    /// The largest count among the spellings of a key that are letters only
    /// (`may`, `May`, but not `I'll` under `ill`).
    key_count: HashMap<String, f64>,
    total: f64,
    floor: f64,
}

fn read_english(table: &mut Table) -> (English, DictBuilder) {
    let mut english = English {
        spelling: HashMap::new(),
        count: HashMap::new(),
        key_count: HashMap::new(),
        total: 0.0,
        floor: 1.0,
    };
    let mut order: Vec<String> = Vec::new();
    table.each_row(|fields| {
        let (Some(word), Some(count)) = (fields.first(), fields.get(1)) else {
            return false;
        };
        let Some(count) = parse_number(count) else {
            return false;
        };
        let key = letters_only(word);
        if key.is_empty() || key.len() > MAX_KEY_LEN {
            return false;
        }
        // A translation is of the plain word: `ill` is not as common as `I'll`.
        if word.bytes().all(|b| b.is_ascii_alphabetic()) {
            let known = english.key_count.get(&key).copied();
            if known.is_none_or(|best| count > best) {
                english.key_count.insert(key.clone(), count);
                english.spelling.insert(key, (*word).to_owned());
            }
        }
        match english.count.get_mut(*word) {
            Some(slot) => {
                if count > *slot {
                    *slot = count;
                }
            }
            None => {
                english.count.insert((*word).to_owned(), count);
                order.push((*word).to_owned());
            }
        }
        true
    });

    let mut builder = DictBuilder::new(DictKind::English);
    let mut smallest = f64::INFINITY;
    for word in &order {
        let count = english.count[word];
        english.total += count;
        if count > 0.0 && count < smallest {
            smallest = count;
        }
    }
    if smallest.is_finite() {
        english.floor = smallest * 0.1;
    }
    if english.total <= 0.0 {
        english.total = FREQ_TOTAL;
    }
    builder.weight_total(english.total);
    for word in &order {
        let count = english.count[word];
        let weight = if count > 0.0 { count } else { english.floor };
        // Keys were validated above, so adding cannot fail.
        let _ = builder.add(letters_only(word).as_bytes(), word, weight);
    }
    (english, builder)
}

/// Builds a dictionary from an English word to a list of texts, best first.
/// The n-th text weighs the word's count divided by n. The word is matched
/// by key, so `monday` finds the count of `Monday`.
fn gloss_dict(
    kind: DictKind,
    table: &mut Table,
    english: &English,
) -> Result<Compiled, CompileError> {
    let mut builder = DictBuilder::new(kind);
    builder.weight_total(english.total);
    let mut failed = None;
    table.each_row(|fields| {
        let Some(word) = fields.first() else {
            return false;
        };
        let key = letters_only(word);
        if key.is_empty() || key.len() > MAX_KEY_LEN {
            return false;
        }
        let base = match english.key_count.get(&key) {
            Some(&count) if count > 0.0 => count,
            _ => english.floor,
        };
        let texts = fields[1..]
            .iter()
            .flat_map(|field| field.split(' '))
            .filter(|text| !text.is_empty() && *text != "-");
        for (i, text) in texts.enumerate() {
            if let Err(e) = builder.add(key.as_bytes(), text, base / (i + 1) as f64) {
                failed.get_or_insert(e);
                return false;
            }
        }
        true
    });
    if let Some(e) = failed {
        return Err(CompileError::Dict(kind, e));
    }
    finish(kind, builder)
}

/// Builds the dictionary from a Chinese word to its English words by
/// turning `en2zh.tsv` around. The n-th Chinese text of an English word
/// gives that word the word's count divided by n, so `輸入` finds `input`
/// before a rarer word that also means it. The English word is written as
/// the English dictionary writes it (`mtr` gives `MTR`).
fn reverse_gloss_dict(
    table: &mut Table,
    english: &English,
    spelling: &HashMap<String, String>,
) -> Result<Compiled, CompileError> {
    let kind = DictKind::ZhEnglish;
    let mut builder = DictBuilder::new(kind);
    builder.weight_total(english.total);
    let mut failed = None;
    table.each_row(|fields| {
        let Some(word) = fields.first() else {
            return false;
        };
        let key = letters_only(word);
        if key.is_empty() || key.len() > MAX_KEY_LEN {
            return false;
        }
        let base = match english.key_count.get(&key) {
            Some(&count) if count > 0.0 => count,
            _ => english.floor,
        };
        let written = spelling.get(&key).map_or(*word, String::as_str);
        let texts = fields[1..]
            .iter()
            .flat_map(|field| field.split(' '))
            .filter(|text| !text.is_empty() && *text != "-");
        for (i, text) in texts.enumerate() {
            if text.len() > MAX_KEY_LEN {
                continue;
            }
            if let Err(e) = builder.add(text.as_bytes(), written, base / (i + 1) as f64) {
                failed.get_or_insert(e);
                return false;
            }
        }
        true
    });
    if let Some(e) = failed {
        return Err(CompileError::Dict(kind, e));
    }
    finish(kind, builder)
}

/// Language namespace, folded input key, original spelling and frequency.
fn language_dict(table: &mut Table) -> Result<Compiled, CompileError> {
    let mut builder = DictBuilder::new(DictKind::Languages);
    table.each_row(|fields| {
        let [group, key, text, weight] = fields else {
            return false;
        };
        let Ok(weight) = weight.parse::<f64>() else {
            return false;
        };
        let valid_key = if *group == "ko" {
            (2..=64).contains(&key.chars().count())
                && key.chars().all(|c| ('가'..='힣').contains(&c))
        } else if matches!(*group, "tr" | "short") {
            // Short forms may expand within the same language (tmr → tomorrow).
            // Regular translation rows still require a distinct target language.
            let language = |field: &str| {
                let (tag, value) = field.split_once(':')?;
                Language::ALL.into_iter().find(|language| {
                    language.name() == tag
                        && !value.is_empty()
                        && !value.chars().any(char::is_control)
                })
            };
            key.len() + group.len() < MAX_KEY_LEN
                && language(key)
                    .zip(language(text))
                    .is_some_and(|(from, to)| *group == "short" || from != to)
        } else {
            matches!(
                *group,
                "de" | "fr" | "es" | "it" | "brands" | "people" | "places"
            ) && !key.is_empty()
                && key.len() <= 64
                && key.bytes().all(|c| c.is_ascii_lowercase())
        };
        if !valid_key
            || text.is_empty()
            || text.chars().count() > 128
            || text.chars().any(char::is_control)
            || !weight.is_finite()
            || weight <= 0.0
        {
            return false;
        }
        builder
            .add(format!("{group}:{key}").as_bytes(), text, weight)
            .is_ok()
    });
    finish(DictKind::Languages, builder)
}

/// Each source key has one or more complete fields, in source order.
/// Weight the n-th address or translation by 1/n. Only English translation
/// keys use the spelling normalisation of the English dictionary.
fn ordered_texts_dict(kind: DictKind, table: &mut Table) -> Result<Compiled, CompileError> {
    let from_english = kind.translation_pair().map(|(from, _)| from) == Some(Language::English);
    let mut builder = DictBuilder::new(kind);
    builder.weight_total(1.0);
    table.each_row(|fields| {
        let Some(source) = fields.first() else {
            return false;
        };
        let source = if from_english {
            letters_only(source)
        } else {
            (*source).to_owned()
        };
        if kind == DictKind::Postal
            && (source.len() != 7 || !source.bytes().all(|b| b.is_ascii_digit()))
        {
            return false;
        }
        if source.is_empty() || source.len() > MAX_KEY_LEN {
            return false;
        }
        let texts = fields[1..].iter().filter(|text| {
            !text.is_empty() && **text != "-" && text.len() <= usize::from(u16::MAX)
        });
        let mut any = false;
        for (i, text) in texts.enumerate() {
            if builder
                .add(source.as_bytes(), text, 1.0 / (i + 1) as f64)
                .is_err()
            {
                return false;
            }
            any = true;
        }
        any
    });
    finish(kind, builder)
}

/// The longest beginning of a word that has a continuation.
pub const CONTINUATION_PREFIX: usize = 4;

/// Occurrences per million added to what a beginning is followed by, so
/// that a rare beginning gives an unsure guess.
pub const CONTINUATION_PRIOR: f64 = 1.0;

/// Continuations less sure than this are not kept. A common character
/// begins many words (打 begins 打算, 打開, 打字 and dozens more), so
/// even a common word is a small share of its uses; the engine's own
/// threshold is relative to the character it is up against.
pub const CONTINUATION_FLOOR: f64 = 0.005;

/// Most continuations kept per beginning, the surest first.
pub const CONTINUATION_MOST: usize = 16;

fn is_han(c: char) -> bool {
    matches!(c, '\u{3400}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{20000}'..='\u{3ffff}')
}

/// Builds the table of continuations: for each beginning (one to
/// [`CONTINUATION_PREFIX`] characters) of the Chinese words of `freq.tsv`,
/// the rest of the commonest words it begins (at most
/// [`CONTINUATION_MOST`]), each weighted by how sure that guess is: the
/// word's count over what the beginning is seen in.
///
/// Sure is the word's frequency over how often the beginning is seen:
/// for one character its own frequency (which counts it inside words
/// too), for a longer beginning its frequency as a word plus that of
/// every longer word it begins; [`CONTINUATION_PRIOR`] is added to it.
/// `None` when no word gives one.
fn continuation_dict(freq: &Freq) -> Result<Option<Compiled>, CompileError> {
    let kind = DictKind::Continuation;
    // Per beginning: the words it begins, added up, and the commonest few
    // of them (count and word), commonest first.
    let mut begins: HashMap<String, (f64, Vec<(f64, String)>)> = HashMap::new();
    for word in &freq.order {
        let chars: Vec<char> = word.chars().collect();
        if chars.len() < 2 || !chars.iter().all(|c| is_han(*c)) {
            continue;
        }
        let Some(&count) = freq.of.get(word).filter(|c| **c > 0.0) else {
            continue;
        };
        for length in 1..chars.len().min(CONTINUATION_PREFIX + 1) {
            let start: String = chars[..length].iter().collect();
            let slot = begins.entry(start).or_default();
            slot.0 += count;
            // The first of equal words in the table's order wins.
            let at = slot.1.partition_point(|(c, _)| *c >= count);
            if at < CONTINUATION_MOST {
                slot.1.insert(at, (count, word.clone()));
                slot.1.truncate(CONTINUATION_MOST);
            }
        }
    }
    let mut builder = DictBuilder::new(kind);
    builder.weight_total(1.0);
    let mut starts: Vec<&String> = begins.keys().collect();
    starts.sort();
    for start in starts {
        let (longer, words) = &begins[start];
        let own = freq.of.get(start).copied().unwrap_or(0.0);
        let seen = if start.chars().nth(1).is_none() {
            own.max(*longer)
        } else {
            own + longer
        };
        if start.len() > MAX_KEY_LEN {
            continue;
        }
        for (count, word) in words {
            let sure = count / (seen + CONTINUATION_PRIOR);
            if sure < CONTINUATION_FLOOR {
                break;
            }
            let rest = &word[start.len()..];
            builder
                .add(start.as_bytes(), rest, sure)
                .map_err(|e| CompileError::Dict(kind, e))?;
        }
    }
    if builder.key_count() == 0 {
        return Ok(None);
    }
    finish(kind, builder).map(Some)
}

/// Builds a conversion table: source text to replacement.
fn convert_dict(kind: DictKind, table: &mut Table) -> Result<Compiled, CompileError> {
    let mut builder = DictBuilder::new(kind);
    builder.weight_total(1.0);
    table.each_row(|fields| {
        let (Some(from), Some(to)) = (fields.first(), fields.get(1)) else {
            return false;
        };
        let Some(to) = to.split(' ').find(|t| !t.is_empty()) else {
            return false;
        };
        !from.is_empty() && builder.add(from.as_bytes(), to, 1.0).is_ok()
    });
    finish(kind, builder)
}

pub(crate) fn compile(dir: &Path) -> Result<Output, CompileError> {
    let mut freq_table = Table::read(dir, "freq.tsv")?;
    let mut cangjie_table = Table::read(dir, "cangjie.tsv")?;
    let mut jyutping_table = Table::read(dir, "jyutping.tsv")?;
    let mut pinyin_table = Table::read(dir, "pinyin.tsv")?;
    let mut english_table = Table::read(dir, "english.tsv")?;
    let mut en2zh_table = Table::read(dir, "en2zh.tsv")?;
    let mut emoji_table = Table::read(dir, "emoji.tsv")?;
    let mut t2s_table = Table::read(dir, "t2s.tsv")?;
    let mut t2hk_table = Table::read(dir, "t2hk.tsv")?;

    let mut dicts = Vec::new();
    let freq = read_freq(&mut freq_table);

    let mut optional_reports = Vec::new();
    let mut tones = Table::read(dir, "tones.tsv")?;
    if cangjie_table.found() || tones.found() {
        let cangjie = read_cangjie(&mut cangjie_table);
        if cangjie_table.found() {
            dicts.extend(shape_dicts(&cangjie, &freq)?);
        }
        if tones.found() {
            dicts.push(input_assist_dict(&cangjie, &mut tones, &freq)?);
            optional_reports.push(tones.report());
        }
    }
    if jyutping_table.found() {
        let mut aliases = Table::read(dir, "jyutping-aliases.tsv")?;
        dicts.push(sound_dict(
            DictKind::Jyutping,
            &mut jyutping_table,
            &freq,
            Some(&mut aliases),
        )?);
        if aliases.found() {
            optional_reports.push(aliases.report());
        }
    }
    if pinyin_table.found() {
        dicts.push(sound_dict(
            DictKind::Pinyin,
            &mut pinyin_table,
            &freq,
            None,
        )?);
    }
    let (english, english_builder) = read_english(&mut english_table);
    if english_table.found() {
        dicts.push(finish(DictKind::English, english_builder)?);
    }
    let mut zh2en = None;
    if en2zh_table.found() {
        dicts.push(gloss_dict(DictKind::EnglishZh, &mut en2zh_table, &english)?);
        let mut again = Table::read(dir, "en2zh.tsv")?;
        zh2en = Some(reverse_gloss_dict(&mut again, &english, &english.spelling)?);
    }
    if emoji_table.found() {
        dicts.push(gloss_dict(DictKind::Emoji, &mut emoji_table, &english)?);
    }
    if t2s_table.found() {
        dicts.push(convert_dict(DictKind::T2s, &mut t2s_table)?);
    }
    if t2hk_table.found() {
        dicts.push(convert_dict(DictKind::T2hk, &mut t2hk_table)?);
    }
    // Chinese to English: the table made for it when there is one, else
    // the English-to-Chinese table turned around.
    let mut zh2en_table = Table::read(dir, "zh2en.tsv")?;
    if zh2en_table.found() {
        zh2en = Some(ordered_texts_dict(DictKind::ZhEnglish, &mut zh2en_table)?);
        optional_reports.push(zh2en_table.report());
    }
    dicts.extend(zh2en);
    dicts.extend(continuation_dict(&freq)?);
    let mut s2t = Table::read(dir, "s2t.tsv")?;
    if s2t.found() {
        dicts.push(convert_dict(DictKind::S2t, &mut s2t)?);
        optional_reports.push(s2t.report());
    }
    let mut languages = Table::read(dir, "languages.tsv")?;
    if languages.found() {
        dicts.push(language_dict(&mut languages)?);
        optional_reports.push(languages.report());
    }
    // Ordered one-to-many tables that are compiled only when they exist.
    for kind in DictKind::OPTIONAL {
        let name = match kind {
            DictKind::ZhJapanese => "zh2ja.tsv",
            DictKind::JapaneseZh => "ja2zh.tsv",
            DictKind::JapaneseEnglish => "ja2en.tsv",
            DictKind::EnJapanese => "en2ja.tsv",
            DictKind::Postal => "postal.tsv",
            _ => continue,
        };
        let mut table = Table::read(dir, name)?;
        if table.found() {
            dicts.push(ordered_texts_dict(kind, &mut table)?);
            optional_reports.push(table.report());
        }
    }

    if dicts.is_empty() {
        return Err(CompileError::NoTables(dir.to_path_buf()));
    }
    let tables: Vec<crate::TableReport> = [
        freq_table,
        cangjie_table,
        jyutping_table,
        pinyin_table,
        english_table,
        en2zh_table,
        emoji_table,
        t2s_table,
        t2hk_table,
    ]
    .into_iter()
    .map(Table::report)
    .chain(optional_reports)
    .collect();
    Ok(Output { dicts, tables })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quick_takes_first_and_last_letter() {
        assert_eq!(quick_code("hqi"), "hi");
        assert_eq!(quick_code("onf"), "of");
        assert_eq!(quick_code("mf"), "mf");
        assert_eq!(quick_code("jjomn"), "jn");
        assert_eq!(quick_code("o"), "o");
        assert_eq!(quick_code(""), "");
    }

    fn codes(lists: &[&[&str]]) -> Vec<Vec<String>> {
        lists
            .iter()
            .map(|list| list.iter().map(|c| (*c).to_owned()).collect())
            .collect()
    }

    #[test]
    fn a_word_is_under_every_way_of_joining_its_codes() {
        // 開心: 開 has three codes, 心 one.
        let keys = word_keys(&codes(&[&["anmjj", "anmkj", "anmt"], &["p"]]));
        assert_eq!(keys, ["anmjjp", "anmkjp", "anmtp"]);
        // The earliest codes first: by the sum of their places.
        let keys = word_keys(&codes(&[&["a", "b"], &["c", "d"]]));
        assert_eq!(keys, ["ac", "ad", "bc", "bd"]);
        // A key made twice is kept once.
        let keys = word_keys(&codes(&[&["a", "ab"], &["bc", "c"]]));
        assert_eq!(keys, ["abc", "ac", "abbc"]);
        assert_eq!(word_keys(&codes(&[&["hqi"]])), ["hqi"]);
    }

    #[test]
    fn a_word_has_at_most_sixteen_keys_the_earliest_codes_first() {
        let two: &[&str] = &["a", "b"];
        let keys = word_keys(&codes(&[two; 6]));
        assert_eq!(keys.len(), MAX_WORD_KEYS);
        assert_eq!(keys[0], "aaaaaa");
        // Every way with one code other than the first comes before any with two.
        assert_eq!(
            &keys[1..7],
            ["aaaaab", "aaaaba", "aaabaa", "aabaaa", "abaaaa", "baaaaa"]
        );
        assert!(keys[7..].iter().all(|k| k.matches('b').count() == 2));
    }

    #[test]
    fn a_word_key_is_never_too_long() {
        let long = "a".repeat(MAX_KEY_LEN);
        let keys = word_keys(&codes(&[&[long.as_str()], &["bb", "c"]]));
        assert!(keys.is_empty());
        let keys = word_keys(&codes(&[&[&long[1..]], &["bb", "c"]]));
        assert_eq!(keys, [format!("{}c", &long[1..])]);
    }

    #[test]
    fn reading_key_drops_tones_and_spaces() {
        assert_eq!(reading_key("nei5 hou2").as_deref(), Some("neihou"));
        assert_eq!(reading_key("ni hao").as_deref(), Some("nihao"));
        assert_eq!(reading_key("Ngo5").as_deref(), Some("ngo"));
        assert_eq!(reading_key("nv").as_deref(), Some("nv"));
        assert_eq!(reading_key("lü"), None);
        assert_eq!(reading_key("5"), None);
        assert_eq!(reading_key(""), None);
    }

    #[test]
    fn english_key_keeps_letters_only() {
        assert_eq!(letters_only("don't"), "dont");
        assert_eq!(letters_only("I'm"), "im");
        assert_eq!(letters_only("o'clock"), "oclock");
        assert_eq!(letters_only("E-mail"), "email");
        assert_eq!(letters_only("123"), "");
    }
}
