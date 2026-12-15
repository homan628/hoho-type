mod common;

use std::collections::BTreeMap;
use std::path::PathBuf;

use common::Rng;
use hoho_core::{
    cost_from_weight, Dict, DictBuilder, DictError, DictKind, COST_PER_NAT, MAX_COST, MAX_KEY_LEN,
};

fn small() -> Vec<u8> {
    let mut b = DictBuilder::new(DictKind::Jyutping);
    b.weight_total(1000.0);
    for (key, text, weight) in [
        ("nei", "你", 70.0),
        ("nei", "尼", 5.0),
        ("nei", "呢", 5.0),
        ("neihou", "你好", 30.0),
        ("neidei", "你哋", 40.0),
        ("ne", "呢", 20.0),
        ("n", "嗯", 1.0),
        ("hou", "好", 90.0),
        ("ngo", "我", 100.0),
    ] {
        b.add(key.as_bytes(), text, weight).unwrap();
    }
    b.build().unwrap()
}

fn texts(dict: &Dict, key: &str) -> Vec<String> {
    dict.get(key.as_bytes())
        .map(|entries| entries.iter().map(|e| e.text.to_owned()).collect())
        .unwrap_or_default()
}

fn temp_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("core-dict-{name}"))
}

#[test]
fn exact_lookup_gives_entries_best_first() {
    let dict = Dict::from_bytes(small()).unwrap();
    assert_eq!(dict.kind(), Some(DictKind::Jyutping));
    assert_eq!(dict.key_count(), 7);
    assert_eq!(dict.entry_count(), 9);
    assert_eq!(dict.weight_total(), 1000.0);
    // Equal weights fall back to text order.
    assert_eq!(texts(&dict, "nei"), ["你", "呢", "尼"]);
    assert!(dict.get(b"neih").is_none());
    assert!(dict.get(b"").is_none());
    assert!(dict.get(b"x").is_none());

    let entries = dict.get(b"nei").unwrap();
    assert_eq!(entries.len(), 3);
    assert!(!entries.is_empty());
    assert_eq!(entries.first().unwrap().text, "你");
    assert_eq!(entries.get(0).unwrap().cost, cost_from_weight(70.0, 1000.0));
    assert_eq!(entries.get(2).unwrap().cost, cost_from_weight(5.0, 1000.0));
    assert!(entries.get(3).is_none());
}

#[test]
fn adding_a_pair_again_keeps_the_larger_weight() {
    let mut b = DictBuilder::new(DictKind::Quick);
    b.weight_total(100.0);
    b.add(b"hi", "我", 10.0).unwrap();
    b.add(b"hi", "我", 30.0).unwrap();
    b.add(b"hi", "我", 20.0).unwrap();
    assert_eq!(b.key_count(), 1);
    assert_eq!(b.entry_count(), 1);
    let dict = Dict::from_bytes(b.build().unwrap()).unwrap();
    let entry = dict.get(b"hi").unwrap().first().unwrap();
    assert_eq!(entry.cost, cost_from_weight(30.0, 100.0));
}

#[test]
fn prefixes_come_shortest_first() {
    let dict = Dict::from_bytes(small()).unwrap();
    let found: Vec<(usize, &str)> = dict
        .prefixes(b"neihoux")
        .into_iter()
        .map(|(len, entries)| (len, entries.first().unwrap().text))
        .collect();
    assert_eq!(found, [(1, "嗯"), (2, "呢"), (3, "你"), (6, "你好")]);
    assert!(dict.prefixes(b"").is_empty());
    assert!(dict.prefixes(b"xnei").is_empty());
}

#[test]
fn completions_are_longer_keys_best_first() {
    let dict = Dict::from_bytes(small()).unwrap();
    let keys = |prefix: &str, limit: usize| -> Vec<String> {
        dict.completions(prefix.as_bytes(), limit)
            .into_iter()
            .map(|m| String::from_utf8(m.key).unwrap())
            .collect()
    };
    assert_eq!(keys("n", 10), ["ngo", "nei", "neidei", "neihou", "ne"]);
    assert_eq!(keys("n", 2), ["ngo", "nei"]);
    assert_eq!(keys("nei", 10), ["neidei", "neihou"]);
    assert_eq!(keys("", 3), ["ngo", "hou", "nei"]);
    assert!(keys("neihou", 10).is_empty());
    assert!(keys("x", 10).is_empty());
    assert!(keys("n", 0).is_empty());
    let first = &dict.completions(b"nei", 1)[0];
    assert_eq!(first.entries.first().unwrap().text, "你哋");
}

#[test]
fn completions_match_a_full_scan() {
    let mut rng = Rng(7);
    let mut model: BTreeMap<Vec<u8>, f64> = BTreeMap::new();
    let mut b = DictBuilder::new(DictKind::English);
    for i in 0..3000 {
        let len = 1 + rng.below(7);
        let key: Vec<u8> = (0..len).map(|_| b'a' + rng.below(4) as u8).collect();
        // Few distinct weights, so that ties are common.
        let weight = (1 + rng.below(40)) as f64;
        b.add(&key, &format!("t{i}"), weight).unwrap();
        let best = model.entry(key).or_insert(0.0);
        if weight > *best {
            *best = weight;
        }
    }
    let dict = Dict::from_bytes(b.build().unwrap()).unwrap();
    assert_eq!(dict.key_count(), model.len());

    let mut scanned = Vec::new();
    dict.for_each_key(|key| scanned.push(key.to_vec()));
    assert_eq!(scanned, model.keys().cloned().collect::<Vec<_>>());

    for _ in 0..500 {
        let len = rng.below(5);
        let prefix: Vec<u8> = (0..len).map(|_| b'a' + rng.below(4) as u8).collect();
        let limit = 1 + rng.below(30);
        let mut expected: Vec<(&Vec<u8>, f64)> = model
            .iter()
            .filter(|(key, _)| key.len() > prefix.len() && key.starts_with(&prefix))
            .map(|(key, weight)| (key, *weight))
            .collect();
        expected.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(b.0)));
        expected.truncate(limit);
        let expected: Vec<&Vec<u8>> = expected.into_iter().map(|(key, _)| key).collect();
        let found = dict.completions(&prefix, limit);
        let found: Vec<&Vec<u8>> = found.iter().map(|m| &m.key).collect();
        assert_eq!(found, expected, "prefix {prefix:?} limit {limit}");
    }
}

#[test]
fn an_empty_dictionary_is_valid() {
    let dict = Dict::from_bytes(DictBuilder::new(DictKind::Emoji).build().unwrap()).unwrap();
    assert_eq!(dict.key_count(), 0);
    assert_eq!(dict.entry_count(), 0);
    assert!(dict.get(b"a").is_none());
    assert!(dict.prefixes(b"abc").is_empty());
    assert!(dict.completions(b"", 5).is_empty());
}

#[test]
fn building_is_deterministic() {
    assert_eq!(small(), small());
}

#[test]
fn the_builder_rejects_entries_the_format_cannot_hold() {
    let mut b = DictBuilder::new(DictKind::Quick);
    let invalid = |r: Result<(), DictError>| matches!(r, Err(DictError::InvalidEntry(_)));
    assert!(invalid(b.add(b"", "x", 1.0)));
    assert!(invalid(b.add(&vec![b'a'; MAX_KEY_LEN + 1], "x", 1.0)));
    assert!(invalid(b.add(b"a", "", 1.0)));
    assert!(invalid(b.add(b"a", &"字".repeat(30_000), 1.0)));
    assert!(invalid(b.add(b"a", "x", f64::NAN)));
    assert!(invalid(b.add(b"a", "x", f64::INFINITY)));
    assert!(invalid(b.add(b"a", "x", -1.0)));
    assert!(b.add(&vec![b'a'; MAX_KEY_LEN], "x", 0.0).is_ok());
    let dict = Dict::from_bytes(b.build().unwrap()).unwrap();
    let long = dict.get(&vec![b'a'; MAX_KEY_LEN]).unwrap();
    assert_eq!(long.first().unwrap().cost, MAX_COST);

    let mut zero_total = DictBuilder::new(DictKind::Quick);
    zero_total.weight_total(0.0);
    assert!(matches!(
        zero_total.build(),
        Err(DictError::InvalidEntry(_))
    ));
}

#[test]
fn costs_are_negative_log_probabilities() {
    let mut b = DictBuilder::new(DictKind::English);
    b.add(b"a", "a", 3.0).unwrap();
    b.add(b"b", "b", 1.0).unwrap();
    // Without an explicit total the weights sum to probability one.
    let dict = Dict::from_bytes(b.build().unwrap()).unwrap();
    assert_eq!(dict.weight_total(), 4.0);
    let a = dict.get(b"a").unwrap().first().unwrap().cost;
    let expected = (-(0.75f64).ln() * f64::from(COST_PER_NAT)).round() as u32;
    assert_eq!(a, expected);
}

#[test]
fn damaged_files_are_errors() {
    let good = small();
    assert!(matches!(
        Dict::from_bytes(Vec::new()),
        Err(DictError::TooShort)
    ));
    assert!(matches!(
        Dict::from_bytes(good[..63].to_vec()),
        Err(DictError::TooShort)
    ));

    let mut magic = good.clone();
    magic[0] = b'X';
    assert!(matches!(Dict::from_bytes(magic), Err(DictError::BadMagic)));

    let mut version = good.clone();
    version[8..12].copy_from_slice(&2u32.to_le_bytes());
    assert!(matches!(
        Dict::from_bytes(version),
        Err(DictError::UnsupportedVersion(2))
    ));

    let mut truncated = good.clone();
    truncated.pop();
    assert!(matches!(
        Dict::from_bytes(truncated),
        Err(DictError::Corrupt(_))
    ));

    let mut extended = good.clone();
    extended.push(0);
    assert!(matches!(
        Dict::from_bytes(extended),
        Err(DictError::Corrupt(_))
    ));

    // Every single damaged byte is noticed.
    for at in 0..good.len() {
        let mut damaged = good.clone();
        damaged[at] ^= 0x40;
        assert!(Dict::from_bytes(damaged).is_err(), "byte {at}");
    }
}

#[test]
fn random_damage_never_panics() {
    let good = small();
    let mut rng = Rng(99);
    for _ in 0..3000 {
        let mut damaged = good.clone();
        match rng.below(4) {
            0 => damaged.truncate(rng.below(good.len())),
            1 => {
                for _ in 0..1 + rng.below(8) {
                    let at = rng.below(damaged.len());
                    damaged[at] = rng.next() as u8;
                }
            }
            2 => {
                let extra = 1 + rng.below(64);
                damaged.extend((0..extra).map(|_| rng.next() as u8));
            }
            _ => damaged = (0..rng.below(200)).map(|_| rng.next() as u8).collect(),
        }
        if damaged == good {
            continue;
        }
        assert!(Dict::from_bytes(damaged).is_err());
    }
}

#[test]
fn files_are_memory_mapped() {
    let path = temp_path("mapped.dict");
    std::fs::write(&path, small()).unwrap();
    for dict in [
        Dict::open(&path).unwrap(),
        Dict::open_trusted(&path).unwrap(),
    ] {
        assert_eq!(dict.byte_len(), small().len());
        assert_eq!(texts(&dict, "nei"), ["你", "呢", "尼"]);
        assert_eq!(dict.completions(b"ne", 9).len(), 3);
    }

    let missing = temp_path("missing.dict");
    assert!(matches!(Dict::open(&missing), Err(DictError::Io(_))));

    let short = temp_path("short.dict");
    std::fs::write(&short, b"HOHODICT").unwrap();
    assert!(matches!(Dict::open(&short), Err(DictError::TooShort)));
    let empty = temp_path("empty.dict");
    std::fs::write(&empty, b"").unwrap();
    assert!(matches!(
        Dict::open_trusted(&empty),
        Err(DictError::TooShort)
    ));

    let mut damaged = small();
    let last = damaged.len() - 1;
    damaged[last] ^= 1;
    let path = temp_path("damaged.dict");
    std::fs::write(&path, damaged).unwrap();
    assert!(matches!(
        Dict::open(&path),
        Err(DictError::ChecksumMismatch)
    ));
}

#[test]
fn a_trusted_open_survives_damage_outside_the_index() {
    let good = small();
    let index_len = u64::from_le_bytes(good[24..32].try_into().unwrap()) as usize;
    let tables_at = 64 + index_len;
    let mut rng = Rng(5);
    let path = temp_path("trusted.dict");
    for _ in 0..300 {
        let mut damaged = good.clone();
        for _ in 0..1 + rng.below(6) {
            let at = tables_at + rng.below(good.len() - tables_at);
            damaged[at] = rng.next() as u8;
        }
        std::fs::write(&path, &damaged).unwrap();
        let dict = Dict::open_trusted(&path).unwrap();
        for key in ["n", "ne", "nei", "neihou", "neidei", "hou", "ngo", "x"] {
            if let Some(entries) = dict.get(key.as_bytes()) {
                for entry in entries {
                    assert!(entry.text.len() <= usize::from(u16::MAX));
                }
            }
            for (_, entries) in dict.prefixes(key.as_bytes()) {
                let _ = entries.first();
            }
            for matched in dict.completions(key.as_bytes(), 10) {
                let _ = matched.entries.iter().count();
            }
        }
    }
}
