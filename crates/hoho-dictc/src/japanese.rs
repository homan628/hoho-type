//! Compiles the Japanese tables into the word dictionary and the connection
//! data. The tables are described in `docs/ARCHITECTURE.md`.

use std::path::Path;

use hoho_core::{
    parse_feature, Conjugation, Form, JapaneseConnectionBuilder, JapaneseWordsBuilder,
};

use crate::table::Table;
use crate::{CompileError, CompiledJapanese};

const WORDS: &str = "ja_words.tsv";
const MATRIX: &str = "ja_matrix.tsv";
const POS: &str = "ja_pos.tsv";
const SEGMENT: &str = "ja_segment.tsv";

fn bad(dir: &Path, name: &str, what: impl Into<String>) -> CompileError {
    CompileError::BadTable(dir.join(name), what.into())
}

/// Reads every row of a table whose rows must all be well formed.
fn strict_rows<T>(
    dir: &Path,
    name: &'static str,
    table: &mut Table,
    mut parse: impl FnMut(usize, &[&str]) -> Option<T>,
) -> Result<Vec<T>, CompileError> {
    let mut rows = Vec::new();
    let mut failed = None;
    table.each_row(|fields| {
        if failed.is_some() {
            return false;
        }
        match parse(rows.len(), fields) {
            Some(row) => {
                rows.push(row);
                true
            }
            None => {
                failed = Some(rows.len());
                false
            }
        }
    });
    match failed {
        Some(row) => Err(bad(dir, name, format!("data row {} is malformed", row + 1))),
        None => Ok(rows),
    }
}

struct Pos {
    kind: Conjugation,
    form: Form,
    attaches: bool,
    as_previous: u16,
    as_next: u16,
    start_penalty: u16,
    end_penalty: u16,
    role: Role,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    Plain,
    Unknown,
    Number,
}

pub(crate) fn compile(dir: &Path) -> Result<Option<CompiledJapanese>, CompileError> {
    let mut words_table = Table::read(dir, WORDS)?;
    let mut matrix_table = Table::read(dir, MATRIX)?;
    let mut pos_table = Table::read(dir, POS)?;
    let mut segment_table = Table::read(dir, SEGMENT)?;
    let found = [
        (WORDS, words_table.found()),
        (MATRIX, matrix_table.found()),
        (POS, pos_table.found()),
        (SEGMENT, segment_table.found()),
    ];
    if found.iter().all(|(_, found)| !found) {
        return Ok(None);
    }
    if let Some((name, _)) = found.iter().find(|(_, found)| !found) {
        return Err(bad(dir, name, "missing; the four ja_ tables come together"));
    }
    let japanese = CompileError::Japanese;

    // ids: one row per id, in order.
    let pos = strict_rows(dir, POS, &mut pos_table, |row, fields| {
        let [id, feature, as_previous, as_next, start_penalty, end_penalty, role] = fields else {
            return None;
        };
        if id.parse::<usize>().ok()? != row {
            return None;
        }
        let (kind, form, attaches) = parse_feature(feature);
        Some(Pos {
            kind,
            form,
            attaches,
            as_previous: as_previous.parse().ok()?,
            as_next: as_next.parse().ok()?,
            start_penalty: start_penalty.parse().ok()?,
            end_penalty: end_penalty.parse().ok()?,
            role: match *role {
                "-" => Role::Plain,
                "unknown" => Role::Unknown,
                "number" => Role::Number,
                _ => return None,
            },
        })
    })?;
    let count = pos.len();
    let special = |role: Role| -> Result<u16, CompileError> {
        let mut ids = pos.iter().enumerate().filter(|(_, p)| p.role == role);
        match (ids.next(), ids.next()) {
            (Some((id, _)), None) => Ok(id as u16),
            _ => Err(bad(
                dir,
                POS,
                "exactly one id must be marked unknown and one number",
            )),
        }
    };
    let mut connection = JapaneseConnectionBuilder::new(count).map_err(japanese)?;
    connection
        .special_ids(special(Role::Unknown)?, special(Role::Number)?)
        .map_err(japanese)?;
    for (id, pos) in pos.iter().enumerate() {
        let id = id as u16;
        connection
            .classes(id, pos.as_previous, pos.as_next)
            .map_err(japanese)?;
        connection
            .penalties(id, pos.start_penalty, pos.end_penalty)
            .map_err(japanese)?;
        connection
            .inflection(id, pos.kind, pos.form, pos.attaches)
            .map_err(japanese)?;
    }

    // Where phrases start: a row per class of the previous word.
    let segment = strict_rows(dir, SEGMENT, &mut segment_table, |_, fields| {
        fields
            .iter()
            .map(|field| match *field {
                "0" => Some(false),
                "1" => Some(true),
                _ => None,
            })
            .collect::<Option<Vec<bool>>>()
    })?;
    connection.phrase_starts(segment).map_err(japanese)?;

    // Connection costs: row = right id of the previous word, column = left
    // id of the next word.
    let mut rows = 0usize;
    let mut failed = false;
    matrix_table.each_row(|fields| {
        if failed || rows >= count || fields.len() != count {
            failed = true;
            return false;
        }
        for (left, field) in fields.iter().enumerate() {
            let Ok(cost) = field.parse::<u16>() else {
                failed = true;
                return false;
            };
            // Both ids are below `count`, so setting the cost cannot fail.
            let _ = connection.cost(rows as u16, left as u16, cost);
        }
        rows += 1;
        true
    });
    if failed || rows != count {
        return Err(bad(
            dir,
            MATRIX,
            format!("must be {count} rows of {count} costs from 0 to 65535"),
        ));
    }
    let connection = connection.build().map_err(japanese)?;

    // Words: reading, left id, right id, cost, text.
    let mut words = JapaneseWordsBuilder::new(count);
    words_table.each_row(|fields| {
        let [reading, left, right, cost, text] = fields else {
            return false;
        };
        let (Ok(left), Ok(right), Ok(cost)) = (
            left.parse::<u16>(),
            right.parse::<u16>(),
            cost.parse::<u16>(),
        ) else {
            return false;
        };
        words.add(reading, left, right, cost, text).is_ok()
    });
    let keys = words.key_count();
    let entries = words.entry_count();
    let words = words.build().map_err(japanese)?;

    Ok(Some(CompiledJapanese {
        words,
        connection,
        keys,
        entries,
        ids: count,
        tables: [words_table, matrix_table, pos_table, segment_table]
            .into_iter()
            .map(Table::report)
            .collect(),
    }))
}
