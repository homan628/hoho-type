mod common;

use std::cmp::Reverse;

use common::{fixture_lexicon, japanese_lexicon, Rng};
use hoho_core::{
    kana_started_by, read_kana, to_katakana, Candidate, Category, Config, Lexicon, Reading,
};

const NOISE: [&str; 20] = [
    "0", "7", " ", "\t", "\n", "\0", "!", "'", "-", ".", "/", "@", "~", "é", "ü", "中", "我們",
    "😀", "❤️", "\u{feff}",
];

fn random_input(rng: &mut Rng, keys: &[String]) -> String {
    let len = rng.below(41);
    // One input in three is made of dictionary keys only, one of keys and
    // letters, one of anything.
    let (low, high) = [(2, 5), (2, 10), (0, 10)][rng.below(3)];
    let mut input = String::new();
    let mut chars = 0;
    while chars < len {
        match low + rng.below(high - low) {
            0 => {
                let noise = NOISE[rng.below(NOISE.len())];
                input.push_str(noise);
                chars += noise.chars().count();
            }
            1 => {
                input.push((b'A' + rng.below(26) as u8) as char);
                chars += 1;
            }
            2..=4 => {
                let key = &keys[rng.below(keys.len())];
                let room = len - chars;
                let take = key.len().min(room);
                input.push_str(&key[..take]);
                chars += take;
            }
            _ => {
                input.push((b'a' + rng.below(26) as u8) as char);
                chars += 1;
            }
        }
    }
    input
}

fn check(input: &str, config: &Config, found: &[Candidate]) {
    assert!(found.iter().all(|c| c.reading != Some(Reading::Japanese)));
    check_all(input, config, found);
}

/// For a lexicon that has the Japanese dictionary.
fn check_with_japanese(lexicon: &Lexicon, input: &str, config: &Config, found: &[Candidate]) {
    check_japanese(lexicon, &input.to_ascii_lowercase(), config, found);
    check_all(input, config, found);
}

fn check_all(input: &str, config: &Config, found: &[Candidate]) {
    let lowered = input.to_ascii_lowercase();
    let len = lowered.len();
    let mut sentences = 0;
    for candidate in found {
        assert!(!candidate.text.is_empty(), "{input:?}");
        assert!(candidate.consumed <= len, "{input:?}");
        if candidate.reading == Some(Reading::Japanese) {
            // Japanese candidates have rules of their own, checked above.
            continue;
        }
        match candidate.category {
            Category::Variant => panic!("non-Japanese variant"),
            Category::Exact => {
                assert_eq!(candidate.consumed, len);
                assert_eq!(candidate.key, lowered);
            }
            Category::Completion => {
                assert_eq!(candidate.consumed, len);
                assert!(candidate.key.len() > len && candidate.key.starts_with(&lowered));
            }
            Category::Prefix => {
                assert!(candidate.consumed < len);
                assert_eq!(candidate.key, lowered[..candidate.consumed]);
            }
            Category::Sentence => {
                sentences += 1;
                assert_eq!(candidate.consumed, len);
                assert!(candidate.segments.len() >= 2);
                let mut at = 0;
                let mut total = 0u64;
                let mut text = String::new();
                for (i, piece) in candidate.segments.iter().enumerate() {
                    assert_eq!(piece.start, at);
                    assert!(piece.len > 0);
                    assert_ne!(piece.reading, Reading::Japanese);
                    assert!(piece.phrase_start);
                    at += piece.len;
                    if i > 0
                        && piece.reading == Reading::English
                        && candidate.segments[i - 1].reading == Reading::English
                    {
                        text.push(' ');
                    }
                    text.push_str(&piece.text);
                    total += u64::from(piece.cost);
                    if i > 0 {
                        total += u64::from(config.segment_cost);
                        if candidate.segments[i - 1].reading != piece.reading {
                            total += u64::from(config.switch_cost);
                        }
                    }
                }
                assert_eq!(at, len);
                assert_eq!(text, candidate.text);
                assert_eq!(total, candidate.cost);
            }
        }
        if candidate.category != Category::Sentence {
            assert!(candidate.reading.is_some());
            assert!(candidate.segments.is_empty());
        }
    }
    assert!(sentences <= 1);
    for pair in found.windows(2) {
        let key = |c: &Candidate| {
            (
                c.category,
                Reverse(c.consumed),
                c.cost,
                c.reading,
                c.text.clone(),
                c.key.clone(),
            )
        };
        assert!(key(&pair[0]) < key(&pair[1]), "{input:?}");
    }
}

/// What must hold for the Japanese candidates of an input.
fn check_japanese(lexicon: &Lexicon, lowered: &str, config: &Config, found: &[Candidate]) {
    let japanese: Vec<&Candidate> = found
        .iter()
        .filter(|c| c.reading == Some(Reading::Japanese))
        .collect();
    let kana = read_kana(lowered.as_bytes());
    let unread = &lowered.as_bytes()[kana.consumed..];
    if !unread.is_empty() {
        // Letters after the kana: the beginning of one more syllable, or
        // there is no Japanese at all.
        let next = match unread[0] {
            b'x' | b'l' => Vec::new(),
            _ => kana_started_by(unread),
        };
        // A small tsu from a doubled consonant is not kana before the
        // syllable; it is the beginning of it.
        let solid = kana
            .pieces
            .iter()
            .rposition(|p| !(p.len == 1 && p.hiragana == "っ"))
            .map_or(0, |last| last + 1);
        if next.is_empty() || solid == 0 {
            assert!(japanese.is_empty(), "{lowered:?}");
        } else {
            assert!(unread.len() <= 3);
            check_unfinished(lexicon, lowered, solid, &next, config, &japanese);
        }
        return;
    }
    if kana.pieces.is_empty() {
        assert!(japanese.is_empty());
        return;
    }
    let len = lowered.len();
    let exact: Vec<&str> = japanese
        .iter()
        .filter(|c| c.category == Category::Exact)
        .map(|c| c.text.as_str())
        .collect();
    // The kana themselves are always there, each text once.
    let hiragana = kana.hiragana();
    assert!(exact.contains(&hiragana.as_str()));
    assert!(exact.contains(&to_katakana(&hiragana).as_str()));
    let mut unique = exact.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(unique.len(), exact.len());

    let mut sentences: Vec<&str> = Vec::new();
    for candidate in &japanese {
        assert_eq!(candidate.consumed, len);
        match candidate.category {
            Category::Variant => {
                assert!(!candidate.text.is_empty() && !candidate.key.is_empty());
                assert_ne!(candidate.key, candidate.text);
                assert_eq!(
                    japanese
                        .iter()
                        .filter(|v| v.category == Category::Variant && v.text == candidate.text)
                        .count(),
                    1
                );
                assert!(japanese.iter().any(|base| base.text == candidate.key
                    && matches!(base.category, Category::Exact | Category::Sentence)));
                assert!(candidate.segments.is_empty());
            }
            Category::Exact => {
                assert_eq!(candidate.key, lowered);
                assert!(candidate.segments.is_empty());
            }
            Category::Completion => {
                assert!(len <= config.japanese_max_letters);
                assert!(hiragana.chars().count() >= config.japanese_completion_min);
                assert!(!candidate.key.is_empty() && candidate.key != lowered);
                assert!(candidate.segments.is_empty());
            }
            Category::Sentence => {
                assert!(len <= config.japanese_max_letters);
                assert!(candidate.segments.len() >= 2);
                assert_eq!(candidate.key, lowered);
                // A sentence is not a dictionary word again; it may be the
                // same text as the kana.
                assert!(
                    !exact.contains(&candidate.text.as_str())
                        || candidate.text == hiragana
                        || candidate.text == to_katakana(&hiragana)
                );
                let mut at = 0;
                let mut text = String::new();
                for (i, piece) in candidate.segments.iter().enumerate() {
                    assert_eq!(piece.start, at);
                    assert!(piece.len > 0);
                    assert_eq!(piece.reading, Reading::Japanese);
                    assert!(!piece.text.is_empty());
                    assert!(i > 0 || piece.phrase_start);
                    at += piece.len;
                    text.push_str(&piece.text);
                }
                assert_eq!(at, len);
                assert_eq!(text, candidate.text);
                sentences.push(&candidate.text);
            }
            Category::Prefix => panic!("japanese prefix for {lowered:?}"),
        }
    }
    assert!(sentences.len() <= config.japanese_sentences);
    let count = sentences.len();
    sentences.sort_unstable();
    sentences.dedup();
    assert_eq!(sentences.len(), count);
}

/// What must hold for the Japanese candidates of kana followed by the
/// first letters of a syllable, which may become one of the kana `next`.
fn check_unfinished(
    lexicon: &Lexicon,
    lowered: &str,
    solid: usize,
    next: &[String],
    config: &Config,
    japanese: &[&Candidate],
) {
    let kana = read_kana(lowered.as_bytes());
    let typed = kana.hiragana();
    let read = &lowered[..kana.pieces[solid - 1].start + kana.pieces[solid - 1].len];
    let hiragana: String = kana.pieces[..solid].iter().map(|p| p.hiragana).collect();
    let katakana = to_katakana(&hiragana);
    // What the kana give on their own, with every word listed.
    let all = Config {
        exact_limit: usize::MAX,
        ..config.clone()
    };
    let alone = lexicon.candidates(read, &all);

    let mut prefixes: Vec<&str> = Vec::new();
    let mut completions: Vec<&str> = Vec::new();
    for candidate in japanese {
        assert!(candidate.segments.is_empty());
        match candidate.category {
            Category::Prefix => {
                assert_eq!(candidate.consumed, read.len());
                assert_eq!(candidate.key, read);
                // The same text at the same cost as without the last
                // letters, or the kana themselves.
                let same = alone.iter().any(|c| {
                    c.reading == Some(Reading::Japanese)
                        && matches!(c.category, Category::Exact | Category::Sentence)
                        && c.text == candidate.text
                        && c.cost == candidate.cost
                });
                assert!(
                    same || candidate.text == hiragana || candidate.text == katakana,
                    "{lowered:?} {}",
                    candidate.text
                );
                prefixes.push(&candidate.text);
            }
            Category::Completion => {
                assert_eq!(candidate.consumed, lowered.len());
                assert!(lowered.len() <= config.japanese_max_letters);
                assert!(typed.chars().count() >= config.japanese_completion_min);
                // The reading goes on with a kana the last letters begin.
                // With `nn` the kana may be read in a second way.
                if !read.contains("nn") {
                    let rest = candidate.key.strip_prefix(typed.as_str());
                    let rest = rest.unwrap_or_else(|| panic!("{lowered:?} {}", candidate.key));
                    assert!(
                        next.iter().any(|kana| rest.starts_with(kana.as_str())),
                        "{lowered:?} {}",
                        candidate.key
                    );
                }
                completions.push(&candidate.text);
            }
            Category::Exact | Category::Sentence | Category::Variant => {
                panic!("japanese {:?} for {lowered:?}", candidate.category)
            }
        }
    }
    assert!(prefixes.len() <= config.japanese_prefix_limit);
    assert!(completions.len() <= config.completion_limit);
    // The kana are always there when there is room for both.
    if config.japanese_prefix_limit >= 2 {
        assert!(prefixes.contains(&hiragana.as_str()), "{lowered:?}");
        assert!(prefixes.contains(&katakana.as_str()), "{lowered:?}");
    }
    for texts in [&mut prefixes, &mut completions] {
        let count = texts.len();
        texts.sort_unstable();
        texts.dedup();
        assert_eq!(texts.len(), count, "{lowered:?}");
    }
}

/// Letters that begin a syllable, and a few that do not.
const TAILS: [&str; 40] = [
    "k", "ky", "s", "sh", "sy", "t", "ts", "ch", "c", "tc", "h", "f", "hw", "hwy", "j", "jy", "z",
    "zy", "n", "ny", "m", "my", "r", "ry", "w", "wh", "y", "g", "d", "b", "p", "v", "q", "t'", "x",
    "l", "xt", "kq", "'", "yy",
];

/// Inputs that stop inside a word of the test dictionary.
const UNFINISHED: [&str; 24] = [
    "toukyout", "kyous", "kyoush", "kyousy", "kyouh", "kyouf", "kyouj", "kyouzy", "nyuur",
    "nyuury", "gak", "gakk", "shinny", "kon", "nihon", "nihong", "kanp", "tab", "watas", "watash",
    "kimon", "suk", "des", "ko-h",
];

const ROMAJI: [&str; 30] = [
    "watashi",
    "ha",
    "ima",
    "nihongo",
    "wo",
    "nyuuryoku",
    "shi",
    "teru",
    "konnichiha",
    "konnnichiha",
    "toukyou",
    "ko-hi-",
    "neko",
    "ga",
    "suki",
    "desu",
    "shinnyuu",
    "nya",
    "n'",
    "nn",
    "kanpai",
    "xtu",
    "-",
    "kimono",
    "tabe",
    "masu",
    "ka",
    "a",
    "nna",
    "nnya",
];

#[test]
fn random_input_with_japanese_never_panics_and_repeats_exactly() {
    let lexicon = japanese_lexicon();
    let keys: Vec<String> = ROMAJI.iter().map(|s| (*s).to_owned()).collect();
    let configs = [
        Config::default(),
        Config {
            japanese_sentences: 7,
            japanese_completion_min: 1,
            japanese_end_penalties: true,
            japanese_nn_cost: 0,
            ..Config::default()
        },
        Config {
            japanese_sentences: 1,
            japanese_max_letters: 12,
            completion_limit: 3,
            exact_limit: 1,
            ..Config::default()
        },
    ];
    let other = japanese_lexicon();
    let mut rng = Rng(0x0BAD_CAFE);
    let mut with_japanese = 0;
    let mut with_sentence = 0;
    let mut with_completion = 0;
    for round in 0..6000 {
        let input = random_input(&mut rng, &keys);
        let config = &configs[round % configs.len()];
        let first = lexicon.candidates(&input, config);
        assert_eq!(first, lexicon.candidates(&input, config), "{input:?}");
        if round % 6 == 0 {
            assert_eq!(first, other.candidates(&input, config), "{input:?}");
        }
        check_with_japanese(&lexicon, &input, config, &first);
        let japanese = |category| {
            first
                .iter()
                .any(|c| c.reading == Some(Reading::Japanese) && c.category == category)
        };
        with_japanese += usize::from(japanese(Category::Exact));
        with_sentence += usize::from(japanese(Category::Sentence));
        with_completion += usize::from(japanese(Category::Completion));
    }
    assert!(with_japanese > 1000, "{with_japanese}");
    assert!(with_sentence > 500, "{with_sentence}");
    assert!(with_completion > 50, "{with_completion}");
}

#[test]
fn random_unfinished_syllables_never_panic_and_repeat_exactly() {
    let lexicon = japanese_lexicon();
    let configs = [
        Config::default(),
        Config {
            japanese_sentences: 7,
            japanese_completion_min: 1,
            japanese_prefix_limit: 12,
            japanese_end_penalties: true,
            japanese_nn_cost: 0,
            ..Config::default()
        },
        Config {
            japanese_sentences: 1,
            japanese_max_letters: 12,
            japanese_prefix_limit: 3,
            completion_limit: 3,
            exact_limit: 1,
            ..Config::default()
        },
        Config {
            japanese_prefix_limit: 1,
            completion_limit: 1,
            ..Config::default()
        },
        Config {
            japanese_prefix_limit: 0,
            japanese_sentences: 0,
            ..Config::default()
        },
    ];
    let mut rng = Rng(0x5EED_CAFE);
    let mut with_prefix = 0;
    let mut with_completion = 0;
    let mut with_both = 0;
    let mut without = 0;
    for round in 0..6000 {
        // A few words in romaji, sometimes cut short, then letters that
        // may begin a syllable.
        let mut input = String::new();
        for _ in 0..rng.below(4) {
            let word = ROMAJI[rng.below(ROMAJI.len())];
            let cut = if rng.below(4) == 0 {
                rng.below(word.len() + 1)
            } else {
                word.len()
            };
            input.push_str(&word[..cut]);
        }
        input.push_str(TAILS[rng.below(TAILS.len())]);
        if rng.below(8) == 0 {
            input.push_str(TAILS[rng.below(TAILS.len())]);
        }
        // One input in four stops inside a word of the dictionary.
        if rng.below(4) == 0 {
            input = UNFINISHED[rng.below(UNFINISHED.len())].to_owned();
        }
        if rng.below(8) == 0 {
            input = input.to_ascii_uppercase();
        }
        let config = &configs[round % configs.len()];
        let first = lexicon.candidates(&input, config);
        assert_eq!(first, lexicon.candidates(&input, config), "{input:?}");
        check_with_japanese(&lexicon, &input, config, &first);
        let japanese = |category| {
            first
                .iter()
                .any(|c| c.reading == Some(Reading::Japanese) && c.category == category)
        };
        let prefix = japanese(Category::Prefix);
        let completion = japanese(Category::Completion);
        with_prefix += usize::from(prefix);
        with_completion += usize::from(completion);
        with_both += usize::from(prefix && completion);
        without += usize::from(first.iter().all(|c| c.reading != Some(Reading::Japanese)));
    }
    assert!(with_prefix > 2000, "{with_prefix}");
    assert!(with_completion > 800, "{with_completion}");
    assert!(with_both > 500, "{with_both}");
    assert!(without > 500, "{without}");
}

/// Number words, counters and a few words that sound like them.
const NUMBERS: [&str; 40] = [
    "zero", "ichi", "ni", "san", "yon", "yo", "go", "roku", "nana", "shichi", "hachi", "kyuu",
    "juu", "hyaku", "byaku", "pyaku", "sen", "zen", "man", "oku", "chou", "i", "ro", "ha", "ju",
    "ji", "hya", "tt", "pp", "kk", "ss", "mai", "nen", "gatsu", "mikka", "nin", "ppon", "ji", "n",
    "nn",
];

/// Inputs that are one number.
const WHOLE_NUMBERS: [&str; 12] = [
    "juu",
    "hyaku",
    "sen",
    "yonjuu",
    "juuroku",
    "yonjuuroku",
    "rokujuuyon",
    "nihyaku",
    "sanzen",
    "rokusen",
    "ichiman",
    "hyakuman",
];

#[test]
fn random_numbers_never_panic_and_repeat_exactly() {
    let lexicon = japanese_lexicon();
    let configs = [
        Config::default(),
        Config {
            japanese_kanji_numbers: false,
            japanese_sentences: 7,
            japanese_completion_min: 1,
            japanese_nn_cost: 0,
            ..Config::default()
        },
        Config {
            japanese_sentences: 1,
            japanese_prefix_limit: 3,
            exact_limit: 2,
            ..Config::default()
        },
        Config {
            japanese_kanji_numbers: false,
            japanese_end_penalties: true,
            japanese_max_letters: 16,
            ..Config::default()
        },
    ];
    let digit = |text: &str| text.bytes().any(|b| b.is_ascii_digit());
    let mut rng = Rng(0x0123_4567);
    let mut with_digits = 0;
    let mut with_both_forms = 0;
    let mut with_wide = 0;
    for round in 0..6000 {
        let mut input = String::new();
        for _ in 0..1 + rng.below(6) {
            input.push_str(NUMBERS[rng.below(NUMBERS.len())]);
        }
        if rng.below(6) == 0 {
            input.push_str(ROMAJI[rng.below(ROMAJI.len())]);
        }
        // One input in four is a number, sometimes with a counter or the
        // first letter of one.
        if rng.below(4) == 0 {
            input = WHOLE_NUMBERS[rng.below(WHOLE_NUMBERS.len())].to_owned();
            input.push_str(["", "", "mai", "nen", "k", "m"][rng.below(6)]);
        }
        let config = &configs[round % configs.len()];
        let first = lexicon.candidates(&input, config);
        assert_eq!(first, lexicon.candidates(&input, config), "{input:?}");
        check_with_japanese(&lexicon, &input, config, &first);

        let japanese: Vec<&Candidate> = first
            .iter()
            .filter(|c| c.reading == Some(Reading::Japanese))
            .collect();
        // A candidate in digits has the same one in kanji next to it, at
        // the next cost, unless that text is there already.
        for (i, candidate) in japanese.iter().enumerate() {
            if candidate.category == Category::Completion || !digit(&candidate.text) {
                continue;
            }
            with_digits += 1;
            let twin = |other: &&Candidate| {
                other.category == candidate.category
                    && !digit(&other.text)
                    && other.cost.abs_diff(candidate.cost) <= 2
                    && other.segments.len() == candidate.segments.len()
            };
            let near = &japanese[i.saturating_sub(3)..(i + 4).min(japanese.len())];
            with_both_forms += usize::from(near.iter().any(twin));
        }
        with_wide += usize::from(
            japanese
                .iter()
                .any(|c| c.text.contains('０') || c.text.contains('１')),
        );
    }
    assert!(with_digits > 3000, "{with_digits}");
    assert!(with_both_forms > 2500, "{with_both_forms}");
    assert!(with_wide > 400, "{with_wide}");
}

#[test]
fn very_long_japanese_input_is_handled() {
    let lexicon = japanese_lexicon();
    // Past the limit only the kana are given.
    let input = "nekogasukidesu".repeat(2000);
    let config = Config::default();
    let found = lexicon.candidates(&input, &config);
    check_with_japanese(&lexicon, &input, &config, &found);
    assert!(found
        .iter()
        .all(|c| c.reading != Some(Reading::Japanese) || c.category == Category::Exact));

    // With the limit raised a long input is still converted.
    let input = "nekogasukidesu".repeat(300);
    let config = Config {
        japanese_max_letters: usize::MAX,
        ..Config::default()
    };
    let found = lexicon.candidates(&input, &config);
    check_with_japanese(&lexicon, &input, &config, &found);
    let sentence = found
        .iter()
        .find(|c| c.reading == Some(Reading::Japanese) && c.category == Category::Sentence)
        .unwrap();
    assert_eq!(sentence.text, "猫が好きです".repeat(300));
    assert_eq!(sentence.segments.len(), 1200);

    // Many ways to read the same letters do not multiply the work.
    let input = "nna".repeat(40);
    let found = lexicon.candidates(&input, &config);
    check_with_japanese(&lexicon, &input, &config, &found);

    // Long numbers, and letters that can be read as numbers in many ways.
    for input in [
        "kyuusenkyuuhyakukyuujuukyuu".repeat(12),
        "sennisenni".repeat(30),
        "sannisanni".repeat(30),
        "juu".repeat(100),
        "ichiman".repeat(40),
    ] {
        let found = lexicon.candidates(&input, &config);
        check_with_japanese(&lexicon, &input, &config, &found);
        assert_eq!(found, lexicon.candidates(&input, &config));
    }

    // The same with a syllable that is still being typed at the end.
    for tail in ["k", "sh", "kk", "n", "ny"] {
        let input = format!("{}{tail}", "nna".repeat(40));
        let found = lexicon.candidates(&input, &config);
        check_with_japanese(&lexicon, &input, &config, &found);

        let input = format!("{}{tail}", "nekogasukidesu".repeat(300));
        let found = lexicon.candidates(&input, &config);
        check_with_japanese(&lexicon, &input, &config, &found);
        let covering = if tail == "n" {
            Category::Sentence
        } else {
            Category::Prefix
        };
        let text = found
            .iter()
            .find(|c| c.reading == Some(Reading::Japanese) && c.category == covering)
            .map(|c| c.text.as_str())
            .unwrap();
        assert!(text.starts_with(&"猫が好きです".repeat(300)), "{tail}");

        // Past the limit the kana before the syllable are still given.
        let input = format!("{}{tail}", "nekogasukidesu".repeat(2000));
        let config = Config::default();
        let found = lexicon.candidates(&input, &config);
        check_with_japanese(&lexicon, &input, &config, &found);
        let japanese: Vec<&Candidate> = found
            .iter()
            .filter(|c| c.reading == Some(Reading::Japanese))
            .collect();
        assert_eq!(japanese.len(), 2, "{tail}");
    }
}

#[test]
fn random_input_never_panics_and_repeats_exactly() {
    let lexicon = fixture_lexicon();
    let mut keys: Vec<String> = Vec::new();
    for reading in Reading::SEGMENTAL {
        lexicon
            .dict(reading)
            .unwrap()
            .for_each_key(|key| keys.push(String::from_utf8(key.to_vec()).unwrap()));
    }
    let config = Config::default();
    let mut rng = Rng(0x00C0_FFEE);
    let mut longest = 0;
    let mut non_empty = 0;
    let mut with_sentence = 0;
    for _ in 0..6000 {
        let input = random_input(&mut rng, &keys);
        longest = longest.max(input.chars().count());
        let first = lexicon.candidates(&input, &config);
        let second = lexicon.candidates(&input, &config);
        assert_eq!(first, second, "{input:?}");
        check(&input, &config, &first);
        non_empty += usize::from(!first.is_empty());
        with_sentence += usize::from(first.iter().any(|c| c.category == Category::Sentence));
    }
    assert!(longest >= 40);
    assert!(non_empty > 3000, "{non_empty}");
    assert!(with_sentence > 1000, "{with_sentence}");

    // A second lexicon built from the same tables gives the same answers.
    let other = fixture_lexicon();
    let mut rng = Rng(0x00C0_FFEE);
    for _ in 0..1000 {
        let input = random_input(&mut rng, &keys);
        assert_eq!(
            lexicon.candidates(&input, &config),
            other.candidates(&input, &config)
        );
    }
}

#[test]
fn very_long_input_is_handled() {
    let lexicon = fixture_lexicon();
    let config = Config::default();
    let input = "neihou".repeat(2000);
    let found = lexicon.candidates(&input, &config);
    check(&input, &config, &found);
    let sentence = found
        .iter()
        .find(|c| c.category == Category::Sentence)
        .unwrap();
    assert_eq!(sentence.segments.len(), 2000);
    assert_eq!(sentence.text, "你好".repeat(2000));
}
