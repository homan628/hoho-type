use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::OnceLock;

fn dict_dir() -> &'static PathBuf {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let tsv = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../hoho-core/tests/fixtures/tsv");
        let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("cli-dict");
        hoho_dictc::compile_to_dir(&tsv, &out).expect("fixtures compile");
        out
    })
}

fn hoho(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_hoho"))
        .args(args)
        .output()
        .expect("hoho runs")
}

fn lookup(args: &[&str]) -> String {
    let dir = dict_dir().to_str().unwrap();
    let mut all = vec!["lookup"];
    all.extend_from_slice(args);
    all.extend_from_slice(&["--dict", dir]);
    let output = hoho(&all);
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn lookup_lists_candidates_by_category_and_reading() {
    let out = lookup(&["neihou"]);
    let expected = "neihou：3 個候選\n\
                    整串\n  粵拼\n    你好\t-8.11\n\
                    拼句\n  粵拼\n    你好\t-12.48\t粵拼 nei 你 + 粵拼 hou 好\n\
                    開頭\n  粵拼\n    你\t-4.96\tnei（3 個字母）\n";
    assert_eq!(out, expected);

    let out = lookup(&["hi"]);
    assert!(out.contains("整串\n  速成\n    的\t-3.51\n    我\t-4.71\n  英文\n    hi\t"));
    assert!(out.contains("  emoji\n    👋\t"));
    assert!(out.contains("補完\n  速成\n    我們\t-6.73\thion\n"));

    let out = lookup(&["hihou"]);
    assert!(out.contains("拼句\n  混合\n    的好\t-15.03\t速成 hi 的 + 粵拼 hou 好\n"));

    let out = lookup(&["input"]);
    assert!(out.contains("  英文字的中文\n    輸入\t"));
}

#[test]
fn lookup_limit_caps_each_group() {
    let out = lookup(&["ext", "--limit", "2"]);
    assert!(out.contains("extra") && out.contains("extend"));
    assert!(!out.contains("external"));
    let out = lookup(&["ext"]);
    assert!(out.contains("extraordinary"));
    let out = lookup(&["zzzz"]);
    assert_eq!(out, "zzzz：0 個候選\n");
}

#[test]
fn bench_reports_percentiles_and_open_time() {
    let output = hoho(&["bench", "--dict", dict_dir().to_str().unwrap()]);
    assert!(output.status.success(), "{output:?}");
    let out = String::from_utf8(output.stdout).unwrap();
    for needle in [
        "開啟",
        "核對 checksum",
        "不核對",
        "p50",
        "p95",
        "p99",
        "全部",
    ] {
        assert!(out.contains(needle), "{needle} missing in:\n{out}");
    }
}

#[test]
fn bad_arguments_and_missing_dictionaries_fail() {
    assert_eq!(hoho(&[]).status.code(), Some(2));
    assert_eq!(hoho(&["lookup"]).status.code(), Some(2));
    assert_eq!(
        hoho(&["lookup", "hi", "--limit", "many"]).status.code(),
        Some(2)
    );
    assert_eq!(hoho(&["lookup", "hi", "--nope"]).status.code(), Some(2));
    assert_eq!(hoho(&["bench", "extra"]).status.code(), Some(2));
    assert!(hoho(&["help"]).status.success());

    let missing = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("cli-no-such-dir");
    let output = hoho(&["lookup", "hi", "--dict", missing.to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("no dictionary files"));
}
