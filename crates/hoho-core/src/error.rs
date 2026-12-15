use std::fmt;
use std::path::PathBuf;

use crate::kind::DictKind;

/// Errors from reading or building dictionary files.
#[derive(Debug)]
pub enum DictError {
    /// The file could not be read or written.
    Io(std::io::Error),
    /// The file is shorter than a dictionary header.
    TooShort,
    /// The file does not start with the dictionary magic bytes.
    BadMagic,
    /// The file was written by a format version this build cannot read.
    UnsupportedVersion(u32),
    /// The header or a section is inconsistent with the file contents.
    Corrupt(&'static str),
    /// The stored checksum does not match the file contents.
    ChecksumMismatch,
    /// The file holds a different kind of table than the one asked for.
    WrongKind {
        /// The kind the caller expected.
        expected: DictKind,
        /// The kind code found in the file header.
        found: u32,
    },
    /// No dictionary file was found in the directory.
    NoDictionaries(PathBuf),
    /// An entry given to the builder is not allowed.
    InvalidEntry(&'static str),
    /// The dictionary exceeds a size limit of the format.
    TooLarge(&'static str),
    /// An error tied to one file.
    File {
        /// The file the error belongs to.
        path: PathBuf,
        /// The underlying error.
        source: Box<DictError>,
    },
}

impl DictError {
    pub(crate) fn in_file(self, path: impl Into<PathBuf>) -> DictError {
        DictError::File {
            path: path.into(),
            source: Box::new(self),
        }
    }
}

impl fmt::Display for DictError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DictError::Io(e) => write!(f, "i/o error: {e}"),
            DictError::TooShort => write!(f, "file is too short to be a dictionary"),
            DictError::BadMagic => write!(f, "not a hoho dictionary file"),
            DictError::UnsupportedVersion(v) => {
                write!(f, "unsupported dictionary format version {v}")
            }
            DictError::Corrupt(what) => write!(f, "dictionary is corrupt: {what}"),
            DictError::ChecksumMismatch => write!(f, "dictionary checksum does not match"),
            DictError::WrongKind { expected, found } => write!(
                f,
                "expected a {} dictionary, found kind code {found}",
                expected.name()
            ),
            DictError::NoDictionaries(dir) => {
                write!(f, "no dictionary files in {}", dir.display())
            }
            DictError::InvalidEntry(what) => write!(f, "invalid entry: {what}"),
            DictError::TooLarge(what) => write!(f, "dictionary too large: {what}"),
            DictError::File { path, source } => write!(f, "{}: {source}", path.display()),
        }
    }
}

impl std::error::Error for DictError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            DictError::Io(e) => Some(e),
            DictError::File { source, .. } => Some(source.as_ref()),
            _ => None,
        }
    }
}

impl From<std::io::Error> for DictError {
    fn from(e: std::io::Error) -> Self {
        DictError::Io(e)
    }
}
