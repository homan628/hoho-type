//! Japanese: letters are read as kana, and the kana are written as words
//! of the dictionary, as hiragana and as katakana.

mod connection;
mod inflection;
mod lattice;
mod negative;
mod number;
mod predicate;
mod verb;
mod words;

use std::collections::HashSet;
use std::path::Path;

use crate::candidate::{Candidate, Category, Config, Segment};
use crate::error::DictError;
use crate::format::{COST_PER_NAT, MAX_COST};
use crate::kana::{
    kana_started_by, nn_alternatives, read_kana, to_katakana, KanaPiece, KanaReading,
};
use crate::kind::Reading;

pub use connection::{JapaneseConnection, JapaneseConnectionBuilder};
pub use inflection::{parse_feature, Conjugation, Form};
pub use words::{JapaneseWord, JapaneseWords, JapaneseWordsBuilder, JAPANESE_FORMAT_VERSION};

use lattice::{Edge, Lattice, Options, Path as LatticePath};

/// The file name of the Japanese word dictionary inside a dictionary directory.
pub const JAPANESE_WORDS_FILE: &str = "japanese.dict";
/// The file name of the Japanese connection data inside a dictionary directory.
pub const JAPANESE_CONNECTION_FILE: &str = "japanese.conn";

/// The cost unit of the Japanese files: a cost is `-500 × ln(probability)`.
const FILE_COST_PER_NAT: u64 = 500;
/// Most ways of reading the same letters that are completed.
const MAX_SPELLINGS: usize = 4;

/// Converts a cost of the Japanese files into the engine's fixed point.
fn engine_cost(cost: u32) -> u64 {
    (u64::from(cost) * u64::from(COST_PER_NAT) + FILE_COST_PER_NAT / 2) / FILE_COST_PER_NAT
}

/// Converts a cost in the engine's fixed point into the unit of the Japanese files.
fn file_cost(cost: u32) -> u32 {
    let cost = (u64::from(cost) * FILE_COST_PER_NAT + u64::from(COST_PER_NAT) / 2)
        / u64::from(COST_PER_NAT);
    u32::try_from(cost).unwrap_or(u32::MAX)
}

/// The Japanese word dictionary together with its connection data.
#[derive(Debug)]
pub struct Japanese {
    words: JapaneseWords,
    connection: JapaneseConnection,
}

impl Japanese {
    /// Pairs a word dictionary with connection data.
    ///
    /// Fails when the two do not use the same number of ids.
    pub fn new(
        words: JapaneseWords,
        connection: JapaneseConnection,
    ) -> Result<Japanese, DictError> {
        if words.pos_count() != connection.pos_count() {
            return Err(DictError::Corrupt(
                "japanese words and connection data have different id counts",
            ));
        }
        Ok(Japanese { words, connection })
    }

    /// Opens the two Japanese files in `dir`, verifying checksums.
    ///
    /// Returns `None` when neither file exists. One file without the other,
    /// or a damaged file, is an error.
    pub fn open_dir(dir: impl AsRef<Path>) -> Result<Option<Japanese>, DictError> {
        Japanese::open_dir_with(dir.as_ref(), true)
    }

    /// Like [`Japanese::open_dir`] but skips checksums.
    pub fn open_dir_trusted(dir: impl AsRef<Path>) -> Result<Option<Japanese>, DictError> {
        Japanese::open_dir_with(dir.as_ref(), false)
    }

    fn open_dir_with(dir: &Path, verify: bool) -> Result<Option<Japanese>, DictError> {
        let words_path = dir.join(JAPANESE_WORDS_FILE);
        let connection_path = dir.join(JAPANESE_CONNECTION_FILE);
        match (words_path.is_file(), connection_path.is_file()) {
            (false, false) => return Ok(None),
            (true, false) => {
                return Err(DictError::Corrupt("japanese.conn is missing").in_file(connection_path))
            }
            (false, true) => {
                return Err(DictError::Corrupt("japanese.dict is missing").in_file(words_path))
            }
            (true, true) => {}
        }
        let words = if verify {
            JapaneseWords::open(&words_path)
        } else {
            JapaneseWords::open_trusted(&words_path)
        }
        .map_err(|e| e.in_file(&words_path))?;
        let connection = if verify {
            JapaneseConnection::open(&connection_path)
        } else {
            JapaneseConnection::open_trusted(&connection_path)
        }
        .map_err(|e| e.in_file(&connection_path))?;
        Japanese::new(words, connection)
            .map(Some)
            .map_err(|e| e.in_file(connection_path))
    }

    /// The word dictionary.
    pub fn words(&self) -> &JapaneseWords {
        &self.words
    }

    /// The connection data.
    pub fn connection(&self) -> &JapaneseConnection {
        &self.connection
    }

    fn options(&self, config: &Config) -> Options {
        Options {
            alternative_cost: file_cost(config.japanese_nn_cost),
            end_penalties: config.japanese_end_penalties,
        }
    }

    /// The cost of `word` as a sentence of its own, in the unit of the files.
    fn alone(&self, left: u16, right: u16, word_cost: u16, options: Options) -> u32 {
        let mut cost = u32::from(self.connection.cost(0, left))
            + u32::from(word_cost)
            + u32::from(self.connection.cost(right, 0));
        if options.end_penalties {
            cost += u32::from(self.connection.start_penalty(left))
                + u32::from(self.connection.end_penalty(right));
        }
        cost
    }

    /// The likeliest word that is all of `kana` on its own, as a piece of
    /// a sentence of several readings: its text and its cost in the
    /// engine's unit.
    pub(crate) fn word_alone(&self, kana: &str, config: &Config) -> Option<(String, u64)> {
        let options = self.options(config);
        let rank = self.words.index().rank(kana.as_bytes())?;
        // Connection costs change which spelling wins. Score the records
        // in place and copy the winning text only. Preserve the first tie.
        let mut best = None;
        for index in self.words.entries(rank) {
            let Some(raw) = self.words.raw(index) else {
                continue;
            };
            let cost = self.alone(raw.left_id, raw.right_id, raw.cost, options);
            if best.as_ref().is_some_and(|(_, old)| cost >= *old) {
                continue;
            }
            if let Some(text) = self.words.text(&raw, kana) {
                best = Some((text, cost));
            }
        }
        best.map(|(text, cost)| (text.into_owned(), engine_cost(cost)))
    }

    /// A path as a candidate. With `kanji` its numbers are written in
    /// kanji. `rank` is added to the cost, to keep the second way of
    /// writing a path right after the first.
    fn sentence(key: &str, path: &LatticePath, kanji: bool, rank: u64) -> Candidate {
        let text_of = |word: &lattice::PathWord| match &word.kanji {
            Some(text) if kanji => text.clone(),
            _ => word.text.clone(),
        };
        Candidate {
            text: path.words.iter().map(text_of).collect(),
            reading: Some(Reading::Japanese),
            category: Category::Sentence,
            consumed: key.len(),
            key: key.to_owned(),
            cost: engine_cost(path.cost) + rank,
            segments: path
                .words
                .iter()
                .map(|word| Segment {
                    start: word.start,
                    len: word.end - word.start,
                    reading: Reading::Japanese,
                    text: text_of(word),
                    cost: u32::try_from(engine_cost(word.word_cost)).unwrap_or(u32::MAX),
                    phrase_start: word.phrase_start,
                })
                .collect(),
        }
    }

    /// The ways to write a path, the first one first: `false` with its
    /// numbers in digits, `true` with them in kanji. A path without a
    /// number read from kana is written one way.
    fn ways(path: &LatticePath, config: &Config) -> &'static [bool] {
        if path.words.iter().all(|word| word.kanji.is_none()) {
            return &[false];
        }
        // Two numbers in a row would run together in digits: 四 and 十六
        // are not 416. Such a path is written in kanji only.
        let run_together = path.words.windows(2).any(|pair| {
            pair.iter().all(|word| word.kanji.is_some())
                && pair[0].text.ends_with(|c: char| c.is_ascii_digit())
                && pair[1].text.starts_with(|c: char| c.is_ascii_digit())
        });
        if run_together {
            &[true]
        } else if config.japanese_kanji_numbers {
            &[true, false]
        } else {
            &[false, true]
        }
    }

    /// The ways to write a word that is the whole input, the first one
    /// first: a number in digits also gets full-width digits.
    fn word_forms(word: lattice::WholeWord, config: &Config) -> Vec<String> {
        let Some(kanji) = word.kanji else {
            return vec![word.text];
        };
        let wide =
            number::text_in_wide_digits(&word.text).filter(|_| number::is_number(&word.text));
        let mut forms = vec![word.text];
        forms.extend(wide);
        if config.japanese_kanji_numbers {
            forms.insert(0, kanji);
        } else {
            forms.push(kanji);
        }
        forms
    }

    /// Writes a reading given in kana as up to `limit` sentences with
    /// different texts, cheapest first.
    ///
    /// Each result is a [`Category::Sentence`] candidate whose segments count
    /// bytes of `kana`. Unlike [`crate::Lexicon::candidates`] a sentence of
    /// a single word is included. Kana that no word covers stay as they are.
    pub fn convert(&self, kana: &str, limit: usize, config: &Config) -> Vec<Candidate> {
        if kana.is_empty() || limit == 0 || kana.len() >= u32::MAX as usize / 2 {
            return Vec::new();
        }
        let reading = lattice::Reading::from_kana(kana);
        let lattice = Lattice::build(self, reading, self.options(config));
        let mut found: Vec<Candidate> = Vec::new();
        let mut texts: HashSet<String> = HashSet::new();
        for path in lattice.paths(limit) {
            for (rank, &kanji) in Japanese::ways(&path, config).iter().enumerate() {
                let sentence = Japanese::sentence(kana, &path, kanji, rank as u64);
                if found.len() < limit && texts.insert(sentence.text.clone()) {
                    found.push(sentence);
                }
            }
            if found.len() >= limit {
                break;
            }
        }
        found
    }

    /// Adds the Japanese candidates for `letters` (already in lower case) to `out`.
    ///
    /// The letters are kana, or kana followed by the first letters of one
    /// more syllable. In the second case the kana get [`Category::Prefix`]
    /// candidates and the completions are the words that go on with a kana
    /// those letters begin.
    pub(crate) fn candidates(&self, letters: &str, config: &Config, out: &mut Vec<Candidate>) {
        let bytes = letters.as_bytes();
        let mut kana = read_kana(bytes);
        let unread = &bytes[kana.consumed..];
        let whole = unread.is_empty();
        let next = next_kana(unread);
        if !whole && next.is_empty() {
            return;
        }
        // A small tsu that was typed by doubling the consonant of the next
        // kana belongs to the syllable that is still being typed: `gakk`
        // is が, then `kk`.
        let mut tsu = String::new();
        while let Some(last) = kana.pieces.pop_if(|p| p.len == 1 && p.hiragana == "っ") {
            kana.consumed = last.start;
            tsu.push_str(last.hiragana);
        }
        let Some(read) = letters.get(..kana.consumed) else {
            return;
        };
        if kana.pieces.is_empty() {
            return;
        }
        let hiragana = kana.hiragana();
        let covering = |text: String, cost: u64| Candidate {
            text,
            reading: Some(Reading::Japanese),
            category: if whole {
                Category::Exact
            } else {
                Category::Prefix
            },
            consumed: read.len(),
            key: read.to_owned(),
            cost,
            segments: Vec::new(),
        };
        // Before an unfinished syllable the kana get a few candidates only:
        // the cheapest of the words and the best sentence, and the two kana
        // forms last.
        let (word_limit, sentence_limit, kana_limit) = if whole {
            (config.exact_limit, config.japanese_sentences, 2)
        } else {
            let room = config.japanese_prefix_limit.saturating_sub(2);
            let sentences = config.japanese_sentences.min(room).min(1);
            (room, sentences, config.japanese_prefix_limit.min(2))
        };

        let mut words: Vec<Candidate> = Vec::new();
        let mut sentences: Vec<Candidate> = Vec::new();
        if bytes.len() <= config.japanese_max_letters {
            let options = self.options(config);
            let reading = reading_of(read.as_bytes(), &kana);
            let typed = hiragana.chars().count() + tsu.chars().count();
            let completes = config.completion_limit > 0 && typed >= config.japanese_completion_min;
            let spellings = if completes {
                reading.spellings(MAX_SPELLINGS)
            } else {
                Vec::new()
            };
            let lattice = Lattice::build(self, reading, options);

            // Words that are all of the kana.
            let mut found = lattice.whole_words();
            found.sort_unstable();
            let mut texts: HashSet<String> = HashSet::new();
            for word in found {
                let cost = engine_cost(word.cost);
                for (rank, text) in Japanese::word_forms(word, config).into_iter().enumerate() {
                    if words.len() >= word_limit {
                        if whole {
                            break;
                        }
                        // Still a word: the sentence below must not repeat it.
                        texts.insert(text);
                    } else if texts.insert(text.clone()) {
                        words.push(covering(text, cost + rank as u64));
                    }
                }
                if whole && words.len() >= word_limit {
                    break;
                }
            }

            // Sentences of two or more words. One without any dictionary
            // word is the hiragana again and is left out.
            if sentence_limit > 0 && kana.pieces.len() >= 2 {
                'paths: for path in lattice.paths(config.japanese_sentences) {
                    if path.words.len() < 2 || !path.words.iter().any(|word| word.in_dictionary) {
                        continue;
                    }
                    for (rank, &kanji) in Japanese::ways(&path, config).iter().enumerate() {
                        let sentence = Japanese::sentence(read, &path, kanji, rank as u64);
                        if !texts.insert(sentence.text.clone()) {
                            continue;
                        }
                        sentences.push(if whole {
                            sentence
                        } else {
                            covering(sentence.text, sentence.cost)
                        });
                        if sentences.len() >= sentence_limit {
                            break 'paths;
                        }
                    }
                }
            }
            if !whole {
                // The cheapest of the words and the sentence fill the room.
                words.append(&mut sentences);
                words.sort_by_key(|c| c.cost);
                words.truncate(word_limit);
            }

            // Longer words that go on from what was typed.
            let mut starts: Vec<(String, bool, Start)> = Vec::new();
            for (spelling, alternative) in &spellings {
                if whole {
                    starts.push((spelling.clone(), *alternative, Start::Typed));
                    continue;
                }
                for kana in &next {
                    starts.push((format!("{spelling}{tsu}{kana}"), *alternative, Start::Next));
                }
                // `nn` and then `y`: read the other way, the second `n`
                // begins にゃ, にゅ or にょ.
                if unread == b"y" && tsu.is_empty() && read.ends_with("nn") {
                    for kana in kana_started_by(b"ny") {
                        starts.push((format!("{spelling}{kana}"), true, Start::Next));
                    }
                }
            }
            if let Some(before) = before_last_n(&kana).filter(|_| whole && completes) {
                // A last `n` is ん, and it may also be the first letter of
                // な, に, ぬ, ね or の.
                let n_row = kana_started_by(b"n");
                let reading = reading_of(&bytes[..before.consumed], &before);
                for (spelling, alternative) in reading.spellings(MAX_SPELLINGS) {
                    for kana in &n_row {
                        starts.push((format!("{spelling}{kana}"), alternative, Start::NRow));
                    }
                }
            }
            self.complete(&starts, bytes.len(), options, config.completion_limit, out);
        }

        // The kana themselves, after every word.
        let after = words
            .iter()
            .map(|c| c.cost + 1)
            .max()
            .unwrap_or(0)
            .max(u64::from(MAX_COST));
        // Kana without a katakana form, like ー, are listed once.
        let mut forms: Vec<Candidate> = Vec::new();
        for text in [hiragana.clone(), to_katakana(&hiragana)] {
            let listed = words.iter().chain(&forms).any(|c| c.text == text);
            if forms.len() < kana_limit && !listed {
                forms.push(covering(text, after));
            }
        }
        if whole && bytes.len() <= config.japanese_max_letters && bytes.len() >= 2 {
            let mut originals: Vec<_> = words.iter().chain(&sentences).collect();
            originals.sort_by_key(|c| c.cost);
            let mut variants = Vec::new();
            // Prefer a complete predicate over its trailing auxiliary.
            let predicate_first = matches!(hiragana.as_str(), "ます" | "です")
                || ["そう", "そうです", "ありません", "ありませんでした"]
                    .iter()
                    .any(|suffix| hiragana.ends_with(suffix));
            if predicate_first {
                self.predicate_variants(&originals, &mut variants);
            } else if hiragana.ends_with("ない") {
                self.negatives(&words, &sentences, &mut variants);
                if let Some(first) = variants.first() {
                    originals.retain(|c| c.text == first.key);
                }
            }
            if !predicate_first || variants.is_empty() {
                self.verb_variants(&originals, &mut variants);
            }
            if !predicate_first && variants.is_empty() {
                self.predicate_variants(&originals, &mut variants);
            }
            if let Some(first) = variants.first() {
                let cost = first.cost;
                let mut seen = HashSet::new();
                for mut variant in variants {
                    if seen.insert(variant.text.clone()) {
                        variant.cost = cost + seen.len() as u64;
                        out.push(variant);
                    }
                }
            }
        }
        out.append(&mut sentences);
        out.append(&mut words);
        out.append(&mut forms);
    }

    /// Adds up to `limit` words whose reading begins with one of `starts`.
    fn complete(
        &self,
        starts: &[(String, bool, Start)],
        consumed: usize,
        options: Options,
        limit: usize,
        out: &mut Vec<Candidate>,
    ) {
        let mut longer: Vec<(u32, String, String, bool)> = Vec::new();
        for start in [Start::Typed, Start::Next, Start::NRow] {
            for alternative in [false, true] {
                let prefixes: Vec<&str> = starts
                    .iter()
                    .filter(|s| s.1 == alternative && s.2 == start)
                    .map(|s| s.0.as_str())
                    .collect();
                if prefixes.is_empty() {
                    continue;
                }
                let found = self
                    .words
                    .completions_of(&prefixes, start != Start::Typed, limit);
                for (reading, words) in found {
                    for word in words.into_iter().take(limit) {
                        let mut cost = self.alone(word.left_id, word.right_id, word.cost, options);
                        if alternative {
                            cost = cost.saturating_add(options.alternative_cost);
                        }
                        longer.push((cost, word.text, reading.clone(), start == Start::NRow));
                    }
                }
            }
        }
        longer.sort_unstable();
        // Words of な行 after a last `n` take at most half of the places,
        // so they never push out the words that read it as ん.
        let n_row_limit = limit / 2;
        let mut n_row = 0;
        let mut texts: HashSet<&str> = HashSet::new();
        for (cost, text, reading, in_n_row) in &longer {
            if texts.len() >= limit {
                break;
            }
            if *in_n_row && n_row >= n_row_limit {
                continue;
            }
            if texts.insert(text) {
                n_row += usize::from(*in_n_row);
                out.push(Candidate {
                    text: text.clone(),
                    reading: Some(Reading::Japanese),
                    category: Category::Completion,
                    consumed,
                    key: reading.clone(),
                    cost: engine_cost(*cost),
                    segments: Vec::new(),
                });
            }
        }
    }
}

/// Where the readings that complete an input start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Start {
    /// The kana of the whole input; only a longer reading completes it.
    Typed,
    /// The kana that were read, then a kana the last letters begin.
    Next,
    /// The kana before a last `n`, then a kana of な行.
    NRow,
}

/// The kana that the letters after the last whole syllable may become.
///
/// Empty when they begin no syllable. One to three letters can be the
/// beginning of a syllable. `x` and `l` start the small kana that are typed
/// on their own; they are not counted, so that `ext` or `nil` do not turn
/// into え or に with a small kana on the way.
fn next_kana(unread: &[u8]) -> Vec<String> {
    match unread.first() {
        None | Some(b'x' | b'l') => Vec::new(),
        Some(_) => kana_started_by(unread),
    }
}

/// The kana before a last `n` that was read as ん; `None` when the input
/// does not end that way or has nothing before the `n`.
fn before_last_n(kana: &KanaReading) -> Option<KanaReading> {
    let (last, before) = kana.pieces.split_last()?;
    if last.len != 1 || last.hiragana != "ん" || before.is_empty() {
        return None;
    }
    Some(KanaReading {
        pieces: before.to_vec(),
        consumed: last.start,
    })
}

/// The kana of `letters` as the edges of a lattice, with the other way to
/// read each `nn`.
fn reading_of<'a>(letters: &[u8], kana: &KanaReading) -> lattice::Reading<'a> {
    let edge = |piece: &KanaPiece, alternative: bool, charged: bool| Edge {
        from: piece.start as u32,
        to: (piece.start + piece.len) as u32,
        kana: piece.hiragana,
        alternative,
        charged,
    };
    let mut edges: Vec<Edge<'_>> = kana
        .pieces
        .iter()
        .map(|piece| edge(piece, false, false))
        .collect();
    for [n, syllable] in nn_alternatives(letters, kana) {
        // The ん pays for the second reading; the syllable after it can
        // only be reached through that ん.
        edges.push(edge(&n, true, true));
        edges.push(edge(&syllable, true, false));
    }
    lattice::Reading::new(letters.len(), edges)
}
