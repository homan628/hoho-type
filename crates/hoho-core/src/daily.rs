//! Quick phrases are edited explicitly and never enter the automatic learning store.
use crate::{datetime, Engine};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::Path;

const FILE: &str = "snippets.json";

fn key_ok(key: &str) -> bool {
    (1..=32).contains(&key.len()) && key.bytes().all(|c| c.is_ascii_lowercase())
}

fn text_ok(text: &str) -> bool {
    !text.contains('\0') && text.chars().count() <= 4096
}

#[derive(Debug, Default)]
pub(crate) struct Snippets {
    entries: BTreeMap<String, String>,
    unreadable: bool,
}

impl Snippets {
    pub(crate) fn open(dir: &Path) -> Self {
        let unreadable = Self {
            unreadable: true,
            ..Self::default()
        };
        match std::fs::read(dir.join(FILE)) {
            Ok(bytes) => {
                if let Ok(entries) = serde_json::from_slice::<BTreeMap<String, String>>(&bytes) {
                    if entries
                        .iter()
                        .all(|(k, t)| key_ok(k) && text_ok(t) && !t.is_empty())
                    {
                        return Self {
                            entries,
                            unreadable: false,
                        };
                    }
                }
                unreadable
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Self::default(),
            _ => unreadable,
        }
    }
}

impl Engine {
    // A single Chinese reading excludes built-in dates and times.
    // Explicit user shortcuts (even one called "date") still take priority.
    fn builtin_snippets(&self) -> &'static [(&'static str, &'static str)] {
        if self.typing().only.is_some() {
            &[]
        } else {
            &[("date", "{date}"), ("time", "{time}")]
        }
    }

    pub(crate) fn snippet_prefix(&self, key: &str) -> bool {
        self.builtin_snippets()
            .iter()
            .any(|(k, _)| k.starts_with(key))
            || self
                .snippets
                .entries
                .range(key.to_owned()..)
                .next()
                .is_some_and(|(k, _)| k.starts_with(key))
    }

    /// List user-defined shortcuts, or JSON null if the file could not be read.
    pub fn snippets_json(&self) -> String {
        if self.snippets.unreadable {
            return "null".into();
        }
        Value::Array(
            self.snippets
                .entries
                .iter()
                .map(|(key, text)| json!({"key":key,"text":text}))
                .collect(),
        )
        .to_string()
    }

    /// Store a shortcut without the semicolon. Empty text removes it.
    pub fn set_snippet(&mut self, key: &str, text: &str) -> bool {
        if self.snippets.unreadable || !key_ok(key) || !text_ok(text) {
            return false;
        }
        let mut next = self.snippets.entries.clone();
        if text.is_empty() {
            next.remove(key);
        } else {
            next.insert(key.into(), text.into());
        }
        if let Some(dir) = &self.user_dir {
            let tmp = dir.join("snippets.json.tmp");
            let Ok(bytes) = serde_json::to_vec_pretty(&next) else {
                return false;
            };
            if std::fs::write(&tmp, bytes)
                .and_then(|()| std::fs::rename(&tmp, dir.join(FILE)))
                .is_err()
            {
                return false;
            }
        }
        self.snippets.entries = next;
        true
    }

    pub(crate) fn expand_snippet(&self, key: &str, at: u64) -> Option<String> {
        let template = self
            .snippets
            .entries
            .get(key)
            .map(String::as_str)
            .or_else(|| {
                self.builtin_snippets()
                    .iter()
                    .find_map(|&(k, value)| (k == key).then_some(value))
            })?;
        let offset = self.settings().utc_offset_minutes;
        Some(
            template
                .replace("{date}", &datetime::forms("date", at, offset)[1])
                .replace("{time}", &datetime::forms("time", at, offset)[0]),
        )
    }
    /// One input code, including its manual translations, never surrounding text.
    pub fn learning_info_json(&self, key: &str, now: u64) -> String {
        if !valid_code(key) {
            return "[]".into();
        }
        self.learning().info(key, self.settings(), now).to_string()
    }
    /// Reset this code and its translations together, preserving manual preferences.
    pub fn reset_learning(&mut self, key: &str) -> bool {
        valid_code(key) && self.learning_mut().reset_code(key)
    }
}

fn valid_code(key: &str) -> bool {
    (1..=crate::session::MAX_LETTERS).contains(&key.len())
        && key
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c == b'-' || c == 39)
}
