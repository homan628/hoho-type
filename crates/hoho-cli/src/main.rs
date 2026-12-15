//! `hoho`: command line tool for the hoho type engine.

#![forbid(unsafe_code)]

mod bench;
mod hitrate;
mod ja_eval;
mod lookup;
mod run_script;
mod type_keys;

use std::path::PathBuf;
use std::process::ExitCode;

const USAGE: &str = "usage:
  hoho lookup <letters> [--dict <dir>] [--limit N] [--digits-first]
  hoho bench [--dict <dir>]
  hoho script <file>... [--dict <dir>] [--tables <dir>]
  hoho type [--keys <keys>] [--user <dir>] [--set <name=value ...>] [--dict <dir>]
  hoho hitrate [--typist quick|cangjie|jyutping|pinyin] [--english] [--primary auto|fixed]
               [--unit word|char] [--codes first|last] [--learn] [--misses N]
               [--sample N] [--raw-text]
               [--tune name=nats]...
               [--dict <dir>] [--corpus <dir>] [--tsv <dir>] [--own <dir>]
  hoho ja-eval [--dict <dir>] [--raw <dir>] [--show] [--end-penalties] [--digits-first]

--dict           directory with the compiled dictionaries (default data/dict)
--keys           keys to press, one JSON line per key; without it keys are
                 read line by line from the terminal
--user           directory for learning and settings (default: a temporary
                 one that is removed afterwards)
--set            settings for this run, as in a typing script
--typist         how the simulated typist types Chinese (default quick)
--english        the typist also types the English words of the corpus
--primary        fixed: the main way of typing is set to the typist's (default);
                 auto: left to be found, which without learning never happens
--unit           type word by word (default) or character by character
--codes          which Cangjie code the Quick or Cangjie typist types for a
                 character with several: the first in cangjie.tsv (default)
                 or the last
--learn          the engine learns from the typist's choices as it goes
--misses         list the N most frequent misses
--sample         type only every N-th utterance
--raw-text       type the corpus as written, without the dictionary's rewrites
--tune           change a number the order depends on, for measuring
--corpus         directory with the HKCanCor .cha files (default data/raw/hkcancor)
--tsv            directory with the tables (default data/tsv)
--own            directory with the project's own data (default data/own)
--tables         directory with the tables a script runs on (default: the
                 `tables` directory next to the script, or one level up)
--limit          most candidates per reading in each category (default 10)
--raw            directory with the downloaded test files (default data/raw)
--show           list the sentences that differ from the expected text
--end-penalties  apply the penalties at the start and end of a sentence
--digits-first   write Japanese numbers in digits first, in kanji second";

struct Args {
    command: String,
    input: Option<String>,
    more: Vec<String>,
    dict_given: bool,
    tables: Option<PathBuf>,
    keys: Option<String>,
    user: Option<PathBuf>,
    set: Option<String>,
    corpus: PathBuf,
    tsv: PathBuf,
    own: PathBuf,
    hitrate: hitrate::Options,
    dict: PathBuf,
    limit: usize,
    raw: PathBuf,
    show: bool,
    end_penalties: bool,
    digits_first: bool,
}

fn parse_args() -> Result<Args, String> {
    let mut raw = std::env::args().skip(1);
    let command = raw.next().ok_or("missing command")?;
    let mut args = Args {
        command,
        input: None,
        more: Vec::new(),
        dict_given: false,
        tables: None,
        keys: None,
        user: None,
        set: None,
        corpus: PathBuf::from("data/raw/hkcancor"),
        tsv: PathBuf::from("data/tsv"),
        own: PathBuf::from("data/own"),
        hitrate: hitrate::Options {
            typist: hoho_core::Reading::Quick,
            english: false,
            fixed_primary: true,
            by_character: false,
            misses: 0,
            raw_text: false,
            tune: Vec::new(),
            sample: 1,
            learn: false,
            codes: hitrate::CodeChoice::First,
        },
        dict: PathBuf::from("data/dict"),
        limit: 10,
        raw: PathBuf::from("data/raw"),
        show: false,
        end_penalties: false,
        digits_first: false,
    };
    while let Some(arg) = raw.next() {
        match arg.as_str() {
            "--dict" => {
                args.dict = PathBuf::from(raw.next().ok_or("--dict needs a directory")?);
                args.dict_given = true;
            }
            "--tables" => {
                args.tables = Some(PathBuf::from(
                    raw.next().ok_or("--tables needs a directory")?,
                ));
            }
            "--limit" => {
                let value = raw.next().ok_or("--limit needs a number")?;
                args.limit = value
                    .parse()
                    .map_err(|_| format!("--limit: {value} is not a number"))?;
            }
            "--raw" => {
                args.raw = PathBuf::from(raw.next().ok_or("--raw needs a directory")?);
            }
            "--keys" => args.keys = Some(raw.next().ok_or("--keys needs the keys")?),
            "--user" => {
                args.user = Some(PathBuf::from(raw.next().ok_or("--user needs a directory")?));
            }
            "--set" => args.set = Some(raw.next().ok_or("--set needs name=value")?),
            "--corpus" => {
                args.corpus = PathBuf::from(raw.next().ok_or("--corpus needs a directory")?);
            }
            "--tsv" => {
                args.tsv = PathBuf::from(raw.next().ok_or("--tsv needs a directory")?);
            }
            "--own" => {
                args.own = PathBuf::from(raw.next().ok_or("--own needs a directory")?);
            }
            "--typist" => {
                let value = raw.next().ok_or("--typist needs a name")?;
                args.hitrate.typist = hoho_core::Reading::from_name(&value)
                    .filter(|r| hoho_core::Reading::CHINESE_METHODS.contains(r))
                    .ok_or(format!("--typist: {value} is not a way of typing Chinese"))?;
            }
            "--english" => args.hitrate.english = true,
            "--learn" => args.hitrate.learn = true,
            "--raw-text" => args.hitrate.raw_text = true,
            "--primary" => {
                args.hitrate.fixed_primary = match raw.next().as_deref() {
                    Some("fixed") => true,
                    Some("auto") => false,
                    _ => return Err("--primary is fixed or auto".to_owned()),
                };
            }
            "--codes" => {
                args.hitrate.codes = match raw.next().as_deref() {
                    Some("first") => hitrate::CodeChoice::First,
                    Some("last") => hitrate::CodeChoice::Last,
                    _ => return Err("--codes is first or last".to_owned()),
                };
            }
            "--unit" => {
                args.hitrate.by_character = match raw.next().as_deref() {
                    Some("word") => false,
                    Some("char") => true,
                    _ => return Err("--unit is word or char".to_owned()),
                };
            }
            "--misses" | "--sample" => {
                let value = raw.next().ok_or(format!("{arg} needs a number"))?;
                let number: usize = value
                    .parse()
                    .map_err(|_| format!("{arg}: {value} is not a number"))?;
                if arg == "--misses" {
                    args.hitrate.misses = number;
                } else {
                    args.hitrate.sample = number;
                }
            }
            "--tune" => args
                .hitrate
                .tune
                .push(raw.next().ok_or("--tune needs name=value")?),
            "--show" => args.show = true,
            "--end-penalties" => args.end_penalties = true,
            "--digits-first" => args.digits_first = true,
            _ if arg.starts_with("--") => return Err(format!("unknown option {arg}")),
            _ if args.input.is_none() => args.input = Some(arg),
            _ if args.command == "script" => args.more.push(arg),
            _ => return Err(format!("unexpected argument {arg}")),
        }
    }
    Ok(args)
}

fn main() -> ExitCode {
    let args = match parse_args() {
        Ok(args) => args,
        Err(message) => {
            eprintln!("hoho: {message}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    let result = match (args.command.as_str(), &args.input) {
        ("lookup", Some(input)) => lookup::run(&args.dict, input, args.limit, !args.digits_first),
        ("bench", None) => bench::run(&args.dict),
        ("type", None) => {
            let run = type_keys::run(
                &args.dict,
                args.user.as_deref(),
                args.keys.as_deref(),
                args.set.as_deref(),
            );
            return match run {
                Ok(()) => ExitCode::SUCCESS,
                Err(message) => {
                    eprintln!("hoho: {message}\n{}", type_keys::KEY_HELP);
                    ExitCode::FAILURE
                }
            };
        }
        ("hitrate", None) => {
            let run = hitrate::run(
                &args.dict,
                &args.corpus,
                &args.tsv,
                &args.own,
                &args.hitrate,
            );
            return match run {
                Ok(()) => ExitCode::SUCCESS,
                Err(message) => {
                    eprintln!("hoho: {message}");
                    ExitCode::FAILURE
                }
            };
        }
        ("script", Some(first)) => {
            let mut files = vec![first.clone()];
            files.extend(args.more.iter().cloned());
            let dict = args.dict_given.then_some(args.dict.as_path());
            return run_script::run(&files, dict, &args.dict, args.tables.as_deref());
        }
        ("ja-eval", None) => ja_eval::run(
            &args.dict,
            &args.raw,
            args.show,
            args.end_penalties,
            !args.digits_first,
        ),
        ("help" | "-h" | "--help", _) => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("hoho: {e}");
            ExitCode::FAILURE
        }
    }
}
