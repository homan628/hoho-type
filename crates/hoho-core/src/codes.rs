use serde_json::json;

use crate::{Engine, Reading};

impl Engine {
    /// Exact input codes in the four Chinese dictionaries, grouped by reading.
    /// Only queried on demand, independent of the user's learning and settings.
    pub fn codes_json(&self, text: &str) -> String {
        if text.is_empty() {
            return "[]".to_owned();
        }
        let mut rows = Vec::new();
        for reading in Reading::CHINESE_METHODS {
            if let Some(dict) = self.lexicon().dict(reading) {
                dict.for_each_code(text, |code| {
                    rows.push(json!({"reading": reading.name(), "key": code}));
                });
            }
        }
        serde_json::Value::Array(rows).to_string()
    }
}
