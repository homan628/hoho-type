use std::path::PathBuf;
use std::process::ExitCode;

const USAGE: &str = "usage: hoho-dictc [--tsv <dir>] [--out <dir>]

Compiles the tables in <tsv> (default data/tsv) into dictionary files
in <out> (default data/dict).";

fn main() -> ExitCode {
    let mut tsv = PathBuf::from("data/tsv");
    let mut out = PathBuf::from("data/dict");
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--tsv" | "--out" => {
                let Some(value) = args.next() else {
                    eprintln!("{arg} needs a directory\n{USAGE}");
                    return ExitCode::from(2);
                };
                if arg == "--tsv" {
                    tsv = PathBuf::from(value);
                } else {
                    out = PathBuf::from(value);
                }
            }
            "-h" | "--help" => {
                println!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            _ => {
                eprintln!("unknown argument {arg}\n{USAGE}");
                return ExitCode::from(2);
            }
        }
    }

    let compiled = hoho_dictc::compile_all(&tsv).and_then(|(output, japanese)| {
        hoho_dictc::write_to_dir(&out, &output, japanese.as_ref())?;
        Ok((output, japanese))
    });
    let (output, japanese) = match compiled {
        Ok(compiled) => compiled,
        Err(e) => {
            eprintln!("hoho-dictc: {e}");
            return ExitCode::FAILURE;
        }
    };

    println!("tables in {}", tsv.display());
    let japanese_tables = japanese.iter().flat_map(|j| &j.tables);
    for table in output.tables.iter().chain(japanese_tables) {
        if !table.found {
            println!("  {:<14} missing", table.name);
            continue;
        }
        print!(
            "  {:<14} {:>8} rows, {} skipped",
            table.name, table.rows, table.skipped
        );
        if table.skipped > 0 {
            print!(" (first at lines {:?})", table.skipped_lines);
        }
        println!();
    }
    println!("dictionaries in {}", out.display());
    for dict in &output.dicts {
        println!(
            "  {:<14} {:>8} keys {:>8} entries {:>10} bytes",
            dict.kind.file_name(),
            dict.keys,
            dict.entries,
            dict.bytes.len()
        );
    }
    if let Some(japanese) = &japanese {
        println!(
            "  {:<14} {:>8} keys {:>8} entries {:>10} bytes",
            hoho_core::JAPANESE_WORDS_FILE,
            japanese.keys,
            japanese.entries,
            japanese.words.len()
        );
        println!(
            "  {:<14} {:>8} ids  {:>17} {:>10} bytes",
            hoho_core::JAPANESE_CONNECTION_FILE,
            japanese.ids,
            "",
            japanese.connection.len()
        );
    }
    ExitCode::SUCCESS
}
