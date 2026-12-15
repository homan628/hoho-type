use std::path::{Path, PathBuf};
use std::process::ExitCode;

use hoho_cli::script::{self, Dictionaries};

/// The directory of tables for a script: `tables` next to it, or one level up.
fn tables_for(file: &Path) -> Option<PathBuf> {
    let dir = file.parent()?;
    [dir.join("tables"), dir.join("../tables")]
        .into_iter()
        .find(|tables| tables.is_dir())
}

/// Runs the scripts and prints every case; a step that does not hold is
/// printed with the menu that was actually seen.
pub(crate) fn run(
    files: &[String],
    dict: Option<&Path>,
    default_dict: &Path,
    tables: Option<&Path>,
) -> ExitCode {
    let mut failed = 0;
    let mut cases = 0;
    for file in files {
        let path = Path::new(file);
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) => {
                eprintln!("hoho: {file}: {e}");
                return ExitCode::FAILURE;
            }
        };
        let parsed = match script::parse(&text) {
            Ok(parsed) => parsed,
            Err(message) => {
                eprintln!("hoho: {file}: {message}");
                return ExitCode::FAILURE;
            }
        };
        let dictionaries = match (dict, parsed.full) {
            (Some(dir), _) => Ok(Dictionaries::Dir(dir.to_path_buf())),
            (None, true) => Ok(Dictionaries::Dir(default_dict.to_path_buf())),
            (None, false) => match tables.map(Path::to_path_buf).or_else(|| tables_for(path)) {
                Some(dir) => Dictionaries::compile(&dir),
                None => Err("找不到劇本用的表（tables 資料夾）".to_owned()),
            },
        };
        let dictionaries = match dictionaries {
            Ok(dictionaries) => dictionaries,
            Err(message) => {
                eprintln!("hoho: {file}: {message}");
                return ExitCode::FAILURE;
            }
        };
        println!("{file}");
        let failures = script::run(&parsed, &dictionaries);
        for case in &parsed.cases {
            cases += 1;
            match failures.iter().find(|f| f.case == case.name) {
                None => println!("  通過　{}", case.name),
                Some(failure) => {
                    failed += 1;
                    println!("  不通過　{}", case.name);
                    println!("  第 {} 行{}", failure.line, failure.message);
                }
            }
        }
    }
    println!("{cases} 個個案，{failed} 個不通過");
    if failed == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
