mod common;

use common::fixture_lexicon;
use hoho_core::{cost_from_weight, Candidate, Category, Config, Lexicon, Reading, COST_PER_NAT};

const FREQ_TOTAL: f64 = 1_000_000.0;

fn lookup(lexicon: &Lexicon, input: &str) -> Vec<Candidate> {
    lexicon.candidates(input, &Config::default())
}

fn texts(found: &[Candidate], category: Category, reading: Reading) -> Vec<String> {
    found
        .iter()
        .filter(|c| c.category == category && c.reading == Some(reading))
        .map(|c| c.text.clone())
        .collect()
}

fn count(found: &[Candidate], category: Category) -> usize {
    found.iter().filter(|c| c.category == category).count()
}

fn sentence(found: &[Candidate]) -> Option<&Candidate> {
    found.iter().find(|c| c.category == Category::Sentence)
}

fn pieces(candidate: &Candidate) -> Vec<(Reading, usize, usize, &str)> {
    candidate
        .segments
        .iter()
        .map(|s| (s.reading, s.start, s.len, s.text.as_str()))
        .collect()
}

#[test]
fn one_input_is_read_in_every_way() {
    let lexicon = fixture_lexicon();

    let hi = lookup(&lexicon, "hi");
    assert_eq!(texts(&hi, Category::Exact, Reading::Quick), ["的", "我"]);
    assert_eq!(texts(&hi, Category::Exact, Reading::English), ["hi"]);
    assert_eq!(texts(&hi, Category::Exact, Reading::Emoji), ["👋"]);
    assert_eq!(texts(&hi, Category::Completion, Reading::Quick), ["我們"]);
    // English completes from three letters on.
    assert!(texts(&hi, Category::Completion, Reading::English).is_empty());
    assert!(sentence(&hi).is_none());

    let hqi = lookup(&lexicon, "hqi");
    assert_eq!(texts(&hqi, Category::Exact, Reading::Cangjie), ["我"]);
    assert_eq!(
        texts(&hqi, Category::Completion, Reading::Cangjie),
        ["我們"]
    );
    assert_eq!(hqi.len(), 2);

    let ngo = lookup(&lexicon, "ngo");
    assert_eq!(texts(&ngo, Category::Exact, Reading::Jyutping), ["我"]);
    assert_eq!(
        texts(&ngo, Category::Completion, Reading::Jyutping),
        ["我們"]
    );

    let wo = lookup(&lexicon, "wo");
    assert_eq!(texts(&wo, Category::Exact, Reading::Pinyin), ["我"]);
    assert_eq!(texts(&wo, Category::Exact, Reading::Jyutping), ["和"]);
    assert_eq!(texts(&wo, Category::Completion, Reading::Pinyin), ["我們"]);
}

#[test]
fn every_candidate_reports_its_source() {
    let lexicon = fixture_lexicon();
    let found = lookup(&lexicon, "hi");
    let first = &found[0];
    assert_eq!(first.text, "的");
    assert_eq!(first.reading, Some(Reading::Quick));
    assert_eq!(first.category, Category::Exact);
    assert_eq!(first.consumed, 2);
    assert_eq!(first.key, "hi");
    assert_eq!(first.cost, u64::from(cost_from_weight(30000.0, FREQ_TOTAL)));
    assert!((first.score() - (0.03f64).ln()).abs() < 1e-4);
    assert!(first.segments.is_empty());

    let completion = found
        .iter()
        .find(|c| c.category == Category::Completion)
        .unwrap();
    assert_eq!(completion.key, "hion");
    assert_eq!(completion.consumed, 2);
    assert_eq!(
        completion.cost,
        u64::from(cost_from_weight(1200.0, FREQ_TOTAL))
    );
}

#[test]
fn a_whole_word_also_comes_as_a_sentence_and_as_prefixes() {
    let lexicon = fixture_lexicon();

    let neihou = lookup(&lexicon, "neihou");
    assert_eq!(texts(&neihou, Category::Exact, Reading::Jyutping), ["你好"]);
    let s = sentence(&neihou).unwrap();
    assert_eq!(s.text, "你好");
    assert_eq!(s.reading, Some(Reading::Jyutping));
    assert_eq!(s.consumed, 6);
    assert_eq!(
        pieces(s),
        [
            (Reading::Jyutping, 0, 3, "你"),
            (Reading::Jyutping, 3, 3, "好")
        ]
    );
    let expected = u64::from(cost_from_weight(7000.0, FREQ_TOTAL))
        + u64::from(cost_from_weight(4000.0, FREQ_TOTAL))
        + u64::from(Config::default().segment_cost);
    assert_eq!(s.cost, expected);
    assert_eq!(texts(&neihou, Category::Prefix, Reading::Jyutping), ["你"]);
    let prefix = neihou
        .iter()
        .find(|c| c.category == Category::Prefix)
        .unwrap();
    assert_eq!((prefix.consumed, prefix.key.as_str()), (3, "nei"));

    let nihao = lookup(&lexicon, "nihao");
    assert_eq!(texts(&nihao, Category::Exact, Reading::Pinyin), ["你好"]);
    let s = sentence(&nihao).unwrap();
    assert_eq!(
        pieces(s),
        [(Reading::Pinyin, 0, 2, "你"), (Reading::Pinyin, 2, 3, "好")]
    );
    assert_eq!(texts(&nihao, Category::Prefix, Reading::Pinyin), ["你"]);
    assert_eq!(texts(&nihao, Category::Prefix, Reading::Quick), ["多"]);
}

#[test]
fn english_completes_and_translates() {
    let lexicon = fixture_lexicon();

    let ext = lookup(&lexicon, "ext");
    assert_eq!(count(&ext, Category::Exact), 0);
    assert_eq!(
        texts(&ext, Category::Completion, Reading::English),
        ["extra", "extend", "external", "extraordinary"]
    );
    let ex = lookup(&lexicon, "ex");
    assert!(texts(&ex, Category::Completion, Reading::English).is_empty());
    let relaxed = Config {
        english_completion_min: 2,
        ..Config::default()
    };
    let ex = lexicon.candidates("ex", &relaxed);
    assert_eq!(
        texts(&ex, Category::Completion, Reading::English),
        ["extra", "extend", "exit", "external", "extraordinary"]
    );

    let input = lookup(&lexicon, "input");
    assert_eq!(texts(&input, Category::Exact, Reading::English), ["input"]);
    assert_eq!(texts(&input, Category::Exact, Reading::EnglishZh), ["輸入"]);
    let s = sentence(&input).unwrap();
    assert_eq!(
        pieces(s),
        [
            (Reading::English, 0, 2, "in"),
            (Reading::English, 2, 3, "put")
        ]
    );
    // English words in a row are spaced; other pieces are not.
    assert_eq!(s.text, "in put");
    let thankyou = lookup(&lexicon, "thankyouhqi");
    assert_eq!(sentence(&thankyou).unwrap().text, "thank you我");
    assert_eq!(
        texts(&input, Category::Prefix, Reading::English),
        ["in", "i"]
    );

    let heart = lookup(&lexicon, "heart");
    assert_eq!(
        texts(&heart, Category::Exact, Reading::EnglishZh),
        ["心", "心臟"]
    );
    assert_eq!(texts(&heart, Category::Exact, Reading::Emoji), ["❤️", "💖"]);

    // A key made of letters only reaches a word written with other characters.
    let dont = lookup(&lexicon, "dont");
    assert_eq!(texts(&dont, Category::Exact, Reading::English), ["don't"]);
}

#[test]
fn codes_typed_in_a_row_make_a_sentence() {
    let lexicon = fixture_lexicon();

    let found = lookup(&lexicon, "hqionf");
    assert_eq!(count(&found, Category::Exact), 0);
    assert_eq!(count(&found, Category::Completion), 0);
    let s = sentence(&found).unwrap();
    assert_eq!(s.text, "我你");
    assert_eq!(s.reading, Some(Reading::Cangjie));
    assert_eq!(s.key, "hqionf");
    assert_eq!(
        pieces(s),
        [
            (Reading::Cangjie, 0, 3, "我"),
            (Reading::Cangjie, 3, 3, "你")
        ]
    );
    assert_eq!(texts(&found, Category::Prefix, Reading::Cangjie), ["我"]);

    // A word (你好, ofvd) is preferred to its characters one by one.
    let found = lookup(&lexicon, "hiofvd");
    let s = sentence(&found).unwrap();
    assert_eq!(
        pieces(s),
        [(Reading::Quick, 0, 2, "的"), (Reading::Quick, 2, 4, "你好")]
    );
    assert_eq!(s.reading, Some(Reading::Quick));

    // Three Quick characters with no word among them: 的 (hi), 好 (vd), 你 (of).
    let found = lookup(&lexicon, "hivdof");
    let s = sentence(&found).unwrap();
    assert_eq!(s.text, "的好你");
    assert_eq!(s.segments.len(), 3);
}

#[test]
fn a_sentence_can_mix_readings() {
    let lexicon = fixture_lexicon();
    let config = Config::default();

    // Quick 的 (hi) followed by Jyutping 好 (hou).
    let found = lookup(&lexicon, "hihou");
    let s = sentence(&found).unwrap();
    assert_eq!(s.text, "的好");
    assert_eq!(s.reading, None);
    assert_eq!(
        pieces(s),
        [
            (Reading::Quick, 0, 2, "的"),
            (Reading::Jyutping, 2, 3, "好")
        ]
    );
    let expected = u64::from(cost_from_weight(30000.0, FREQ_TOTAL))
        + u64::from(cost_from_weight(4000.0, FREQ_TOTAL))
        + u64::from(config.segment_cost)
        + u64::from(config.switch_cost);
    assert_eq!(s.cost, expected);
    assert_eq!(s.segments[0].cost, cost_from_weight(30000.0, FREQ_TOTAL));
}

#[test]
fn polyphones_split_their_frequency() {
    let lexicon = fixture_lexicon();
    let cost = |input: &str| {
        lookup(&lexicon, input)
            .into_iter()
            .find(|c| c.category == Category::Exact && c.text == "行")
            .unwrap()
            .cost
    };
    assert_eq!(
        cost("hang"),
        u64::from(cost_from_weight(1080.0, FREQ_TOTAL))
    );
    assert_eq!(cost("hong"), u64::from(cost_from_weight(540.0, FREQ_TOTAL)));
    assert!(cost("haang") > cost("hong"));
}

#[test]
fn input_is_matched_without_regard_to_case() {
    let lexicon = fixture_lexicon();
    assert_eq!(lookup(&lexicon, "NeiHou"), lookup(&lexicon, "neihou"));
    assert_eq!(lookup(&lexicon, "EXT"), lookup(&lexicon, "ext"));
}

#[test]
fn input_that_is_not_letters_gives_what_can_be_read() {
    let lexicon = fixture_lexicon();
    assert!(lookup(&lexicon, "").is_empty());
    assert!(lookup(&lexicon, "你好").is_empty());
    assert!(lookup(&lexicon, "123").is_empty());
    assert!(lookup(&lexicon, " ").is_empty());

    let found = lookup(&lexicon, "hi!");
    assert_eq!(count(&found, Category::Exact), 0);
    assert_eq!(count(&found, Category::Sentence), 0);
    assert_eq!(
        texts(&found, Category::Prefix, Reading::Quick),
        ["的", "我"]
    );
    assert!(found.iter().all(|c| c.consumed == 2));
}

#[test]
fn limits_cap_each_reading() {
    let lexicon = fixture_lexicon();
    let config = Config {
        exact_limit: 1,
        completion_limit: 2,
        prefix_limit: 1,
        ..Config::default()
    };
    let hi = lexicon.candidates("hi", &config);
    assert_eq!(texts(&hi, Category::Exact, Reading::Quick), ["的"]);

    let h = lexicon.candidates("h", &config);
    assert_eq!(
        texts(&h, Category::Completion, Reading::Quick),
        ["的", "我"]
    );
    let h = lookup(&lexicon, "h");
    assert_eq!(
        texts(&h, Category::Completion, Reading::Quick),
        ["的", "我", "和", "行", "我們", "香港", "白", "香"]
    );

    let hix = lexicon.candidates("hix", &config);
    assert_eq!(texts(&hix, Category::Prefix, Reading::Quick), ["的"]);

    let none = Config {
        exact_limit: 0,
        completion_limit: 0,
        prefix_limit: 0,
        ..Config::default()
    };
    assert!(lexicon.candidates("hi", &none).is_empty());
}

#[test]
fn candidates_come_in_the_documented_order() {
    let lexicon = fixture_lexicon();
    for input in [
        "h", "hi", "neihou", "nihao", "input", "hihou", "m", "o", "ni",
    ] {
        let found = lookup(&lexicon, input);
        assert!(!found.is_empty(), "{input}");
        for pair in found.windows(2) {
            let key = |c: &Candidate| {
                (
                    c.category,
                    std::cmp::Reverse(c.consumed),
                    c.cost,
                    c.reading,
                    c.text.clone(),
                    c.key.clone(),
                )
            };
            assert!(key(&pair[0]) < key(&pair[1]), "{input}: {pair:?}");
        }
    }
}

#[test]
fn completions_match_a_scan_of_every_key() {
    let lexicon = fixture_lexicon();
    let config = Config {
        english_completion_min: 1,
        completion_limit: 5,
        ..Config::default()
    };
    for reading in Reading::SEGMENTAL {
        let dict = lexicon.dict(reading).unwrap();
        let mut keys: Vec<Vec<u8>> = Vec::new();
        dict.for_each_key(|key| keys.push(key.to_vec()));
        let mut prefixes: Vec<&[u8]> = keys
            .iter()
            .flat_map(|key| (1..key.len()).map(move |end| &key[..end]))
            .collect();
        prefixes.sort();
        prefixes.dedup();
        for prefix in prefixes {
            let mut expected: Vec<(u64, String, String)> = Vec::new();
            for key in keys
                .iter()
                .filter(|k| k.len() > prefix.len() && k.starts_with(prefix))
            {
                for entry in dict.get(key).unwrap() {
                    expected.push((
                        u64::from(entry.cost),
                        entry.text.to_owned(),
                        String::from_utf8(key.clone()).unwrap(),
                    ));
                }
            }
            expected.sort_by(|a, b| (a.0, &a.2, &a.1).cmp(&(b.0, &b.2, &b.1)));
            expected.truncate(config.completion_limit);
            expected.sort();
            let input = std::str::from_utf8(prefix).unwrap();
            let mut found: Vec<(u64, String, String)> = lexicon
                .candidates(input, &config)
                .into_iter()
                .filter(|c| c.category == Category::Completion && c.reading == Some(reading))
                .map(|c| (c.cost, c.text, c.key))
                .collect();
            found.sort();
            assert_eq!(found, expected, "{reading:?} {input}");
        }
    }
}

#[test]
fn text_is_converted_with_the_longest_match() {
    let lexicon = fixture_lexicon();
    assert_eq!(lexicon.to_simplified("我們輸入"), "我们输入");
    assert_eq!(lexicon.to_simplified("乾淨的乾坤，乾"), "干净的乾坤，干");
    assert_eq!(lexicon.to_simplified(""), "");
    assert_eq!(lexicon.to_simplified("abc 😀"), "abc 😀");
    assert_eq!(lexicon.to_hong_kong("這裡看着"), "這裏看著");
    assert_eq!(Lexicon::new().to_simplified("輸入"), "輸入");
}

#[test]
fn an_empty_lexicon_gives_nothing() {
    let lexicon = Lexicon::new();
    assert!(lexicon.candidates("neihou", &Config::default()).is_empty());
    assert_eq!(Config::default().segment_cost, 2 * COST_PER_NAT);
    assert_eq!(Config::default().switch_cost, 4 * COST_PER_NAT);
}
