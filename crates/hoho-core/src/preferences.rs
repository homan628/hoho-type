//! Explicit dictionary entries are independent of learned counts. They survive
//! clearing learning and are saved on edit, not at the end of a typing session.
use std::collections::BTreeMap;
use std::path::Path;

use serde_json::{json, Value};

use crate::session::MAX_LETTERS;
use crate::{Engine, Item, Reading, Source};

const FILE: &str = "preferences.json";
const MAX_TEXT: usize = 128;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Priority {
    Always,
    Chinese,
    Boost,
    Lower,
}

impl Priority {
    fn parse(action: &str) -> Option<Self> {
        match action {
            "always" => Some(Self::Always),
            "chinese" => Some(Self::Chinese),
            "boost" => Some(Self::Boost),
            "lower" => Some(Self::Lower),
            _ => None,
        }
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Always => "always",
            Self::Chinese => "chinese",
            Self::Boost => "boost",
            Self::Lower => "lower",
        }
    }

    pub(crate) fn pinned(self) -> bool {
        matches!(self, Self::Always | Self::Chinese)
    }
}

type Rows = BTreeMap<String, Priority>;

#[derive(Clone, Debug, Default)]
pub(crate) struct Preferences {
    entries: BTreeMap<String, Rows>,
    // Don't overwrite an unreadable file with a partial or empty dictionary.
    unavailable: bool,
}

pub(crate) fn valid_entry(key: &str, text: &str) -> bool {
    key.len() <= MAX_LETTERS
        && key.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
        && key.bytes().all(|b| b.is_ascii_alphabetic() || b == b'-')
        && !text.is_empty()
        && text.chars().count() <= MAX_TEXT
        && !text
            .chars()
            .any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'))
}

impl Preferences {
    pub(crate) fn unavailable() -> Self {
        Self {
            unavailable: true,
            ..Self::default()
        }
    }

    pub(crate) fn load(dir: &Path) -> Self {
        match std::fs::read(dir.join(FILE)) {
            Ok(bytes) => {
                if let Some(parsed) = Self::parse(&bytes) {
                    return parsed;
                }
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Self::default(),
            _ => {}
        }
        Self::unavailable()
    }

    fn parse(bytes: &[u8]) -> Option<Self> {
        let entries = serde_json::from_slice::<Vec<Value>>(bytes).ok()?;
        let mut result = Self::default();
        for row in entries {
            let key = row.get("key")?.as_str()?;
            let text = row.get("text")?.as_str()?;
            let action = row.get("action")?.as_str()?;
            Priority::parse(action)?;
            result.edit(key, text, action).ok()?;
        }
        Some(result)
    }

    // The list can show "Hi" and "hi" as separate rows. Preserve that
    // distinction while using dictionary spelling across Chinese scripts.
    pub(crate) fn spelling<'a>(&self, item: &'a Item) -> &'a str {
        if item.source == Source::Reading(Reading::English)
            || self
                .entries
                .get(&item.key)
                .is_some_and(|rows| !rows.contains_key(&item.base) && rows.contains_key(&item.text))
        {
            &item.text
        } else {
            &item.base
        }
    }

    pub(crate) fn priority(&self, item: &Item) -> Option<Priority> {
        self.entries
            .get(&item.key)?
            .get(self.spelling(item))
            .copied()
    }

    pub(crate) fn edit(&mut self, key: &str, text: &str, action: &str) -> Result<(), String> {
        if self.unavailable {
            return Err("cannot read personal dictionary".into());
        }
        if !valid_entry(key, text) {
            return Err("invalid personal dictionary entry".into());
        }
        if matches!(action, "reset" | "forget") {
            if let Some(rows) = self.entries.get_mut(key) {
                rows.remove(text);
                if rows.is_empty() {
                    self.entries.remove(key);
                }
            }
        } else {
            let priority = Priority::parse(action).ok_or("unknown priority")?;
            let rows = self.entries.entry(key.to_ascii_lowercase()).or_default();
            if priority.pinned() {
                rows.retain(|_, value| !value.pinned());
            }
            rows.insert(text.to_owned(), priority);
        }
        Ok(())
    }

    pub(crate) fn json(&self) -> String {
        if self.unavailable {
            return "null".into();
        }
        let values = self.entries.iter().flat_map(|(key, rows)| {
            rows.iter().map(
                move |(text, priority)| json!({"key":key, "text":text, "action":priority.name()}),
            )
        });
        Value::Array(values.collect()).to_string()
    }

    pub(crate) fn save(&self, dir: &Path) -> std::io::Result<()> {
        let temp = dir.join("preferences.json.tmp");
        std::fs::write(&temp, self.json())?;
        std::fs::rename(temp, dir.join(FILE))
    }
}

impl Engine {
    /// Only explicitly added preferences, never the user's automatic history.
    /// JSON null means the file could not be read, distinct from an empty list.
    pub fn preferences_json(&self) -> String {
        self.learning().preferences.json()
    }

    /// Edit one full input code and candidate. "reset" only removes the
    /// override. "forget" also removes automatic learning for this pair.
    pub fn set_preference(&mut self, key: &str, text: &str, action: &str) -> Result<(), String> {
        let key = key.trim().to_ascii_lowercase();
        self.learning_mut()
            .set_preference(&key, text.trim(), text.trim(), action)
    }
}

impl Preferences {
    /// Move whole candidates without losing their original readings,
    /// segmentation or learning key. A preferred Chinese choice still yields
    /// to the active language, an unconditional one does not.
    pub(crate) fn arrange(
        &self,
        items: &mut Vec<crate::Item>,
        query: &crate::Query,
        settings: &crate::Settings,
        lexicon: &crate::Lexicon,
        standalone: bool,
    ) {
        use crate::{Category, Script};
        if self.entries.is_empty() || query.english_only {
            return;
        }
        let key = query.input.to_ascii_lowercase();
        let Some(rows) = self.entries.get(&key) else {
            return;
        };
        // A personal phrase need not already be in the public dictionary.
        for text in rows.keys() {
            if items
                .iter()
                .any(|i| i.consumed == key.len() && self.spelling(i) == text)
            {
                continue;
            }
            let display = if settings.script == Script::Simplified {
                lexicon.to_simplified(text)
            } else {
                text.clone()
            };
            if items
                .iter()
                .any(|i| i.consumed == key.len() && i.text == display)
            {
                continue;
            }
            items.push(Item {
                text: display,
                base: text.clone(),
                key: key.clone(),
                consumed: key.len(),
                source: Source::Own,
                readings: 0,
                category: Category::Exact,
                segments: vec![],
                note: "自訂".into(),
                other_sources: Vec::new(),
            });
        }
        // A focused part can use the entry, but only the complete
        // input code has its explicit ranking.
        if !standalone {
            return;
        }
        let foreign = |item: &Item| {
            (query.english_first
                && item.source == Source::Reading(Reading::English)
                && item.category == Category::Exact)
                || (query.japanese_first && item.source == Source::Reading(Reading::Japanese))
        };
        let language_lead = items.first().filter(|i| foreign(i)).map(|i| i.text.clone());
        let priority = |item: &Item| {
            if item.consumed == key.len() {
                rows.get(self.spelling(item)).copied()
            } else {
                None
            }
        };
        // Stable within each group. Demoted words remain selectable before
        // partial matches, even on codes with a long list of alternatives.
        items.sort_by_key(|item| match priority(item) {
            Some(Priority::Always) => 0,
            Some(Priority::Lower) => 5,
            _ if language_lead.as_ref() == Some(&item.text) && foreign(item) => 1,
            Some(Priority::Chinese) => 2,
            Some(Priority::Boost) => 3,
            None if item.consumed == key.len() => 4,
            None => 6,
        });
    }
}
