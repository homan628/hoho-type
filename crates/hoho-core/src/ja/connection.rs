//! The Japanese connection file. All integers are little-endian.
//!
//! ```text
//! header   64 bytes
//! matrix   pos_count² * 2      u16 cost of putting a word after another,
//!                              at [left id of the next word][right id of
//!                              the previous word]
//! ids      pos_count * 14      per id: phrase class as a previous word u16,
//!                              phrase class as a next word u16, penalty at
//!                              the start of a sentence u16, penalty at the
//!                              end u16, conjugation type u16, conjugation
//!                              form u16, attaches to the word before u16
//! phrases  ⌈classes / 8⌉       bit [class of the previous word][class of
//!                              the next word]: a phrase (文節) starts
//!                              between the two words
//! ```
//!
//! Version 1 stores only the first four fields of each id (8 bytes).
//! The matrix is stored by the left id of the next word because that is how
//! the lattice reads it: one next word against every word that ends before it.

use std::ops::Range;
use std::path::Path;

use crate::error::DictError;
use crate::format::{file_checksum, read_u16, read_u32, read_u64, CHECKSUM_OFFSET, HEADER_LEN};
use crate::ja::inflection::{Conjugation, Form};
use crate::ja::words::JAPANESE_FORMAT_VERSION;
use crate::storage::Storage;

const MAGIC: [u8; 8] = *b"HOHOJACN";
const V1_ID_LEN: usize = 8;
const ID_LEN: usize = 14;

/// The read-only Japanese connection data: the cost of every pair of
/// neighbouring words, where phrases start, and which ids stand for unknown
/// text.
pub struct JapaneseConnection {
    storage: Storage,
    pos_count: u32,
    left_classes: u32,
    right_classes: u32,
    unknown_id: u16,
    number_id: u16,
    matrix_at: usize,
    ids_at: usize,
    id_len: usize,
    phrases: Range<usize>,
}

impl std::fmt::Debug for JapaneseConnection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("JapaneseConnection")
            .field("pos_count", &self.pos_count)
            .field("left_classes", &self.left_classes)
            .field("right_classes", &self.right_classes)
            .finish()
    }
}

impl JapaneseConnection {
    /// Maps a connection file into memory and checks its header and checksum.
    pub fn open(path: impl AsRef<Path>) -> Result<JapaneseConnection, DictError> {
        JapaneseConnection::from_storage(Storage::open(path.as_ref())?, true)
    }

    /// Like [`JapaneseConnection::open`] but skips the checksum, which reads the whole file.
    pub fn open_trusted(path: impl AsRef<Path>) -> Result<JapaneseConnection, DictError> {
        JapaneseConnection::from_storage(Storage::open(path.as_ref())?, false)
    }

    /// Reads connection data from memory and checks its header and checksum.
    pub fn from_bytes(bytes: Vec<u8>) -> Result<JapaneseConnection, DictError> {
        JapaneseConnection::from_storage(Storage::Owned(bytes), true)
    }

    fn from_storage(storage: Storage, verify: bool) -> Result<JapaneseConnection, DictError> {
        let bytes = storage.bytes();
        if bytes.len() < HEADER_LEN {
            return Err(DictError::TooShort);
        }
        if bytes[0..8] != MAGIC {
            return Err(DictError::BadMagic);
        }
        let field32 = |at| read_u32(bytes, at).ok_or(DictError::TooShort);
        let version = field32(8)?;
        let id_len = match version {
            1 => V1_ID_LEN,
            JAPANESE_FORMAT_VERSION => ID_LEN,
            _ => return Err(DictError::UnsupportedVersion(version)),
        };
        let pos_count = field32(12)?;
        let left_classes = field32(16)?;
        let right_classes = field32(20)?;
        let unknown_id = field32(24)?;
        let number_id = field32(28)?;
        let checksum = read_u64(bytes, CHECKSUM_OFFSET).ok_or(DictError::TooShort)?;

        if pos_count == 0 || pos_count > u32::from(u16::MAX) + 1 {
            return Err(DictError::Corrupt("id count"));
        }
        if unknown_id >= pos_count || number_id >= pos_count {
            return Err(DictError::Corrupt("special id"));
        }
        if left_classes == 0
            || right_classes == 0
            || left_classes > pos_count
            || right_classes > pos_count
        {
            return Err(DictError::Corrupt("phrase classes"));
        }
        let count = pos_count as usize;
        let matrix_len = count
            .checked_mul(count)
            .and_then(|n| n.checked_mul(2))
            .ok_or(DictError::Corrupt("id count"))?;
        let ids_len = count * id_len;
        let phrases_len = (left_classes as usize * right_classes as usize).div_ceil(8);
        let matrix_at = HEADER_LEN;
        let ids_at = matrix_at
            .checked_add(matrix_len)
            .ok_or(DictError::Corrupt("id count"))?;
        let phrases_at = ids_at
            .checked_add(ids_len)
            .ok_or(DictError::Corrupt("id count"))?;
        let end = phrases_at
            .checked_add(phrases_len)
            .ok_or(DictError::Corrupt("phrase classes"))?;
        if end != bytes.len() {
            return Err(DictError::Corrupt("file length"));
        }
        if verify {
            storage.verify(checksum)?;
        }
        Ok(JapaneseConnection {
            storage,
            pos_count,
            left_classes,
            right_classes,
            unknown_id: unknown_id as u16,
            number_id: number_id as u16,
            matrix_at,
            ids_at,
            id_len,
            phrases: phrases_at..end,
        })
    }

    /// Number of connection ids. Id 0 is the start and the end of a sentence.
    pub fn pos_count(&self) -> usize {
        self.pos_count as usize
    }

    /// Size of the file in bytes.
    pub fn byte_len(&self) -> usize {
        self.storage.bytes().len()
    }

    /// The id given to text that is not in the dictionary.
    pub fn unknown_id(&self) -> u16 {
        self.unknown_id
    }

    /// The id given to Arabic digits that are not in the dictionary.
    pub fn number_id(&self) -> u16 {
        self.number_id
    }

    /// The cost of a word with `next_left` right after a word with
    /// `previous_right`, `-500 × ln(probability)`. Ids out of range cost the most.
    pub fn cost(&self, previous_right: u16, next_left: u16) -> u16 {
        self.costs_into(next_left)
            .and_then(|column| read_u16(column, usize::from(previous_right) * 2))
            .unwrap_or(u16::MAX)
    }

    /// The costs of every previous right id against one next left id, two
    /// bytes each.
    pub(crate) fn costs_into(&self, next_left: u16) -> Option<&[u8]> {
        let count = self.pos_count as usize;
        if usize::from(next_left) >= count {
            return None;
        }
        let start = self.matrix_at + usize::from(next_left) * count * 2;
        self.storage.bytes().get(start..start + count * 2)
    }

    fn id_field(&self, id: u16, field: usize) -> Option<u16> {
        if u32::from(id) >= self.pos_count || field >= self.id_len / 2 {
            return None;
        }
        read_u16(
            self.storage.bytes(),
            self.ids_at + usize::from(id) * self.id_len + field * 2,
        )
    }

    /// Whether a phrase (文節) starts between a word with `previous_right`
    /// and a word with `next_left`. Unreadable data counts as a start.
    pub fn is_phrase_start(&self, previous_right: u16, next_left: u16) -> bool {
        let (Some(left), Some(right)) = (
            self.id_field(previous_right, 0),
            self.id_field(next_left, 1),
        ) else {
            return true;
        };
        if u32::from(left) >= self.left_classes || u32::from(right) >= self.right_classes {
            return true;
        }
        let bit = usize::from(left) * self.right_classes as usize + usize::from(right);
        self.storage
            .bytes()
            .get(self.phrases.start + bit / 8)
            .is_none_or(|byte| byte >> (bit % 8) & 1 == 1)
    }

    /// The penalty for a word with `left_id` at the start of a sentence.
    pub fn start_penalty(&self, left_id: u16) -> u16 {
        self.id_field(left_id, 2).unwrap_or(0)
    }

    /// The penalty for a word with `right_id` at the end of a sentence.
    pub fn end_penalty(&self, right_id: u16) -> u16 {
        self.id_field(right_id, 3).unwrap_or(0)
    }

    /// The conjugation type and form of words with `id`.
    pub fn conjugation(&self, id: u16) -> (Conjugation, Form) {
        (
            Conjugation::from_code(self.id_field(id, 4).unwrap_or(0)),
            Form::from_code(self.id_field(id, 5).unwrap_or(0)),
        )
    }

    /// Whether words with `id` attach to the word before them: auxiliaries,
    /// particles, 非自立 and 接尾 verbs and adjectives.
    pub fn attaches(&self, id: u16) -> bool {
        self.id_field(id, 6).unwrap_or(0) != 0
    }
}

/// Collects Japanese connection data and writes it as a connection file.
#[derive(Debug)]
pub struct JapaneseConnectionBuilder {
    pos_count: usize,
    // [left id of the next word][right id of the previous word]
    matrix: Vec<u16>,
    // class as previous word, class as next word, start penalty, end
    // penalty, conjugation type, conjugation form, attaches
    ids: Vec<[u16; 7]>,
    // [class as previous word][class as next word]
    phrases: Vec<Vec<bool>>,
    unknown_id: u16,
    number_id: u16,
}

impl JapaneseConnectionBuilder {
    /// Starts connection data for `pos_count` ids, all costs zero, every
    /// pair of words a phrase start.
    pub fn new(pos_count: usize) -> Result<JapaneseConnectionBuilder, DictError> {
        if pos_count == 0 || pos_count > usize::from(u16::MAX) + 1 {
            return Err(DictError::InvalidEntry("id count"));
        }
        Ok(JapaneseConnectionBuilder {
            pos_count,
            matrix: vec![0; pos_count * pos_count],
            ids: vec![[0; 7]; pos_count],
            phrases: vec![vec![true]],
            unknown_id: 0,
            number_id: 0,
        })
    }

    fn check(&self, id: u16) -> Result<usize, DictError> {
        let id = usize::from(id);
        if id < self.pos_count {
            Ok(id)
        } else {
            Err(DictError::InvalidEntry("id out of range"))
        }
    }

    /// Sets the cost of a word with `next_left` right after a word with `previous_right`.
    pub fn cost(
        &mut self,
        previous_right: u16,
        next_left: u16,
        cost: u16,
    ) -> Result<(), DictError> {
        let (right, left) = (self.check(previous_right)?, self.check(next_left)?);
        self.matrix[left * self.pos_count + right] = cost;
        Ok(())
    }

    /// Sets the phrase classes of an id: one for when it is the right id of
    /// the previous word, one for when it is the left id of the next word.
    pub fn classes(&mut self, id: u16, as_previous: u16, as_next: u16) -> Result<(), DictError> {
        let id = self.check(id)?;
        self.ids[id][0] = as_previous;
        self.ids[id][1] = as_next;
        Ok(())
    }

    /// Sets the penalties of an id at the start and at the end of a sentence.
    pub fn penalties(&mut self, id: u16, start: u16, end: u16) -> Result<(), DictError> {
        let id = self.check(id)?;
        self.ids[id][2] = start;
        self.ids[id][3] = end;
        Ok(())
    }

    /// Sets what the feature of an id says: its conjugation type and form,
    /// and whether its words attach to the word before them.
    pub fn inflection(
        &mut self,
        id: u16,
        kind: Conjugation,
        form: Form,
        attaches: bool,
    ) -> Result<(), DictError> {
        let id = self.check(id)?;
        self.ids[id][4] = kind.code();
        self.ids[id][5] = form.code();
        self.ids[id][6] = u16::from(attaches);
        Ok(())
    }

    /// Sets the table that tells where phrases start: one row per class of
    /// the previous word, one column per class of the next word.
    pub fn phrase_starts(&mut self, table: Vec<Vec<bool>>) -> Result<(), DictError> {
        let width = table.first().map_or(0, Vec::len);
        if width == 0 || table.iter().any(|row| row.len() != width) {
            return Err(DictError::InvalidEntry("phrase table"));
        }
        self.phrases = table;
        Ok(())
    }

    /// Sets the ids given to unknown text and to Arabic digits.
    pub fn special_ids(&mut self, unknown: u16, number: u16) -> Result<(), DictError> {
        self.check(unknown)?;
        self.check(number)?;
        self.unknown_id = unknown;
        self.number_id = number;
        Ok(())
    }

    /// Builds the file contents.
    pub fn build(self) -> Result<Vec<u8>, DictError> {
        let left_classes = self.phrases.len();
        let right_classes = self.phrases[0].len();
        if left_classes > self.pos_count || right_classes > self.pos_count {
            return Err(DictError::InvalidEntry("phrase table"));
        }
        if self
            .ids
            .iter()
            .any(|id| usize::from(id[0]) >= left_classes || usize::from(id[1]) >= right_classes)
        {
            return Err(DictError::InvalidEntry("phrase class out of range"));
        }
        let mut bits = vec![0u8; (left_classes * right_classes).div_ceil(8)];
        for (left, row) in self.phrases.iter().enumerate() {
            for (right, &starts) in row.iter().enumerate() {
                if starts {
                    let bit = left * right_classes + right;
                    bits[bit / 8] |= 1 << (bit % 8);
                }
            }
        }

        let mut file =
            Vec::with_capacity(HEADER_LEN + self.matrix.len() * 2 + self.ids.len() * ID_LEN);
        file.extend_from_slice(&MAGIC);
        file.extend_from_slice(&JAPANESE_FORMAT_VERSION.to_le_bytes());
        file.extend_from_slice(&(self.pos_count as u32).to_le_bytes());
        file.extend_from_slice(&(left_classes as u32).to_le_bytes());
        file.extend_from_slice(&(right_classes as u32).to_le_bytes());
        file.extend_from_slice(&u32::from(self.unknown_id).to_le_bytes());
        file.extend_from_slice(&u32::from(self.number_id).to_le_bytes());
        file.resize(HEADER_LEN, 0);
        for cost in &self.matrix {
            file.extend_from_slice(&cost.to_le_bytes());
        }
        for id in &self.ids {
            for field in id {
                file.extend_from_slice(&field.to_le_bytes());
            }
        }
        file.extend_from_slice(&bits);
        let checksum = file_checksum(&file).ok_or(DictError::TooShort)?;
        file[CHECKSUM_OFFSET..HEADER_LEN].copy_from_slice(&checksum.to_le_bytes());
        Ok(file)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ja::{Japanese, JapaneseWords, JapaneseWordsBuilder};

    fn v1(mut file: Vec<u8>) -> Vec<u8> {
        file[8..12].copy_from_slice(&1u32.to_le_bytes());
        let checksum = file_checksum(&file).unwrap();
        file[CHECKSUM_OFFSET..HEADER_LEN].copy_from_slice(&checksum.to_le_bytes());
        file
    }

    #[test]
    fn legacy_ids_do_not_read_inflection_from_the_next_id_or_phrase_table() {
        let mut words = JapaneseWordsBuilder::new(2);
        words.add("わから", 1, 1, 10, "分から").unwrap();
        let words = JapaneseWords::from_bytes(v1(words.build().unwrap())).unwrap();

        let mut builder = JapaneseConnectionBuilder::new(2).unwrap();
        builder.classes(1, 1, 1).unwrap();
        builder.penalties(1, 20, 40).unwrap();
        builder.cost(0, 1, 50).unwrap();
        builder
            .phrase_starts(vec![vec![true, false], vec![false, true]])
            .unwrap();
        let mut file = builder.build().unwrap();
        // Reconstruct the two v1 rows by removing their trailing v2 fields.
        let ids_at = HEADER_LEN + 2 * 2 * 2;
        for id in (0..2).rev() {
            let start = ids_at + id * ID_LEN;
            file.drain(start + V1_ID_LEN..start + ID_LEN);
        }
        let connection = JapaneseConnection::from_bytes(v1(file)).unwrap();
        let japanese = Japanese::new(words, connection).unwrap();
        assert_eq!(japanese.words().get("わから")[0].text, "分から");
        let connection = japanese.connection();
        assert_eq!(connection.cost(0, 1), 50);
        assert_eq!(connection.start_penalty(1), 20);
        assert_eq!(connection.end_penalty(1), 40);
        assert!(!connection.is_phrase_start(0, 1));
        assert!(connection.is_phrase_start(1, 1));
        for id in [0, 1, 2] {
            assert_eq!(connection.conjugation(id), (Conjugation::None, Form::None));
            assert!(!connection.attaches(id));
        }
    }
}
