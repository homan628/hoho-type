mod common;

use std::path::PathBuf;

use common::fixture_files;
use hoho_core::{Category, Config, Dict, DictError, DictKind, Lexicon, Reading};

fn temp_dir(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("core-lexicon-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn assert_send_sync<T: Send + Sync>() {}

#[test]
fn a_lexicon_can_be_shared_between_threads() {
    assert_send_sync::<Dict>();
    assert_send_sync::<Lexicon>();
}

#[test]
fn a_directory_is_opened_with_the_files_it_has() {
    let dir = temp_dir("partial");
    for (kind, bytes) in fixture_files() {
        if matches!(kind, DictKind::Jyutping | DictKind::English | DictKind::T2s) {
            std::fs::write(dir.join(kind.file_name()), bytes).unwrap();
        }
    }
    std::fs::write(dir.join("notes.txt"), "not a dictionary").unwrap();

    let lexicon = Lexicon::open_dir(&dir).unwrap();
    assert!(lexicon.dict(Reading::Jyutping).is_some());
    assert!(lexicon.dict(Reading::English).is_some());
    assert!(lexicon.dict(Reading::Quick).is_none());
    assert!(lexicon.table(DictKind::T2s).is_some());
    assert!(lexicon.table(DictKind::T2hk).is_none());

    let found = lexicon.candidates("neihou", &Config::default());
    assert!(found.iter().any(|c| c.category == Category::Exact));
    assert!(found.iter().all(|c| c.reading == Some(Reading::Jyutping)));
    assert!(lexicon.candidates("hqi", &Config::default()).is_empty());
}

#[test]
fn a_directory_without_dictionaries_is_an_error() {
    let dir = temp_dir("none");
    assert!(matches!(
        Lexicon::open_dir(&dir),
        Err(DictError::NoDictionaries(_))
    ));
    assert!(matches!(
        Lexicon::open_dir(dir.join("missing")),
        Err(DictError::NoDictionaries(_))
    ));
}

#[test]
fn a_damaged_file_is_reported_with_its_path() {
    let dir = temp_dir("damaged");
    for (kind, mut bytes) in fixture_files() {
        if kind == DictKind::Pinyin {
            let middle = bytes.len() / 2;
            bytes[middle] ^= 0xff;
        }
        std::fs::write(dir.join(kind.file_name()), bytes).unwrap();
    }
    let error = Lexicon::open_dir(&dir).unwrap_err();
    let DictError::File { path, source } = &error else {
        panic!("unexpected error {error:?}");
    };
    assert!(path.ends_with("pinyin.dict"));
    assert!(matches!(**source, DictError::ChecksumMismatch));
    assert!(error.to_string().contains("pinyin.dict"));
}

#[test]
fn a_file_of_the_wrong_kind_is_rejected() {
    let files = fixture_files();
    let quick = files.iter().find(|(k, _)| *k == DictKind::Quick).unwrap();

    let mut lexicon = Lexicon::new();
    let dict = Dict::from_bytes(quick.1.clone()).unwrap();
    assert!(matches!(
        lexicon.insert(DictKind::Cangjie, dict),
        Err(DictError::WrongKind {
            expected: DictKind::Cangjie,
            found: 1
        })
    ));

    // A file renamed to another table's name does not load.
    let dir = temp_dir("renamed");
    std::fs::write(dir.join(DictKind::Jyutping.file_name()), &quick.1).unwrap();
    let error = Lexicon::open_dir(&dir).unwrap_err();
    assert!(matches!(
        error,
        DictError::File { ref source, .. } if matches!(**source, DictError::WrongKind { .. })
    ));
}
