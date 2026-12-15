mod common;

use hoho_core::{Engine, Learning, Lexicon, Settings};
use serde_json::{json, Value};

fn codes(engine: &Engine, text: &str) -> Value {
    serde_json::from_str(&engine.codes_json(text)).unwrap()
}

#[test]
fn the_same_character_has_codes_in_all_four_chinese_methods() {
    let engine = Engine::new(
        common::fixture_lexicon(),
        Learning::in_memory(),
        Settings::default(),
    );
    assert_eq!(
        codes(&engine, "我"),
        json!([
            {"reading":"quick","key":"hi"},
            {"reading":"cangjie","key":"hqi"},
            {"reading":"jyutping","key":"ngo"},
            {"reading":"pinyin","key":"wo"}
        ])
    );
    // Two Cangjie keys produce the same Quick key.
    assert_eq!(
        codes(&engine, "面"),
        json!([
            {"reading":"quick","key":"ml"},
            {"reading":"cangjie","key":"mwsl"},
            {"reading":"cangjie","key":"mwyl"}
        ])
    );
}

#[test]
fn codes_match_the_whole_text_and_exclude_translation_tables() {
    let engine = Engine::new(
        common::fixture_lexicon(),
        Learning::in_memory(),
        Settings::default(),
    );
    let found = codes(&engine, "你好");
    let rows = found.as_array().unwrap();
    assert!(rows.contains(&json!({"reading":"jyutping","key":"neihou"})));
    assert!(rows.contains(&json!({"reading":"pinyin","key":"nihao"})));
    assert!(rows
        .iter()
        .all(|row| row["key"] != "hello" && row["key"] != "nei"));
    assert_eq!(codes(&engine, "hello"), json!([]));
    assert_eq!(codes(&engine, ""), json!([]));
    let empty = Engine::new(Lexicon::new(), Learning::in_memory(), Settings::default());
    assert_eq!(codes(&empty, "我"), json!([]));
}

#[test]
fn rank_pruning_keeps_prefixes_and_rare_codes_in_key_order() {
    use hoho_core::{Dict, DictBuilder, DictKind, MAX_KEY_LEN};
    let mut builder = DictBuilder::new(DictKind::Quick);
    // The rank of "a" is worse than any of its children. It still has to
    // be found when looking up a rare code, and skipped for a common one.
    for (key, text, weight) in [
        ("a", "罕", 1.),
        ("aa", "常", 8.),
        ("abc", "常", 10.),
        ("z", "罕", 4.),
    ] {
        builder.add(key.as_bytes(), text, weight).unwrap();
    }
    let long = "z".repeat(MAX_KEY_LEN);
    builder.add(long.as_bytes(), "罕", 2.).unwrap();
    let mut lexicon = Lexicon::new();
    lexicon
        .insert(
            DictKind::Quick,
            Dict::from_bytes(builder.build().unwrap()).unwrap(),
        )
        .unwrap();
    let engine = Engine::new(lexicon, Learning::in_memory(), Settings::default());
    assert_eq!(
        codes(&engine, "罕"),
        json!([
            {"reading":"quick","key":"a"},
            {"reading":"quick","key":"z"},
            {"reading":"quick","key":long}
        ])
    );
    assert_eq!(
        codes(&engine, "常"),
        json!([
            {"reading":"quick","key":"aa"},
            {"reading":"quick","key":"abc"}
        ])
    );
}
