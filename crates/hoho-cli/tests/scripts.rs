//! Runs every typing script in `tests/scripts`.

use std::path::{Path, PathBuf};

use hoho_cli::script::{self, Dictionaries};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn scripts_in(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|e| e == "txt"))
        .collect();
    files.sort();
    files
}

fn run_all(files: &[PathBuf], dictionaries: &Dictionaries, full: bool) -> usize {
    let mut failed = Vec::new();
    let mut cases = 0;
    for file in files {
        let text = std::fs::read_to_string(file).unwrap();
        let parsed =
            script::parse(&text).unwrap_or_else(|message| panic!("{}: {message}", file.display()));
        assert_eq!(parsed.full, full, "{}", file.display());
        cases += parsed.cases.len();
        for failure in script::run(&parsed, dictionaries) {
            failed.push(format!(
                "{}：【{}】第 {} 行{}",
                file.display(),
                failure.case,
                failure.line,
                failure.message
            ));
        }
    }
    assert!(failed.is_empty(), "\n{}", failed.join("\n"));
    cases
}

#[test]
fn every_script_passes() {
    let dir = root().join("tests/scripts");
    let files = scripts_in(&dir);
    assert!(files.len() >= 18, "scripts are missing");
    let dictionaries = Dictionaries::compile(&dir.join("tables")).unwrap();
    let cases = run_all(&files, &dictionaries, false);
    assert!(cases >= 200, "only {cases} cases");
}

/// The scripts in `tests/scripts/full` need the real dictionaries, which
/// are built from downloaded data and are not in the repository.
#[test]
fn scripts_on_the_full_dictionaries_pass() {
    let dict = root().join("data/dict");
    let files = scripts_in(&root().join("tests/scripts/full"));
    if !dict.join("quick.dict").is_file() || !dict.join("zh2en.dict").is_file() {
        eprintln!(
            "skipped {} scripts: no dictionaries in {}",
            files.len(),
            dict.display()
        );
        return;
    }
    assert!(!files.is_empty());
    run_all(&files, &Dictionaries::Dir(dict), true);
}

#[test]
fn every_script_names_its_rules() {
    let dir = root().join("tests/scripts");
    let mut files = scripts_in(&dir);
    files.extend(scripts_in(&dir.join("full")));
    for file in files {
        let text = std::fs::read_to_string(&file).unwrap();
        let parsed = script::parse(&text).unwrap();
        assert!(!parsed.rules.is_empty(), "{}", file.display());
        // Names are unique within a file, so a failure points at one case.
        let mut names: Vec<&str> = parsed.cases.iter().map(|c| c.name.as_str()).collect();
        names.sort_unstable();
        let count = names.len();
        names.dedup();
        assert_eq!(names.len(), count, "{}", file.display());
    }
}
