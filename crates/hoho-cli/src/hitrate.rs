//! `hoho hitrate`: a simulated typist types a corpus through a session,
//! and the tool measures where the wanted word appears in the menu.

use std::collections::{HashMap, VecDeque};
use std::path::Path;

use hoho_core::{
    Answer, Engine, Key, KeyEvent, Learning, Lexicon, Mode, Reading, Session, Settings,
};

/// How the corpus is typed.
#[derive(Clone, Debug)]
pub(crate) struct Options {
    /// The way the typist types Chinese.
    pub typist: Reading,
    /// Whether English words of the corpus are typed too, as letters.
    pub english: bool,
    /// Whether the main way of typing is set to the typist's.
    pub fixed_primary: bool,
    /// Whether each character is typed on its own instead of word by word.
    pub by_character: bool,
    /// How many of the most frequent misses to list.
    pub misses: usize,
    /// Whether the corpus is typed as it is written, without the rewrites
    /// the dictionaries were built with.
    pub raw_text: bool,
    /// Changes to the numbers the order depends on, `name=nats`.
    pub tune: Vec<String>,
    /// Type only every n-th utterance.
    pub sample: usize,
    /// Whether the engine learns from what the typist chooses, as it does
    /// in use; without it every word is typed with nothing learned.
    pub learn: bool,
    /// Which of a character's Cangjie codes the Quick or Cangjie typist types.
    pub codes: CodeChoice,
}

/// Which code a Quick or Cangjie typist types for a character that has
/// several in `cangjie.tsv`. The table lists them in the order of the
/// codes and does not say which is the 3rd-generation code that Hong Kong
/// typists learn; it is sometimes the first (的 `hapi`), sometimes the
/// last (開 `anmt`, 說 `yrcru`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CodeChoice {
    First,
    Last,
}

#[derive(Clone)]
struct Token {
    text: String,
    jyutping: Vec<String>,
    han: bool,
}

fn is_han(c: char) -> bool {
    matches!(c, '\u{3400}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{20000}'..='\u{3ffff}')
}

fn read_table(path: &Path) -> Result<Vec<Vec<String>>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(text
        .lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .map(|l| l.split('\t').map(|f| f.trim().to_owned()).collect())
        .collect())
}

/// The syllables of a `%mor` tag such as `vn|leoi5hang4`, without tones.
fn syllables(tag: &str) -> Vec<String> {
    let reading = tag.split_once('|').map_or("", |(_, r)| r);
    let mut found = Vec::new();
    let mut current = String::new();
    for c in reading.chars() {
        if c.is_ascii_lowercase() {
            current.push(c);
        } else if c.is_ascii_digit() {
            if !current.is_empty() {
                found.push(std::mem::take(&mut current));
            }
        } else {
            return Vec::new();
        }
    }
    if current.is_empty() {
        found
    } else {
        Vec::new()
    }
}

/// The utterances of the corpus, each a list of words.
fn read_corpus(
    dir: &Path,
    rewrite: &HashMap<(char, String), String>,
    variants: &HashMap<char, char>,
) -> Result<Vec<Vec<Token>>, String> {
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|e| e == "cha"))
        .collect();
    files.sort();
    if files.is_empty() {
        return Err(format!("{}: no .cha files", dir.display()));
    }
    let mut utterances = Vec::new();
    for path in files {
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut tiers: Vec<(String, String)> = Vec::new();
        for line in text.lines() {
            match (line.strip_prefix('\t'), tiers.last_mut()) {
                (Some(more), Some(last)) => {
                    last.1.push(' ');
                    last.1.push_str(more.trim());
                }
                _ => {
                    let (key, value) = line.split_once('\t').unwrap_or((line, ""));
                    tiers.push((key.to_owned(), value.to_owned()));
                }
            }
        }
        for (i, (key, value)) in tiers.iter().enumerate() {
            if !key.starts_with('*') {
                continue;
            }
            let words: Vec<&str> = value.split_whitespace().collect();
            let tags: Vec<&str> = match tiers.get(i + 1) {
                Some((key, value)) if key == "%mor:" => value.split_whitespace().collect(),
                _ => Vec::new(),
            };
            let mut utterance = Vec::new();
            for (at, word) in words.iter().enumerate() {
                let han = !word.is_empty() && word.chars().all(is_han);
                let mut jyutping = tags.get(at).map_or(Vec::new(), |tag| syllables(tag));
                let mut text = (*word).to_owned();
                if han {
                    if jyutping.len() != word.chars().count() {
                        jyutping.clear();
                    }
                    let mut rewritten = String::new();
                    let mut kept = Vec::new();
                    for (n, c) in word.chars().enumerate() {
                        let key = jyutping.get(n).map(|s| (c, s.clone()));
                        let to = key.and_then(|key| rewrite.get(&key));
                        match to.map(String::as_str) {
                            Some("-") => {}
                            Some(to) => {
                                rewritten.push_str(to);
                                kept.extend(jyutping.get(n).cloned());
                            }
                            None => {
                                rewritten.push(*variants.get(&c).unwrap_or(&c));
                                kept.extend(jyutping.get(n).cloned());
                            }
                        }
                    }
                    if rewritten.is_empty() {
                        continue;
                    }
                    text = rewritten;
                    jyutping = kept;
                }
                utterance.push(Token {
                    text,
                    jyutping,
                    han,
                });
            }
            utterances.push(utterance);
        }
    }
    Ok(utterances)
}

struct Typist<'a> {
    engine: &'a mut Engine,
    session: Session,
    field: String,
    time_ms: u64,
    keys: u64,
    last: Option<Answer>,
}

impl Typist<'_> {
    fn press(&mut self, key: Key) {
        self.time_ms += 150;
        self.keys += 1;
        let count = self.field.chars().count();
        let before: String = self.field.chars().skip(count.saturating_sub(64)).collect();
        let event = KeyEvent::new(key, self.time_ms, Some(&before));
        let answer = self.session.key(self.engine, &event);
        for _ in 0..answer.delete_before {
            self.field.pop();
        }
        self.field.push_str(&answer.commit);
        if !answer.handled {
            match key {
                Key::Character(c) => self.field.push(c),
                Key::Space => self.field.push(' '),
                Key::Return => self.field.push('\n'),
                _ => {}
            }
        }
        self.last = Some(answer);
    }

    fn type_letters(&mut self, letters: &str) {
        for c in letters.chars() {
            self.press(Key::Character(c));
        }
    }

    /// Where `wanted` stands in the whole menu, from 0.
    fn place(&self, wanted: &str, loose: bool) -> Option<usize> {
        self.session.menu().iter().position(|line| {
            line.text == wanted || (loose && line.text.eq_ignore_ascii_case(wanted))
        })
    }

    fn first(&self) -> String {
        self.last
            .as_ref()
            .and_then(|a| a.candidates.first())
            .map(|c| format!("{}{}", c.text, c.note))
            .unwrap_or_default()
    }

    /// Chooses the candidate at `place` of the whole menu: turns pages,
    /// then presses Space for the first of a page or its digit.
    fn choose(&mut self, place: usize) {
        let size = self.engine.settings().page_size;
        for _ in 0..place / size {
            self.press(Key::Character(']'));
        }
        match place % size {
            0 => self.press(Key::Space),
            n => self.press(Key::Character(char::from(b'1' + n as u8))),
        }
    }

    fn escape(&mut self) {
        self.time_ms += 150;
        let event = KeyEvent::new(Key::Escape, self.time_ms, None);
        self.session.key(self.engine, &event);
    }
}

#[derive(Default)]
struct Count {
    /// Keys pressed for these tokens, from the first letter to the commit.
    keys: u64,
    tokens: u64,
    hits: u64,
    top_three: u64,
    first_page: u64,
    loose_hits: u64,
    characters: u64,
    character_hits: u64,
    found_lower: u64,
    not_found: u64,
}

impl Count {
    /// Count the exact (case-sensitive) rank before any page turns or
    /// fallback to typing single characters. A miss still counts as a token.
    fn record_rank(&mut self, place: Option<usize>, page_size: usize) {
        self.tokens += 1;
        if let Some(at) = place {
            self.hits += u64::from(at == 0);
            self.top_three += u64::from(at < 3);
            self.first_page += u64::from(at < page_size);
        }
    }

    fn report_ranks(&self) {
        println!(
            "  前三位命中 {}（{:.2}%），第一頁命中 {}（{:.2}%）",
            self.top_three,
            percent(self.top_three, self.tokens),
            self.first_page,
            percent(self.first_page, self.tokens),
        );
    }
}

fn percent(part: u64, whole: u64) -> f64 {
    if whole == 0 {
        0.0
    } else {
        part as f64 * 100.0 / whole as f64
    }
}

fn apply_tuning(engine: &mut Engine, tune: &[String]) -> Result<(), String> {
    let unit = f64::from(hoho_core::COST_PER_NAT);
    for pair in tune {
        let (name, value) = pair
            .split_once('=')
            .ok_or_else(|| format!("--tune {pair}: write name=value"))?;
        let value: f64 = value
            .parse()
            .map_err(|_| format!("--tune {pair}: not a number"))?;
        if matches!(name, "overtake_margin" | "japanese_sentence_margin") {
            engine.set_settings_json(&format!("{{\"{name}\":{}}}", value as u32))?;
            continue;
        }
        let tuning = engine.tuning_mut();
        match name {
            "letters_prior" => tuning.letters_prior = (value * unit) as u32,
            "letter_cost" => tuning.letter_cost = (value * unit) as u32,
            "completion_cost" => tuning.completion_cost = (value * unit) as u32,
            "sentence_margin" => tuning.sentence_margin = (value * unit) as u32,
            "sentence_behind" => tuning.sentence_behind = (value * unit) as u32,
            "unknown_cost" => tuning.unknown_cost = (value * unit) as u32,
            "context_word_cost" => tuning.context_word_cost = (value * unit) as u32,
            "share_strength" => tuning.share_strength = value,
            "fixed_primary_commits" => tuning.fixed_primary_commits = value,
            "english_share" => tuning.default_share[Reading::English.index()] = value,
            "japanese_share" => tuning.default_share[Reading::Japanese.index()] = value,
            "quick_share" => tuning.default_share[Reading::Quick.index()] = value,
            "cangjie_share" => tuning.default_share[Reading::Cangjie.index()] = value,
            "jyutping_share" => tuning.default_share[Reading::Jyutping.index()] = value,
            "pinyin_share" => tuning.default_share[Reading::Pinyin.index()] = value,
            _ => return Err(format!("--tune {name}: unknown name")),
        }
    }
    Ok(())
}

pub(crate) fn run(
    dict: &Path,
    corpus: &Path,
    tsv: &Path,
    own: &Path,
    options: &Options,
) -> Result<(), String> {
    let lexicon = Lexicon::open_dir(dict).map_err(|e| e.to_string())?;
    let mut settings = Settings::default();
    if options.fixed_primary {
        settings.primary = hoho_core::Primary::Fixed(options.typist);
    }
    let mut engine = Engine::new(lexicon, Learning::in_memory(), settings);
    apply_tuning(&mut engine, &options.tune)?;

    let mut rewrite = HashMap::new();
    let mut variants = HashMap::new();
    if !options.raw_text {
        for row in read_table(&own.join("hkcancor-rewrite.tsv"))? {
            if let [from, reading, to] = row.as_slice() {
                if let Some(c) = from.chars().next() {
                    let toneless: String =
                        reading.chars().filter(|c| !c.is_ascii_digit()).collect();
                    rewrite.insert((c, toneless), to.clone());
                }
            }
        }
        for row in read_table(&own.join("variants.tsv"))? {
            if let (Some(from), Some(to)) = (row.first(), row.get(1)) {
                if let (Some(from), Some(to)) = (from.chars().next(), to.chars().next()) {
                    variants.insert(from, to);
                }
            }
        }
    }
    let utterances = read_corpus(corpus, &rewrite, &variants)?;

    // The codes the typist knows: the first or the last code of each
    // character.
    let mut shape: HashMap<char, String> = HashMap::new();
    let mut sound: HashMap<String, String> = HashMap::new();
    match options.typist {
        Reading::Quick | Reading::Cangjie => {
            for row in read_table(&tsv.join("cangjie.tsv"))? {
                let (Some(text), Some(code)) = (row.first(), row.get(1)) else {
                    continue;
                };
                let Some(c) = text.chars().next() else {
                    continue;
                };
                let code = if options.typist == Reading::Quick {
                    hoho_dictc::quick_code(code)
                } else {
                    code.clone()
                };
                match options.codes {
                    CodeChoice::First => {
                        shape.entry(c).or_insert(code);
                    }
                    CodeChoice::Last => {
                        shape.insert(c, code);
                    }
                }
            }
        }
        Reading::Pinyin => {
            let mut share: HashMap<String, f64> = HashMap::new();
            for row in read_table(&tsv.join("pinyin.tsv"))? {
                let (Some(text), Some(reading)) = (row.first(), row.get(1)) else {
                    continue;
                };
                let weight = row
                    .get(2)
                    .and_then(|w| w.parse::<f64>().ok())
                    .unwrap_or(1.0);
                if share.get(text).is_none_or(|best| weight > *best) {
                    share.insert(text.clone(), weight);
                    sound.insert(text.clone(), reading.replace(' ', ""));
                }
            }
        }
        _ => {}
    }
    let code_of = |token: &Token| -> Option<String> {
        match options.typist {
            Reading::Quick | Reading::Cangjie => token
                .text
                .chars()
                .map(|c| shape.get(&c).cloned())
                .collect::<Option<Vec<String>>>()
                .map(|codes| codes.concat()),
            Reading::Jyutping => (!token.jyutping.is_empty()).then(|| token.jyutping.concat()),
            Reading::Pinyin => sound.get(&token.text).cloned().or_else(|| {
                token
                    .text
                    .chars()
                    .map(|c| sound.get(&c.to_string()).cloned())
                    .collect::<Option<Vec<String>>>()
                    .map(|codes| codes.concat())
            }),
            _ => None,
        }
    };

    let session = Session::new(&mut engine, Mode::Mixed);
    let mut typist = Typist {
        engine: &mut engine,
        session,
        field: String::new(),
        time_ms: 1_794_577_080_000,
        keys: 0,
        last: None,
    };
    let mut chinese = Count::default();
    let mut english = Count::default();
    let mut skipped = 0u64;
    let mut missed: HashMap<(String, String, String, String), u64> = HashMap::new();
    let sample = options.sample.max(1);
    let is_english = |token: &Token| {
        !token.han && token.text.len() >= 2 && token.text.chars().all(|c| c.is_ascii_alphabetic())
    };
    for utterance in utterances.iter().step_by(sample) {
        typist.session = Session::new(typist.engine, Mode::Mixed);
        typist.field.clear();
        // What is typed, one unit at a time: a word, or a character.
        let mut queue: VecDeque<Token> = VecDeque::new();
        for token in utterance {
            if token.han && options.by_character {
                for (n, c) in token.text.chars().enumerate() {
                    queue.push_back(Token {
                        text: c.to_string(),
                        jyutping: token.jyutping.get(n).cloned().into_iter().collect(),
                        han: true,
                    });
                }
            } else {
                queue.push_back(token.clone());
            }
        }
        loop {
            let Some(unit) = queue.pop_front() else {
                break;
            };
            if !(unit.han || options.english && is_english(&unit)) {
                // Punctuation and whatever the typist does not type: it
                // still stands in the text.
                typist.field.push_str(&unit.text);
                continue;
            }
            let code = if unit.han {
                code_of(&unit)
            } else {
                Some(unit.text.to_ascii_lowercase())
            };
            let Some(code) = code.filter(|c| !c.is_empty() && c.len() <= 60) else {
                skipped += 1;
                typist.field.push_str(&unit.text);
                continue;
            };
            let keys_before = typist.keys;
            let count = if unit.han { &mut chinese } else { &mut english };
            let length = unit.text.chars().count() as u64;
            count.characters += length;
            typist.type_letters(&code);
            let first = typist.first();
            let place = typist.place(&unit.text, false);
            count.record_rank(place, typist.engine.settings().page_size);
            match place {
                Some(0) => {
                    count.loose_hits += 1;
                    count.character_hits += length;
                    typist.choose(0);
                }
                place => {
                    let loose = !unit.han && typist.place(&unit.text, true) == Some(0);
                    if loose {
                        count.loose_hits += 1;
                    }
                    let seen = match place {
                        Some(at) => (at + 1).to_string(),
                        None => "無".to_owned(),
                    };
                    if !loose {
                        *missed
                            .entry((unit.text.clone(), code.clone(), first, seen))
                            .or_insert(0) += 1;
                    }
                    match place {
                        Some(at) => {
                            count.found_lower += 1;
                            typist.choose(at);
                        }
                        None => {
                            // Not in the menu: typed character by character.
                            count.not_found += 1;
                            typist.escape();
                            for c in unit.text.chars() {
                                let single = Token {
                                    text: c.to_string(),
                                    jyutping: Vec::new(),
                                    han: unit.han,
                                };
                                let code = if unit.han && options.typist != Reading::Jyutping {
                                    code_of(&single)
                                } else {
                                    None
                                };
                                let placed = code.and_then(|code| {
                                    typist.type_letters(&code);
                                    typist.place(&single.text, false)
                                });
                                match placed {
                                    Some(at) => typist.choose(at),
                                    None => {
                                        typist.escape();
                                        typist.field.push(c);
                                    }
                                }
                            }
                        }
                    }
                }
            }
            let spent = typist.keys - keys_before;
            if unit.han {
                chinese.keys += spent;
            } else {
                english.keys += spent;
            }
            if !options.learn {
                // Nothing is learned between words.
                typist.engine.clear_learning();
            }
        }
    }

    let keys = typist.keys;
    println!(
        "語料 {}：{} 句（每 {sample} 句取一句）",
        corpus.display(),
        utterances.len().div_ceil(sample)
    );
    println!(
        "打字員：{}{}{}，逐{}打，主要輸入法{}{}",
        options.typist.name(),
        match (options.typist, options.codes) {
            (Reading::Quick | Reading::Cangjie, CodeChoice::Last) => "（有幾個碼的字打最後一個）",
            (Reading::Quick | Reading::Cangjie, CodeChoice::First) => "（有幾個碼的字打第一個）",
            _ => "",
        },
        if options.english { " 加英文" } else { "" },
        if options.by_character { "字" } else { "詞" },
        if options.fixed_primary {
            "已指定"
        } else if options.learn {
            "由引擎判斷"
        } else {
            "未判斷"
        },
        if options.learn {
            "，由零開始學習"
        } else {
            "，沒有學習記錄"
        },
    );
    if options.learn {
        println!("（引擎邊打邊學習，和實際使用一樣；下面的數字包括未學到之前的頭一段）");
    }
    println!(
        "中文：{} 個詞（{} 個字），首選命中 {}，{:.2}%；按字計 {:.2}%",
        chinese.tokens,
        chinese.characters,
        chinese.hits,
        percent(chinese.hits, chinese.tokens),
        percent(chinese.character_hits, chinese.characters),
    );
    chinese.report_ranks();
    println!(
        "  不中的：在選單較後 {}（{:.2}%），選單沒有 {}（{:.2}%）；打不出碼而略過 {}",
        chinese.found_lower,
        percent(chinese.found_lower, chinese.tokens),
        chinese.not_found,
        percent(chinese.not_found, chinese.tokens),
        skipped,
    );
    if options.english {
        println!(
            "英文：{} 個字，首選命中 {}，{:.2}%；不計大小寫 {:.2}%",
            english.tokens,
            english.hits,
            percent(english.hits, english.tokens),
            percent(english.loose_hits, english.tokens),
        );
        english.report_ranks();
        let all = chinese.tokens + english.tokens;
        println!(
            "合計：{:.2}%；英文不計大小寫 {:.2}%",
            percent(chinese.hits + english.hits, all),
            percent(chinese.hits + english.loose_hits, all),
        );
    }
    let characters = chinese.characters + english.tokens;
    println!(
        "按鍵 {keys} 下，每個字 {:.3} 下（英文一個字當一個）",
        keys as f64 / characters.max(1) as f64
    );
    if options.misses > 0 {
        let mut list: Vec<_> = missed.into_iter().collect();
        list.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        println!("最常不中的（要打的、碼、第一位是甚麼、要打的在第幾位、次數）");
        for ((text, code, first, seen), count) in list.into_iter().take(options.misses) {
            println!("  {text}\t{code}\t{first}\t{seen}\t{count}");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{percent, Count};

    #[test]
    fn exact_ranks_include_first_and_count_misses_in_the_denominator() {
        let mut count = Count::default();
        for at in [Some(0), Some(2), Some(3), Some(8), Some(9), None] {
            count.record_rank(at, 9);
        }
        assert_eq!(count.tokens, 6);
        assert_eq!(count.hits, 1);
        assert_eq!(count.top_three, 2);
        assert_eq!(count.first_page, 4);
    }

    #[test]
    fn first_page_uses_the_configured_size_independently_of_top_three() {
        let mut count = Count::default();
        assert_eq!(percent(count.first_page, count.tokens), 0.0);
        count.record_rank(Some(1), 2);
        count.record_rank(Some(2), 2);
        assert_eq!(count.top_three, 2);
        assert_eq!(percent(count.first_page, count.tokens), 50.0);
    }
}
