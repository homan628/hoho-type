use std::path::Path;

use hoho_core::{Candidate, Category, Config, DictError, Lexicon, Reading};

pub(crate) fn reading_label(reading: Option<Reading>) -> &'static str {
    match reading {
        Some(Reading::Quick) => "速成",
        Some(Reading::Cangjie) => "倉頡",
        Some(Reading::Jyutping) => "粵拼",
        Some(Reading::Pinyin) => "拼音",
        Some(Reading::English) => "英文",
        Some(Reading::EnglishZh) => "英文字的中文",
        Some(Reading::Emoji) => "emoji",
        Some(Reading::Japanese) => "日文",
        None => "混合",
    }
}

fn category_label(category: Category) -> &'static str {
    match category {
        Category::Exact => "整串",
        Category::Completion => "補完",
        Category::Sentence => "拼句",
        Category::Variant => "活用",
        Category::Prefix => "開頭",
    }
}

fn line(candidate: &Candidate) -> String {
    let mut line = format!("    {}\t{:.2}", candidate.text, candidate.score());
    match candidate.category {
        Category::Exact | Category::Variant => {}
        Category::Completion => line.push_str(&format!("\t{}", candidate.key)),
        Category::Prefix => {
            line.push_str(&format!(
                "\t{}（{} 個字母）",
                candidate.key, candidate.consumed
            ));
        }
        Category::Sentence if candidate.reading == Some(Reading::Japanese) => {
            // Words of one phrase (文節) are joined by "+", phrases by "｜".
            let mut parts = String::new();
            for (i, s) in candidate.segments.iter().enumerate() {
                if i > 0 {
                    parts.push_str(if s.phrase_start { " ｜ " } else { " + " });
                }
                let key = candidate.key.get(s.start..s.start + s.len).unwrap_or("?");
                parts.push_str(&format!("{key} {}", s.text));
            }
            line.push_str(&format!("\t{parts}"));
        }
        Category::Sentence => {
            let parts: Vec<String> = candidate
                .segments
                .iter()
                .map(|s| {
                    let key = candidate.key.get(s.start..s.start + s.len).unwrap_or("?");
                    format!("{} {} {}", reading_label(Some(s.reading)), key, s.text)
                })
                .collect();
            line.push_str(&format!("\t{}", parts.join(" + ")));
        }
    }
    line
}

pub(crate) fn run(
    dict: &Path,
    input: &str,
    limit: usize,
    kanji_numbers: bool,
) -> Result<(), DictError> {
    let lexicon = Lexicon::open_dir(dict)?;
    let config = Config {
        exact_limit: limit,
        completion_limit: limit,
        prefix_limit: limit,
        japanese_kanji_numbers: kanji_numbers,
        ..Config::default()
    };
    let candidates = lexicon.candidates(input, &config);
    println!("{input}：{} 個候選", candidates.len());

    let categories = [
        Category::Exact,
        Category::Completion,
        Category::Sentence,
        Category::Variant,
        Category::Prefix,
    ];
    let readings = Reading::ALL.into_iter().map(Some).chain([None]);
    for category in categories {
        if !candidates.iter().any(|c| c.category == category) {
            continue;
        }
        println!("{}", category_label(category));
        for reading in readings.clone() {
            let mut group = candidates
                .iter()
                .filter(|c| c.category == category && c.reading == reading)
                .peekable();
            if group.peek().is_none() {
                continue;
            }
            println!("  {}", reading_label(reading));
            for candidate in group {
                println!("{}", line(candidate));
            }
        }
    }
    Ok(())
}
