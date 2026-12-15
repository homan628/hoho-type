mod common;

use common::{fixture_japanese, fixture_lexicon, japanese_files, japanese_lexicon};
use hoho_core::{
    Candidate, Category, Config, Dict, DictError, Japanese, JapaneseConnection,
    JapaneseConnectionBuilder, JapaneseWords, JapaneseWordsBuilder, Lexicon, Reading, COST_PER_NAT,
    MAX_COST,
};

/// A cost of the Japanese tables (-500 × ln p) in the engine's fixed point.
fn cost(units: u64) -> u64 {
    (units * u64::from(COST_PER_NAT) + 250) / 500
}

fn lookup(lexicon: &Lexicon, input: &str) -> Vec<Candidate> {
    lexicon.candidates(input, &Config::default())
}

fn japanese(found: &[Candidate], category: Category) -> Vec<&Candidate> {
    found
        .iter()
        .filter(|c| c.reading == Some(Reading::Japanese) && c.category == category)
        .collect()
}

fn texts(found: &[Candidate], category: Category) -> Vec<&str> {
    japanese(found, category)
        .into_iter()
        .map(|c| c.text.as_str())
        .collect()
}

fn pieces(candidate: &Candidate) -> Vec<(usize, usize, &str, bool)> {
    candidate
        .segments
        .iter()
        .map(|s| (s.start, s.len, s.text.as_str(), s.phrase_start))
        .collect()
}

#[test]
fn a_word_comes_with_its_hiragana_and_katakana() {
    let lexicon = japanese_lexicon();

    let found = lookup(&lexicon, "nihongo");
    assert_eq!(
        texts(&found, Category::Exact),
        ["日本語", "にほんご", "ニホンゴ"]
    );
    let exact = japanese(&found, Category::Exact);
    // Start of sentence to noun 500, the word 1000, noun to end 800.
    assert_eq!(exact[0].cost, cost(500 + 1000 + 800));
    assert_eq!(exact[0].key, "nihongo");
    assert_eq!(exact[0].consumed, 7);
    assert!(exact[0].segments.is_empty());
    // The kana come after every word.
    assert_eq!(exact[1].cost, u64::from(MAX_COST));
    assert_eq!(exact[2].cost, u64::from(MAX_COST));

    assert_eq!(
        texts(&lookup(&lexicon, "toukyou"), Category::Exact)[0],
        "東京"
    );
    assert_eq!(
        texts(&lookup(&lexicon, "ko-hi-"), Category::Exact),
        ["コーヒー", "珈琲", "こーひー"]
    );
    // Upper case letters are read like lower case ones.
    assert_eq!(
        texts(&lookup(&lexicon, "Nihongo"), Category::Exact),
        ["日本語", "にほんご", "ニホンゴ"]
    );
}

#[test]
fn kana_are_offered_even_without_a_word() {
    let lexicon = japanese_lexicon();
    let found = lookup(&lexicon, "nyanya");
    assert_eq!(texts(&found, Category::Exact), ["にゃにゃ", "ニャニャ"]);
    // Kana that are already a word are not listed twice.
    let found = lookup(&lexicon, "konnnichiha");
    assert_eq!(texts(&found, Category::Exact), ["こんにちは", "コンニチハ"]);
    assert_eq!(
        japanese(&found, Category::Exact)[0].cost,
        cost(800 + 800 + 300)
    );
    let found = lookup(&lexicon, "a");
    assert_eq!(texts(&found, Category::Exact), ["あ", "ア"]);
}

#[test]
fn letters_that_are_not_kana_give_no_japanese() {
    let lexicon = japanese_lexicon();
    for input in [
        "hqi",
        "ext",
        "nil",
        "nihongox",
        "nihongokq",
        "nihongo'",
        // Letters that begin a syllable, with no kana before them.
        "k",
        "ky",
        "sh",
        "q",
        "kq",
        "日本語",
        "ni hon",
    ] {
        let found = lookup(&lexicon, input);
        assert!(
            found.iter().all(|c| c.reading != Some(Reading::Japanese)),
            "{input}"
        );
        // Without Japanese the other readings are what they were before.
        assert_eq!(found, lookup(&fixture_lexicon(), input), "{input}");
    }
}

#[test]
fn other_readings_are_not_changed_by_japanese() {
    let with = japanese_lexicon();
    let without = fixture_lexicon();
    for input in [
        "hi", "neihou", "nihao", "ngo", "wo", "hihou", "input", "ext", "hqionf",
    ] {
        let rest: Vec<Candidate> = lookup(&with, input)
            .into_iter()
            .filter(|c| c.reading != Some(Reading::Japanese))
            .collect();
        assert_eq!(rest, lookup(&without, input), "{input}");
    }
    // The sentence of the other readings never has a Japanese piece.
    for input in ["neihou", "hihou", "nihongo", "wohqi"] {
        for candidate in lookup(&with, input) {
            if candidate.reading != Some(Reading::Japanese) {
                assert!(candidate
                    .segments
                    .iter()
                    .all(|s| s.reading != Reading::Japanese));
            }
        }
    }
}

#[test]
fn nn_before_a_vowel_is_read_both_ways() {
    let lexicon = japanese_lexicon();
    // By the rule of romaji keyboards `konnichiha` is こんいちは; the word
    // こんにちは is still found, at a cost.
    let found = lookup(&lexicon, "konnichiha");
    assert_eq!(
        texts(&found, Category::Exact),
        ["こんにちは", "こんいちは", "コンイチハ"]
    );
    let strict = lookup(&lexicon, "konnnichiha");
    assert_eq!(
        japanese(&found, Category::Exact)[0].cost,
        japanese(&strict, Category::Exact)[0].cost + 6 * u64::from(COST_PER_NAT)
    );
    // The sentence keeps the letters each word was read from.
    let sentence = japanese(&found, Category::Sentence)[0];
    assert_eq!(sentence.text, "今日は");
    assert_eq!(
        pieces(sentence),
        [(0, 8, "今日", true), (8, 2, "は", false)]
    );

    // `shinnyuu` is しんゆう by the rule, so 親友 comes before 侵入.
    let found = lookup(&lexicon, "shinnyuu");
    assert_eq!(
        texts(&found, Category::Exact),
        ["親友", "侵入", "しんゆう", "シンユウ"]
    );
    // Without the cost the more frequent word wins.
    let free = Config {
        japanese_nn_cost: 0,
        ..Config::default()
    };
    let found = lexicon.candidates("shinnyuu", &free);
    assert_eq!(texts(&found, Category::Exact)[..2], ["侵入", "親友"]);
    // Three n are not ambiguous.
    let found = lookup(&lexicon, "shinnnyuu");
    assert_eq!(
        texts(&found, Category::Exact),
        ["侵入", "しんにゅう", "シンニュウ"]
    );
}

#[test]
fn a_sentence_is_the_cheapest_path_with_connection_costs() {
    let lexicon = japanese_lexicon();
    let input = "watashihaimanihongowonyuuryokushiteru";
    let found = lookup(&lexicon, input);
    let sentences = japanese(&found, Category::Sentence);
    assert_eq!(
        sentences
            .iter()
            .map(|c| c.text.as_str())
            .collect::<Vec<_>>(),
        [
            "私は今日本語を入力してる",
            "私はいま日本語を入力してる",
            "わたしは今日本語を入力してる"
        ]
    );
    let best = sentences[0];
    assert_eq!(best.key, input);
    assert_eq!(best.consumed, input.len());
    // Every word maps back to the letters it was read from, and a phrase
    // starts at each content word but not at a particle or an ending.
    assert_eq!(
        pieces(best),
        [
            (0, 7, "私", true),
            (7, 2, "は", false),
            (9, 3, "今", true),
            (12, 7, "日本語", true),
            (19, 2, "を", false),
            (21, 9, "入力", true),
            (30, 3, "し", false),
            (33, 4, "てる", false),
        ]
    );
    for (i, segment) in best.segments.iter().enumerate() {
        assert_eq!(segment.reading, Reading::Japanese, "{i}");
    }
    assert_eq!(best.segments[0].cost as u64, cost(300));
    // Word costs 300+200+900+1000+100+1200+800+600, connections
    // 500+300+900+900+300+600+1200+300 and 300 to the end.
    assert_eq!(best.cost, cost(5100 + 5000 + 300));
    // いま costs 300 more than 今, わたし 2200 more than 私.
    assert_eq!(sentences[1].cost, cost(10_400 + 300));
    assert_eq!(sentences[2].cost, cost(10_400 + 2200));
    assert!(sentences
        .windows(2)
        .all(|pair| pair[0].cost <= pair[1].cost));

    // The whole input in kana is always there.
    assert_eq!(
        texts(&found, Category::Exact),
        [
            "わたしはいまにほんごをにゅうりょくしてる",
            "ワタシハイマニホンゴヲニュウリョクシテル"
        ]
    );
}

#[test]
fn the_number_of_sentences_can_be_set() {
    let lexicon = japanese_lexicon();
    let input = "nekogasukidesu";
    let found = lookup(&lexicon, input);
    assert_eq!(
        texts(&found, Category::Sentence),
        ["猫が好きです", "ネコが好きです", "猫がす木です"]
    );
    // 500 + 猫 1000 + 300 + が 150 + 600 + 好き 1300 + 2500 + です 200 + 300.
    assert_eq!(japanese(&found, Category::Sentence)[0].cost, cost(6850));

    for limit in [0, 1, 2, 5] {
        let config = Config {
            japanese_sentences: limit,
            ..Config::default()
        };
        let found = lexicon.candidates(input, &config);
        let sentences = texts(&found, Category::Sentence);
        assert_eq!(sentences.len(), limit, "{limit}");
        // Every sentence has a text of its own.
        let mut unique = sentences.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), sentences.len());
    }
}

#[test]
fn a_sentence_has_two_words_and_is_not_a_word_again() {
    let lexicon = japanese_lexicon();
    // 日本語 is a word; 日本 + 語 would be the same text and is left out.
    let found = lookup(&lexicon, "nihongo");
    let sentences = japanese(&found, Category::Sentence);
    assert!(!sentences.is_empty());
    for sentence in sentences {
        assert!(sentence.segments.len() >= 2);
        assert_ne!(sentence.text, "日本語");
    }
    // One kana cannot be a sentence.
    assert!(texts(&lookup(&lexicon, "ka"), Category::Sentence).is_empty());
    // Kana without any word are not repeated as a sentence.
    assert!(texts(&lookup(&lexicon, "nyanya"), Category::Sentence).is_empty());
    // A word next to kana that are not in the dictionary still makes one.
    let found = lookup(&lexicon, "nekonya");
    let sentence = japanese(&found, Category::Sentence)[0];
    assert_eq!(sentence.text, "猫にゃ");
    assert_eq!(pieces(sentence), [(0, 4, "猫", true), (4, 3, "にゃ", true)]);
    // Start to noun 500, 猫 1000, noun to unknown 2500, an unknown kana
    // 32767, unknown to end 1500.
    assert_eq!(sentence.cost, cost(500 + 1000 + 2500 + 32767 + 1500));
}

#[test]
fn completions_are_longer_words() {
    let lexicon = japanese_lexicon();
    let found = lookup(&lexicon, "nyuuryo");
    let completions = japanese(&found, Category::Completion);
    assert_eq!(completions.len(), 1);
    assert_eq!(completions[0].text, "入力");
    assert_eq!(completions[0].key, "にゅうりょく");
    assert_eq!(completions[0].consumed, 7);
    assert_eq!(completions[0].cost, cost(500 + 1200 + 800));

    // Best first, and one kana is too short by default.
    assert_eq!(
        texts(&lookup(&lexicon, "niho"), Category::Completion),
        ["日本", "日本語", "二本"]
    );
    assert!(texts(&lookup(&lexicon, "ni"), Category::Completion).is_empty());
    let eager = Config {
        japanese_completion_min: 1,
        ..Config::default()
    };
    assert_eq!(
        texts(&lexicon.candidates("ni", &eager), Category::Completion),
        ["日本", "日本語", "入力", "乳", "二本"]
    );
    let two = Config {
        completion_limit: 2,
        ..eager
    };
    assert_eq!(
        texts(&lexicon.candidates("ni", &two), Category::Completion).len(),
        2
    );
    // The second reading of `nn` is completed too.
    assert_eq!(
        texts(&lookup(&lexicon, "konni"), Category::Completion),
        ["こんにちは", "今日"]
    );
}

/// The candidates that are not Japanese.
fn others(found: &[Candidate]) -> Vec<Candidate> {
    found
        .iter()
        .filter(|c| c.reading != Some(Reading::Japanese))
        .cloned()
        .collect()
}

#[test]
fn an_unfinished_syllable_keeps_the_candidates() {
    let lexicon = japanese_lexicon();
    // `nyuur` is にゅう and an `r`; the り of にゅうりょく is typed `ri`.
    let found = lookup(&lexicon, "nyuur");
    let completions = japanese(&found, Category::Completion);
    assert_eq!(completions.len(), 1);
    assert_eq!(completions[0].text, "入力");
    assert_eq!(completions[0].key, "にゅうりょく");
    assert_eq!(completions[0].consumed, 5);
    assert_eq!(completions[0].cost, cost(500 + 1200 + 800));

    // The kana that were read are written as they are on their own, and
    // tell how many letters they cover.
    assert_eq!(texts(&found, Category::Prefix), ["乳", "にゅう", "ニュウ"]);
    let prefixes = japanese(&found, Category::Prefix);
    for prefix in &prefixes {
        assert_eq!(prefix.key, "nyuu");
        assert_eq!(prefix.consumed, 4);
        assert!(prefix.segments.is_empty());
    }
    assert_eq!(prefixes[0].cost, cost(500 + 4000 + 800));
    assert_eq!(prefixes[1].cost, u64::from(MAX_COST));
    assert_eq!(prefixes[2].cost, u64::from(MAX_COST));
    assert!(texts(&found, Category::Exact).is_empty());
    assert!(texts(&found, Category::Sentence).is_empty());
    // The other readings are what they are without Japanese.
    assert_eq!(others(&found), lookup(&fixture_lexicon(), "nyuur"));
    assert_eq!(lookup(&lexicon, "NyuuR"), found);

    // Only a word that goes on with a kana of the last letters completes
    // the input: と of 東京都 is typed `to`, え of 東京駅 is not.
    let found = lookup(&lexicon, "toukyout");
    assert_eq!(texts(&found, Category::Completion), ["東京都"]);
    assert_eq!(japanese(&found, Category::Completion)[0].consumed, 8);
    let found = lookup(&lexicon, "toukyouk");
    assert!(texts(&found, Category::Completion).is_empty());
    assert_eq!(
        texts(&found, Category::Prefix),
        ["東京", "塔今日", "とうきょう", "トウキョウ"]
    );
    assert_eq!(
        texts(&lookup(&lexicon, "toukyoue"), Category::Completion),
        ["東京駅"]
    );
}

#[test]
fn every_spelling_of_the_next_kana_counts() {
    let lexicon = japanese_lexicon();
    let completions = |input: &str| -> Vec<String> {
        texts(&lookup(&lexicon, input), Category::Completion)
            .into_iter()
            .map(str::to_owned)
            .collect()
    };
    // し is `si` and `shi`, しゃ is `sya` and `sha`.
    assert_eq!(completions("kyous"), ["教室", "強者"]);
    assert_eq!(completions("kyoush"), ["教室", "強者"]);
    assert_eq!(completions("kyousy"), ["強者"]);
    // ふ is `hu` and `fu`.
    assert_eq!(completions("kyouh"), ["恐怖"]);
    assert_eq!(completions("kyouf"), ["恐怖"]);
    // じゃ is `ja`, `zya` and `jya`.
    for input in ["kyouj", "kyouz", "kyoujy", "kyouzy"] {
        assert_eq!(completions(input), ["強弱"], "{input}");
    }
    // No word goes on with た行 or ま行.
    assert!(completions("kyout").is_empty());
    assert!(completions("kyoum").is_empty());
    for input in ["kyous", "kyoush", "kyousy", "kyouh", "kyouzy", "kyout"] {
        let found = lookup(&lexicon, input);
        assert_eq!(
            texts(&found, Category::Prefix),
            ["今日", "きょう", "キョウ"],
            "{input}"
        );
        for candidate in &found {
            if candidate.reading != Some(Reading::Japanese) {
                continue;
            }
            let covered = match candidate.category {
                Category::Prefix => 4,
                _ => input.len(),
            };
            assert_eq!(candidate.consumed, covered, "{input}");
        }
    }
}

#[test]
fn a_small_tsu_may_come_before_the_next_kana() {
    let lexicon = japanese_lexicon();
    // が and `kk`: a small tsu, and こ of がっこう is typed `ko`.
    let found = lookup(&lexicon, "gakk");
    assert_eq!(texts(&found, Category::Completion), ["学校"]);
    assert_eq!(japanese(&found, Category::Completion)[0].consumed, 4);
    // The small tsu is part of what is still being typed: the kana before
    // it are が.
    assert_eq!(texts(&found, Category::Prefix), ["が", "ガ"]);
    for prefix in japanese(&found, Category::Prefix) {
        assert_eq!(prefix.key, "ga");
        assert_eq!(prefix.consumed, 2);
    }
    // Nothing before the doubled consonant: no Japanese.
    for input in ["kk", "kkk", "tts", "ssh"] {
        let found = lookup(&lexicon, input);
        assert!(
            found.iter().all(|c| c.reading != Some(Reading::Japanese)),
            "{input}"
        );
    }
    // One kana is too short to be completed, with or without the letter
    // after it.
    let found = lookup(&lexicon, "gak");
    assert!(texts(&found, Category::Completion).is_empty());
    assert_eq!(texts(&found, Category::Prefix), ["が", "ガ"]);
    // が and a `k`: the `k` begins く, or it is doubled for a small tsu.
    let eager = Config {
        japanese_completion_min: 1,
        ..Config::default()
    };
    assert_eq!(
        texts(&lexicon.candidates("gak", &eager), Category::Completion),
        ["学校", "学"]
    );
    assert!(texts(&lexicon.candidates("gat", &eager), Category::Completion).is_empty());
}

#[test]
fn a_last_n_also_begins_the_na_row() {
    let lexicon = japanese_lexicon();
    // `kon` is こん; the `n` may also become な, に, ぬ, ね or の.
    let found = lookup(&lexicon, "kon");
    assert_eq!(texts(&found, Category::Exact), ["紺", "こん", "コン"]);
    assert_eq!(
        texts(&found, Category::Completion),
        ["こんにちは", "この", "来ない", "今日"]
    );
    let completions = japanese(&found, Category::Completion);
    assert_eq!(completions[1].key, "この");
    assert_eq!(completions[1].consumed, 3);
    assert_eq!(completions[1].cost, cost(900 + 400 + 1500));
    assert!(texts(&found, Category::Prefix).is_empty());

    // Words of な行 take at most half of the places, so 来ない gives way
    // to 今日 although it costs less.
    for (limit, expected) in [
        (4, vec!["こんにちは", "この", "来ない", "今日"]),
        (3, vec!["こんにちは", "この", "今日"]),
        (2, vec!["こんにちは", "この"]),
        (1, vec!["こんにちは"]),
    ] {
        let config = Config {
            completion_limit: limit,
            ..Config::default()
        };
        assert_eq!(
            texts(&lexicon.candidates("kon", &config), Category::Completion),
            expected,
            "{limit}"
        );
    }

    // `nn` is ん and nothing else.
    assert_eq!(
        texts(&lookup(&lexicon, "konn"), Category::Completion),
        ["こんにちは", "今日"]
    );
    // An `n` with nothing before it is not completed.
    let found = lookup(&lexicon, "n");
    assert_eq!(texts(&found, Category::Exact), ["ん", "ン"]);
    assert!(texts(&found, Category::Completion).is_empty());
    // に and an `n`: one kana before it, so ん makes two.
    assert_eq!(
        texts(&lookup(&lexicon, "nihon"), Category::Completion),
        ["日本語"]
    );

    // `nn` and then `y`: や行 by the rule, にゃ行 at the cost of the other
    // way to read `nn`.
    let found = lookup(&lexicon, "shinny");
    assert_eq!(texts(&found, Category::Completion), ["親友", "侵入"]);
    let completions = japanese(&found, Category::Completion);
    assert_eq!(completions[0].cost, cost(500 + 1500 + 800));
    assert_eq!(completions[1].cost, cost(500 + 1400 + 800 + 3000));
    assert_eq!(texts(&found, Category::Prefix), ["新", "しん", "シン"]);
    assert_eq!(japanese(&found, Category::Prefix)[0].consumed, 5);
}

#[test]
fn the_number_of_prefix_candidates_can_be_set() {
    let lexicon = japanese_lexicon();
    // By default four places for words and the sentence, two for the kana;
    // わたし is a word already.
    let found = lookup(&lexicon, "watashih");
    assert_eq!(
        texts(&found, Category::Prefix),
        ["私", "わたし", "渡し", "わた市", "ワタシ"]
    );
    // Each one is what `watashi` gives on its own, at the same cost.
    let alone = lookup(&lexicon, "watashi");
    for prefix in japanese(&found, Category::Prefix) {
        assert_eq!(prefix.key, "watashi");
        assert_eq!(prefix.consumed, 7);
        assert!(
            prefix.text == "ワタシ"
                || alone.iter().any(|c| {
                    c.reading == Some(Reading::Japanese)
                        && c.text == prefix.text
                        && c.cost == prefix.cost
                }),
            "{}",
            prefix.text
        );
    }

    for (limit, expected) in [
        (5, vec!["私", "わたし", "渡し", "ワタシ"]),
        (4, vec!["私", "わたし", "ワタシ"]),
        (3, vec!["私", "わたし", "ワタシ"]),
        (2, vec!["わたし", "ワタシ"]),
        (1, vec!["わたし"]),
        (0, vec![]),
    ] {
        let config = Config {
            japanese_prefix_limit: limit,
            ..Config::default()
        };
        let found = lexicon.candidates("watashih", &config);
        assert_eq!(texts(&found, Category::Prefix), expected, "{limit}");
        assert_eq!(others(&found), lookup(&fixture_lexicon(), "watashih"));
    }
    // With three places the word わたし has no room; the kana take its place.
    let config = Config {
        japanese_prefix_limit: 3,
        ..Config::default()
    };
    let found = lexicon.candidates("watashih", &config);
    assert_eq!(
        japanese(&found, Category::Prefix)[1].cost,
        u64::from(MAX_COST)
    );

    // Kana that are no word are written as the best sentence.
    let found = lookup(&lexicon, "nekogas");
    assert_eq!(
        texts(&found, Category::Prefix),
        ["猫が", "ねこが", "ネコガ"]
    );
    let prefix = japanese(&found, Category::Prefix)[0];
    let alone = lookup(&lexicon, "nekoga");
    let sentence = japanese(&alone, Category::Sentence)[0];
    assert_eq!(prefix.text, sentence.text);
    assert_eq!(prefix.cost, sentence.cost);
    assert_eq!(prefix.consumed, 6);
    assert!(prefix.segments.is_empty());
    let config = Config {
        japanese_sentences: 0,
        ..Config::default()
    };
    assert_eq!(
        texts(&lexicon.candidates("nekogas", &config), Category::Prefix),
        ["ねこが", "ネコガ"]
    );

    // Past the longest input that is looked up, the kana only.
    let config = Config {
        japanese_max_letters: 6,
        ..Config::default()
    };
    let found = lexicon.candidates("toukyout", &config);
    assert_eq!(
        texts(&found, Category::Prefix),
        ["とうきょう", "トウキョウ"]
    );
    assert!(texts(&found, Category::Completion).is_empty());
}

#[test]
fn a_number_spelled_out_is_one_word() {
    let lexicon = japanese_lexicon();
    // よん, じゅう and ろく are one number, not 4, 重 and 6. Kanji first,
    // then digits and full-width digits.
    let found = lookup(&lexicon, "yonjuuroku");
    assert_eq!(
        texts(&found, Category::Exact),
        ["四十六", "46", "４６", "よんじゅうろく", "ヨンジュウロク"]
    );
    let exact = japanese(&found, Category::Exact);
    // Start of sentence to number 1500, two digits 3000, number to end 1000.
    assert_eq!(exact[0].cost, cost(1500 + 3000 + 1000));
    assert_eq!(exact[1].cost, exact[0].cost + 1);
    assert_eq!(exact[2].cost, exact[0].cost + 2);
    assert!(exact
        .iter()
        .all(|c| c.key == "yonjuuroku" && c.consumed == 10));
    // The words one by one are a sentence far behind, in both forms.
    let sentences = japanese(&found, Category::Sentence);
    assert_eq!(sentences[0].text, "四重六");
    assert_eq!(sentences[1].text, "4重6");
    assert!(sentences[0].cost > exact[2].cost);
    // 四 and 十六 in a row are not 416.
    assert!(found.iter().all(|c| c.text != "416" && c.text != "406"));

    // Digits first when asked.
    let digits = Config {
        japanese_kanji_numbers: false,
        ..Config::default()
    };
    let found = lexicon.candidates("yonjuuroku", &digits);
    assert_eq!(
        texts(&found, Category::Exact),
        ["46", "４６", "四十六", "よんじゅうろく", "ヨンジュウロク"]
    );
    assert_eq!(texts(&found, Category::Sentence)[..2], ["4重6", "四重六"]);

    // A ten on its own is a number too; one unit is the word of the
    // dictionary, written both ways.
    assert_eq!(
        texts(&lookup(&lexicon, "juu"), Category::Exact),
        ["重", "十", "10", "１０", "じゅう", "ジュウ"]
    );
    assert_eq!(
        texts(&lookup(&lexicon, "yon"), Category::Exact),
        ["四", "4", "４", "よん", "ヨン"]
    );
    // Words without a number are what they were.
    assert_eq!(
        texts(&lookup(&lexicon, "nihongo"), Category::Exact),
        ["日本語", "にほんご", "ニホンゴ"]
    );
}

#[test]
fn a_number_takes_a_counter() {
    let lexicon = japanese_lexicon();
    let found = lookup(&lexicon, "yonjuurokumai");
    let sentences = japanese(&found, Category::Sentence);
    assert_eq!(sentences[0].text, "四十六枚");
    assert_eq!(
        pieces(sentences[0]),
        [(0, 10, "四十六", true), (10, 3, "枚", true)]
    );
    // Number 3000, number to noun 800, 枚 1500, noun to end 800.
    assert_eq!(sentences[0].cost, cost(1500 + 3000 + 800 + 1500 + 800));
    // The same path in digits comes right after it.
    assert_eq!(sentences[1].text, "46枚");
    assert_eq!(
        pieces(sentences[1]),
        [(0, 10, "46", true), (10, 3, "枚", true)]
    );
    assert_eq!(sentences[1].cost, sentences[0].cost + 1);
    assert_eq!(
        texts(&lookup(&lexicon, "rokujuuyonmai"), Category::Sentence)[..2],
        ["六十四枚", "64枚"]
    );
    assert_eq!(
        texts(&lookup(&lexicon, "juunen"), Category::Sentence),
        ["重年", "十年", "10年"]
    );

    // The two ways to write a path both count as sentences.
    for (limit, expected) in [(1, vec!["四十六枚"]), (2, vec!["四十六枚", "46枚"])] {
        let config = Config {
            japanese_sentences: limit,
            ..Config::default()
        };
        assert_eq!(
            texts(
                &lexicon.candidates("yonjuurokumai", &config),
                Category::Sentence
            ),
            expected
        );
    }
    let digits = Config {
        japanese_kanji_numbers: false,
        ..Config::default()
    };
    assert_eq!(
        texts(
            &lexicon.candidates("yonjuurokumai", &digits),
            Category::Sentence
        )[..2],
        ["46枚", "四十六枚"]
    );

    // `sennen` is せんえん by the rule; read the other way it is 千 and 年,
    // at the cost of that reading.
    let found = lookup(&lexicon, "sennen");
    let sentences = japanese(&found, Category::Sentence);
    assert_eq!(sentences[0].text, "千年");
    assert_eq!(sentences[1].text, "1000年");
    assert_eq!(
        pieces(sentences[0]),
        [(0, 3, "千", true), (3, 3, "年", true)]
    );
    assert_eq!(
        sentences[0].cost,
        cost(1500 + 5000 + 3000 + 800 + 900 + 800)
    );

    // Before an unfinished syllable the number is still there.
    assert_eq!(
        texts(&lookup(&lexicon, "yonjuurokuk"), Category::Prefix)[..3],
        ["四十六", "46", "４６"]
    );
}

#[test]
fn words_with_digits_are_written_in_kanji_too() {
    let lexicon = japanese_lexicon();
    // The dictionary has 5月 before 五月; with kanji first the two change
    // places and stay next to each other.
    let found = lookup(&lexicon, "gogatsu");
    assert_eq!(
        texts(&found, Category::Exact),
        ["五月", "5月", "ごがつ", "ゴガツ"]
    );
    let exact = japanese(&found, Category::Exact);
    assert_eq!(exact[0].cost, cost(500 + 2600 + 800));
    assert_eq!(exact[1].cost, exact[0].cost + 1);
    let found = lookup(&lexicon, "gogatsumikka");
    assert_eq!(
        texts(&found, Category::Sentence),
        ["五月三日", "5月3日", "五月3日"]
    );

    let digits = Config {
        japanese_kanji_numbers: false,
        ..Config::default()
    };
    assert_eq!(
        texts(&lexicon.candidates("gogatsu", &digits), Category::Exact),
        ["5月", "五月", "ごがつ", "ゴガツ"]
    );
    assert_eq!(
        texts(
            &lexicon.candidates("gogatsumikka", &digits),
            Category::Sentence
        ),
        ["5月3日", "五月三日", "五月3日"]
    );

    // Digits that are in the reading stay digits.
    let japanese = fixture_japanese();
    let written: Vec<String> = japanese
        .convert("46まい", 4, &Config::default())
        .into_iter()
        .map(|c| c.text)
        .collect();
    assert_eq!(written[0], "46枚");
    assert!(written.iter().all(|text| !text.contains('四')));
    // Kana are written both ways, here too.
    let written: Vec<String> = japanese
        .convert("よんじゅうろくまい", 2, &Config::default())
        .into_iter()
        .map(|c| c.text)
        .collect();
    assert_eq!(written, ["四十六枚", "46枚"]);
}

#[test]
fn a_short_input_gets_words_and_kana_only() {
    let lexicon = japanese_lexicon();
    let found = lookup(&lexicon, "ka");
    assert_eq!(texts(&found, Category::Exact), ["蚊", "か", "カ"]);
    assert_eq!(
        found
            .iter()
            .filter(|c| c.reading == Some(Reading::Japanese))
            .count(),
        3
    );
    // As a sentence of its own a particle costs more than a noun.
    let exact = japanese(&found, Category::Exact);
    assert_eq!(exact[0].cost, cost(500 + 3500 + 800));
    assert_eq!(exact[1].cost, cost(3000 + 400 + 2500));
}

#[test]
fn penalties_at_the_ends_can_be_turned_on() {
    let lexicon = japanese_lexicon();
    let config = Config {
        japanese_end_penalties: true,
        ..Config::default()
    };
    // The particle は gets 3000 at the start of a sentence, a noun nothing.
    let plain = lookup(&lexicon, "ha");
    let penalised = lexicon.candidates("ha", &config);
    let of = |found: &[Candidate], text: &str| {
        found
            .iter()
            .find(|c| c.reading == Some(Reading::Japanese) && c.text == text)
            .map(|c| c.cost)
            .unwrap()
    };
    assert_eq!(of(&plain, "は"), cost(3000 + 200 + 2500));
    assert_eq!(of(&penalised, "は"), cost(3000 + 200 + 2500 + 3000));
    assert_eq!(of(&penalised, "歯"), of(&plain, "歯"));
    // The adverb 今 gets 300 at the end.
    assert_eq!(of(&lookup(&lexicon, "ima"), "今"), cost(900 + 900 + 1500));
    assert_eq!(
        of(&lexicon.candidates("ima", &config), "今"),
        cost(900 + 900 + 1500 + 300)
    );
    // Only the first and the last word of a sentence are touched.
    let sentence = |config: &Config| {
        lexicon
            .candidates("nekogasukidesu", config)
            .into_iter()
            .find(|c| c.category == Category::Sentence && c.reading == Some(Reading::Japanese))
            .unwrap()
    };
    assert_eq!(sentence(&config), sentence(&Config::default()));
}

#[test]
fn a_long_input_only_gets_its_kana() {
    let lexicon = japanese_lexicon();
    let config = Config {
        japanese_max_letters: 6,
        ..Config::default()
    };
    let found = lexicon.candidates("nihongo", &config);
    assert_eq!(texts(&found, Category::Exact), ["にほんご", "ニホンゴ"]);
    assert!(texts(&found, Category::Sentence).is_empty());
    assert!(texts(&found, Category::Completion).is_empty());
    let found = lexicon.candidates("nihon", &config);
    assert_eq!(texts(&found, Category::Exact)[0], "日本");

    let long = "nekoga".repeat(3000);
    let found = lookup(&lexicon, &long);
    let exact = texts(&found, Category::Exact);
    assert_eq!(exact, ["ねこが".repeat(3000), "ネコガ".repeat(3000)]);
    assert!(texts(&found, Category::Sentence).is_empty());
}

#[test]
fn japanese_keeps_its_own_character_forms() {
    let lexicon = japanese_lexicon();
    // The tables for Chinese would turn 着 into 著 and 乾 into 干.
    assert_eq!(lexicon.to_hong_kong("着物"), "著物");
    assert_eq!(lexicon.to_simplified("乾杯"), "干杯");

    for (input, text) in [("kimono", "着物"), ("kanpai", "乾杯")] {
        let found = lookup(&lexicon, input);
        let word = japanese(&found, Category::Exact)[0];
        assert_eq!(word.text, text);
        assert_eq!(lexicon.candidate_to_hong_kong(word), text);
        assert_eq!(lexicon.candidate_to_simplified(word), text);
    }
    let found = lookup(&lexicon, "kimonotokanpai");
    for candidate in found
        .iter()
        .filter(|c| c.reading == Some(Reading::Japanese))
    {
        assert_eq!(lexicon.candidate_to_hong_kong(candidate), candidate.text);
        assert_eq!(lexicon.candidate_to_simplified(candidate), candidate.text);
    }
    assert!(!Reading::Japanese.is_chinese());

    // Chinese candidates are converted, also piece by piece in a sentence
    // that mixes readings, where English stays as it is.
    let found = lookup(&lexicon, "input");
    let chinese = found
        .iter()
        .find(|c| c.reading == Some(Reading::EnglishZh))
        .unwrap();
    assert_eq!(chinese.text, "輸入");
    assert_eq!(lexicon.candidate_to_simplified(chinese), "输入");
    let english = found
        .iter()
        .find(|c| c.reading == Some(Reading::English))
        .unwrap();
    assert_eq!(lexicon.candidate_to_simplified(english), "input");
    for input in ["hihou", "hiinput", "neihouhqi", "inputhi"] {
        for candidate in lookup(&lexicon, input) {
            if candidate.reading == Some(Reading::Japanese) {
                continue;
            }
            let all_chinese = match candidate.reading {
                Some(reading) => reading.is_chinese(),
                None => candidate.segments.iter().all(|s| s.reading.is_chinese()),
            };
            let simplified = lexicon.candidate_to_simplified(&candidate);
            if all_chinese {
                assert_eq!(simplified, lexicon.to_simplified(&candidate.text));
            }
            let none_chinese = match candidate.reading {
                Some(reading) => !reading.is_chinese(),
                None => !candidate.segments.iter().any(|s| s.reading.is_chinese()),
            };
            if none_chinese {
                assert_eq!(simplified, candidate.text);
            }
        }
    }
}

#[test]
fn kana_can_be_converted_directly() {
    let japanese = fixture_japanese();
    let config = Config::default();
    let found = japanese.convert("ねこがすきです", 3, &config);
    assert_eq!(found.len(), 3);
    assert_eq!(found[0].text, "猫が好きです");
    assert_eq!(found[0].cost, cost(6850));
    assert_eq!(found[0].category, Category::Sentence);
    assert_eq!(found[0].reading, Some(Reading::Japanese));
    // Segments count bytes of the kana.
    assert_eq!(
        pieces(&found[0]),
        [
            (0, 6, "猫", true),
            (6, 3, "が", false),
            (9, 6, "好き", true),
            (15, 6, "です", false)
        ]
    );
    // A single word is a result too.
    let found = japanese.convert("とうきょう", 1, &config);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].text, "東京");
    assert_eq!(found[0].segments.len(), 1);

    // A digit is a number that costs 3000: start to number 1500, number
    // to noun 800, 時 1500, noun to end 800.
    let found = japanese.convert("3じ", 1, &config);
    assert_eq!(found[0].text, "3時");
    assert_eq!(found[0].cost, cost(1500 + 3000 + 800 + 1500 + 800));
    // Latin letters and katakana that are not words stay together as one
    // piece that costs 16383, other characters stand alone at 32767.
    let found = japanese.convert("abcが", 1, &config);
    assert_eq!(found[0].text, "abcが");
    assert_eq!(pieces(&found[0])[0], (0, 3, "abc", true));
    assert_eq!(found[0].cost, cost(2000 + 16383 + 1500 + 150 + 2500));
    let found = japanese.convert("ピカチュウが", 1, &config);
    assert_eq!(pieces(&found[0])[0], (0, 15, "ピカチュウ", true));
    let found = japanese.convert("！", 1, &config);
    assert_eq!(found[0].text, "！");
    assert_eq!(found[0].cost, cost(2000 + 32767 + 1500));

    assert!(japanese.convert("", 3, &config).is_empty());
    assert!(japanese.convert("ねこ", 0, &config).is_empty());
}

#[test]
fn words_are_stored_and_found_by_reading() {
    let japanese = fixture_japanese();
    let words = japanese.words();
    assert_eq!(words.pos_count(), 9);
    assert_eq!(words.key_count(), 62);
    assert_eq!(words.entry_count(), 81);

    let found = words.get("わたし");
    let list: Vec<(&str, u16, u16, u16)> = found
        .iter()
        .map(|w| (w.text.as_str(), w.left_id, w.right_id, w.cost))
        .collect();
    assert_eq!(
        list,
        [
            ("私", 1, 1, 300),
            ("わたし", 1, 1, 2500),
            ("渡し", 1, 1, 4000)
        ]
    );
    assert_eq!(words.get("にほん")[1].left_id, 7);
    assert_eq!(words.get("にほん")[1].right_id, 1);
    assert!(words.get("わた").is_empty());
    assert!(words.get("").is_empty());

    // Longer readings, the one with the cheapest word first.
    let longer: Vec<String> = words
        .completions("に", 10)
        .into_iter()
        .map(|(reading, _)| reading)
        .collect();
    assert_eq!(longer, ["にほん", "にほんご", "にゅうりょく", "にゅう"]);
    assert_eq!(words.completions("に", 2).len(), 2);
    assert!(words.completions("にほんご", 10).is_empty());

    let mut keys = Vec::new();
    words.for_each_key(|key| keys.push(String::from_utf8(key.to_vec()).unwrap()));
    assert_eq!(keys.len(), 62);
    assert!(keys.windows(2).all(|pair| pair[0] < pair[1]));
}

#[test]
fn text_that_is_the_reading_is_not_stored() {
    let build = |text: &str| {
        let mut builder = JapaneseWordsBuilder::new(4);
        builder.add("ねこ", 1, 2, 700, text).unwrap();
        builder.build().unwrap()
    };
    let hiragana = build("ねこ");
    let katakana = build("ネコ");
    let kanji = build("猫");
    assert_eq!(hiragana.len(), katakana.len());
    assert_eq!(kanji.len(), hiragana.len() + "猫".len());
    let contains =
        |bytes: &[u8], text: &str| bytes.windows(text.len()).any(|w| w == text.as_bytes());
    assert!(!contains(&katakana, "ネコ"));
    assert!(contains(&kanji, "猫"));
    for (bytes, text) in [(hiragana, "ねこ"), (katakana, "ネコ"), (kanji, "猫")] {
        let words = JapaneseWords::from_bytes(bytes).unwrap();
        let found = words.get("ねこ");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].text, text);
        assert_eq!(
            (found[0].left_id, found[0].right_id, found[0].cost),
            (1, 2, 700)
        );
    }
}

#[test]
fn the_word_builder_checks_its_input() {
    let mut builder = JapaneseWordsBuilder::new(4);
    assert!(matches!(
        builder.add("", 1, 1, 0, "x"),
        Err(DictError::InvalidEntry(_))
    ));
    assert!(matches!(
        builder.add("ね", 1, 1, 0, ""),
        Err(DictError::InvalidEntry(_))
    ));
    assert!(matches!(
        builder.add("ね", 4, 1, 0, "x"),
        Err(DictError::InvalidEntry(_))
    ));
    assert!(matches!(
        builder.add("ね", 1, 4, 0, "x"),
        Err(DictError::InvalidEntry(_))
    ));
    assert!(matches!(
        builder.add(&"ね".repeat(86), 1, 1, 0, "x"),
        Err(DictError::InvalidEntry(_))
    ));
    // The same word twice keeps the lower cost.
    builder.add("ね", 1, 1, 900, "根").unwrap();
    builder.add("ね", 1, 1, 500, "根").unwrap();
    builder.add("ね", 1, 1, 700, "根").unwrap();
    builder.add("ね", 2, 1, 100, "根").unwrap();
    assert_eq!(builder.key_count(), 1);
    assert_eq!(builder.entry_count(), 2);
    let words = JapaneseWords::from_bytes(builder.build().unwrap()).unwrap();
    let costs: Vec<(u16, u16)> = words
        .get("ね")
        .iter()
        .map(|w| (w.left_id, w.cost))
        .collect();
    assert_eq!(costs, [(2, 100), (1, 500)]);
    // An empty dictionary is a valid file.
    let empty = JapaneseWords::from_bytes(JapaneseWordsBuilder::new(1).build().unwrap()).unwrap();
    assert_eq!(empty.key_count(), 0);
    assert!(empty.get("ね").is_empty());
    assert!(matches!(
        JapaneseWordsBuilder::new(0).build(),
        Err(DictError::InvalidEntry(_))
    ));
}

#[test]
fn connection_data_answers_by_id() {
    let japanese = fixture_japanese();
    let connection = japanese.connection();
    assert_eq!(connection.pos_count(), 9);
    assert_eq!(connection.unknown_id(), 6);
    assert_eq!(connection.number_id(), 7);
    // Row = right id of the previous word, column = left id of the next.
    assert_eq!(connection.cost(0, 0), 0);
    assert_eq!(connection.cost(0, 2), 3000);
    assert_eq!(connection.cost(2, 0), 2500);
    assert_eq!(connection.cost(1, 2), 300);
    assert_eq!(connection.cost(2, 1), 600);
    assert_eq!(connection.cost(8, 3), 600);
    assert_eq!(connection.cost(9, 1), u16::MAX);
    assert_eq!(connection.cost(1, 9), u16::MAX);

    // A phrase starts before a content word, not before a particle, and
    // not between a noun and a verb.
    assert!(connection.is_phrase_start(2, 1));
    assert!(!connection.is_phrase_start(1, 2));
    assert!(!connection.is_phrase_start(1, 3));
    assert!(connection.is_phrase_start(2, 3));
    assert!(connection.is_phrase_start(0, 2));
    assert!(connection.is_phrase_start(1, 0));
    assert!(connection.is_phrase_start(40, 1));

    assert_eq!(connection.start_penalty(2), 3000);
    assert_eq!(connection.start_penalty(1), 0);
    assert_eq!(connection.end_penalty(8), 300);
    assert_eq!(connection.end_penalty(99), 0);
}

#[test]
fn the_connection_builder_checks_its_input() {
    assert!(JapaneseConnectionBuilder::new(0).is_err());
    let mut builder = JapaneseConnectionBuilder::new(3).unwrap();
    assert!(builder.cost(3, 0, 1).is_err());
    assert!(builder.cost(0, 3, 1).is_err());
    assert!(builder.special_ids(3, 0).is_err());
    assert!(builder.classes(3, 0, 0).is_err());
    assert!(builder.penalties(3, 0, 0).is_err());
    assert!(builder.phrase_starts(Vec::new()).is_err());
    assert!(builder
        .phrase_starts(vec![vec![true, false], vec![true]])
        .is_err());
    builder.cost(1, 2, 77).unwrap();
    builder.special_ids(1, 2).unwrap();
    builder.classes(1, 1, 0).unwrap();
    builder
        .phrase_starts(vec![vec![true, true], vec![false, true]])
        .unwrap();
    let connection = JapaneseConnection::from_bytes(builder.build().unwrap()).unwrap();
    assert_eq!(connection.cost(1, 2), 77);
    assert_eq!(connection.cost(2, 1), 0);
    assert!(!connection.is_phrase_start(1, 0));
    assert!(connection.is_phrase_start(0, 0));

    // A class that the phrase table does not have is refused.
    let mut builder = JapaneseConnectionBuilder::new(3).unwrap();
    builder.classes(1, 5, 0).unwrap();
    assert!(matches!(builder.build(), Err(DictError::InvalidEntry(_))));
}

#[test]
fn damaged_files_are_refused() {
    let (words, connection) = japanese_files();

    for file in [&words, &connection] {
        // Truncated, wrong magic, unknown version, one flipped byte.
        assert!(matches!(
            JapaneseWords::from_bytes(file[..20].to_vec()),
            Err(DictError::TooShort)
        ));
        assert!(matches!(
            JapaneseConnection::from_bytes(Vec::new()),
            Err(DictError::TooShort)
        ));
        let mut bad = file.clone();
        bad[0] ^= 0xff;
        assert!(matches!(
            JapaneseWords::from_bytes(bad.clone()),
            Err(DictError::BadMagic)
        ));
        assert!(matches!(
            JapaneseConnection::from_bytes(bad),
            Err(DictError::BadMagic)
        ));
    }
    let open_words = |bytes: Vec<u8>| JapaneseWords::from_bytes(bytes).map(|_| ());
    let open_connection = |bytes: Vec<u8>| JapaneseConnection::from_bytes(bytes).map(|_| ());
    type Open<'a> = &'a dyn Fn(Vec<u8>) -> Result<(), DictError>;
    let cases: [(&Vec<u8>, Open<'_>); 2] = [(&words, &open_words), (&connection, &open_connection)];
    for (file, open) in cases {
        open(file.clone()).unwrap();
        let mut version = file.clone();
        version[8] = 9;
        assert!(matches!(
            open(version),
            Err(DictError::UnsupportedVersion(9))
        ));
        let mut cut = file.clone();
        cut.pop();
        assert!(matches!(open(cut), Err(DictError::Corrupt(_))));
        let mut longer = file.clone();
        longer.push(0);
        assert!(matches!(open(longer), Err(DictError::Corrupt(_))));
        for at in [64, file.len() / 2, file.len() - 1] {
            let mut flipped = file.clone();
            flipped[at] ^= 0x01;
            assert!(
                matches!(open(flipped), Err(DictError::ChecksumMismatch)),
                "byte {at}"
            );
        }
    }
    // The two kinds of file are not taken for each other or for a
    // dictionary of another reading.
    assert!(matches!(
        JapaneseWords::from_bytes(connection.clone()),
        Err(DictError::BadMagic)
    ));
    assert!(matches!(
        JapaneseConnection::from_bytes(words.clone()),
        Err(DictError::BadMagic)
    ));
    assert!(matches!(
        Dict::from_bytes(words.clone()),
        Err(DictError::BadMagic)
    ));

    // Files with different id counts do not belong together.
    let other = JapaneseConnectionBuilder::new(5).unwrap().build().unwrap();
    assert!(matches!(
        Japanese::new(
            JapaneseWords::from_bytes(words).unwrap(),
            JapaneseConnection::from_bytes(other).unwrap()
        ),
        Err(DictError::Corrupt(_))
    ));
}

#[test]
fn the_same_input_gives_the_same_candidates() {
    let lexicon = japanese_lexicon();
    let other = japanese_lexicon();
    for input in [
        "watashihaimanihongowonyuuryokushiteru",
        "konnichiha",
        "nekogasukidesu",
        "shinnyuu",
        "nannanannananna",
    ] {
        let first = lookup(&lexicon, input);
        assert_eq!(first, lookup(&lexicon, input), "{input}");
        assert_eq!(first, lookup(&other, input), "{input}");
    }
}
