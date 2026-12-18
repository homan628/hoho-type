use std::path::{Path, PathBuf};

use hoho_core::{cost_from_weight, Dict, DictKind, Lexicon, COST_PER_NAT};
use hoho_dictc::{compile, compile_to_dir, CompileError, FREQ_TOTAL, MISSING_FREQ};

const ENGLISH_TOTAL: f64 = 145_910.0;

fn fixture_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../hoho-core/tests/fixtures/tsv")
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("dictc-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn dict(dir: &Path, kind: DictKind) -> Dict {
    let output = compile(dir).unwrap();
    let compiled = output.dicts.into_iter().find(|d| d.kind == kind).unwrap();
    Dict::from_bytes(compiled.bytes).unwrap()
}

fn fixture(kind: DictKind) -> Dict {
    dict(&fixture_dir(), kind)
}

fn entries(dict: &Dict, key: &str) -> Vec<(String, u32)> {
    dict.get(key.as_bytes())
        .map(|found| found.iter().map(|e| (e.text.to_owned(), e.cost)).collect())
        .unwrap_or_default()
}

fn texts(dict: &Dict, key: &str) -> Vec<String> {
    entries(dict, key)
        .into_iter()
        .map(|(text, _)| text)
        .collect()
}

fn freq_cost(freq: f64) -> u32 {
    cost_from_weight(freq, FREQ_TOTAL)
}

#[test]
fn every_table_becomes_a_dictionary() {
    let output = compile(&fixture_dir()).unwrap();
    let kinds: Vec<DictKind> = output.dicts.iter().map(|d| d.kind).collect();
    assert_eq!(kinds, DictKind::ALL);
    for table in &output.tables {
        assert!(table.found, "{}", table.name);
        assert!(table.rows > 0, "{}", table.name);
        assert_eq!(table.skipped, 0, "{}", table.name);
    }
    for compiled in &output.dicts {
        let dict = Dict::from_bytes(compiled.bytes.clone()).unwrap();
        assert_eq!(dict.kind(), Some(compiled.kind));
        assert_eq!(dict.key_count(), compiled.keys);
        assert_eq!(dict.entry_count(), compiled.entries);
    }
}

#[test]
fn compiling_twice_gives_the_same_bytes() {
    let first = compile(&fixture_dir()).unwrap();
    let second = compile(&fixture_dir()).unwrap();
    for (a, b) in first.dicts.iter().zip(&second.dicts) {
        assert_eq!(a.bytes, b.bytes, "{}", a.kind.name());
    }
}

#[test]
fn quick_codes_are_the_first_and_last_cangjie_letter() {
    let quick = fixture(DictKind::Quick);
    assert_eq!(
        entries(&quick, "hi"),
        [
            ("的".to_owned(), freq_cost(30000.0)),
            ("我".to_owned(), freq_cost(9000.0))
        ]
    );
    assert_eq!(texts(&quick, "of"), ["你"]);
    assert_eq!(texts(&quick, "vd"), ["好", "她"]);
    assert_eq!(texts(&quick, "mf"), ["不"]);
    // A one-letter Cangjie code is the Quick code as it is.
    assert_eq!(texts(&quick, "m"), ["一"]);
    assert_eq!(texts(&quick, "o"), ["人"]);
    assert!(quick.get(b"hqi").is_none());
}

#[test]
fn cangjie_keys_are_the_whole_code() {
    let cangjie = fixture(DictKind::Cangjie);
    assert_eq!(
        entries(&cangjie, "hqi"),
        [("我".to_owned(), freq_cost(9000.0))]
    );
    assert_eq!(texts(&cangjie, "hapi"), ["的"]);
    assert_eq!(texts(&cangjie, "o"), ["人"]);
    assert!(cangjie.get(b"hi").is_none());
}

#[test]
fn a_character_with_two_codes_is_under_both() {
    let quick = fixture(DictKind::Quick);
    let cangjie = fixture(DictKind::Cangjie);
    assert_eq!(texts(&cangjie, "mwyl"), ["面"]);
    assert_eq!(texts(&cangjie, "mwsl"), ["面"]);
    // Both codes give the same Quick code; the character is listed once.
    assert_eq!(
        entries(&quick, "ml"),
        [("面".to_owned(), freq_cost(1400.0))]
    );
}

#[test]
fn words_join_the_codes_of_their_characters() {
    let quick = fixture(DictKind::Quick);
    let cangjie = fixture(DictKind::Cangjie);
    assert_eq!(
        entries(&quick, "hion"),
        [("我們".to_owned(), freq_cost(1200.0))]
    );
    assert_eq!(texts(&cangjie, "hqioan"), ["我們"]);
    assert_eq!(texts(&quick, "jnohei"), ["輸入法"]);
    assert_eq!(texts(&cangjie, "jjomnohegi"), ["輸入法"]);
    // 面 has two codes: the word is under both, with the same weight.
    for key in ["mmwyl", "mmwsl"] {
        assert_eq!(
            entries(&cangjie, key),
            [("一面".to_owned(), freq_cost(80.5))],
            "{key}"
        );
    }
    // Both give the same Quick code.
    assert_eq!(
        entries(&quick, "mml"),
        [("一面".to_owned(), freq_cost(80.5))]
    );

    // 唔 has no code, so 唔好 is not a Quick or Cangjie word.
    for dict in [&quick, &cangjie] {
        let mut keys = Vec::new();
        dict.for_each_key(|key| keys.push(key.to_vec()));
        for key in keys {
            for entry in dict.get(&key).unwrap() {
                assert!(!entry.text.contains('唔'), "{}", entry.text);
            }
        }
    }
}

#[test]
fn text_without_a_frequency_gets_the_small_fixed_weight() {
    let quick = fixture(DictKind::Quick);
    let missing = cost_from_weight(MISSING_FREQ, FREQ_TOTAL);
    assert_eq!(entries(&quick, "oe"), [("飯".to_owned(), missing)]);
    // 食飯 is in freq.tsv even though 飯 alone is not.
    assert_eq!(
        entries(&quick, "ovoe"),
        [("食飯".to_owned(), freq_cost(90.0))]
    );
    let jyutping = fixture(DictKind::Jyutping);
    assert_eq!(entries(&jyutping, "faan"), [("飯".to_owned(), missing)]);
}

#[test]
fn sound_keys_drop_tones_and_spaces() {
    let jyutping = fixture(DictKind::Jyutping);
    assert_eq!(
        entries(&jyutping, "neihou"),
        [("你好".to_owned(), freq_cost(300.0))]
    );
    assert_eq!(texts(&jyutping, "syujapfaat"), ["輸入法"]);
    assert_eq!(texts(&jyutping, "si"), ["是", "時"]);
    assert_eq!(texts(&jyutping, "m"), ["唔"]);
    assert!(jyutping.get(b"nei5").is_none());

    let pinyin = fixture(DictKind::Pinyin);
    assert_eq!(texts(&pinyin, "nihao"), ["你好"]);
    assert_eq!(texts(&pinyin, "nv"), ["女"]);
    assert_eq!(texts(&pinyin, "zhongwen"), ["中文"]);
}

#[test]
fn a_reading_weighs_its_share_of_the_frequency() {
    let jyutping = fixture(DictKind::Jyutping);
    assert_eq!(
        entries(&jyutping, "hang"),
        [("行".to_owned(), freq_cost(1800.0 * 0.6))]
    );
    assert_eq!(
        entries(&jyutping, "hong"),
        [("行".to_owned(), freq_cost(1800.0 * 0.3))]
    );
    assert_eq!(
        entries(&jyutping, "haang"),
        [("行".to_owned(), freq_cost(1800.0 * 0.1))]
    );
    // hou2 and hou3 give the same key; their shares add up.
    let hou = entries(&jyutping, "hou");
    assert_eq!(hou.len(), 1);
    assert!(hou[0].1.abs_diff(freq_cost(4000.0)) <= 1);
    // No share means the whole frequency.
    assert_eq!(
        entries(&jyutping, "ngo"),
        [("我".to_owned(), freq_cost(9000.0))]
    );

    let pinyin = fixture(DictKind::Pinyin);
    assert_eq!(
        entries(&pinyin, "he"),
        [("和".to_owned(), freq_cost(3500.0 * 0.8))]
    );
    assert_eq!(
        entries(&pinyin, "huo"),
        [("和".to_owned(), freq_cost(3500.0 * 0.2))]
    );
}

#[test]
fn english_uses_its_own_counts() {
    let english = fixture(DictKind::English);
    assert_eq!(english.weight_total(), ENGLISH_TOTAL);
    assert_eq!(
        entries(&english, "the"),
        [("the".to_owned(), cost_from_weight(50000.0, ENGLISH_TOTAL))]
    );
    assert_eq!(texts(&english, "dont"), ["don't"]);
    assert!(english.get(b"don't").is_none());
}

#[test]
fn translations_and_emoji_keep_their_order() {
    let en2zh = fixture(DictKind::EnglishZh);
    assert_eq!(
        entries(&en2zh, "hello"),
        [
            ("你好".to_owned(), cost_from_weight(400.0, ENGLISH_TOTAL)),
            ("哈囉".to_owned(), cost_from_weight(200.0, ENGLISH_TOTAL))
        ]
    );
    // Texts may be in separate columns or separated by spaces.
    assert_eq!(texts(&en2zh, "extra"), ["額外", "多餘"]);
    assert_eq!(texts(&en2zh, "input"), ["輸入"]);
    // "-" marks a word without a translation.
    assert!(en2zh.get(b"the").is_none());

    let emoji = fixture(DictKind::Emoji);
    assert_eq!(texts(&emoji, "heart"), ["❤️", "💖"]);
    assert_eq!(texts(&emoji, "hi"), ["👋"]);
}

#[test]
fn english_keeps_the_case_of_the_word_and_keys_it_in_lower_case() {
    let dir = temp_dir("english-case");
    std::fs::write(
        dir.join("english.tsv"),
        "I\t900\nmay\t500\nMonday\t300\nMay\t200\niPhone\t100\n",
    )
    .unwrap();
    std::fs::write(dir.join("en2zh.tsv"), "monday\t星期一\nmay\t可能 五月\n").unwrap();
    let total = 2000.0;

    let english = dict(&dir, DictKind::English);
    assert_eq!(texts(&english, "monday"), ["Monday"]);
    assert_eq!(texts(&english, "iphone"), ["iPhone"]);
    assert_eq!(texts(&english, "i"), ["I"]);
    // Two spellings of one key are both kept, the more frequent first.
    assert_eq!(
        entries(&english, "may"),
        [
            ("may".to_owned(), cost_from_weight(500.0, total)),
            ("May".to_owned(), cost_from_weight(200.0, total))
        ]
    );
    assert!(english.get(b"Monday").is_none());

    // A translation finds the count of its word whatever the case.
    let en2zh = dict(&dir, DictKind::EnglishZh);
    assert_eq!(
        entries(&en2zh, "monday"),
        [("星期一".to_owned(), cost_from_weight(300.0, total))]
    );
    assert_eq!(
        entries(&en2zh, "may"),
        [
            ("可能".to_owned(), cost_from_weight(500.0, total)),
            ("五月".to_owned(), cost_from_weight(250.0, total))
        ]
    );
}

#[test]
fn a_word_with_an_apostrophe_is_typed_without_it() {
    let dir = temp_dir("english-apostrophe");
    std::fs::write(
        dir.join("english.tsv"),
        "don't\t900\nI'm\t800\nit's\t700\nits\t600\nwell\t500\nI'll\t400\nwe'll\t50\nill\t40\no'clock\t10\n",
    )
    .unwrap();
    std::fs::write(dir.join("en2zh.tsv"), "ill\t生病\nwell\t好\n").unwrap();
    let total = 4000.0;

    let english = dict(&dir, DictKind::English);
    assert_eq!(texts(&english, "dont"), ["don't"]);
    assert_eq!(texts(&english, "im"), ["I'm"]);
    assert_eq!(texts(&english, "oclock"), ["o'clock"]);
    assert!(english.get(b"don't").is_none());
    // Spellings with and without the apostrophe share a key, the more frequent first.
    assert_eq!(texts(&english, "its"), ["it's", "its"]);
    assert_eq!(texts(&english, "well"), ["well", "we'll"]);
    assert_eq!(
        entries(&english, "ill"),
        [
            ("I'll".to_owned(), cost_from_weight(400.0, total)),
            ("ill".to_owned(), cost_from_weight(40.0, total))
        ]
    );

    // A translation weighs as much as the plain word, not the contraction.
    let en2zh = dict(&dir, DictKind::EnglishZh);
    assert_eq!(
        entries(&en2zh, "ill"),
        [("生病".to_owned(), cost_from_weight(40.0, total))]
    );
    assert_eq!(
        entries(&en2zh, "well"),
        [("好".to_owned(), cost_from_weight(500.0, total))]
    );
}

#[test]
fn conversion_tables_are_keyed_by_the_source_text() {
    let t2s = fixture(DictKind::T2s);
    assert_eq!(texts(&t2s, "輸"), ["输"]);
    assert_eq!(texts(&t2s, "乾淨"), ["干净"]);
    let t2hk = fixture(DictKind::T2hk);
    assert_eq!(texts(&t2hk, "裡"), ["裏"]);
}

#[test]
fn continuations_come_from_the_word_frequencies() {
    let output = compile(&fixture_dir()).unwrap();
    let compiled = output
        .dicts
        .iter()
        .find(|d| d.kind == DictKind::Continuation)
        .unwrap();
    let next = Dict::from_bytes(compiled.bytes.clone()).unwrap();
    // The rests of the words a beginning begins, surest first, each with
    // how sure that guess is.
    let rests = |start: &str| -> Vec<(String, f64)> {
        entries(&next, start)
            .into_iter()
            .map(|(rest, cost)| (rest, (-f64::from(cost) / f64::from(COST_PER_NAT)).exp()))
            .collect()
    };
    // 香港 900 over 香 seen at least as often as the words it begins.
    let found = rests("香");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].0, "港");
    assert!((found[0].1 - 900.0 / 901.0).abs() < 1e-3, "{}", found[0].1);
    // A single character: its own count, which counts it inside words.
    let found = rests("今");
    assert_eq!(found[0].0, "天");
    assert!((found[0].1 - 500.0 / 701.0).abs() < 1e-3, "{}", found[0].1);
    // Several words: 輸 begins 輸入 120 and 輸入法 60, out of 200.
    let found = rests("輸");
    let texts: Vec<&str> = found.iter().map(|(r, _)| r.as_str()).collect();
    assert_eq!(texts, ["入", "入法"]);
    assert!((found[1].1 - 60.0 / 201.0).abs() < 1e-3, "{}", found[1].1);
    // A longer beginning: as a word and as the start of longer ones.
    let found = rests("輸入");
    assert_eq!(found[0].0, "法");
    assert!((found[0].1 - 60.0 / 181.0).abs() < 1e-3, "{}", found[0].1);
    // A word that begins nothing, and an unsure guess, are left out.
    assert!(entries(&next, "香港").is_empty());
    assert!(entries(&next, "的").is_empty());
}

#[test]
fn malformed_rows_are_skipped_and_counted() {
    let dir = temp_dir("malformed");
    std::fs::write(
        dir.join("cangjie.tsv"),
        "\u{feff}# comment\r\n\
         我\thqi\r\n\
         \r\n\
         你\tonf\textra column\n\
         好\n\
         她\tvp1\n\
         香港\thda\n\
         的\thapiab\n\
         是\tAMYO\n\
         # another comment\n\
         人\to\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("freq.tsv"),
        "我\t9000\n你\tmany\n人\t-5\n好\n我\t100\n人\t6000\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("jyutping.tsv"),
        "我\tngo5\n你\tnei5\thalf\n好\thou-2\n\t\n人\tjan4\t0.5\n人\t5\n",
    )
    .unwrap();

    let output = compile(&dir).unwrap();
    let report = |name: &str| output.tables.iter().find(|t| t.name == name).unwrap();
    let cangjie = report("cangjie.tsv");
    // Line 9 is skipped because codes are lower case.
    assert_eq!((cangjie.rows, cangjie.skipped), (8, 5));
    assert_eq!(cangjie.skipped_lines, [5, 6, 7, 8, 9]);
    let freq = report("freq.tsv");
    assert_eq!((freq.rows, freq.skipped), (6, 3));
    let jyutping = report("jyutping.tsv");
    assert_eq!((jyutping.rows, jyutping.skipped), (5, 3));
    assert!(!report("pinyin.tsv").found);
    assert!(!report("english.tsv").found);

    let kinds: Vec<DictKind> = output.dicts.iter().map(|d| d.kind).collect();
    assert_eq!(
        kinds,
        [DictKind::Quick, DictKind::Cangjie, DictKind::Jyutping]
    );

    let cangjie = dict(&dir, DictKind::Cangjie);
    assert_eq!(cangjie.key_count(), 3);
    // A repeated row in freq.tsv keeps the larger number.
    assert_eq!(
        entries(&cangjie, "hqi"),
        [("我".to_owned(), freq_cost(9000.0))]
    );
    assert_eq!(
        entries(&cangjie, "o"),
        [("人".to_owned(), freq_cost(6000.0))]
    );
    let jyutping = dict(&dir, DictKind::Jyutping);
    assert_eq!(
        entries(&jyutping, "jan"),
        [("人".to_owned(), freq_cost(3000.0))]
    );
}

#[test]
fn a_directory_without_tables_is_an_error() {
    let dir = temp_dir("empty");
    assert!(matches!(compile(&dir), Err(CompileError::NoTables(_))));
    let missing = dir.join("nowhere");
    assert!(matches!(compile(&missing), Err(CompileError::NoTables(_))));

    std::fs::write(dir.join("cangjie.tsv"), [0xff, 0xfe, 0x00]).unwrap();
    assert!(matches!(compile(&dir), Err(CompileError::Io(_, _))));
}

#[test]
fn written_files_load_as_a_lexicon() {
    let out = temp_dir("out");
    let output = compile_to_dir(&fixture_dir(), &out.join("nested/dict")).unwrap();
    assert_eq!(output.dicts.len(), 11);
    let dir = out.join("nested/dict");
    for kind in DictKind::ALL {
        let on_disk = std::fs::read(dir.join(kind.file_name())).unwrap();
        let compiled = output.dicts.iter().find(|d| d.kind == kind).unwrap();
        assert_eq!(on_disk, compiled.bytes);
    }
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 11);

    for lexicon in [
        Lexicon::open_dir(&dir).unwrap(),
        Lexicon::open_dir_trusted(&dir).unwrap(),
    ] {
        for kind in DictKind::ALL {
            assert!(lexicon.table(kind).is_some());
        }
        assert_eq!(lexicon.to_simplified("輸入"), "输入");
    }
}

#[test]
fn the_translation_tables_compile_when_they_are_there() {
    let tsv = temp_dir("translation-tsv");
    for entry in std::fs::read_dir(fixture_dir()).unwrap() {
        let path = entry.unwrap().path();
        std::fs::copy(&path, tsv.join(path.file_name().unwrap())).unwrap();
    }
    // Without the tables: Chinese to English comes from en2zh turned
    // round, and the other three are not made.
    let plain = compile(&tsv).unwrap();
    assert_eq!(plain.dicts.len(), 11);
    assert!(plain.dicts.iter().any(|d| d.kind == DictKind::ZhEnglish));

    std::fs::write(
        tsv.join("zh2en.tsv"),
        "輸入\tinput\tenter\n# note\n港鐵\tMTR\n",
    )
    .unwrap();
    std::fs::write(tsv.join("zh2ja.tsv"), "輸入\t入力\n").unwrap();
    std::fs::write(tsv.join("ja2zh.tsv"), "入力\t輸入\t-\n").unwrap();
    std::fs::write(tsv.join("ja2en.tsv"), "入力\tinput\tdata entry\n").unwrap();
    std::fs::write(tsv.join("en2ja.tsv"), "input\t入力\nDon't\tしないで\n").unwrap();
    let out = temp_dir("translation-dict");
    let output = compile_to_dir(&tsv, &out).unwrap();
    assert_eq!(output.dicts.len(), 15);
    assert_eq!(std::fs::read_dir(&out).unwrap().count(), 15);

    let lexicon = Lexicon::open_dir(&out).unwrap();
    let of = |kind: DictKind, key: &str| texts(lexicon.table(kind).unwrap(), key);
    // The table, not en2zh turned round, when the table is there.
    assert_eq!(of(DictKind::ZhEnglish, "輸入"), ["input", "enter"]);
    assert_eq!(of(DictKind::ZhEnglish, "港鐵"), ["MTR"]);
    assert_eq!(of(DictKind::ZhJapanese, "輸入"), ["入力"]);
    assert_eq!(of(DictKind::JapaneseZh, "入力"), ["輸入"]);
    // A translation is a whole field: it may have a space in it.
    assert_eq!(
        of(DictKind::JapaneseEnglish, "入力"),
        ["input", "data entry"]
    );
    // From English the key is the letters in lower case.
    assert_eq!(of(DictKind::EnJapanese, "input"), ["入力"]);
    assert_eq!(of(DictKind::EnJapanese, "dont"), ["しないで"]);
}

#[test]
fn optional_language_tables_keep_spelling_and_separate_groups() {
    let dir = temp_dir("additional");
    std::fs::write(
        dir.join("languages.tsv"),
        concat!(
            "brands\talange\tA. Lange & Söhne\t300\n",
            "de\talange\tLänge\t5\n",
            "fr\tcafe\tcafé\t85\n",
            "fr\tcafe\tCafé\t10\n",
            "fr\tcafe\tBad frequency\tNaN\n",
            "zz\tinvalid\tUnknown\t10\n",
            "es\tno numbers 1\tInvalid code\t10\n",
        ),
    )
    .unwrap();
    let compiled = compile(&dir).unwrap();
    let report = compiled
        .tables
        .iter()
        .find(|t| t.name == "languages.tsv")
        .unwrap();
    assert_eq!(report.skipped, 3);
    let dictionary = dict(&dir, DictKind::Languages);
    assert_eq!(texts(&dictionary, "brands:alange"), ["A. Lange & Söhne"]);
    assert_eq!(texts(&dictionary, "de:alange"), ["Länge"]);
    assert_eq!(texts(&dictionary, "fr:cafe"), ["café", "Café"]);
    assert!(texts(&dictionary, "it:cafe").is_empty());
}

#[test]
fn shorthand_rows_accept_expansions_and_translations_but_reject_bad_languages() {
    let dir = temp_dir("shorthand");
    std::fs::write(
        dir.join("languages.tsv"),
        concat!(
            "short\ten:tmr\ten:tomorrow\t90\n",
            "short\ten:tmr\tzh:明天\t80\n",
            "short\ten:tmr\tzh:聽日\t70\n",
            "short\tja:なるはや\ten:ASAP\t80\n",
            "short\txx:tmr\ten:tomorrow\t40\n",
            "short\ten:tmr\txx:oops\t30\n",
            "short\ten:\ten:tomorrow\t20\n",
            "tr\ten:tmr\ten:tomorrow\t20\n",
        ),
    )
    .unwrap();
    let compiled = compile(&dir).unwrap();
    let report = compiled
        .tables
        .iter()
        .find(|t| t.name == "languages.tsv")
        .unwrap();
    assert_eq!(report.skipped, 4);
    let dictionary = dict(&dir, DictKind::Languages);
    assert_eq!(
        texts(&dictionary, "short:en:tmr"),
        ["en:tomorrow", "zh:明天", "zh:聽日"]
    );
    assert_eq!(texts(&dictionary, "short:ja:なるはや"), ["en:ASAP"]);
    assert!(texts(&dictionary, "tr:en:tmr").is_empty());
}

#[test]
fn input_assist_is_optional_and_preserves_shape_order_and_tones() {
    let src = temp_dir("assist-src");
    let out = temp_dir("assist-out");
    std::fs::write(
        src.join("cangjie.tsv"),
        "陳\tnldw\n塵\tipg\n開\tanmt\n開\tanmjj\n開\tanmkj\n",
    )
    .unwrap();
    std::fs::write(src.join("freq.tsv"), "陳\t100\n塵\t90\n親\t1000\n").unwrap();
    let old = compile_to_dir(&src, &out).unwrap();
    assert!(!out.join("input-assist.dict").exists());
    let legacy = Lexicon::open_dir(&out).unwrap();
    assert!(legacy.table(DictKind::Quick).is_some());
    assert!(legacy.table(DictKind::InputAssist).is_none());

    std::fs::write(
        src.join("tones.tsv"),
        concat!(
            "陳\tj\tzan6\t0.2\n",
            "陳\tj\tcan4\t0.8\n",
            "塵\tj\tcan4\t1\n",
            "塵\tj\tcan2\t0\n",
            "親\tj\tcan1\t1\n",
            "陳\tp\tchen2\t1\n",
            "塵\tp\tchen2\t1\n",
        ),
    )
    .unwrap();
    let first = compile_to_dir(&src, &out).unwrap();
    assert!(out.join("input-assist.dict").is_file());
    for original in old.dicts {
        let current = first
            .dicts
            .iter()
            .find(|d| d.kind == original.kind)
            .unwrap();
        assert_eq!(original.bytes, current.bytes);
    }
    let second = compile(&src).unwrap();
    assert_eq!(first.dicts.len(), second.dicts.len());
    for (a, b) in first.dicts.iter().zip(&second.dicts) {
        assert_eq!(a.bytes, b.bytes);
    }
    let lexicon = Lexicon::open_dir(&out).unwrap();
    let assist = lexicon.table(DictKind::InputAssist).unwrap();
    assert_eq!(texts(assist, "q:陳"), ["nw"]);
    assert_eq!(texts(assist, "c:陳"), ["nldw"]);
    assert_eq!(texts(assist, "q:塵"), ["ig"]);
    assert_eq!(texts(assist, "c:塵"), ["ipg"]);
    assert_eq!(texts(assist, "c:開"), ["anmt", "anmjj", "anmkj"]);
    assert_eq!(texts(assist, "q:開"), ["at", "aj"]);
    assert_eq!(texts(assist, "j:陳"), ["can4", "zan6"]);
    assert_eq!(texts(assist, "j:塵"), ["can4"]);
    assert!(texts(assist, "J:can2").is_empty());
    assert_eq!(
        entries(assist, "J:can4"),
        [
            ("塵".to_owned(), freq_cost(90.0)),
            ("陳".to_owned(), freq_cost(80.0)),
        ]
    );
    assert_eq!(texts(assist, "J:can1"), ["親"]);
    assert_eq!(texts(assist, "p:陳"), ["chen2"]);
    assert_eq!(texts(assist, "P:chen2"), ["陳", "塵"]);
    assert!(texts(assist, "J:chen2").is_empty());
}

#[test]
fn changed_cantonese_tones_are_separate_from_citation_tones_in_both_directions() {
    let dir = temp_dir("assist-changed-tones");
    std::fs::write(dir.join("freq.tsv"), "陳\t100\n疹\t90\n尾\t40\n").unwrap();
    std::fs::write(
        dir.join("tones.tsv"),
        concat!(
            "陳\tj\tcan4\t1\n",
            "疹\tj\tcan2\t1\n",
            "陳\tv\tcan2\t1\n",
            "尾\tv\tmei2\t0.25\n",
            "尾\tv\tmei1\t0.75\n",
            "塵\tv\tcan2\t0\n",
        ),
    )
    .unwrap();
    let output = compile(&dir).unwrap();
    let dict = Dict::from_bytes(output.dicts.into_iter().next().unwrap().bytes).unwrap();
    assert_eq!(texts(&dict, "j:陳"), ["can4"]);
    assert_eq!(texts(&dict, "J:can2"), ["疹"]);
    assert_eq!(texts(&dict, "v:陳"), ["can2"]);
    assert_eq!(texts(&dict, "V:can2"), ["陳"]);
    assert_eq!(texts(&dict, "v:尾"), ["mei1", "mei2"]);
    assert_eq!(
        entries(&dict, "V:mei2"),
        [("尾".to_owned(), freq_cost(10.0))]
    );
    assert!(texts(&dict, "v:塵").is_empty());
}

#[test]
fn input_assist_only_accepts_one_han_character_and_one_toned_syllable() {
    let dir = temp_dir("assist-bad-rows");
    std::fs::write(
        dir.join("tones.tsv"),
        concat!(
            "我\tj\tngo5\t1\n",
            "我\tp\two3\t1\n",
            "我們\tp\two3men5\t1\n",
            "A\tp\two3\t0.9\n",
            "我\tx\two3\t1\n",
            "我\tj\tngo\t1\n",
            "我\tp\two6\t1\n",
            "我\tj\tngo9\t1\n",
            "我\tv\tngo0\t1\n",
            "我\tv\tngo3\t1\n",
            "我\tv\tngo6\t1\n",
            "我\tj\tNgo5\t1\n",
            "我\tp\two3\tNaN\n",
            "我\tp\two3\t1.2\n",
            "我\tp\two3\t-1\n",
            "我\tp\tw3o3\t1\n",
            "我\tp\t3\t1\n",
            "我\tj\t我\t1\n",
        ),
    )
    .unwrap();
    let output = compile(&dir).unwrap();
    let report = output
        .tables
        .iter()
        .find(|t| t.name == "tones.tsv")
        .unwrap();
    assert_eq!(report.skipped, 16);
    let dict = Dict::from_bytes(output.dicts.into_iter().next().unwrap().bytes).unwrap();
    assert_eq!(texts(&dict, "j:我"), ["ngo5"]);
    assert_eq!(texts(&dict, "p:我"), ["wo3"]);
    assert_eq!(dict.key_count(), 4);
}

#[test]
fn postal_codes_are_seven_digits_and_preserve_address_order() {
    let dir = temp_dir("postal");
    std::fs::write(
        dir.join("postal.tsv"),
        "0123456\t甲市乙町\t甲市甲町\n123456\t短\n012-3456\t連字號\n012345a\t字母\n",
    )
    .unwrap();
    let postal = dict(&dir, DictKind::Postal);
    assert_eq!(postal.key_count(), 1);
    assert_eq!(texts(&postal, "0123456"), ["甲市乙町", "甲市甲町"]);
}

#[test]
fn script_conversion_uses_longest_phrases_and_keeps_the_rest() {
    let dir = temp_dir("script-switch");
    std::fs::write(
        dir.join("s2t.tsv"),
        "头\t頭\n发\t發\n头发\t頭髮\n后\t後\n皇后\t皇后\n",
    )
    .unwrap();
    std::fs::write(dir.join("t2s.tsv"), "頭\t头\n髮\t发\n發\t发\n後\t后\n").unwrap();
    let mut lex = Lexicon::new();
    assert_eq!(lex.toggle_chinese("头发"), None);
    for kind in [DictKind::T2s, DictKind::S2t] {
        lex.insert(kind, dict(&dir, kind)).unwrap();
    }
    assert_eq!(
        lex.toggle_chinese("頭髮 📩\nA 發").unwrap(),
        "头发 📩\nA 发"
    );
    assert_eq!(
        lex.toggle_chinese("皇后 头发 后发").unwrap(),
        "皇后 頭髮 後發"
    );
    assert_eq!(lex.toggle_chinese("皇后🙂 hello 123"), None);
}

#[test]
fn rebuilding_with_a_removed_table_refuses_stale_output() {
    let src = temp_dir("stale-table-src");
    let out = temp_dir("stale-table-out");
    std::fs::write(src.join("postal.tsv"), "1000005\t東京都千代田区丸の内\n").unwrap();
    std::fs::write(src.join("t2s.tsv"), "門\t门\n").unwrap();
    compile_to_dir(&src, &out).unwrap();
    std::fs::remove_file(src.join("postal.tsv")).unwrap();
    std::fs::write(src.join("t2s.tsv"), "體\t体\n").unwrap();
    let original = std::fs::read(out.join("t2s.dict")).unwrap();
    let err = compile_to_dir(&src, &out).unwrap_err().to_string();
    assert!(err.contains("postal.dict"), "{err}");
    assert_eq!(std::fs::read(out.join("t2s.dict")).unwrap(), original);
    assert!(out.join("postal.dict").is_file());
}

#[test]
fn cantonese_aliases_are_independent_of_reading_shares_and_pinyin() {
    let dir = temp_dir("cantonese-aliases");
    std::fs::write(dir.join("freq.tsv"), "芫茜\t2\n").unwrap();
    std::fs::write(dir.join("jyutping.tsv"), "芫茜\tjim4 sai1\t0.5\n").unwrap();
    std::fs::write(dir.join("pinyin.tsv"), "芫茜\tyuan qian\n").unwrap();
    let before = entries(&dict(&dir, DictKind::Jyutping), "jimsai");
    std::fs::write(
        dir.join("jyutping-aliases.tsv"),
        "yamsai\t芫茜\njimsai\t芫茜\nbad!\t芫茜\nother\t未知\n",
    )
    .unwrap();
    let jp = dict(&dir, DictKind::Jyutping);
    assert_eq!(texts(&jp, "yamsai"), ["芫茜"]);
    assert_eq!(entries(&jp, "jimsai"), before);
    assert!(texts(&jp, "other").is_empty());
    assert!(texts(&dict(&dir, DictKind::Pinyin), "yamsai").is_empty());
    let report = compile(&dir)
        .unwrap()
        .tables
        .into_iter()
        .find(|t| t.name == "jyutping-aliases.tsv")
        .unwrap();
    assert_eq!(report.skipped, 3);
}
