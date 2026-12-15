//! `hoho ja-eval`: how often the first Japanese sentence is the expected one.
//!
//! The test files are downloaded by `data/scripts/fetch.py` into `data/raw`.
//! They are used for measuring only and never enter git or the product.

use std::path::Path;

use hoho_core::{Config, DictError, Lexicon};

struct Item {
    reading: String,
    answers: Vec<String>,
}

fn read(path: &Path) -> Result<String, DictError> {
    std::fs::read_to_string(path).map_err(|e| DictError::File {
        path: path.to_path_buf(),
        source: Box::new(DictError::Io(e)),
    })
}

/// The items of a Mozc quality regression file whose first result must
/// equal the expected text: command `Conversion Expected`, rank 0.
fn mozc_items(text: &str) -> Vec<Item> {
    let mut items = Vec::new();
    for line in text.lines() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').filter(|f| !f.is_empty()).collect();
        let &[_, reading, answer, command, ref rest @ ..] = fields.as_slice() else {
            continue;
        };
        if command != "Conversion Expected" || rest.first().is_some_and(|rank| *rank != "0") {
            continue;
        }
        items.push(Item {
            reading: reading.to_owned(),
            answers: vec![answer.to_owned()],
        });
    }
    items
}

/// A value of the small part of JSON that the AJIMEE-Bench file uses.
enum Json {
    Text(String),
    List(Vec<Json>),
    Object(Vec<(String, Json)>),
    Other,
}

struct JsonReader<'a> {
    rest: std::iter::Peekable<std::str::Chars<'a>>,
}

impl JsonReader<'_> {
    fn skip_space(&mut self) {
        while self.rest.next_if(|c| c.is_whitespace()).is_some() {}
    }

    fn value(&mut self, depth: usize) -> Option<Json> {
        if depth > 32 {
            return None;
        }
        self.skip_space();
        match self.rest.peek()? {
            '"' => self.text().map(Json::Text),
            '[' => {
                self.rest.next();
                let mut list = Vec::new();
                loop {
                    self.skip_space();
                    if self.rest.next_if_eq(&']').is_some() {
                        return Some(Json::List(list));
                    }
                    if !list.is_empty() {
                        self.rest.next_if_eq(&',')?;
                    }
                    list.push(self.value(depth + 1)?);
                }
            }
            '{' => {
                self.rest.next();
                let mut fields = Vec::new();
                loop {
                    self.skip_space();
                    if self.rest.next_if_eq(&'}').is_some() {
                        return Some(Json::Object(fields));
                    }
                    if !fields.is_empty() {
                        self.rest.next_if_eq(&',')?;
                        self.skip_space();
                    }
                    let name = self.text()?;
                    self.skip_space();
                    self.rest.next_if_eq(&':')?;
                    fields.push((name, self.value(depth + 1)?));
                }
            }
            _ => {
                // Numbers, true, false and null are not needed.
                while self
                    .rest
                    .next_if(|c| !matches!(c, ',' | ']' | '}') && !c.is_whitespace())
                    .is_some()
                {}
                Some(Json::Other)
            }
        }
    }

    fn text(&mut self) -> Option<String> {
        self.rest.next_if_eq(&'"')?;
        let mut text = String::new();
        loop {
            match self.rest.next()? {
                '"' => return Some(text),
                '\\' => match self.rest.next()? {
                    'n' => text.push('\n'),
                    't' => text.push('\t'),
                    'r' => text.push('\r'),
                    'b' => text.push('\u{8}'),
                    'f' => text.push('\u{c}'),
                    'u' => {
                        let mut unit = self.hex4()?;
                        // A pair of escapes for one character above U+FFFF.
                        if (0xD800..0xDC00).contains(&unit) {
                            self.rest.next_if_eq(&'\\')?;
                            self.rest.next_if_eq(&'u')?;
                            let low = self.hex4()?;
                            unit = 0x10000 + ((unit - 0xD800) << 10) + low.checked_sub(0xDC00)?;
                        }
                        text.push(char::from_u32(unit)?);
                    }
                    other => text.push(other),
                },
                c => text.push(c),
            }
        }
    }

    fn hex4(&mut self) -> Option<u32> {
        let mut unit = 0;
        for _ in 0..4 {
            unit = unit * 16 + self.rest.next()?.to_digit(16)?;
        }
        Some(unit)
    }
}

/// Katakana to hiragana; other characters are kept.
fn to_hiragana(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            'ァ'..='ヶ' => char::from_u32(u32::from(c) - 0x60).unwrap_or(c),
            _ => c,
        })
        .collect()
}

/// The items of AJIMEE-Bench: the input is in katakana and any of the
/// listed outputs is right.
fn ajimee_items(text: &str) -> Option<Vec<Item>> {
    let mut reader = JsonReader {
        rest: text.chars().peekable(),
    };
    let Json::List(entries) = reader.value(0)? else {
        return None;
    };
    let mut items = Vec::new();
    for entry in entries {
        let Json::Object(fields) = entry else {
            return None;
        };
        let mut reading = None;
        let mut answers = Vec::new();
        for (name, value) in fields {
            match (name.as_str(), value) {
                ("input", Json::Text(input)) => reading = Some(to_hiragana(&input)),
                ("expected_output", Json::List(list)) => {
                    for answer in list {
                        if let Json::Text(answer) = answer {
                            answers.push(answer);
                        }
                    }
                }
                _ => {}
            }
        }
        items.push(Item {
            reading: reading?,
            answers,
        });
    }
    Some(items)
}

fn percent(right: usize, all: usize) -> f64 {
    if all == 0 {
        0.0
    } else {
        right as f64 * 100.0 / all as f64
    }
}

pub(crate) fn run(
    dict: &Path,
    raw: &Path,
    show: bool,
    end_penalties: bool,
    kanji_numbers: bool,
) -> Result<(), DictError> {
    let lexicon = Lexicon::open_dir(dict)?;
    let Some(japanese) = lexicon.japanese() else {
        return Err(DictError::File {
            path: dict.join(hoho_core::JAPANESE_WORDS_FILE),
            source: Box::new(DictError::Io(std::io::ErrorKind::NotFound.into())),
        });
    };
    let config = Config {
        japanese_end_penalties: end_penalties,
        japanese_kanji_numbers: kanji_numbers,
        ..Config::default()
    };

    let oss = raw.join("mozc-eval/oss.tsv");
    let regression = raw.join("mozc-eval/regression.tsv");
    let ajimee = raw.join("ajimee-bench/evaluation_items.json");
    let sets = [
        ("oss.tsv", mozc_items(&read(&oss)?)),
        ("regression.tsv", mozc_items(&read(&regression)?)),
        (
            "AJIMEE-Bench",
            ajimee_items(&read(&ajimee)?).ok_or_else(|| DictError::File {
                path: ajimee.clone(),
                source: Box::new(DictError::Corrupt("not the expected JSON")),
            })?,
        ),
    ];

    println!("第一個整句和答案全等的題數");
    for (name, items) in &sets {
        let mut right = 0;
        for item in items {
            let found = japanese.convert(&item.reading, 1, &config);
            let text = found.first().map_or("", |c| c.text.as_str());
            if item.answers.iter().any(|answer| answer == text) {
                right += 1;
            } else if show {
                let pieces: Vec<&str> = found
                    .first()
                    .map(|c| c.segments.iter().map(|s| s.text.as_str()).collect())
                    .unwrap_or_default();
                println!(
                    "    {name}\t{}\t{}\t{}",
                    item.reading,
                    pieces.join("/"),
                    item.answers.first().map_or("", String::as_str)
                );
            }
        }
        println!(
            "  {name}\t{right}/{}\t{:.1}%",
            items.len(),
            percent(right, items.len()),
        );
    }
    println!(
        "  句首句尾的懲罰：{}",
        if end_penalties { "開" } else { "關" }
    );
    println!(
        "  數字先寫：{}",
        if kanji_numbers {
            "漢數字"
        } else {
            "阿拉伯數字"
        }
    );
    Ok(())
}
