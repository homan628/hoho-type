use std::path::{Path, PathBuf};

use hoho_core::{
    Category, Config, Conjugation, DictKind, Form, Japanese, JapaneseConnection, JapaneseWords,
    Lexicon, Reading, JAPANESE_CONNECTION_FILE, JAPANESE_WORDS_FILE,
};
use hoho_dictc::{compile, compile_all, compile_japanese, compile_to_dir, CompileError};

const TABLES: [&str; 4] = [
    "ja_words.tsv",
    "ja_matrix.tsv",
    "ja_pos.tsv",
    "ja_segment.tsv",
];

fn fixture_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../hoho-core/tests/fixtures/ja")
}

fn chinese_fixture_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../hoho-core/tests/fixtures/tsv")
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("dictc-ja-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A copy of the Japanese fixture tables that a test can change.
fn copy_tables(name: &str) -> PathBuf {
    let dir = temp_dir(name);
    for table in TABLES {
        std::fs::copy(fixture_dir().join(table), dir.join(table)).unwrap();
    }
    dir
}

fn rewrite(dir: &Path, table: &str, change: impl Fn(&str) -> String) {
    let path = dir.join(table);
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, change(&text)).unwrap();
}

#[test]
fn the_four_tables_become_two_files() {
    let compiled = compile_japanese(&fixture_dir()).unwrap().unwrap();
    assert_eq!(compiled.ids, 9);
    assert_eq!(compiled.keys, 62);
    assert_eq!(compiled.entries, 81);
    let names: Vec<&str> = compiled.tables.iter().map(|t| t.name).collect();
    assert_eq!(names, TABLES);
    for table in &compiled.tables {
        assert!(table.found && table.rows > 0, "{}", table.name);
        assert_eq!(table.skipped, 0, "{}", table.name);
    }

    let words = JapaneseWords::from_bytes(compiled.words.clone()).unwrap();
    assert_eq!(words.key_count(), 62);
    assert_eq!(words.entry_count(), 81);
    assert_eq!(words.byte_len(), compiled.words.len());
    let nihon = words.get("にほん");
    assert_eq!(nihon.len(), 2);
    assert_eq!(
        (
            nihon[0].text.as_str(),
            nihon[0].left_id,
            nihon[0].right_id,
            nihon[0].cost
        ),
        ("日本", 1, 1, 600)
    );
    assert_eq!(
        (
            nihon[1].text.as_str(),
            nihon[1].left_id,
            nihon[1].right_id,
            nihon[1].cost
        ),
        ("二本", 7, 1, 3500)
    );
    // ねこ is written as 猫 and as ネコ; the katakana is not stored.
    assert_eq!(words.get("ねこ")[1].text, "ネコ");
    assert!(!compiled
        .words
        .windows("ネコ".len())
        .any(|w| w == "ネコ".as_bytes()));

    let connection = JapaneseConnection::from_bytes(compiled.connection.clone()).unwrap();
    assert_eq!(connection.pos_count(), 9);
    // 64 bytes of header, 9 × 9 costs, 9 ids of 7 fields, 12 bits of phrase table.
    assert_eq!(compiled.connection.len(), 64 + 81 * 2 + 9 * 14 + 2);
    // The ids of the fixture have no conjugation; the auxiliary attaches.
    assert_eq!(connection.conjugation(3), (Conjugation::None, Form::None));
    assert!(connection.attaches(4));
    assert!(!connection.attaches(3));
    // The row of the table is the previous word, the column the next.
    assert_eq!(connection.cost(1, 2), 300);
    assert_eq!(connection.cost(2, 1), 600);
    assert_eq!(connection.unknown_id(), 6);
    assert_eq!(connection.number_id(), 7);
    assert_eq!(connection.start_penalty(4), 2000);
    assert!(!connection.is_phrase_start(1, 3));
    assert!(connection.is_phrase_start(3, 3));
    Japanese::new(words, connection).unwrap();
}

#[test]
fn inflection_survives_compilation() {
    let dir = copy_tables("inflection");
    rewrite(&dir, "ja_pos.tsv", |t| {
        t.replace("\t動詞\t", "\t動詞,自立,*,*,五段動詞,未然形,*\t")
            .replace("\t助動詞\t", "\t助動詞,*,*,*,特殊・ナイ,基本形,ない\t")
    });
    let compiled = compile_japanese(&dir).unwrap().unwrap();
    let connection = JapaneseConnection::from_bytes(compiled.connection).unwrap();
    assert_eq!(
        connection.conjugation(3),
        (Conjugation::Godan, Form::Irrealis)
    );
    assert!(!connection.attaches(3));
    assert_eq!(connection.conjugation(4), (Conjugation::Other, Form::Base));
    assert!(connection.attaches(4));
}

#[test]
fn compiling_twice_gives_the_same_bytes() {
    let first = compile_japanese(&fixture_dir()).unwrap().unwrap();
    let second = compile_japanese(&fixture_dir()).unwrap().unwrap();
    assert_eq!(first.words, second.words);
    assert_eq!(first.connection, second.connection);
}

#[test]
fn a_directory_without_japanese_tables_gives_none() {
    assert!(compile_japanese(&chinese_fixture_dir()).unwrap().is_none());
    assert!(compile_japanese(&temp_dir("empty")).unwrap().is_none());
    // The other dictionaries are compiled as before.
    let (output, japanese) = compile_all(&chinese_fixture_dir()).unwrap();
    assert!(japanese.is_none());
    let kinds: Vec<DictKind> = output.dicts.iter().map(|d| d.kind).collect();
    assert_eq!(kinds, DictKind::ALL);
}

#[test]
fn the_tables_come_together() {
    for missing in TABLES {
        let dir = copy_tables(&format!("missing-{missing}"));
        std::fs::remove_file(dir.join(missing)).unwrap();
        let error = compile_japanese(&dir).unwrap_err();
        let CompileError::BadTable(path, _) = &error else {
            panic!("unexpected error {error:?}");
        };
        assert!(path.ends_with(missing));
        assert!(error.to_string().contains(missing));
    }
}

#[test]
fn malformed_structure_tables_are_errors() {
    type Change = fn(&str) -> String;
    let cases: [(&str, &str, Change); 9] = [
        // A cost that is not a number, a short row, a missing row, a cost
        // above 16 bits.
        ("ja_matrix.tsv", "letters", |t| {
            t.replacen("\t3000\t", "\tmany\t", 1)
        }),
        ("ja_matrix.tsv", "short", |t| {
            t.replacen("0\t500\t", "500\t", 1)
        }),
        ("ja_matrix.tsv", "rows", |t| {
            let mut lines: Vec<&str> = t.lines().collect();
            lines.pop();
            lines.join("\n") + "\n"
        }),
        ("ja_matrix.tsv", "wide", |t| {
            t.replacen("\t3000\t", "\t65536\t", 1)
        }),
        // Ids out of order, an unknown role, two ids marked unknown, a
        // class the phrase table does not have.
        ("ja_pos.tsv", "order", |t| t.replacen("\n3\t", "\n5\t", 1)),
        ("ja_pos.tsv", "role", |t| {
            t.replacen("\tnumber", "\tdigit", 1)
        }),
        ("ja_pos.tsv", "twice", |t| {
            t.replacen("\tnumber", "\tunknown", 1)
        }),
        ("ja_pos.tsv", "class", |t| {
            t.replacen("1\t名詞\t0\t0", "1\t名詞\t7\t0", 1)
        }),
        // A cell that is not 0 or 1.
        ("ja_segment.tsv", "cell", |t| {
            t.replacen("1\t0\t0\t1", "1\t0\t2\t1", 1)
        }),
    ];
    for (table, name, change) in cases {
        let dir = copy_tables(&format!("bad-{name}"));
        rewrite(&dir, table, change);
        let error = compile_japanese(&dir).unwrap_err();
        match &error {
            CompileError::BadTable(path, _) => assert!(path.ends_with(table), "{name}"),
            CompileError::Japanese(_) => assert_eq!(name, "class"),
            other => panic!("{name}: unexpected error {other:?}"),
        }
    }
}

#[test]
fn malformed_words_are_skipped_and_counted() {
    let dir = copy_tables("words");
    rewrite(&dir, "ja_words.tsv", |text| {
        format!(
            "{text}\
             # a comment\n\
             いぬ\t1\t1\t1000\t犬\n\
             いぬ\t1\t1\t1000\n\
             いぬ\t9\t1\t1000\t戌\n\
             いぬ\t1\t1\tcheap\t狗\n\
             \t1\t1\t1000\t犬\n\
             いぬ\t1\t1\t70000\t犬\n\
             いぬ\t1\t1\t400\t犬\n"
        )
    });
    let compiled = compile_japanese(&dir).unwrap().unwrap();
    let report = &compiled.tables[0];
    assert_eq!(report.name, "ja_words.tsv");
    assert_eq!(report.rows, 81 + 7);
    assert_eq!(report.skipped, 5);
    assert_eq!(compiled.entries, 82);
    let words = JapaneseWords::from_bytes(compiled.words).unwrap();
    let inu = words.get("いぬ");
    assert_eq!(inu.len(), 1);
    // The same word twice keeps the lower cost.
    assert_eq!((inu[0].text.as_str(), inu[0].cost), ("犬", 400));
}

#[test]
fn files_are_written_next_to_the_other_dictionaries() {
    // Japanese tables alone.
    let out = temp_dir("out-alone");
    let output = compile_to_dir(&fixture_dir(), &out).unwrap();
    assert!(output.dicts.is_empty());
    let mut names: Vec<String> = std::fs::read_dir(&out)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    assert_eq!(names, [JAPANESE_CONNECTION_FILE, JAPANESE_WORDS_FILE]);
    assert!(matches!(
        compile(&fixture_dir()),
        Err(CompileError::NoTables(_))
    ));
    let lexicon = Lexicon::open_dir(&out).unwrap();
    assert!(lexicon.japanese().is_some());
    assert!(lexicon.dict(Reading::Jyutping).is_none());
    let found = lexicon.candidates("nihongo", &Config::default());
    assert_eq!(found[0].text, "日本語");
    assert!(found.iter().all(|c| c.reading == Some(Reading::Japanese)));

    // Together with the other tables.
    let tsv = temp_dir("tsv-all");
    for dir in [chinese_fixture_dir(), fixture_dir()] {
        for entry in std::fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            std::fs::copy(entry.path(), tsv.join(entry.file_name())).unwrap();
        }
    }
    let out = temp_dir("out-all");
    let output = compile_to_dir(&tsv, &out).unwrap();
    assert_eq!(output.dicts.len(), DictKind::ALL.len());
    for trusted in [false, true] {
        let lexicon = if trusted {
            Lexicon::open_dir_trusted(&out).unwrap()
        } else {
            Lexicon::open_dir(&out).unwrap()
        };
        assert!(lexicon.japanese().is_some());
        let found = lexicon.candidates("neihou", &Config::default());
        assert!(found
            .iter()
            .any(|c| c.reading == Some(Reading::Jyutping) && c.text == "你好"));
        assert!(found
            .iter()
            .any(|c| c.reading == Some(Reading::Japanese) && c.text == "ネイホウ"));
        let found = lexicon.candidates("nekogasukidesu", &Config::default());
        assert!(found.iter().any(|c| c.category == Category::Sentence
            && c.reading == Some(Reading::Japanese)
            && c.text == "猫が好きです"));
    }
    assert!(!out.join("japanese.dict.tmp").exists());

    // One Japanese file without the other, or a damaged one, is an error
    // that names the file.
    let words = std::fs::read(out.join(JAPANESE_WORDS_FILE)).unwrap();
    std::fs::remove_file(out.join(JAPANESE_WORDS_FILE)).unwrap();
    let error = Lexicon::open_dir(&out).unwrap_err();
    assert!(error.to_string().contains(JAPANESE_WORDS_FILE), "{error}");
    let mut damaged = words.clone();
    let middle = damaged.len() / 2;
    damaged[middle] ^= 0xff;
    std::fs::write(out.join(JAPANESE_WORDS_FILE), &damaged).unwrap();
    let error = Lexicon::open_dir(&out).unwrap_err();
    assert!(error.to_string().contains(JAPANESE_WORDS_FILE), "{error}");
    assert!(error.to_string().contains("checksum"), "{error}");
    // Skipping the checksum still checks the layout.
    Lexicon::open_dir_trusted(&out).unwrap();
    std::fs::write(out.join(JAPANESE_WORDS_FILE), &words[..words.len() - 1]).unwrap();
    assert!(Lexicon::open_dir_trusted(&out).is_err());
    std::fs::write(out.join(JAPANESE_WORDS_FILE), &words).unwrap();
    std::fs::remove_file(out.join(JAPANESE_CONNECTION_FILE)).unwrap();
    let error = Lexicon::open_dir(&out).unwrap_err();
    assert!(
        error.to_string().contains(JAPANESE_CONNECTION_FILE),
        "{error}"
    );
}
