#![allow(dead_code)]

use std::path::PathBuf;

use hoho_core::{Dict, DictKind, Japanese, JapaneseConnection, JapaneseWords, Lexicon};

/// The handwritten tables shared by the tests of every crate.
pub fn fixture_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tsv")
}

/// The compiled fixture dictionaries as file contents.
pub fn fixture_files() -> Vec<(DictKind, Vec<u8>)> {
    let output = hoho_dictc::compile(&fixture_dir()).expect("fixtures compile");
    output
        .dicts
        .into_iter()
        .map(|d| (d.kind, d.bytes))
        .collect()
}

/// A lexicon built in memory from the fixture tables.
pub fn fixture_lexicon() -> Lexicon {
    let mut lexicon = Lexicon::new();
    for (kind, bytes) in fixture_files() {
        let dict = Dict::from_bytes(bytes).expect("fixture dictionary loads");
        lexicon.insert(kind, dict).expect("kind matches");
    }
    lexicon
}

/// The handwritten Japanese tables: a few dozen words and nine ids.
pub fn japanese_fixture_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/ja")
}

/// The compiled Japanese fixture files: the word dictionary and the connection data.
pub fn japanese_files() -> (Vec<u8>, Vec<u8>) {
    let compiled = hoho_dictc::compile_japanese(&japanese_fixture_dir())
        .expect("japanese fixtures compile")
        .expect("japanese fixtures exist");
    (compiled.words, compiled.connection)
}

/// The Japanese fixture dictionary, built in memory.
pub fn fixture_japanese() -> Japanese {
    let (words, connection) = japanese_files();
    Japanese::new(
        JapaneseWords::from_bytes(words).expect("fixture words load"),
        JapaneseConnection::from_bytes(connection).expect("fixture connection loads"),
    )
    .expect("fixture files belong together")
}

/// The fixture lexicon with the Japanese fixture dictionary added.
pub fn japanese_lexicon() -> Lexicon {
    let mut lexicon = fixture_lexicon();
    lexicon.set_japanese(fixture_japanese());
    lexicon
}

/// A small deterministic random number generator.
pub struct Rng(pub u64);

impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}
