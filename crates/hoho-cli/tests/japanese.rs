use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::OnceLock;

/// The fixture dictionaries of every reading, the Japanese one included.
fn dict_dir() -> &'static PathBuf {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let fixtures =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../hoho-core/tests/fixtures");
        let tsv = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("cli-ja-tsv");
        let _ = std::fs::remove_dir_all(&tsv);
        std::fs::create_dir_all(&tsv).unwrap();
        for dir in ["tsv", "ja"] {
            for entry in std::fs::read_dir(fixtures.join(dir)).unwrap() {
                let entry = entry.unwrap();
                std::fs::copy(entry.path(), tsv.join(entry.file_name())).unwrap();
            }
        }
        let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("cli-ja-dict");
        hoho_dictc::compile_to_dir(&tsv, &out).expect("fixtures compile");
        out
    })
}

/// Handwritten test files in the layout of `data/raw`.
fn raw_dir() -> &'static PathBuf {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let raw = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("cli-ja-raw");
        let _ = std::fs::remove_dir_all(&raw);
        std::fs::create_dir_all(raw.join("mozc-eval")).unwrap();
        std::fs::create_dir_all(raw.join("ajimee-bench")).unwrap();
        std::fs::write(
            raw.join("mozc-eval/oss.tsv"),
            "# label\tkey\tvalue\tcommand\n\
             test\tねこがすきです\t猫が好きです\tConversion Expected\n\
             test\tとうきょう\t東京\tConversion Expected\n\
             test\tねこがすきです\t犬が好きです\tConversion Expected\n\
             test\t3じ\t3時\tConversion Expected\n\
             test\tねこ\tネコ\tConversion Expected\t2\n\
             test\tねこ\t.*犬.*\tConversion Not Match\n\
             test\tねこ\t猫\tPrediction Expected\n",
        )
        .unwrap();
        std::fs::write(
            raw.join("mozc-eval/regression.tsv"),
            "test\tこんにちは\tこんにちは\tConversion Expected\n",
        )
        .unwrap();
        std::fs::write(
            raw.join("ajimee-bench/evaluation_items.json"),
            r#"[
  {"index": "1", "context_text": "", "input": "ネコガスキデス",
   "expected_output": ["犬が好きです", "猫が好きです"], "n": 1, "flag": true, "none": null},
  {"index": "2", "context_text": "前の\"文\"", "input": "ニホンゴ、ヲ",
   "expected_output": ["\u65e5\u672c\u8a9e\u3001\u3092"],
   "splitted_input_for_limited_input_length": []},
  {"index": "3", "context_text": "", "input": "トウキョウ", "expected_output": ["京都"]}
]"#,
        )
        .unwrap();
        raw
    })
}

fn hoho(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_hoho"))
        .args(args)
        .output()
        .expect("hoho runs")
}

fn run(args: &[&str]) -> String {
    let output = hoho(args);
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout).unwrap()
}

fn lookup(input: &str) -> String {
    run(&["lookup", input, "--dict", dict_dir().to_str().unwrap()])
}

#[test]
fn lookup_shows_japanese_next_to_the_other_readings() {
    let out = lookup("nihongo");
    assert!(out
        .contains("整串\n  日文\n    日本語\t-4.60\n    にほんご\t-64.00\n    ニホンゴ\t-64.00\n"));

    // Words of one phrase are joined by "+", phrases by "｜".
    let out = lookup("nekogasukidesu");
    assert!(out.contains(
        "拼句\n  日文\n    猫が好きです\t-13.70\tneko 猫 + ga が ｜ suki 好き + desu です\n"
    ));
    let out = lookup("nyuuryo");
    assert!(out.contains("補完\n  日文\n    入力\t-5.00\tにゅうりょく\n"));

    // Other readings are listed as before, Japanese after them.
    let out = lookup("neihou");
    assert!(out.contains(
        "整串\n  粵拼\n    你好\t-8.11\n  日文\n    ねいほう\t-64.00\n    ネイホウ\t-64.00\n"
    ));
    assert!(out.contains("拼句\n  粵拼\n    你好\t-12.48\t粵拼 nei 你 + 粵拼 hou 好\n"));
    for input in ["hqi", "ext"] {
        assert!(!lookup(input).contains("日文"), "{input}");
    }
    for (input, text) in [
        ("toukyou", "東京"),
        ("konnichiha", "こんにちは"),
        ("konnnichiha", "こんにちは"),
        ("ko-hi-", "コーヒー"),
    ] {
        assert!(
            lookup(input).contains(&format!("  日文\n    {text}\t")),
            "{input}"
        );
    }
}

#[test]
fn ja_eval_counts_first_sentences_that_match() {
    let dict = dict_dir().to_str().unwrap();
    let raw = raw_dir().to_str().unwrap();
    let out = run(&["ja-eval", "--dict", dict, "--raw", raw]);
    // Only `Conversion Expected` without a rank counts: four items, the
    // third expects another text.
    assert!(out.contains("  oss.tsv\t3/4\t75.0%\n"), "{out}");
    assert!(out.contains("  regression.tsv\t1/1\t100.0%\n"), "{out}");
    // Katakana input, any of the listed answers is right.
    assert!(out.contains("  AJIMEE-Bench\t2/3\t66.7%\n"), "{out}");
    assert!(out.contains("句首句尾的懲罰：關"), "{out}");
    assert!(out.contains("數字先寫：漢數字"), "{out}");
    assert!(!out.contains("犬が好きです"));

    let out = run(&[
        "ja-eval",
        "--dict",
        dict,
        "--raw",
        raw,
        "--show",
        "--end-penalties",
        "--digits-first",
    ]);
    assert!(
        out.contains("    oss.tsv\tねこがすきです\t猫/が/好き/です\t犬が好きです\n"),
        "{out}"
    );
    assert!(
        out.contains("    AJIMEE-Bench\tとうきょう\t東京\t京都\n"),
        "{out}"
    );
    assert!(out.contains("句首句尾的懲罰：開"), "{out}");
    assert!(out.contains("數字先寫：阿拉伯數字"), "{out}");
}

#[test]
fn ja_eval_needs_its_files() {
    let dict = dict_dir().to_str().unwrap();
    let missing = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("cli-ja-no-raw");
    let output = hoho(&[
        "ja-eval",
        "--dict",
        dict,
        "--raw",
        missing.to_str().unwrap(),
    ]);
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("oss.tsv"));

    // A dictionary directory without the Japanese files.
    let chinese = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("cli-ja-chinese-dict");
    let tsv = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../hoho-core/tests/fixtures/tsv");
    hoho_dictc::compile_to_dir(&tsv, &chinese).unwrap();
    let output = hoho(&[
        "ja-eval",
        "--dict",
        chinese.to_str().unwrap(),
        "--raw",
        raw_dir().to_str().unwrap(),
    ]);
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("japanese.dict"));

    assert_eq!(hoho(&["ja-eval", "extra"]).status.code(), Some(2));
    assert_eq!(hoho(&["ja-eval", "--raw"]).status.code(), Some(2));

    // Broken JSON is reported, not a panic.
    let broken = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("cli-ja-broken-raw");
    let _ = std::fs::remove_dir_all(&broken);
    for dir in ["mozc-eval", "ajimee-bench"] {
        std::fs::create_dir_all(broken.join(dir)).unwrap();
        for entry in std::fs::read_dir(raw_dir().join(dir)).unwrap() {
            let entry = entry.unwrap();
            std::fs::copy(entry.path(), broken.join(dir).join(entry.file_name())).unwrap();
        }
    }
    for text in [
        "",
        "{",
        "[{\"input\": \"ネコ\"",
        "[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[",
        "[{\"expected_output\": []}]",
        "[\"\\ud83d\"]",
    ] {
        std::fs::write(broken.join("ajimee-bench/evaluation_items.json"), text).unwrap();
        let output = hoho(&["ja-eval", "--dict", dict, "--raw", broken.to_str().unwrap()]);
        assert_eq!(output.status.code(), Some(1), "{text}");
        assert!(String::from_utf8_lossy(&output.stderr).contains("evaluation_items.json"));
    }
}

#[test]
fn lookup_keeps_japanese_inside_a_syllable() {
    // にゅう and an `r`: the word that goes on with り, and the kana so far.
    let out = lookup("nyuur");
    assert!(out.contains("補完\n  日文\n    入力\t-5.00\tにゅうりょく\n"));
    assert!(out.contains(
        "開頭\n  日文\n    乳\t-10.60\tnyuu（4 個字母）\n    \
         にゅう\t-64.00\tnyuu（4 個字母）\n    ニュウ\t-64.00\tnyuu（4 個字母）\n"
    ));
    // A last `n` is ん, or the beginning of な行.
    let out = lookup("kon");
    assert!(out.contains("整串\n  日文\n    紺\t-8.60\n"));
    assert!(out.contains("    こんにちは\t-3.80\tこんにちは\n    この\t-5.60\tこの\n"));
    // Letters with no kana before them stay as they were.
    for input in ["k", "ky", "sh", "kk", "hqi", "ext"] {
        assert!(!lookup(input).contains("日文"), "{input}");
    }
}

#[test]
fn lookup_writes_numbers_in_kanji_and_in_digits() {
    let out = lookup("yonjuuroku");
    assert!(out.contains(
        "  日文\n    四十六\t-11.00\n    46\t-11.00\n    ４６\t-11.00\n    \
         よんじゅうろく\t-64.00\n"
    ));
    let out = lookup("yonjuurokumai");
    assert!(out.contains(
        "拼句\n  日文\n    四十六枚\t-15.20\tyonjuuroku 四十六 ｜ mai 枚\n    \
         46枚\t-15.20\tyonjuuroku 46 ｜ mai 枚\n"
    ));
    let out = run(&[
        "lookup",
        "yonjuurokumai",
        "--digits-first",
        "--dict",
        dict_dir().to_str().unwrap(),
    ]);
    assert!(out.contains("拼句\n  日文\n    46枚\t-15.20\tyonjuuroku 46 ｜ mai 枚\n    四十六枚\t"));
}

#[test]
fn bench_reports_japanese_input() {
    let out = run(&["bench", "--dict", dict_dir().to_str().unwrap()]);
    for needle in [
        "  japanese\t62 個讀音\t81 個詞\t",
        "  japanese 接續\t9 個 id\t",
        "一至兩個字母\t702 個輸入",
        "日文：逐個字母打出句子\t704 個輸入",
        // Only inputs with no kana before the first unfinished syllable.
        "日文：逐個字母打出句子\t當中 21 個輸入沒有日文候選",
        "日文：整句\t24 個輸入",
        "p50",
        "p99",
    ] {
        assert!(out.contains(needle), "{needle} missing in:\n{out}");
    }
}
