//! Confirmed Chinese phrases can supply a shorter suggestion. No synthetic
//! picks, single-character counts or extra user files are created.
use crate::learn::RankGroup;
use crate::rank::{is_han, note_of};
use crate::{
    reading_bit, Category, Dict, DictKind, Item, Learning, Lexicon, Reading, Segment, Settings,
    Source,
};
use std::collections::BTreeSet;

const MAX_CODE: usize = 64;
const MIN_SUFFIX: usize = 5;
const MIN_CHARS: usize = 3;

/// One reversed code per eligible parent, never a copy of its text. Only codes
/// sharing the entire suffix are visited, in a single index range.
#[derive(Clone, Debug, Default)]
pub(crate) struct Parents(BTreeSet<String>);

impl Parents {
    pub(crate) fn add(&mut self, key: &str, text: &str) {
        if (MIN_SUFFIX + 1..=MAX_CODE).contains(&key.len())
            && key.bytes().all(|b| b.is_ascii_lowercase())
            && text.chars().nth(MIN_CHARS).is_some()
            && text.chars().all(is_han)
        {
            self.0.insert(key.chars().rev().collect());
        }
    }

    pub(crate) fn remove(&mut self, key: &str) {
        if key.len() > MIN_SUFFIX {
            self.0.remove(&key.chars().rev().collect::<String>());
        }
    }

    fn matching(&self, suffix: &str) -> impl Iterator<Item = String> + '_ {
        let prefix: String = suffix.chars().rev().collect();
        self.0
            .range(prefix.clone()..)
            .take_while(move |s| s.starts_with(&prefix))
            .skip_while({
                let n = suffix.len();
                move |s| s.len() == n
            })
            .map(|s| s.chars().rev().collect())
    }
}

fn piece(start: usize, code: &str, text: &str, reading: Reading, cost: u32) -> Segment {
    Segment {
        start,
        len: code.len(),
        reading,
        text: text.into(),
        cost,
        phrase_start: true,
    }
}

fn phrase(key: &str, segments: Vec<Segment>, learned: bool) -> Item {
    let method = segments[0].reading;
    let source = if learned {
        Source::Own
    } else {
        Source::Reading(method)
    };
    let text: String = segments.iter().map(|p| p.text.as_str()).collect();
    Item {
        base: text.clone(),
        text,
        key: key.to_owned(),
        consumed: key.len(),
        source,
        readings: reading_bit(method),
        category: Category::Sentence,
        segments,
        note: note_of(source, Category::Sentence).into(),
        other_sources: vec![],
    }
}

/// Validate every character of the original choice against the reverse
/// index. A byte suffix in the middle of a code is never a phrase boundary.
fn align(
    index: &Dict,
    method: Reading,
    key: &str,
    text: &str,
    boundary: usize,
) -> Option<Vec<Segment>> {
    let prefix = if method == Reading::Quick { 'q' } else { 'c' };
    // Retain each predecessor by character *and* byte offset: a shorter
    // alternate spelling can reach the same offset one character later.
    let mut paths = vec![(0usize, 0usize, ' ')];
    let mut layer = 0;
    for ch in text.chars() {
        let choices = index.get(format!("{prefix}:{ch}").as_bytes())?;
        let next = paths.len();
        for node in layer..next {
            let pos = paths[node].0;
            for entry in choices.iter() {
                let end = pos + entry.text.len();
                if entry.text.is_empty()
                    || (pos < boundary && end > boundary)
                    || !key[pos..].starts_with(entry.text)
                {
                    continue;
                }
                if !paths[next..].iter().any(|path| path.0 == end) {
                    paths.push((end, node, ch));
                }
            }
        }
        if paths.len() == next {
            return None;
        }
        layer = next;
    }
    let mut node = layer + paths[layer..].iter().position(|p| p.0 == key.len())?;
    let mut at = key.len();
    let mut parts = Vec::new();
    while at > boundary {
        let (_, parent, ch) = paths[node];
        let start = paths[parent].0;
        parts.push(piece(
            start - boundary,
            &key[start..at],
            &ch.to_string(),
            method,
            0,
        ));
        node = parent;
        at = start;
    }
    parts.reverse();
    if at != boundary || parts.len() < MIN_CHARS {
        return None;
    }
    // A character boundary is not always a word boundary. In particular
    // never split 我們 or 我哋 and offer the plural suffix as a new sentence.
    if matches!(
        parts[0].text.as_str(),
        "們" | "哋" | "嘅" | "咗" | "了" | "嗎" | "吧" | "啦" | "喎"
    ) {
        return None;
    }
    Some(parts)
}

/// A chosen suggestion can outlive the original sentence. The learning
/// file stores the key and text but no reading. Check the whole spelling
/// only when a pick would otherwise be restored without a source.
pub(crate) fn disabled(lexicon: &Lexicon, settings: &Settings, key: &str, text: &str) -> bool {
    let methods = [Reading::Quick, Reading::Cangjie];
    if methods.iter().all(|&r| settings.reading_enabled(r))
        || !(MIN_SUFFIX..=MAX_CODE).contains(&key.len())
        || !key.bytes().all(|b| b.is_ascii_lowercase())
        || !text.chars().all(is_han)
    {
        return false;
    }
    let Some(index) = lexicon.table(DictKind::InputAssist) else {
        return false;
    };
    let mut hidden = false;
    for method in methods {
        if align(index, method, key, text, 0).is_some() {
            if settings.reading_enabled(method) {
                return false;
            }
            hidden = true;
        }
    }
    hidden
}

fn recalled(
    lexicon: &Lexicon,
    learning: &Learning,
    settings: &Settings,
    raw: &str,
) -> Option<Item> {
    if learning.parents.0.is_empty() {
        return None;
    }
    let index = lexicon.table(DictKind::InputAssist)?;
    let mut best = None;
    for key in learning.parents.matching(raw) {
        let boundary = key.len() - raw.len();
        let primary = learning.pinned_for(&key, RankGroup::Phrase);
        let recent = learning.streak_for(&key, RankGroup::Phrase);
        for pick in learning.picks(&key).iter().filter(|p| !p.raw) {
            // Snapshot times have day precision. Keep equal-count choices
            // stable across reopening via the recorded, per-phrase streak.
            let streak = recent
                .filter(|(s, _)| *s == pick.text)
                .map_or(0, |(_, n)| n);
            let weight = (
                settings.pin_after > 0 && primary == Some(pick.text.as_str()),
                u64::from(pick.count) * u64::from(streak.max(1)),
                streak,
                pick.time / 86_400_000,
                std::cmp::Reverse(boundary),
            );
            if best.as_ref().is_some_and(|(current, _)| *current >= weight) {
                continue;
            }
            for method in [Reading::Quick, Reading::Cangjie] {
                if !settings.reading_enabled(method) {
                    continue;
                }
                if let Some(parts) = align(index, method, &key, &pick.text, boundary) {
                    best = Some((weight, phrase(raw, parts, true)));
                    break;
                }
            }
        }
    }
    best.map(|(_, item)| item)
}

fn exact(dict: &Dict, code: &str, at: usize, accepts: impl Fn(&str) -> bool) -> Option<Segment> {
    let e = dict
        .get(code.as_bytes())?
        .iter()
        .find(|e| accepts(e.text))?;
    Some(piece(at, code, e.text, Reading::Quick, e.cost))
}

fn subject(text: &str) -> bool {
    matches!(
        text,
        "我" | "你" | "佢" | "我哋" | "你哋" | "佢哋" | "大家" | "爸爸" | "媽媽"
    )
}

fn time_word(text: &str) -> bool {
    matches!(
        text,
        "今日"
            | "今天"
            | "今晚"
            | "琴日"
            | "昨日"
            | "尋日"
            | "昨天"
            | "剛才"
            | "頭先"
            | "啱啱"
            | "今朝"
            | "今早"
            | "早上"
            | "中午"
            | "晏晝"
            | "下午"
            | "昨晚"
            | "上星期"
            | "上個月"
    )
}

fn lead(dict: &Dict, code: &str) -> Option<Vec<Segment>> {
    if code.is_empty() {
        return Some(vec![]);
    }
    if let Some(word) = exact(dict, code, 0, |s| subject(s) || time_word(s)) {
        return Some(vec![word]);
    }
    for i in 1..code.len().min(5) {
        let (a, b) = code.split_at(i);
        if let (Some(who), Some(when)) = (exact(dict, a, 0, subject), exact(dict, b, i, time_word))
        {
            return Some(vec![who, when]);
        }
    }
    None
}

/// Cantonese aspect marker between a verb and its object. The two spellings
/// have different shape codes; never silently normalise 左 to 咗 or append 未.
fn aspect(lexicon: &Lexicon, raw: &str) -> Option<Item> {
    if !(5..=20).contains(&raw.len()) || !(raw.contains("km") || raw.contains("rm")) {
        return None;
    }
    let dict = lexicon.dict(Reading::Quick)?;
    for i in 2..raw.len() - 2 {
        let mark = &raw[i..i + 2];
        if !matches!(mark, "km" | "rm") {
            continue;
        }
        let verb = &raw[i - 2..i];
        let object = &raw[i + 2..];
        if object.len() > 6 {
            continue;
        }
        let joined = format!("{verb}{object}");
        let Some(entries) = dict.get(joined.as_bytes()) else {
            continue;
        };
        for e in entries.iter().take(12) {
            let Some(first) = e.text.chars().next() else {
                continue;
            };
            if !"食飲買睇返去做寫讀交開搭洗聽玩收打".contains(first) {
                continue;
            }
            let (action, thing) = e.text.split_at(first.len_utf8());
            if thing.is_empty() {
                continue;
            }
            let Some(v) = exact(dict, verb, i - 2, |s| s == action) else {
                continue;
            };
            let Some(n) = exact(dict, object, i + 2, |s| s == thing) else {
                continue;
            };
            let Some(marker) = exact(dict, mark, i, |s| matches!(s, "咗" | "左")) else {
                continue;
            };
            let Some(mut segments) = lead(dict, &raw[..i - 2]) else {
                continue;
            };
            segments.extend([v, marker, n]);
            return Some(phrase(raw, segments, false));
        }
    }
    None
}

pub(crate) fn add(
    lexicon: &Lexicon,
    learning: &Learning,
    settings: &Settings,
    raw: &str,
    items: &mut Vec<Item>,
    tail: &mut Vec<Item>,
) {
    if !(MIN_SUFFIX..MAX_CODE).contains(&raw.len())
        || !raw.bytes().all(|c| c.is_ascii_lowercase())
        || !(settings.reading_enabled(Reading::Quick) || settings.reading_enabled(Reading::Cangjie))
    {
        return;
    }
    let learned = recalled(lexicon, learning, settings, raw);
    if settings.reading_enabled(Reading::Quick)
        && items.first().is_none_or(|i| i.category != Category::Exact)
    {
        if let Some(rule) = aspect(lexicon, raw) {
            // A verified verb-object combination supersedes an unchosen
            // mechanical parse, not a word, manual preference or past pick.
            items.retain(|i| {
                i.category != Category::Sentence
                    || i.source != Source::Reading(Reading::Quick)
                    || learning.count(raw, &i.base) > 0
                    || learning.preferences.priority(i).is_some()
            });
            offer(rule, items, tail);
        }
    }
    if let Some(item) = learned {
        offer(item, items, tail);
    }
}

fn offer(item: Item, items: &mut Vec<Item>, tail: &mut Vec<Item>) {
    items.retain(|i| i.base != item.base || i.consumed != item.consumed);
    tail.retain(|i| i.base != item.base || i.consumed != item.consumed);
    items.insert(0, item);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DictBuilder, Record};

    fn index() -> Dict {
        let mut b = DictBuilder::new(DictKind::InputAssist);
        // Two ways to reach offset three; retaining only the most recent
        // edge could splice different paths together.
        for (key, letters) in [
            ("q:甲", "a"),
            ("q:甲", "aa"),
            ("q:乙", "a"),
            ("q:乙", "aa"),
            ("q:丙", "a"),
            ("q:丁", "bb"),
            ("q:戊", "cc"),
        ] {
            b.add(key.as_bytes(), letters, 1.0).unwrap();
        }
        Dict::from_bytes(b.build().unwrap()).unwrap()
    }

    #[test]
    fn suffixes_start_at_a_real_character_boundary() {
        let d = index();
        let parts = align(&d, Reading::Quick, "aaaabbcc", "甲乙丙丁戊", 1).unwrap();
        assert_eq!(
            parts.iter().map(|p| p.text.as_str()).collect::<String>(),
            "乙丙丁戊"
        );
        assert_eq!(parts.iter().map(|p| p.len).sum::<usize>(), 7);
        assert!(align(&d, Reading::Quick, "aaaabbcc", "甲乙丙丁戊", 5).is_none());
        assert!(align(&d, Reading::Quick, "aaaabbcc", "甲乙丙丁戊", 4).is_none());
        assert!(align(&d, Reading::Quick, "aaaabbcc", "甲乙丙丁戊", 2).is_some());
    }

    #[test]
    fn recall_is_not_a_vote_on_the_suffix_or_its_characters() {
        let mut learning = Learning::in_memory();
        let pick = Record::Pick {
            key: "hionaovkmoe".into(),
            text: "我今日食左飯".into(),
            readings: reading_bit(Reading::Quick),
        };
        let id = learning.commit(1, std::slice::from_ref(&pick), 3);
        assert_eq!(learning.parents.matching("onaovkmoe").count(), 1);
        assert_eq!(learning.count("onaovkmoe", "今日食左飯"), 0);
        assert!(learning.words("onaovkmoe").is_empty());
        assert_eq!(learning.count("hi", "我"), 0);
        assert!(learning.undo(id));
        assert_eq!(learning.parents.matching("onaovkmoe").count(), 0);
        learning.commit(2, &[pick], 3);
        assert!(learning.reset_code("hionaovkmoe"));
        assert_eq!(learning.parents.matching("onaovkmoe").count(), 0);
    }
}
