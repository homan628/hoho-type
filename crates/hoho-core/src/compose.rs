use crate::candidate::{Candidate, Category, Config, Segment};
use crate::kana::{nn_alternatives, read_kana};
use crate::kind::Reading;
use crate::lexicon::Lexicon;

const READINGS: usize = Reading::SEGMENTAL.len();
const UNREACHED: u64 = u64::MAX;
/// The places of [`compose`]: the readings of [`Reading::SEGMENTAL`], then Japanese.
const SLOTS: usize = READINGS + 1;
const JAPANESE: usize = READINGS;
/// Most kana of a Japanese word in a sentence.
const MAX_KANA: usize = 16;
/// Most ways to read the same letters as kana (see [`nn_alternatives`]).
const MAX_WAYS: usize = 4;

fn slot_reading(slot: usize) -> Reading {
    if slot == JAPANESE {
        Reading::Japanese
    } else {
        Reading::SEGMENTAL[slot]
    }
}

#[derive(Clone, Copy)]
struct Step<'a> {
    total: u64,
    from: usize,
    from_reading: usize,
    text: &'a str,
    cost: u32,
}

const EMPTY: Step<'static> = Step {
    total: UNREACHED,
    from: 0,
    from_reading: 0,
    text: "",
    cost: 0,
};

/// The cheapest way to cover all of `input` with two or more keys.
///
/// The cost of a path is the sum of the entry costs, plus `segment_cost` for
/// every piece after the first, plus `switch_cost` for every change of
/// reading. Ties go to the path found first: positions left to right,
/// readings in their fixed order, shorter keys first.
pub(crate) fn best_sentence(lexicon: &Lexicon, input: &[u8], config: &Config) -> Option<Candidate> {
    let len = input.len();
    if len < 2 {
        return None;
    }
    let segment_cost = u64::from(config.segment_cost);
    let switch_cost = u64::from(config.switch_cost);

    // best[pos][reading]: cheapest path that ends at `pos` with a piece of `reading`.
    let mut best: Vec<[Step<'_>; READINGS]> = vec![[EMPTY; READINGS]; len + 1];

    for pos in 0..len {
        let here = best[pos];
        if pos > 0 && here.iter().all(|step| step.total == UNREACHED) {
            continue;
        }
        for (r, reading) in Reading::SEGMENTAL.into_iter().enumerate() {
            let Some(dict) = lexicon.dict(reading) else {
                continue;
            };
            // Cheapest way to arrive at `pos` and continue with `reading`.
            let (base, from_reading) = if pos == 0 {
                (0, r)
            } else {
                let mut base = UNREACHED;
                let mut from_reading = r;
                for (p, step) in here.iter().enumerate() {
                    if step.total == UNREACHED {
                        continue;
                    }
                    let mut cost = step.total.saturating_add(segment_cost);
                    if p != r {
                        cost = cost.saturating_add(switch_cost);
                    }
                    if cost < base {
                        base = cost;
                        from_reading = p;
                    }
                }
                if base == UNREACHED {
                    continue;
                }
                (base, from_reading)
            };
            dict.for_each_prefix(&input[pos..], |covered, entries| {
                if pos == 0 && covered == len {
                    return;
                }
                let Some(entry) = entries.first() else {
                    return;
                };
                let total = base.saturating_add(u64::from(entry.cost));
                let slot = &mut best[pos + covered][r];
                if total < slot.total {
                    *slot = Step {
                        total,
                        from: pos,
                        from_reading,
                        text: entry.text,
                        cost: entry.cost,
                    };
                }
            });
        }
    }

    let mut end_reading = None;
    let mut end_total = UNREACHED;
    for (r, step) in best[len].iter().enumerate() {
        if step.total < end_total {
            end_total = step.total;
            end_reading = Some(r);
        }
    }
    let mut reading = end_reading?;

    let mut segments = Vec::new();
    let mut pos = len;
    while pos > 0 {
        let step = best[pos][reading];
        if step.total == UNREACHED || step.from >= pos {
            return None;
        }
        segments.push(Segment {
            start: step.from,
            len: pos - step.from,
            reading: Reading::SEGMENTAL[reading],
            text: step.text.to_owned(),
            cost: step.cost,
            phrase_start: true,
        });
        pos = step.from;
        reading = step.from_reading;
    }
    segments.reverse();
    if segments.len() < 2 {
        return None;
    }

    let first = segments[0].reading;
    let uniform = segments.iter().all(|s| s.reading == first);
    let mut text = String::new();
    for (i, segment) in segments.iter().enumerate() {
        // Two English words in a row are written with a space between them.
        if i > 0
            && segment.reading == Reading::English
            && segments[i - 1].reading == Reading::English
        {
            text.push(' ');
        }
        text.push_str(&segment.text);
    }
    Some(Candidate {
        text,
        reading: uniform.then_some(first),
        category: Category::Sentence,
        consumed: len,
        key: String::from_utf8_lossy(input).into_owned(),
        cost: end_total,
        segments,
    })
}

/// How [`compose`] reads a sentence.
#[derive(Clone, Debug)]
pub(crate) struct ComposeOptions {
    /// Which of [`Reading::SEGMENTAL`] may give pieces.
    pub enabled: [bool; READINGS],
    /// Cost added to every piece of a reading: how unlikely the user is to
    /// type that way.
    pub piece_cost: [u32; READINGS],
    /// Cost added to a last piece that is only the beginning of a key.
    pub completion_cost: u32,
    /// Fewest letters of such a beginning, per reading.
    pub completion_min: [usize; READINGS],
    /// The cost added to every Japanese word, which is a piece when the
    /// letters read as its kana; `None` leaves Japanese out.
    pub japanese: Option<u32>,
}

/// Like [`best_sentence`], with a cost per reading, and with a last piece
/// that may be a word the user has not finished typing: `hionh` is 我們
/// and then the best word that starts with `h`.
pub(crate) fn compose(
    lexicon: &Lexicon,
    input: &[u8],
    config: &Config,
    options: &ComposeOptions,
) -> Option<Candidate> {
    let len = input.len();
    if len < 2 {
        return None;
    }
    let segment_cost = u64::from(config.segment_cost);
    let switch_cost = u64::from(config.switch_cost);
    // The Japanese words that letters read as, by where the letters start:
    // where they end, the text, its cost, and how many kana.
    let japanese = options
        .japanese
        .and_then(|cost| Some((u64::from(cost), lexicon.japanese()?)));
    let mut kana_words: Vec<Vec<(usize, String, u32, usize)>> = vec![Vec::new(); len];
    if let Some((_, words)) = japanese {
        for (pos, found) in kana_words.iter_mut().enumerate() {
            let letters = &input[pos..];
            let reading = read_kana(letters);
            let others = nn_alternatives(letters, &reading);
            // The kana read so far, each with what its way of reading costs:
            // an `nn` before a vowel is also ん and a syllable of the な row.
            let mut ways: Vec<(String, u32)> = vec![(String::new(), 0)];
            let mut pending: Vec<(String, u32)> = Vec::new();
            for (count, piece) in reading.pieces.iter().enumerate().take(MAX_KANA) {
                let alternative = others.iter().find(|o| o[0].start == piece.start);
                let before = alternative.map(|_| ways.clone());
                for way in &mut ways {
                    way.0.push_str(piece.hiragana);
                }
                ways.append(&mut pending);
                if let (Some(other), Some(before)) = (alternative, before) {
                    pending = before
                        .into_iter()
                        .map(|(kana, cost)| {
                            let kana = kana + other[0].hiragana + other[1].hiragana;
                            (kana, cost.saturating_add(config.japanese_nn_cost))
                        })
                        .collect();
                }
                ways.truncate(MAX_WAYS);
                let covered = piece.start + piece.len;
                if pos == 0 && covered == len {
                    continue;
                }
                let word = ways
                    .iter()
                    .filter_map(|(kana, extra)| {
                        let (text, cost) = words.word_alone(kana, config)?;
                        let cost = u32::try_from(cost).unwrap_or(u32::MAX);
                        Some((text, cost.saturating_add(*extra)))
                    })
                    .min_by_key(|(_, cost)| *cost);
                if let Some((text, cost)) = word {
                    found.push((covered, text, cost, count + 1));
                }
            }
        }
    }
    let mut best: Vec<[Step<'_>; SLOTS]> = vec![[EMPTY; SLOTS]; len + 1];
    // Cheapest way to arrive at `pos` and go on with reading `r`.
    let arrive = |here: &[Step<'_>; SLOTS], pos: usize, r: usize| -> Option<(u64, usize)> {
        if pos == 0 {
            return Some((0, r));
        }
        let mut found: Option<(u64, usize)> = None;
        for (p, step) in here.iter().enumerate() {
            // Japanese goes on to the end: nothing else follows it.
            if step.total == UNREACHED || (p == JAPANESE && r != JAPANESE) {
                continue;
            }
            let mut cost = step.total.saturating_add(segment_cost);
            if p != r {
                cost = cost.saturating_add(switch_cost);
            }
            if found.is_none_or(|(base, _)| cost < base) {
                found = Some((cost, p));
            }
        }
        found
    };

    // The best sentence that ends in an unfinished word.
    let mut tail: Option<(u64, usize, usize, usize, String, u32)> = None;
    for pos in 0..len {
        let here = best[pos];
        if pos > 0 && here.iter().all(|step| step.total == UNREACHED) {
            continue;
        }
        for (r, reading) in Reading::SEGMENTAL.into_iter().enumerate() {
            if !options.enabled[r] {
                continue;
            }
            let Some(dict) = lexicon.dict(reading) else {
                continue;
            };
            let Some((base, from_reading)) = arrive(&here, pos, r) else {
                continue;
            };
            let base = base.saturating_add(u64::from(options.piece_cost[r]));
            dict.for_each_prefix(&input[pos..], |covered, entries| {
                if pos == 0 && covered == len {
                    return;
                }
                let Some(entry) = entries.first() else {
                    return;
                };
                let total = base.saturating_add(u64::from(entry.cost));
                let slot = &mut best[pos + covered][r];
                if total < slot.total {
                    *slot = Step {
                        total,
                        from: pos,
                        from_reading,
                        text: entry.text,
                        cost: entry.cost,
                    };
                }
            });
            let rest = &input[pos..];
            if pos > 0 && rest.len() >= options.completion_min[r] {
                if let Some(entry) = dict.first_completion(rest) {
                    let total = base
                        .saturating_add(u64::from(entry.cost))
                        .saturating_add(u64::from(options.completion_cost));
                    if tail.as_ref().is_none_or(|t| total < t.0) {
                        tail = Some((
                            total,
                            pos,
                            r,
                            from_reading,
                            entry.text.to_owned(),
                            entry.cost,
                        ));
                    }
                }
            }
        }
        if let Some((piece_cost, _)) = japanese {
            for (covered, text, cost, kana) in &kana_words[pos] {
                // A kana on its own (は, に) only goes on Japanese.
                let arrival = if *kana < 2 {
                    let step = here[JAPANESE];
                    (pos > 0 && step.total != UNREACHED)
                        .then(|| (step.total.saturating_add(segment_cost), JAPANESE))
                } else {
                    arrive(&here, pos, JAPANESE)
                };
                let Some((base, from_reading)) = arrival else {
                    continue;
                };
                let total = base
                    .saturating_add(piece_cost)
                    .saturating_add(u64::from(*cost));
                let slot = &mut best[pos + covered][JAPANESE];
                if total < slot.total {
                    *slot = Step {
                        total,
                        from: pos,
                        from_reading,
                        text: text.as_str(),
                        cost: *cost,
                    };
                }
            }
        }
    }

    let mut end: Option<(u64, usize)> = None;
    for (r, step) in best[len].iter().enumerate() {
        if step.total != UNREACHED && end.is_none_or(|(total, _)| step.total < total) {
            end = Some((step.total, r));
        }
    }
    let mut segments = Vec::new();
    let (total, mut pos, mut reading) = match (end, tail) {
        (Some((whole, _)), Some((unfinished, at, r, from_reading, text, cost)))
            if unfinished < whole =>
        {
            segments.push(Segment {
                start: at,
                len: len - at,
                reading: Reading::SEGMENTAL[r],
                text,
                cost,
                phrase_start: true,
            });
            (unfinished, at, from_reading)
        }
        (None, Some((unfinished, at, r, from_reading, text, cost))) => {
            segments.push(Segment {
                start: at,
                len: len - at,
                reading: Reading::SEGMENTAL[r],
                text,
                cost,
                phrase_start: true,
            });
            (unfinished, at, from_reading)
        }
        (Some((whole, r)), _) => (whole, len, r),
        (None, None) => return None,
    };
    while pos > 0 {
        let step = best[pos][reading];
        if step.total == UNREACHED || step.from >= pos {
            return None;
        }
        segments.push(Segment {
            start: step.from,
            len: pos - step.from,
            reading: slot_reading(reading),
            text: step.text.to_owned(),
            cost: step.cost,
            phrase_start: true,
        });
        pos = step.from;
        reading = step.from_reading;
    }
    segments.reverse();
    if segments.len() < 2 {
        return None;
    }
    let first = segments[0].reading;
    let uniform = segments.iter().all(|s| s.reading == first);
    let candidate = Candidate {
        text: join_pieces(&segments),
        reading: uniform.then_some(first),
        category: Category::Sentence,
        consumed: len,
        key: String::from_utf8_lossy(input).into_owned(),
        cost: total,
        segments,
    };
    Some(candidate)
}

/// The text of a sentence: its pieces in a row, with a space between two
/// English words.
pub(crate) fn join_pieces(segments: &[Segment]) -> String {
    let mut text = String::new();
    for (i, segment) in segments.iter().enumerate() {
        if i > 0
            && segment.reading == Reading::English
            && segments[i - 1].reading == Reading::English
        {
            text.push(' ');
        }
        text.push_str(&segment.text);
    }
    text
}
