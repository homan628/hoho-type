use std::cmp::Reverse;

use crate::compose::best_sentence;
use crate::format::COST_PER_NAT;
use crate::kind::Reading;
use crate::lexicon::Lexicon;

/// How a candidate relates to the typed letters.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Category {
    /// The whole input is a key.
    Exact,
    /// The input is the beginning of a longer key.
    Completion,
    /// Two or more keys in a row that cover the whole input.
    Sentence,
    /// An alternative inflection of a complete Japanese expression.
    Variant,
    /// A key that covers only the beginning of the input.
    Prefix,
}

/// One piece of a [`Category::Sentence`] candidate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Segment {
    /// Byte offset of the piece in the input.
    pub start: usize,
    /// Number of input bytes the piece covers.
    pub len: usize,
    /// The reading that produced the piece.
    pub reading: Reading,
    /// The text of the piece.
    pub text: String,
    /// The dictionary cost of the piece, without sentence penalties.
    pub cost: u32,
    /// Whether a phrase starts with this piece. In a Japanese sentence a
    /// phrase is a 文節, a word with the particles and endings that follow
    /// it; everywhere else every piece is a phrase.
    pub phrase_start: bool,
}

/// A candidate with its source and raw score. Ranking is done elsewhere.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    /// The text to commit. A sentence joins its pieces, with a space between
    /// two English words in a row.
    pub text: String,
    /// The reading that produced it; `None` for a sentence that mixes readings.
    pub reading: Option<Reading>,
    /// How it relates to the input.
    pub category: Category,
    /// Number of input bytes it covers, counted from the start.
    pub consumed: usize,
    /// The dictionary key: the input for exact matches and sentences, the
    /// longer key for completions, the covered part for prefixes. The key
    /// of a Japanese completion is the reading of the word in kana.
    /// A variant names its original candidate so it can be filtered with it.
    pub key: String,
    /// Raw score as a fixed-point cost, `-ln(probability)` times
    /// [`COST_PER_NAT`]; lower is better. Sentences include their penalties.
    /// A Japanese word or sentence also includes the costs of connecting
    /// its words to each other and to the start and end of the sentence.
    pub cost: u64,
    /// The pieces of a sentence; empty for the other categories.
    pub segments: Vec<Segment>,
}

impl Candidate {
    /// The raw score as a natural-log probability; higher is better.
    pub fn score(&self) -> f64 {
        -(self.cost as f64) / f64::from(COST_PER_NAT)
    }
}

/// Settings for candidate generation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    /// Cost added for every piece of a sentence after the first.
    /// Default: 2 nats.
    pub segment_cost: u32,
    /// Cost added whenever two neighbouring pieces use different readings.
    /// Default: 4 nats.
    pub switch_cost: u32,
    /// Most exact candidates per reading. Default: 256.
    pub exact_limit: usize,
    /// Most completion candidates per reading. Default: 20.
    pub completion_limit: usize,
    /// Most prefix candidates per reading and prefix length. Default: 16.
    pub prefix_limit: usize,
    /// Shortest input that gets English completions. Default: 3.
    pub english_completion_min: usize,
    /// Most Japanese sentences, each with a different text. Default: 3.
    pub japanese_sentences: usize,
    /// Fewest kana the input must read as to get Japanese completions.
    /// Default: 2.
    pub japanese_completion_min: usize,
    /// Longest input, in letters, that is looked up in the Japanese
    /// dictionary; a longer one only gets its kana. Default: 128.
    pub japanese_max_letters: usize,
    /// Cost added to a Japanese word that reads `nn` before a vowel or `y`
    /// as ん and な行 (`konnichiha` as こんにちは) instead of ん and the
    /// vowel. Default: 6 nats.
    pub japanese_nn_cost: u32,
    /// Most Japanese candidates for the kana before an unfinished syllable
    /// (`watashih` is わたし and an `h`): the cheapest of the words and the
    /// best sentence, with hiragana and katakana in the last two places.
    /// Default: 6.
    pub japanese_prefix_limit: usize,
    /// Whether a Japanese number that was read from kana is written in
    /// kanji first (四十五) and in digits second (45), or the other way
    /// round. Default: kanji first.
    pub japanese_kanji_numbers: bool,
    /// Whether the first and the last word of a Japanese sentence get the
    /// penalties of the connection data. Default: off.
    pub japanese_end_penalties: bool,
}

impl Default for Config {
    fn default() -> Config {
        Config {
            segment_cost: 2 * COST_PER_NAT,
            switch_cost: 4 * COST_PER_NAT,
            exact_limit: 256,
            completion_limit: 20,
            prefix_limit: 16,
            english_completion_min: 3,
            japanese_sentences: 3,
            japanese_completion_min: 2,
            japanese_max_letters: 128,
            japanese_nn_cost: 6 * COST_PER_NAT,
            japanese_prefix_limit: 6,
            japanese_kanji_numbers: true,
            japanese_end_penalties: false,
        }
    }
}

impl Lexicon {
    /// Produces every candidate for `input` in a fixed order.
    ///
    /// ASCII letters are matched without regard to case. The order is:
    /// category, longer coverage first, lower cost first, reading, text, key.
    pub fn candidates(&self, input: &str, config: &Config) -> Vec<Candidate> {
        self.generate(&input.to_ascii_lowercase(), config, true, |_| {
            config.prefix_limit
        })
    }

    /// The ranker composes with priors afterwards; avoid doing it twice
    /// unless checking learned items hidden by a disabled reading.
    pub(crate) fn generate(
        &self,
        input: &str,
        config: &Config,
        basic_sentence: bool,
        prefix_limit: impl Fn(Reading) -> usize,
    ) -> Vec<Candidate> {
        let lowered = input;
        let bytes = lowered.as_bytes();
        let len = bytes.len();
        let mut out = Vec::new();
        if len == 0 {
            return out;
        }

        for reading in Reading::ALL {
            let Some(entries) = self.dict(reading).and_then(|dict| dict.get(bytes)) else {
                continue;
            };
            for entry in entries.iter().take(config.exact_limit) {
                out.push(Candidate {
                    text: entry.text.to_owned(),
                    reading: Some(reading),
                    category: Category::Exact,
                    consumed: len,
                    key: lowered.to_owned(),
                    cost: u64::from(entry.cost),
                    segments: Vec::new(),
                });
            }
        }

        for reading in Reading::SEGMENTAL {
            let Some(dict) = self.dict(reading) else {
                continue;
            };
            if reading == Reading::English && len < config.english_completion_min {
                continue;
            }
            let limit = config.completion_limit;
            let keys = dict.menu_completions(bytes, limit);
            let mut found: Vec<(u32, &[u8], &str)> = Vec::new();
            for matched in &keys {
                for entry in matched.entries.iter().take(limit) {
                    found.push((entry.cost, matched.key.as_slice(), entry.text));
                }
            }
            // Usually there are many variants per key. Only the cheapest
            // limit can reach the menu, so sort just that partition.
            if found.len() > limit {
                found.select_nth_unstable(limit);
                found.truncate(limit);
            }
            found.sort_unstable();
            for (cost, key, text) in found.into_iter().take(limit) {
                out.push(Candidate {
                    text: text.to_owned(),
                    reading: Some(reading),
                    category: Category::Completion,
                    consumed: len,
                    key: String::from_utf8_lossy(key).into_owned(),
                    cost: u64::from(cost),
                    segments: Vec::new(),
                });
            }
        }

        if basic_sentence {
            if let Some(sentence) = best_sentence(self, bytes, config) {
                out.push(sentence);
            }
        }

        // Japanese is a path of its own: its sentences are never mixed with
        // the pieces of other readings.
        if let Some(japanese) = self.japanese() {
            japanese.candidates(lowered, config, &mut out);
        }

        for reading in Reading::SEGMENTAL {
            let Some(dict) = self.dict(reading) else {
                continue;
            };
            let keep = prefix_limit(reading);
            if keep == 0 {
                continue;
            }
            dict.for_each_prefix(bytes, |covered, entries| {
                if covered >= len {
                    return;
                }
                // Entry costs are monotone. Keep all ties at the cutoff
                // so the subsequent text tie-breaker sees every contender.
                let mut cutoff = u32::MAX;
                for (i, entry) in entries.iter().take(config.prefix_limit).enumerate() {
                    if entry.cost > cutoff {
                        break;
                    }
                    if i + 1 == keep {
                        cutoff = entry.cost;
                    }
                    out.push(Candidate {
                        text: entry.text.to_owned(),
                        reading: Some(reading),
                        category: Category::Prefix,
                        consumed: covered,
                        key: String::from_utf8_lossy(&bytes[..covered]).into_owned(),
                        cost: u64::from(entry.cost),
                        segments: Vec::new(),
                    });
                }
            });
        }

        out.sort_by(|a, b| {
            (a.category, Reverse(a.consumed), a.cost, a.reading)
                .cmp(&(b.category, Reverse(b.consumed), b.cost, b.reading))
                .then_with(|| a.text.cmp(&b.text))
                .then_with(|| a.key.cmp(&b.key))
        });
        out
    }
}
