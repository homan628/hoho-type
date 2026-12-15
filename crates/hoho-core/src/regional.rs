//! Exact Hong Kong aliases, contextual Chinese spelling and optional near matches.
//! The two small, immutable tables ship with the core. All non-local spellings
//! are looked up against the enabled dictionaries, never inferred from a log.
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use crate::{
    reading_bit, Category, DictKind, Item, Lexicon, Reading, Settings, Source, COST_PER_NAT,
};

#[derive(Clone, Copy)]
struct Alias {
    kind: &'static str,
    zh: &'static str,
    en: &'static str,
}

impl Alias {
    fn enabled(self, settings: &Settings) -> bool {
        let group = match self.kind {
            "place" | "station" => "places",
            "brand" => "brands",
            _ => return true,
        };
        settings.extra_languages.iter().any(|g| g == group)
    }

    fn show_chinese(self, settings: &Settings) -> bool {
        if self.zh == "-" {
            return false;
        }
        if self.kind != "term" {
            return self.enabled(settings);
        }
        settings.reading_enabled(Reading::EnglishZh)
            && match settings.translation {
                crate::Translation::Follow => Reading::CHINESE_METHODS
                    .into_iter()
                    .any(|r| settings.reading_enabled(r)),
                other => other.shows(crate::Language::Chinese),
            }
    }

    fn show_english(self, settings: &Settings) -> bool {
        self.enabled(settings)
            && (self.kind != "term" || settings.reading_enabled(Reading::English))
    }

    fn label(self) -> &'static str {
        match self.kind {
            "place" | "station" => "地名",
            "brand" => "品牌",
            _ => "英文",
        }
    }
}

fn lines(table: &'static str) -> impl Iterator<Item = &'static str> {
    table
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
}

static LOCAL: LazyLock<HashMap<&str, Alias>> = LazyLock::new(|| {
    let mut map = HashMap::new();
    for row in lines(include_str!("../../../data/own/hk-daily.tsv")) {
        let mut fields = row.split('\t');
        let (Some(kind), Some(codes), Some(zh), Some(en)) =
            (fields.next(), fields.next(), fields.next(), fields.next())
        else {
            continue;
        };
        for key in codes.split_ascii_whitespace() {
            map.insert(key, Alias { kind, zh, en });
        }
    }
    map
});

static LOCATIONS: LazyLock<HashSet<&str>> = LazyLock::new(|| {
    LOCAL
        .values()
        .filter(|a| matches!(a.kind, "station" | "place") && a.zh != "-")
        .map(|a| a.zh)
        .collect()
});

/// Do not turn a previous pick into an ordinary learned word when the
/// corresponding source is hidden. Called only if the pick isn't on the menu.
pub(crate) fn disabled(settings: &Settings, key: &str, text: &str) -> bool {
    LOCAL.get(key).is_some_and(|a| {
        let chinese =
            a.zh == text || (a.kind == "station" && text.strip_suffix('站') == Some(a.zh));
        if chinese {
            !a.show_chinese(settings)
        } else {
            text == a.en && !a.show_english(settings)
        }
    })
}

/// An explicit translation request may look up an English term even
/// when automatic translation is off. Only match a full English spelling.
pub(crate) fn term_translation(text: &str) -> Option<&'static str> {
    let code = text
        .chars()
        .filter(char::is_ascii_alphabetic)
        .map(|c| c.to_ascii_lowercase())
        .collect::<String>();
    LOCAL
        .get(code.as_str())
        .filter(|a| a.kind == "term" && a.en.eq_ignore_ascii_case(text))
        .map(|a| a.zh)
}

fn candidate(key: &str, text: &str, reading: Option<Reading>, label: &str) -> Item {
    Item {
        text: text.to_owned(),
        base: text.to_owned(),
        key: key.to_owned(),
        consumed: key.len(),
        source: reading.map_or(Source::Latin, Source::Reading),
        category: Category::Exact,
        readings: reading.map_or(0, reading_bit),
        segments: Vec::new(),
        note: label.to_owned(),
        other_sources: Vec::new(),
    }
}

/// An exact local name beats an unrelated completion. Short codes keep the
/// first three ordinary choices. Full English words keep their first slot.
fn add_alias(
    settings: &Settings,
    key: &str,
    a: Alias,
    items: &mut Vec<Item>,
    tail: &mut Vec<Item>,
) {
    if !a.enabled(settings) {
        return;
    }
    let mut names = Vec::with_capacity(3);
    let chinese = a.show_chinese(settings);
    let english = a.show_english(settings);
    let zh = |s| {
        candidate(
            key,
            s,
            Some(Reading::EnglishZh),
            if a.kind == "term" {
                "中譯"
            } else {
                a.label()
            },
        )
    };
    let en = || {
        candidate(
            key,
            a.en,
            if a.kind == "term" {
                Some(Reading::English)
            } else {
                None
            },
            a.label(),
        )
    };
    let local_first = matches!(a.kind, "station" | "place");
    if english && !local_first {
        names.push(en());
    }
    if chinese {
        names.push(zh(a.zh));
    }
    if english && local_first {
        names.push(en());
    }
    if chinese && a.kind == "station" && key.len() > 2 {
        names.push(zh(&format!("{}站", a.zh)));
    }
    let mut at = if key.len() == 2 {
        3
    } else if items.first().is_some_and(|head| {
        head.category == Category::Exact
            && matches!(head.source, Source::Reading(r) if r != Reading::EnglishZh)
            && !names.iter().any(|n| {
                n.base == head.base || (!local_first && n.base.eq_ignore_ascii_case(&head.base))
            })
    }) {
        1
    } else {
        0
    };
    for item in &mut names {
        if let Some(old) = items
            .iter()
            .chain(tail.iter())
            .find(|i| i.base == item.base)
        {
            if old.source != Source::Letters {
                let label = a.label();
                *item = old.clone();
                if a.kind != "term" && item.note != label && !item.other_sources.contains(&label) {
                    item.other_sources.push(label);
                }
            }
        }
    }
    let keep = |other: &Item| !names.iter().any(|n| n.base == other.base);
    items.retain(keep);
    tail.retain(keep);
    at = at.min(items.len());
    items.splice(at..at, names);
}

// Taiwan uses its own vocabulary. Match whole terms before character variants.
// The caller converts only Chinese text and keeps the original learning base.
type Replacements = HashMap<char, Vec<(&'static str, &'static str)>>;
static TAIWAN: LazyLock<Replacements> = LazyLock::new(|| {
    let mut by_start = Replacements::new();
    for row in lines(include_str!("../../../data/own/zh-tw.tsv")) {
        if let Some((hk, tw)) = row.split_once('\t') {
            if let Some(first) = hk.chars().next() {
                by_start.entry(first).or_default().push((hk, tw));
            }
        }
    }
    for group in by_start.values_mut() {
        group.sort_by_key(|(hk, _)| std::cmp::Reverse(hk.len()));
    }
    by_start
});

pub(crate) fn localize(mut text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    while let Some(c) = text.chars().next() {
        if let Some((from, to)) = TAIWAN
            .get(&c)
            .and_then(|group| group.iter().find(|(src, _)| text.starts_with(src)))
        {
            result.push_str(to);
            text = &text[from.len()..];
        } else {
            result.push(c);
            text = &text[c.len_utf8()..];
        }
    }
    result
}

// The same sound can have a different spelling when it links a verb and
// a result, marks a noun, or links an adverb and a verb.
const ACTIONS: &[&str] = &[
    "跑", "走", "做", "寫", "說", "唱", "笑", "吃", "打", "學", "看", "讀", "跳", "睡", "聽",
    "學習", "工作", "閱讀", "離開", "說話", "讀書", "生活", "思考", "練習", "處理", "回答", "討論",
    "分析", "研究",
];
const ADVERBS: &[&str] = &[
    "慢慢", "認真", "仔細", "輕輕", "努力", "安靜", "清楚", "快速", "高興", "開心", "默默", "大聲",
    "小心", "專心", "耐心", "細心", "用心", "安心", "輕鬆", "勤力", "積極", "平靜", "盡力",
];
const RESULTS: &[&str] = &[
    "好",
    "差",
    "慢",
    "快",
    "很快",
    "很好",
    "不錯",
    "太快",
    "太慢",
    "清楚",
    "漂亮",
    "高興",
    "開心",
    "很差",
    "很慢",
    "很清楚",
    "很漂亮",
];
const PRONOUNS: &[&str] = &[
    "我", "你", "他", "她", "我們", "你們", "他們", "大家", "自己",
];
const NOUNS: &[&str] = &[
    "朋友", "家人", "家", "生活", "工作", "名字", "電腦", "學校", "公司", "老師", "同事", "孩子",
    "手機", "書", "衣服", "問題", "照片", "事", "意思",
];

fn location(text: &str) -> bool {
    const PLACES: &[&str] = &[
        "屋企",
        "公司",
        "學校",
        "辦公室",
        "家",
        "家裏",
        "樓下",
        "樓上",
        "門口",
        "街",
        "度",
        "邊度",
        "邊",
        "呢度",
        "嗰度",
        "車上",
        "車站",
        "地鐵站",
        "機場",
        "酒店",
        "餐廳",
        "商場",
        "課室",
        "醫院",
        "超市",
        "公園",
        "路上",
        "現場",
        "附近",
        "裏面",
        "外面",
        "出面",
        "中國",
        "日本",
        "東京",
        "大阪",
        "台灣",
        "澳門",
        "深圳",
        "廣州",
        "上海",
        "北京",
        "英國",
        "美國",
    ];
    LOCATIONS.contains(text) || PLACES.contains(&text)
}

/// Reconsider the segmentation around de, which may already have been
/// absorbed into a word like 真的. Both sides must be words in the actual
/// dictionary; their real code boundaries remain editable with Tab.
fn particle(lexicon: &Lexicon, key: &str) -> Option<Item> {
    let r = Reading::Pinyin;
    let dict = lexicon.dict(r)?;
    for (i, _) in key.match_indices("de") {
        let (left, right) = (&key[..i], &key[i + 2..]);
        if left.is_empty() || right.is_empty() {
            continue;
        }
        let (Some(first), Some(last), Some(middle)) = (
            dict.get(left.as_bytes()),
            dict.get(right.as_bytes()),
            dict.get(b"de"),
        ) else {
            continue;
        };
        for (before, after, word) in [
            (ADVERBS, ACTIONS, "地"),
            (ACTIONS, RESULTS, "得"),
            (PRONOUNS, NOUNS, "的"),
        ] {
            let Some(a) = first.iter().take(4).find(|e| before.contains(&e.text)) else {
                continue;
            };
            let Some(b) = last.iter().take(4).find(|e| after.contains(&e.text)) else {
                continue;
            };
            let Some(de) = middle.iter().find(|e| e.text == word) else {
                continue;
            };
            let mut row = candidate(key, &format!("{}{word}{}", a.text, b.text), Some(r), "拼句");
            row.category = Category::Sentence;
            row.segments = [(0, i, a), (i, 2, de), (i + 2, right.len(), b)]
                .into_iter()
                .map(|(start, len, entry)| crate::Segment {
                    start,
                    len,
                    reading: r,
                    text: entry.text.to_owned(),
                    cost: entry.cost,
                    phrase_start: true,
                })
                .collect();
            return Some(row);
        }
    }
    None
}

/// Before a repetition count, try the actual 再 + verb dictionary entry
/// even if the composer initially split the verb into a separate segment.
fn repetition(lexicon: &Lexicon, item: &Item) -> Option<Item> {
    let dict = lexicon.dict(Reading::Pinyin)?;
    for (i, count) in item.segments.iter().enumerate() {
        if !matches!(
            count.text.as_str(),
            "一次" | "一遍" | "一下" | "一回" | "兩次" | "三次"
        ) {
            continue;
        }
        for first in i.saturating_sub(2)..i {
            let start = item.segments[first].start;
            let key = item.key.get(start..count.start)?;
            if !key.starts_with("zai") || key.len() == 3 {
                continue;
            }
            let Some(entry) = dict
                .get(key.as_bytes())
                .and_then(|words| words.iter().take(6).find(|e| e.text.starts_with('再')))
            else {
                continue;
            };
            let mut row = item.clone();
            row.segments.splice(
                first..i,
                [crate::Segment {
                    start,
                    len: key.len(),
                    reading: Reading::Pinyin,
                    text: entry.text.to_owned(),
                    cost: entry.cost,
                    phrase_start: true,
                }],
            );
            row.text = row.segments.iter().map(|s| s.text.as_str()).collect();
            row.base = row.text.clone();
            if row.base != item.base {
                return Some(row);
            }
        }
    }
    None
}

/// Only ambiguous sounds inside a composed sentence. Keep exact words,
/// shape codes and the unmodified sentence available to the user.
fn contextual_spelling(lexicon: &Lexicon, item: &Item) -> Option<Item> {
    if item.category != Category::Sentence
        || !matches!(
            item.source,
            Source::Reading(Reading::Jyutping | Reading::Pinyin)
        )
    {
        return None;
    }
    if item.source == Source::Reading(Reading::Pinyin) && item.key.contains("de") {
        if let Some(corrected) = particle(lexicon, &item.key) {
            if corrected.base != item.base {
                return Some(corrected);
            }
        }
    }
    if item.source == Source::Reading(Reading::Pinyin) && item.key.contains("zai") {
        if let Some(corrected) = repetition(lexicon, item) {
            return Some(corrected);
        }
    }
    let mut result = None;
    for (i, part) in item.segments.iter().enumerate() {
        let word = part.text.as_str();
        let next = item.segments.get(i + 1).map_or("", |p| p.text.as_str());
        let prev = i
            .checked_sub(1)
            .map_or("", |j| item.segments[j].text.as_str());
        let replacement = match (part.reading, word) {
            (Reading::Jyutping, "係") if location(next) => "喺",
            (Reading::Jyutping, "喺")
                if matches!(
                    next,
                    "學生" | "老師" | "醫生" | "香港人" | "中國人" | "朋友" | "同事"
                ) =>
            {
                "係"
            }
            (Reading::Jyutping, "識" | "識咩")
                if matches!(
                    prev,
                    "今日"
                        | "今晚"
                        | "聽日"
                        | "朝早"
                        | "中午"
                        | "晏晝"
                        | "夜晚"
                        | "一陣"
                        | "早餐"
                        | "午餐"
                        | "晚餐"
                        | "想"
                ) && (word == "識咩"
                    || matches!(
                        next,
                        "咩" | "乜" | "乜嘢" | "飯" | "麵" | "早餐" | "午餐" | "晚餐"
                    )) =>
            {
                if word == "識咩" {
                    "食咩"
                } else {
                    "食"
                }
            }
            (Reading::Pinyin, "再") if location(next) => "在",
            (Reading::Pinyin, "在")
                if matches!(
                    next,
                    "一次"
                        | "試一次"
                        | "試試"
                        | "試一試"
                        | "來一次"
                        | "說一次"
                        | "等一等"
                        | "等一下"
                        | "見面"
                ) =>
            {
                "再"
            }
            (Reading::Pinyin, "的" | "地" | "得")
                if ACTIONS.contains(&prev) && RESULTS.contains(&next) =>
            {
                "得"
            }
            (Reading::Pinyin, "的" | "地" | "得")
                if ADVERBS.contains(&prev) && ACTIONS.contains(&next) =>
            {
                "地"
            }
            (Reading::Pinyin, "的" | "地" | "得")
                if PRONOUNS.contains(&prev) && NOUNS.contains(&next) =>
            {
                "的"
            }
            _ => continue,
        };
        if replacement != word {
            let changed = result.get_or_insert_with(|| item.clone());
            changed.segments[i].text = replacement.to_owned();
        }
    }
    result.map(|mut changed| {
        changed.text = changed.segments.iter().map(|s| s.text.as_str()).collect();
        changed.base = changed.text.clone();
        changed
    })
}

fn context(lexicon: &Lexicon, items: &mut Vec<Item>, tail: &mut Vec<Item>) {
    let Some((pos, variant)) = items
        .iter()
        .take(5)
        .enumerate()
        .find_map(|(at, i)| contextual_spelling(lexicon, i).map(|v| (at, v)))
    else {
        return;
    };
    if items.iter().take(pos).any(|v| v.base == variant.base) {
        return;
    }
    items.retain(|v| v.base != variant.base);
    tail.retain(|v| v.base != variant.base);
    items.insert(pos, variant);
}

// Alternate spellings are lookup keys only. Keep the key that the user
// actually typed for scoring, and never replace a literal first choice.
const CANTONESE: &[(&str, &str)] = &[
    ("n", "l"),
    ("ng", ""),
    ("ng", "m"),
    ("j", "y"),
    ("z", "j"),
    ("c", "ch"),
    ("s", "sh"),
    ("eo", "eu"),
    ("oe", "eu"),
    ("oeng", "eung"),
    ("o", "oh"),
    ("aa", "a"),
    ("gw", "g"),
    ("kw", "k"),
    ("ou", "o"),
    ("ng", "n"),
];
const MANDARIN: &[(&str, &str)] = &[
    ("zh", "z"),
    ("ch", "c"),
    ("sh", "s"),
    ("eng", "en"),
    ("ang", "an"),
    ("ing", "in"),
];
const MAX_ALIASES: usize = 40;

fn phonetic_aliases(key: &str, rules: &[(&str, &str)]) -> Vec<String> {
    // At most two differences (e.g. dohje → doje → doze). Bound the
    // branching factor on long, repetitive inputs.
    let mut out = vec![key.to_string()];
    let mut start = 0;
    for _ in 0..2 {
        let end = out.len();
        for i in start..end {
            let base = out[i].clone();
            for &(a, b) in rules {
                for (from, to) in [(a, b), (b, a)] {
                    for (at, _) in base.match_indices(from) {
                        if (from.is_empty() || to.is_empty()) && at != 0 {
                            continue;
                        }
                        if !from.is_empty() && to.starts_with(from) && base[at..].starts_with(to) {
                            continue;
                        }
                        let mut changed = base.clone();
                        changed.replace_range(at..at + from.len(), to);
                        if !out.contains(&changed) {
                            out.push(changed);
                            if out.len() == MAX_ALIASES {
                                return out;
                            }
                        }
                    }
                }
            }
        }
        start = end;
    }
    out
}

// Unshifted keys on adjacent rows of a QWERTY keyboard, including the
// diagonals. Never use digits here: those keys choose candidates.
const NEIGHBOURS: [&[u8]; 26] = [
    b"qwsz", b"vghn", b"xdfv", b"serfcx", b"wrsd", b"drtgvc", b"ftyhbv", b"gyujnb", b"uojk",
    b"huikmn", b"jiolm", b"kop", b"njk", b"bhjm", b"ipkl", b"ol", b"wa", b"etdf", b"awedxz",
    b"ryfg", b"yihj", b"cfgb", b"qeas", b"zsdc", b"tugh", b"asx",
];

/// Slow, exhaustive reference for the dictionary-guided search.
#[cfg(test)]
fn one_edit(key: &[u8], mut lookup: impl FnMut(&[u8])) {
    let mut buf = key.to_vec();
    for i in 0..key.len() {
        if i + 1 < key.len() && key[i] != key[i + 1] {
            buf.swap(i, i + 1);
            lookup(&buf);
            buf.swap(i, i + 1);
        }
        for &c in NEIGHBOURS[usize::from(key[i] - b'a')] {
            buf[i] = c;
            lookup(&buf);
        }
        buf[i] = key[i];
    }
    for i in 0..=key.len() {
        buf.insert(i, b'a');
        for c in b'a'..=b'z' {
            if i > 0 && key[i - 1] == c {
                continue;
            }
            buf[i] = c;
            lookup(&buf);
        }
        buf.remove(i);
    }
}

fn suggestions(
    lexicon: &Lexicon,
    settings: &Settings,
    key: &str,
    items: &mut Vec<Item>,
    tail: &mut Vec<Item>,
) {
    if !(3..=24).contains(&key.len()) || !key.bytes().all(|b| b.is_ascii_lowercase()) {
        return;
    }
    let mut hits = Vec::new();
    for (reading, enabled, rules) in [
        (Reading::Jyutping, settings.fuzzy_jyutping, CANTONESE),
        (Reading::Pinyin, settings.fuzzy_pinyin, MANDARIN),
    ] {
        if !enabled || !settings.reading_enabled(reading) {
            continue;
        }
        let Some(dict) = lexicon.dict(reading) else {
            continue;
        };
        for code in phonetic_aliases(key, rules).iter().skip(1) {
            if let Some(group) = dict.get(code.as_bytes()) {
                for e in group.iter().take(2) {
                    if e.cost <= 15 * COST_PER_NAT && (key.len() < 5 || e.text.chars().count() > 1)
                    {
                        hits.push((e.cost, reading, e.text, true));
                    }
                }
            }
        }
    }
    // The broad one-edit search is for unsupported full inputs. A known
    // word, date or proper name must never be crowded out by a typo guess.
    // A two-set Hangul decoding can succeed for an arbitrary misspelling.
    // Keep it selectable, but only a real dictionary match blocks correction.
    let exact = items.iter().any(|i| {
        i.category == Category::Exact
            && i.source != Source::Letters
            && !(i.source == Source::Korean && i.text.chars().all(|c| ('가'..='힣').contains(&c)))
    });
    if settings.typo_correction && !exact && key.len() >= 5 && hits.is_empty() {
        for reading in [
            Reading::Jyutping,
            Reading::Pinyin,
            Reading::Cangjie,
            Reading::Quick,
        ] {
            if !settings.reading_enabled(reading) {
                continue;
            }
            let Some(dict) = lexicon.dict(reading) else {
                continue;
            };
            let same = reading != Reading::Quick || key.len().is_multiple_of(2);
            let insert = reading != Reading::Quick || !same;
            dict.first_edits(key.as_bytes(), &NEIGHBOURS, same, insert, |entry| {
                if entry.cost <= 15 * COST_PER_NAT && entry.text.chars().nth(1).is_some() {
                    hits.push((entry.cost, reading, entry.text, false));
                }
            });
        }
    }
    hits.sort_unstable();
    let mut at = items.len().min(2);
    let max = at + 2;
    for (_, reading, text, fuzzy) in hits {
        if at == max {
            break;
        }
        if items.iter().any(|i| i.base == text) {
            continue;
        }
        let source = Source::Reading(reading);
        let mut suggestion = candidate(
            key,
            text,
            Some(reading),
            crate::rank::note_of(source, Category::Exact),
        );
        suggestion.category = Category::Completion;
        suggestion
            .other_sources
            .push(if fuzzy { "近音" } else { "校正" });
        tail.retain(|item| item.base != text);
        items.insert(at, suggestion);
        at += 1;
    }
}

pub(crate) fn enrich(
    lexicon: &Lexicon,
    settings: &Settings,
    key: &str,
    items: &mut Vec<Item>,
    tail: &mut Vec<Item>,
) {
    if key.len() < 2 {
        return;
    }
    if lexicon.table(DictKind::Languages).is_some() {
        if let Some(alias) = LOCAL.get(key) {
            add_alias(settings, key, *alias, items, tail);
        }
    }
    context(lexicon, items, tail);
    suggestions(lexicon, settings, key, items, tail);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tables_have_distinct_keys_and_printable_labels() {
        let mut keys = HashSet::new();
        for row in lines(include_str!("../../../data/own/hk-daily.tsv")) {
            let parts = row.split('\t').collect::<Vec<_>>();
            assert_eq!(parts.len(), 4, "{row}");
            assert!(matches!(parts[0], "station" | "place" | "brand" | "term"));
            for k in parts[1].split_whitespace() {
                assert!(
                    k.bytes().all(|b| b.is_ascii_lowercase())
                        && (2..=64).contains(&k.len())
                        && keys.insert(k),
                    "{row}"
                );
            }
            for text in &parts[2..] {
                assert!(
                    !text.is_empty() && text.trim() == *text && !text.chars().any(char::is_control)
                );
            }
        }
        assert_eq!(keys.len(), LOCAL.len());
        assert!(keys.len() > 400);
        let mut terms = HashSet::new();
        for row in lines(include_str!("../../../data/own/zh-tw.tsv")) {
            let (from, to) = row.split_once('\t').unwrap();
            assert!(terms.insert(from) && !from.is_empty() && !to.is_empty() && !to.contains('\t'));
            assert_eq!(localize(from), to);
        }
        assert_eq!(localize("我在台北用軟件開會"), "我在臺北用軟體開會");
        assert_eq!(
            localize("台階、月台、後台、的士高"),
            "台階、月台、後台、迪斯可"
        );
    }

    #[test]
    fn regional_terms_follow_the_enabled_languages() {
        let mut settings = Settings::default();
        let term = LOCAL["fps"];
        assert!(term.show_chinese(&settings));
        assert_eq!(term_translation("FPS"), Some("轉數快"));
        for reading in Reading::CHINESE_METHODS {
            settings.readings[reading.index()] = false;
        }
        assert!(!term.show_chinese(&settings));
        assert!(LOCAL["tst"].show_chinese(&settings));
        assert!(disabled(&settings, "fps", "轉數快"));
        settings.extra_languages.clear();
        assert!(disabled(&settings, "tst", "尖沙咀"));
        assert!(disabled(&settings, "tst", "尖沙咀站"));
        assert!(disabled(&settings, "payme", "PayMe"));
        assert!(!disabled(&settings, "tst", "芳草"));
    }

    #[test]
    fn guided_edits_match_all_exhaustive_hits_including_duplicates() {
        let mut builder = crate::DictBuilder::new(DictKind::Quick);
        let keys = [
            "a",
            "zzzzz",
            "zhognwen",
            "sikfaan",
            "hoenggong",
            "xasdfghjkl",
        ];
        for key in keys {
            one_edit(key.as_bytes(), |variant| {
                builder
                    .add(variant, std::str::from_utf8(variant).unwrap(), 1.)
                    .unwrap();
            });
        }
        let dict = crate::Dict::from_bytes(builder.build().unwrap()).unwrap();
        for key in keys
            .into_iter()
            .chain(["invalid", "zaijian", "xaxsdfghjkl"])
        {
            for (same, insert) in [(true, true), (true, false), (false, true)] {
                let mut expected = Vec::new();
                one_edit(key.as_bytes(), |variant| {
                    let eligible = if variant.len() == key.len() {
                        same
                    } else {
                        insert
                    };
                    if eligible {
                        if let Some(e) = dict.get(variant).and_then(|g| g.first()) {
                            expected.push(e.text);
                        }
                    }
                });
                let mut actual = Vec::new();
                dict.first_edits(key.as_bytes(), &NEIGHBOURS, same, insert, |e| {
                    actual.push(e.text)
                });
                expected.sort_unstable();
                actual.sort_unstable();
                assert_eq!(actual, expected, "{key}");
            }
        }
    }

    #[test]
    fn edit_neighbourhood_is_bounded_and_excludes_the_original() {
        for (i, keys) in NEIGHBOURS.iter().enumerate() {
            for &k in *keys {
                assert!(k.is_ascii_lowercase() && k - b'a' != i as u8);
            }
        }
        for key in ["a", "zaijian", "zhognwen", "zzzzzzzzzzzzzzzzzzzzzzzz"] {
            let mut count = 0;
            one_edit(key.as_bytes(), |changed| {
                assert_ne!(changed, key.as_bytes());
                count += 1;
            });
            assert!(count <= (key.len() + 1) * 34);
            assert!(phonetic_aliases(key, CANTONESE).len() <= MAX_ALIASES);
        }
    }
}
