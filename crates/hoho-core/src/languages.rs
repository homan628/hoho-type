//! Optional dictionaries share a single index. A namespace in each key
//! keeps lookups independent when another language is turned on or off.
use crate::{Category, Dict, DictKind, Item, Language, Lexicon, Settings, Source};

const COMPLETIONS: usize = 2;

pub(crate) fn label(group: &str) -> &'static str {
    match group {
        "de" => "德文",
        "fr" => "法文",
        "it" => "意文",
        "es" => "西語",
        "ko" => "韓文",
        "brands" => "品牌",
        "people" => "人名",
        "places" => "地名",
        _ => "",
    }
}

pub(crate) fn language(label_text: &str) -> Option<Language> {
    Language::ADDITIONAL
        .into_iter()
        .find(|lang| label(lang.name()) == label_text)
}

/// The optional dictionary stores all targets of one spelling under one
/// key. This is one FST lookup regardless of the number of enabled languages.
pub(crate) fn translations<'a>(
    dict: &'a Dict,
    from: Language,
    text: &str,
) -> impl Iterator<Item = (Language, &'a str)> {
    tagged_rows(dict, "tr", from, text).filter(move |&(to, _)| to != from)
}

/// A spelling can have several expansions and several translations per language.
/// Only whole keys are used here. Prefix searches would crowd short Chinese codes.
pub(crate) fn short_forms<'a>(
    dict: &'a Dict,
    from: Language,
    text: &str,
) -> impl Iterator<Item = (Language, &'a str)> {
    tagged_rows(dict, "short", from, text)
}

fn tagged_rows<'a>(
    dict: &'a Dict,
    group: &str,
    from: Language,
    text: &str,
) -> impl Iterator<Item = (Language, &'a str)> {
    let key = format!("{group}:{}:{}", from.name(), text.to_lowercase());
    dict.get(key.as_bytes())
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let (code, value) = entry.text.split_once(':')?;
            let to = Language::ALL.into_iter().find(|lang| lang.name() == code)?;
            (!value.is_empty()).then_some((to, value))
        })
}

struct Match<'a> {
    text: &'a str,
    group: &'a str,
    cost: u32,
    completion: bool,
}

fn latin<'a>(dict: &'a Dict, group: &'a str, key: &str, out: &mut Vec<Match<'a>>) {
    if key.len() < 2 || group == "ko" {
        return;
    }
    let lookup = format!("{group}:{key}");
    if let Some(entries) = dict.get(lookup.as_bytes()) {
        out.extend(entries.iter().take(5).map(|e| Match {
            text: e.text,
            group,
            cost: e.cost,
            completion: false,
        }));
    }
    if key.len() >= 3 {
        for longer in dict.completions(lookup.as_bytes(), COMPLETIONS) {
            if let Some(e) = longer.entries.first() {
                out.push(Match {
                    text: e.text,
                    group,
                    cost: e.cost,
                    completion: true,
                });
            }
        }
    }
}

fn korean(lexicon: &Lexicon, key: &str) -> Vec<String> {
    if let Some(chat) = crate::korean::chat(key) {
        return vec![chat];
    }
    let mut words = crate::korean::candidates(key);
    if let Some(dict) = lexicon.table(DictKind::Languages) {
        let mut index = 0;
        while index < words.len() {
            let compact = &words[index];
            if compact.chars().count() >= 2 {
                if let Some(entries) = dict.get(format!("ko:{compact}").as_bytes()) {
                    for entry in entries.iter().take(2) {
                        if !words.iter().any(|s| s == entry.text) {
                            words.insert(index, entry.text.into());
                            index += 1;
                        }
                    }
                }
            }
            index += 1;
        }
    }
    words
}

/// Add these choices before personal rankings and automatic learning.
/// Preserve short Chinese codes and complete English and Japanese words.
pub(crate) fn add(
    lexicon: &Lexicon,
    settings: &Settings,
    key: &str,
    items: &mut Vec<Item>,
    tail: &mut Vec<Item>,
) {
    if settings.extra_languages.is_empty() {
        return;
    }
    let mut choices = Vec::new();
    if let Some(dict) = lexicon.table(DictKind::Languages) {
        for group in &settings.extra_languages {
            latin(dict, group, key, &mut choices);
        }
    }
    choices.sort_by_key(|m| (m.completion, m.cost));
    let korean = if settings.extra_languages.iter().any(|g| g == "ko") {
        korean(lexicon, key)
    } else {
        Vec::new()
    };
    // Korean precedes prefix suggestions but does not displace dictionary matches.
    let split = choices.partition_point(|m| !m.completion);
    choices.splice(
        split..split,
        korean.iter().map(|s| Match {
            text: s.as_str(),
            group: "ko",
            cost: 0,
            completion: false,
        }),
    );
    let mut added: Vec<Item> = Vec::new();
    for hit in choices {
        if let Some(item) = items
            .iter_mut()
            .chain(&mut added)
            .find(|item| item.base == hit.text && item.source != Source::Letters)
        {
            let source = label(hit.group);
            if item.note != source && !item.other_sources.contains(&source) {
                item.other_sources.push(source);
            }
            continue;
        }
        // A real word has the right spacing and learning behaviour even
        // when it looks exactly like the previously offered raw letters.
        items.retain(|item| !(item.source == Source::Letters && item.text == hit.text));
        tail.retain(|item| item.base != hit.text);
        added.push(Item {
            text: hit.text.into(),
            base: hit.text.into(),
            key: key.into(),
            consumed: key.len(),
            source: if hit.group == "ko" {
                Source::Korean
            } else {
                Source::Latin
            },
            category: if hit.completion {
                Category::Completion
            } else {
                Category::Exact
            },
            readings: 0,
            segments: Vec::new(),
            note: label(hit.group).into(),
            other_sources: Vec::new(),
        });
    }
    if added.is_empty() {
        return;
    }
    let exact = added.partition_point(|i| i.category == Category::Exact);
    let before = items.first().is_none_or(|first| {
        first.source == Source::Letters
            || (key.len() >= 5
                && matches!(first.category, Category::Sentence | Category::Completion))
    });
    let at = if before {
        0
    } else if key.len() >= 4 {
        1
    } else {
        3
    };
    // Preserve the contiguous date/time block even if the code is
    // itself a name, for example the city of Date.
    let after_dates = items
        .iter()
        .rposition(|i| i.source == Source::Date)
        .map_or(0, |i| i + 1);
    // Keep a verified Japanese negative and its inflections together
    // ahead of a mechanical Korean transliteration of the same letters.
    let after_verb = if added[..exact]
        .iter()
        .all(|hit| hit.source == Source::Korean)
    {
        items
            .iter()
            .rposition(|i| i.category == Category::Variant)
            .map_or(0, |i| i + 1)
    } else {
        0
    };
    let at = at.max(after_dates).max(after_verb).min(items.len());
    let mut completions = added.split_off(exact);
    let end = at + added.len();
    items.splice(at..at, added);
    // Limit the space taken by suggestions when several lists are on.
    // Other completions stay selectable, after the regular whole words.
    let at = end.max(4).min(items.len());
    let front = completions.len().min(3);
    items.splice(at..at, completions.drain(..front));
    items.extend(completions);
}

/// When a previous selection disappears, the normal learned-word fallback
/// must not silently re-enable a disabled source. Check only missing picks,
/// never the common case of an already present dictionary entry.
pub(crate) fn disabled(lexicon: &Lexicon, settings: &Settings, key: &str, text: &str) -> bool {
    let enabled = |name: &str| settings.extra_languages.iter().any(|n| n == name);
    if text.chars().any(|c| matches!(c, '가'..='힣' | 'ㄱ'..='ㅣ'))
        && !enabled("ko")
        && korean(lexicon, key).iter().any(|s| s == text)
    {
        return true;
    }
    let Some(dict) = lexicon.table(DictKind::Languages) else {
        return false;
    };
    if short_forms(dict, Language::English, key).any(|(_, candidate)| candidate == text) {
        return true;
    }
    let mut missing = Vec::new();
    for group in crate::settings::EXTRA_LANGUAGES {
        if enabled(group) {
            continue;
        }
        // A larger name catalogue can displace an old pick from the two
        // visible completions. The switch still applies to that pick.
        if key.len() >= 3 && matches!(group, "brands" | "places" | "people") {
            let prefix = format!("{group}:{key}");
            if dict
                .get(prefix.as_bytes())
                .is_some_and(|entries| entries.iter().any(|e| e.text == text))
                || dict.has_completion(prefix.as_bytes(), text)
            {
                return true;
            }
        } else {
            latin(dict, group, key, &mut missing);
        }
    }
    if missing.iter().any(|item| item.text == text) {
        return true;
    }
    let translated =
        |from, base: &str| translations(dict, from, base).any(|(_, target)| target == text);
    if !enabled("ko")
        && korean(lexicon, key)
            .iter()
            .any(|s| translated(Language::Korean, s))
    {
        return true;
    }
    missing.iter().any(|item| {
        !item.completion
            && language(label(item.group)).is_some_and(|from| translated(from, item.text))
    })
}
