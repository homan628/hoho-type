//! On-demand, indexed lookups. Nothing here scans the input dictionaries or
//! changes the candidate order during ordinary composition.

use std::cmp::Reverse;
use std::collections::HashSet;

use crate::{
    Category, CodeHint, Dict, DictKind, Engine, Homophones, Item, Reading, Script, Source,
};

fn shape(index: &Dict, engine: &Engine, item: &Item, method: Reading) -> Option<String> {
    if item.source == Source::Reading(method) {
        return None;
    }
    let (prefix, label) = match method {
        Reading::Quick => ('q', "速"),
        Reading::Cangjie => ('c', "倉"),
        _ => return None,
    };
    // The first code of each character is the compiler's first spelling
    // for a word. Verify the entire word, since translations, new phrases
    // and personal entries need not have a dictionary spelling.
    let mut code = String::new();
    for ch in item.base.chars() {
        let key = format!("{prefix}:{ch}");
        code.push_str(index.get(key.as_bytes())?.first()?.text);
    }
    if code == item.key
        || !engine
            .lexicon()
            .dict(method)?
            .get(code.as_bytes())?
            .iter()
            .any(|entry| entry.text == item.base)
    {
        return None;
    }
    Some(format!("{label} {code}"))
}

pub(crate) fn code_hint(engine: &Engine, item: &Item) -> Option<String> {
    let mode = engine.settings().code_hint;
    // Keep long sentences out of this small inline column. The existing
    // context menu can still enumerate every code for longer words.
    if mode == CodeHint::Off
        || item.base.chars().take(5).count() > 4
        || !item.base.chars().all(crate::rank::is_han)
    {
        return None;
    }
    let index = engine.lexicon().table(DictKind::InputAssist)?;
    let quick = || shape(index, engine, item, Reading::Quick);
    let cangjie = || shape(index, engine, item, Reading::Cangjie);
    match mode {
        CodeHint::Off => None,
        CodeHint::Quick => quick(),
        CodeHint::Cangjie => cangjie(),
        CodeHint::Both => match (quick(), cangjie()) {
            (Some(q), Some(c)) => Some(format!("{q} · {c}")),
            (q, c) => q.or(c),
        },
    }
}

/// Shift+Space operates on the highlighted character, not the first row or
/// its input letters. The dictionary stores primary readings first.
pub(crate) fn homophones(engine: &Engine, anchor: &Item) -> Option<Vec<Item>> {
    let (prefix, method) = match engine.settings().homophones {
        Homophones::Off => return None,
        Homophones::Jyutping => ('j', Reading::Jyutping),
        Homophones::Pinyin => ('p', Reading::Pinyin),
    };
    if anchor.base.chars().count() != 1 || !anchor.base.chars().all(crate::rank::is_han) {
        return None;
    }
    let lexicon = engine.lexicon();
    let index = lexicon.table(DictKind::InputAssist)?;
    let sounds = index.get(format!("{prefix}:{}", anchor.base).as_bytes())?;
    // Respect a phonetic spelling explicitly used for a polyphonic character.
    let primary = sounds.first()?.text;
    let sound = sounds
        .iter()
        .find(|entry| {
            anchor.readings & crate::reading_bit(method) != 0
                && entry.text.trim_end_matches(|c: char| c.is_ascii_digit()) == anchor.key
        })
        .map_or(primary, |entry| entry.text);
    let mut seen = HashSet::from([anchor.text.clone()]);
    // Only one end of a match may be a changed tone. 陳 can find both
    // 塵 and 疹, but looking up 塵 must never walk through 陳 to 疹.
    let mut group = |lookup: char, reading: &str, changed: bool| {
        let mut choices = Vec::new();
        let Some(rows) = index.get(format!("{lookup}:{reading}").as_bytes()) else {
            return choices;
        };
        // Always learn under the actual language and tone, including for
        // reverse matches. Never attribute a can2 selection to can4 or nw.
        let key = format!("@{}:{reading}", prefix.to_ascii_uppercase());
        let source = Source::Homophone(method);
        let note = if changed {
            format!("變調 {reading}")
        } else {
            crate::rank::note_of(source, Category::Exact).to_owned()
        };
        for row in rows {
            if row.text == anchor.base {
                continue;
            }
            let text = if engine.settings().script == Script::Simplified {
                lexicon.to_simplified(row.text)
            } else {
                row.text.to_owned()
            };
            if !seen.insert(text.clone()) {
                continue;
            }
            choices.push(Item {
                text,
                base: row.text.to_owned(),
                key: key.clone(),
                consumed: anchor.consumed,
                source,
                readings: 0,
                category: Category::Exact,
                segments: vec![],
                note: note.clone(),
                other_sources: vec![],
            });
        }
        if !engine.learning().picks(&key).is_empty() {
            choices.sort_by_cached_key(|item| Reverse(engine.learning().count(&key, &item.base)));
        }
        choices
    };
    let mut choices = group(prefix.to_ascii_uppercase(), sound, false);
    if method == Reading::Jyutping {
        let mut alternatives = Vec::new();
        if let Some(variants) = index.get(format!("v:{}", anchor.base).as_bytes()) {
            for variant in variants {
                // Title readings apply to the primary spelling too (鄭).
                // An explicit secondary spelling should stay on its own
                // syllable, e.g. zan6 for 陳 must not lead to can2.
                if sound != primary
                    && variant.text.trim_end_matches(|c: char| c.is_ascii_digit()) != anchor.key
                {
                    continue;
                }
                alternatives.push(group('J', variant.text, true));
            }
        }
        alternatives.push(group('V', sound, true));

        // Keep the original first choice. Make common variants accessible
        // even when a regular reading has many pages of rare characters.
        let mut at = choices.len().min(1);
        for mut alternate in alternatives {
            let count = alternate.len().min(3);
            choices.splice(at..at, alternate.drain(..count));
            at += count;
            choices.extend(alternate);
        }
    }
    (!choices.is_empty()).then_some(choices)
}

/// The footer follows the highlighted result even with source labels hidden.
pub(crate) fn caption(anchor: &str, item: &Item) -> Option<String> {
    let (_, reading) = item.key.split_once(':')?;
    Some(format!("{anchor} · {reading}"))
}
