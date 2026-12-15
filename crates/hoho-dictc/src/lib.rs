//! Compiles the text tables in `data/tsv` into hoho type dictionary files.
//!
//! The table formats are described in `docs/ARCHITECTURE.md`.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod compile;
mod japanese;
mod table;

use std::fmt;
use std::path::{Path, PathBuf};

use hoho_core::{DictError, DictKind, JAPANESE_CONNECTION_FILE, JAPANESE_WORDS_FILE};

pub use compile::{letters_only, quick_code, reading_key, FREQ_TOTAL, MISSING_FREQ};

/// One compiled dictionary, ready to be written or loaded.
#[derive(Clone, Debug)]
pub struct Compiled {
    /// The kind of table.
    pub kind: DictKind,
    /// The file contents.
    pub bytes: Vec<u8>,
    /// Number of keys.
    pub keys: usize,
    /// Number of entries.
    pub entries: usize,
}

/// What was read from one input table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TableReport {
    /// File name of the table.
    pub name: &'static str,
    /// Whether the file exists.
    pub found: bool,
    /// Data rows read.
    pub rows: usize,
    /// Rows left out because they are malformed or unusable.
    pub skipped: usize,
    /// Line numbers of the first few skipped rows.
    pub skipped_lines: Vec<usize>,
}

/// The result of compiling a directory of tables.
#[derive(Clone, Debug)]
pub struct Output {
    /// The dictionaries that could be built from the tables present.
    pub dicts: Vec<Compiled>,
    /// One report per known input table.
    pub tables: Vec<TableReport>,
}

/// The compiled Japanese files: the word dictionary and the connection data.
#[derive(Clone, Debug)]
pub struct CompiledJapanese {
    /// The contents of the word dictionary file.
    pub words: Vec<u8>,
    /// The contents of the connection file.
    pub connection: Vec<u8>,
    /// Number of readings.
    pub keys: usize,
    /// Number of words.
    pub entries: usize,
    /// Number of connection ids.
    pub ids: usize,
    /// One report per Japanese table.
    pub tables: Vec<TableReport>,
}

/// Errors from compiling tables.
#[derive(Debug)]
pub enum CompileError {
    /// A file could not be read or written.
    Io(PathBuf, std::io::Error),
    /// A dictionary could not be built.
    Dict(DictKind, DictError),
    /// None of the known tables exists in the directory.
    NoTables(PathBuf),
    /// A Japanese file could not be built.
    Japanese(DictError),
    /// A table that must be complete is missing or has a malformed row.
    BadTable(PathBuf, String),
}

impl fmt::Display for CompileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CompileError::Io(path, e) => write!(f, "{}: {e}", path.display()),
            CompileError::Dict(kind, e) => write!(f, "{}: {e}", kind.name()),
            CompileError::NoTables(dir) => write!(f, "no tables found in {}", dir.display()),
            CompileError::Japanese(e) => write!(f, "japanese: {e}"),
            CompileError::BadTable(path, what) => write!(f, "{}: {what}", path.display()),
        }
    }
}

impl std::error::Error for CompileError {}

/// Compiles the tables in `tsv_dir` in memory.
pub fn compile(tsv_dir: &Path) -> Result<Output, CompileError> {
    compile::compile(tsv_dir)
}

/// Compiles the Japanese tables in `tsv_dir` in memory.
///
/// Returns `None` when the directory has none of them.
pub fn compile_japanese(tsv_dir: &Path) -> Result<Option<CompiledJapanese>, CompileError> {
    japanese::compile(tsv_dir)
}

/// Writes compiled dictionaries into `out_dir`, each under its own file name.
pub fn write_to_dir(
    out_dir: &Path,
    output: &Output,
    japanese: Option<&CompiledJapanese>,
) -> Result<(), CompileError> {
    std::fs::create_dir_all(out_dir).map_err(|e| CompileError::Io(out_dir.to_path_buf(), e))?;
    let mut files: Vec<(String, &[u8])> = output
        .dicts
        .iter()
        .map(|dict| (dict.kind.file_name(), dict.bytes.as_slice()))
        .collect();
    if let Some(japanese) = japanese {
        files.push((JAPANESE_WORDS_FILE.to_owned(), &japanese.words));
        files.push((JAPANESE_CONNECTION_FILE.to_owned(), &japanese.connection));
    }
    // Reusing an output folder after removing an optional table would
    // silently keep the old dictionary active. Refuse before any writes.
    for name in DictKind::ALL
        .into_iter()
        .chain(DictKind::OPTIONAL)
        .map(DictKind::file_name)
        .chain([
            JAPANESE_WORDS_FILE.to_owned(),
            JAPANESE_CONNECTION_FILE.to_owned(),
        ])
    {
        let path = out_dir.join(&name);
        if !files.iter().any(|(current, _)| current == &name)
            && path
                .try_exists()
                .map_err(|e| CompileError::Io(path.clone(), e))?
        {
            return Err(CompileError::Io(
                path,
                std::io::Error::new(
                    std::io::ErrorKind::AlreadyExists,
                    "obsolete dictionary in output directory, rebuild into a clean --out directory",
                ),
            ));
        }
    }
    for (name, bytes) in files {
        let path = out_dir.join(&name);
        let temp = out_dir.join(format!("{name}.tmp"));
        std::fs::write(&temp, bytes).map_err(|e| CompileError::Io(temp.clone(), e))?;
        std::fs::rename(&temp, &path).map_err(|e| CompileError::Io(path.clone(), e))?;
    }
    Ok(())
}

/// Compiles every table in `tsv_dir` in memory, the Japanese ones included.
///
/// A directory with the Japanese tables alone is enough.
pub fn compile_all(tsv_dir: &Path) -> Result<(Output, Option<CompiledJapanese>), CompileError> {
    let japanese = compile_japanese(tsv_dir)?;
    let output = match compile(tsv_dir) {
        Ok(output) => output,
        Err(CompileError::NoTables(_)) if japanese.is_some() => Output {
            dicts: Vec::new(),
            tables: Vec::new(),
        },
        Err(e) => return Err(e),
    };
    Ok((output, japanese))
}

/// Compiles the tables in `tsv_dir`, the Japanese ones included, and writes
/// one file per dictionary into `out_dir`.
pub fn compile_to_dir(tsv_dir: &Path, out_dir: &Path) -> Result<Output, CompileError> {
    let (output, japanese) = compile_all(tsv_dir)?;
    write_to_dir(out_dir, &output, japanese.as_ref())?;
    Ok(output)
}
