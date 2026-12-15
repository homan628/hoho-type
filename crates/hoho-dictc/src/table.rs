use std::path::Path;

use crate::{CompileError, TableReport};

const REPORTED_LINES: usize = 5;

/// The contents of one table file.
pub(crate) struct Table {
    name: &'static str,
    text: Option<String>,
    rows: usize,
    skipped: usize,
    skipped_lines: Vec<usize>,
}

impl Table {
    /// Reads `name` from `dir`. A missing file gives an empty table.
    pub(crate) fn read(dir: &Path, name: &'static str) -> Result<Table, CompileError> {
        let path = dir.join(name);
        let text = match std::fs::read(&path) {
            Ok(bytes) => Some(String::from_utf8(bytes).map_err(|e| {
                CompileError::Io(
                    path.clone(),
                    std::io::Error::new(std::io::ErrorKind::InvalidData, e),
                )
            })?),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(CompileError::Io(path, e)),
        };
        Ok(Table {
            name,
            text,
            rows: 0,
            skipped: 0,
            skipped_lines: Vec::new(),
        })
    }

    pub(crate) fn found(&self) -> bool {
        self.text.is_some()
    }

    /// Calls `row` with the fields of every data row. A row that returns
    /// `false` is counted as skipped.
    pub(crate) fn each_row(&mut self, mut row: impl FnMut(&[&str]) -> bool) {
        let Some(text) = self.text.as_deref() else {
            return;
        };
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        let mut fields: Vec<&str> = Vec::new();
        for (number, line) in text.lines().enumerate() {
            let line = line.strip_suffix('\r').unwrap_or(line);
            if line.trim().is_empty() || line.starts_with('#') {
                continue;
            }
            fields.clear();
            fields.extend(line.split('\t').map(str::trim));
            self.rows += 1;
            if !row(&fields) {
                self.skipped += 1;
                if self.skipped_lines.len() < REPORTED_LINES {
                    self.skipped_lines.push(number + 1);
                }
            }
        }
    }

    pub(crate) fn report(self) -> TableReport {
        TableReport {
            name: self.name,
            found: self.text.is_some(),
            rows: self.rows,
            skipped: self.skipped,
            skipped_lines: self.skipped_lines,
        }
    }
}
