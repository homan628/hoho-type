//! The Japanese word dictionary file. All integers are little-endian.
//!
//! ```text
//! header   64 bytes
//! index    fst_len bytes            fst map: reading in kana -> rank
//! groups   (key_count + 1) * 4      u32 entry index where each rank starts
//! entries  entry_count * 12         text_off u32, text_len u16, left id u16,
//!                                   right id u16, cost u16
//! strings  strings_len bytes        UTF-8 text heap
//! ```
//!
//! A word whose text is its reading, or its reading in katakana, stores no
//! text: `text_len` holds a marker instead.

use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};
use std::ops::Range;
use std::path::Path;
use std::sync::Arc;

use crate::error::DictError;
use crate::format::{
    file_checksum, read_u16, read_u32, read_u64, CHECKSUM_OFFSET, GROUP_LEN, HEADER_LEN,
    MAX_KEY_LEN,
};
use crate::kana::to_katakana;
use crate::storage::{KeyIndex, Storage};

/// The version written by this build. The word layout is unchanged from v1.
pub const JAPANESE_FORMAT_VERSION: u32 = 2;

const MAGIC: [u8; 8] = *b"HOHOJAWD";
const ENTRY_LEN: usize = 12;
const TEXT_IS_READING: u16 = 0xFFFF;
const TEXT_IS_KATAKANA: u16 = 0xFFFE;
const MAX_TEXT_LEN: usize = 0xFFFD;

/// One word of the Japanese dictionary.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JapaneseWord {
    /// The text the word is written as.
    pub text: String,
    /// The id that decides how the word connects to the word before it.
    pub left_id: u16,
    /// The id that decides how the word connects to the word after it.
    pub right_id: u16,
    /// The cost of the word, `-500 × ln(probability)`; lower is more frequent.
    pub cost: u16,
}

/// An entry as stored, before its text is looked up.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RawWord {
    text_off: u32,
    text_len: u16,
    pub(crate) left_id: u16,
    pub(crate) right_id: u16,
    pub(crate) cost: u16,
}

/// The read-only Japanese word dictionary: readings in kana to words.
pub struct JapaneseWords {
    storage: Arc<Storage>,
    index: KeyIndex,
    pos_count: u32,
    key_count: u32,
    entry_count: u32,
    groups_at: usize,
    entries_at: usize,
    strings: Range<usize>,
}

impl std::fmt::Debug for JapaneseWords {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("JapaneseWords")
            .field("pos_count", &self.pos_count)
            .field("key_count", &self.key_count)
            .field("entry_count", &self.entry_count)
            .finish()
    }
}

impl JapaneseWords {
    /// Maps a word dictionary file into memory and checks its header and checksum.
    pub fn open(path: impl AsRef<Path>) -> Result<JapaneseWords, DictError> {
        JapaneseWords::from_storage(Storage::open(path.as_ref())?, true)
    }

    /// Like [`JapaneseWords::open`] but skips the checksum, which reads the whole file.
    pub fn open_trusted(path: impl AsRef<Path>) -> Result<JapaneseWords, DictError> {
        JapaneseWords::from_storage(Storage::open(path.as_ref())?, false)
    }

    /// Reads a word dictionary from memory and checks its header and checksum.
    pub fn from_bytes(bytes: Vec<u8>) -> Result<JapaneseWords, DictError> {
        JapaneseWords::from_storage(Storage::Owned(bytes), true)
    }

    fn from_storage(storage: Storage, verify: bool) -> Result<JapaneseWords, DictError> {
        let bytes = storage.bytes();
        if bytes.len() < HEADER_LEN {
            return Err(DictError::TooShort);
        }
        if bytes[0..8] != MAGIC {
            return Err(DictError::BadMagic);
        }
        let field32 = |at| read_u32(bytes, at).ok_or(DictError::TooShort);
        let field64 = |at| read_u64(bytes, at).ok_or(DictError::TooShort);
        let version = field32(8)?;
        if !matches!(version, 1 | JAPANESE_FORMAT_VERSION) {
            return Err(DictError::UnsupportedVersion(version));
        }
        let pos_count = field32(12)?;
        let key_count = field32(16)?;
        let entry_count = field32(20)?;
        let fst_len =
            usize::try_from(field64(24)?).map_err(|_| DictError::Corrupt("index length"))?;
        let strings_len =
            usize::try_from(field64(32)?).map_err(|_| DictError::Corrupt("text length"))?;
        let checksum = field64(CHECKSUM_OFFSET)?;

        if pos_count == 0 || pos_count > u32::from(u16::MAX) + 1 {
            return Err(DictError::Corrupt("id count"));
        }
        let groups_len = (key_count as usize)
            .checked_add(1)
            .and_then(|n| n.checked_mul(GROUP_LEN))
            .ok_or(DictError::Corrupt("key count"))?;
        let entries_len = (entry_count as usize)
            .checked_mul(ENTRY_LEN)
            .ok_or(DictError::Corrupt("entry count"))?;
        let fst_at = HEADER_LEN;
        let groups_at = fst_at
            .checked_add(fst_len)
            .ok_or(DictError::Corrupt("index length"))?;
        let entries_at = groups_at
            .checked_add(groups_len)
            .ok_or(DictError::Corrupt("key count"))?;
        let strings_at = entries_at
            .checked_add(entries_len)
            .ok_or(DictError::Corrupt("entry count"))?;
        let end = strings_at
            .checked_add(strings_len)
            .ok_or(DictError::Corrupt("text length"))?;
        if end != bytes.len() {
            return Err(DictError::Corrupt("file length"));
        }
        if verify {
            storage.verify(checksum)?;
        }

        let storage = Arc::new(storage);
        let index = KeyIndex::new(&storage, fst_at..groups_at, key_count)?;
        Ok(JapaneseWords {
            storage,
            index,
            pos_count,
            key_count,
            entry_count,
            groups_at,
            entries_at,
            strings: strings_at..end,
        })
    }

    /// Number of connection ids the words refer to.
    pub fn pos_count(&self) -> usize {
        self.pos_count as usize
    }

    /// Number of readings.
    pub fn key_count(&self) -> usize {
        self.key_count as usize
    }

    /// Number of words over all readings.
    pub fn entry_count(&self) -> usize {
        self.entry_count as usize
    }

    /// Size of the file in bytes.
    pub fn byte_len(&self) -> usize {
        self.storage.bytes().len()
    }

    /// The words read as `reading` (in kana), lowest cost first.
    pub fn get(&self, reading: &str) -> Vec<JapaneseWord> {
        let Some(rank) = self.index.rank(reading.as_bytes()) else {
            return Vec::new();
        };
        self.words_of(rank, reading)
    }

    /// Up to `limit` readings that start with `prefix` and are longer than
    /// it, each with its words. Readings come in order of their best word.
    pub fn completions(&self, prefix: &str, limit: usize) -> Vec<(String, Vec<JapaneseWord>)> {
        self.completions_of(&[prefix], false, limit)
    }

    /// Like [`JapaneseWords::completions`] for several prefixes at once:
    /// the `limit` readings are the best ones whichever prefix they start
    /// with. With `with_prefix` a prefix that is a reading itself is found
    /// too. No prefix may be the beginning of another one.
    pub(crate) fn completions_of(
        &self,
        prefixes: &[&str],
        with_prefix: bool,
        limit: usize,
    ) -> Vec<(String, Vec<JapaneseWord>)> {
        let prefixes: Vec<&[u8]> = prefixes.iter().map(|prefix| prefix.as_bytes()).collect();
        let mut found = Vec::new();
        self.index
            .completions_of(&prefixes, with_prefix, limit, |key, rank| {
                let Ok(reading) = String::from_utf8(key) else {
                    return false;
                };
                let words = self.words_of(rank, &reading);
                if words.is_empty() {
                    return false;
                }
                found.push((reading, words));
                true
            });
        found
    }

    /// Calls `visit` for every reading in byte order.
    pub fn for_each_key(&self, visit: impl FnMut(&[u8])) {
        self.index.for_each_key(visit);
    }

    fn words_of(&self, rank: u64, reading: &str) -> Vec<JapaneseWord> {
        self.entries(rank)
            .filter_map(|at| {
                let raw = self.raw(at)?;
                Some(JapaneseWord {
                    text: self.text(&raw, reading)?.into_owned(),
                    left_id: raw.left_id,
                    right_id: raw.right_id,
                    cost: raw.cost,
                })
            })
            .collect()
    }

    pub(crate) fn index(&self) -> &KeyIndex {
        &self.index
    }

    /// The entry indexes of the reading with `rank`; empty when out of range.
    pub(crate) fn entries(&self, rank: u64) -> Range<u32> {
        self.group(rank).unwrap_or(0..0)
    }

    fn group(&self, rank: u64) -> Option<Range<u32>> {
        if rank >= u64::from(self.key_count) {
            return None;
        }
        let bytes = self.storage.bytes();
        let at = self
            .groups_at
            .checked_add((rank as usize).checked_mul(GROUP_LEN)?)?;
        let start = read_u32(bytes, at)?;
        let end = read_u32(bytes, at.checked_add(GROUP_LEN)?)?;
        (start <= end && end <= self.entry_count).then_some(start..end)
    }

    /// The entry at `index`; `None` when out of range or its ids are not valid.
    pub(crate) fn raw(&self, index: u32) -> Option<RawWord> {
        if index >= self.entry_count {
            return None;
        }
        let bytes = self.storage.bytes();
        let at = self
            .entries_at
            .checked_add((index as usize).checked_mul(ENTRY_LEN)?)?;
        let raw = RawWord {
            text_off: read_u32(bytes, at)?,
            text_len: read_u16(bytes, at.checked_add(4)?)?,
            left_id: read_u16(bytes, at.checked_add(6)?)?,
            right_id: read_u16(bytes, at.checked_add(8)?)?,
            cost: read_u16(bytes, at.checked_add(10)?)?,
        };
        (u32::from(raw.left_id) < self.pos_count && u32::from(raw.right_id) < self.pos_count)
            .then_some(raw)
    }

    /// The text of an entry found under `reading`.
    pub(crate) fn text<'a>(&'a self, raw: &RawWord, reading: &str) -> Option<Cow<'a, str>> {
        match raw.text_len {
            TEXT_IS_READING => Some(Cow::Owned(reading.to_owned())),
            TEXT_IS_KATAKANA => Some(Cow::Owned(to_katakana(reading))),
            len => {
                let start = self.strings.start.checked_add(raw.text_off as usize)?;
                let end = start.checked_add(usize::from(len))?;
                if end > self.strings.end {
                    return None;
                }
                let text = std::str::from_utf8(self.storage.bytes().get(start..end)?).ok()?;
                Some(Cow::Borrowed(text))
            }
        }
    }
}

/// Collects Japanese words and writes them as a word dictionary file.
#[derive(Debug)]
pub struct JapaneseWordsBuilder {
    pos_count: u32,
    // reading -> (text, left id, right id) -> cost
    keys: BTreeMap<String, BTreeMap<(String, u16, u16), u16>>,
}

impl JapaneseWordsBuilder {
    /// Starts an empty dictionary whose ids are below `pos_count`.
    pub fn new(pos_count: usize) -> JapaneseWordsBuilder {
        JapaneseWordsBuilder {
            pos_count: u32::try_from(pos_count).unwrap_or(u32::MAX),
            keys: BTreeMap::new(),
        }
    }

    /// Adds a word. Adding the same reading, text and ids again keeps the lower cost.
    pub fn add(
        &mut self,
        reading: &str,
        left_id: u16,
        right_id: u16,
        cost: u16,
        text: &str,
    ) -> Result<(), DictError> {
        if reading.is_empty() {
            return Err(DictError::InvalidEntry("empty reading"));
        }
        if reading.len() > MAX_KEY_LEN {
            return Err(DictError::InvalidEntry("reading too long"));
        }
        if text.is_empty() {
            return Err(DictError::InvalidEntry("empty text"));
        }
        if text.len() > MAX_TEXT_LEN {
            return Err(DictError::InvalidEntry("text too long"));
        }
        if u32::from(left_id) >= self.pos_count || u32::from(right_id) >= self.pos_count {
            return Err(DictError::InvalidEntry("id out of range"));
        }
        let words = self.keys.entry(reading.to_owned()).or_default();
        let slot = words
            .entry((text.to_owned(), left_id, right_id))
            .or_insert(cost);
        if cost < *slot {
            *slot = cost;
        }
        Ok(())
    }

    /// Number of readings added so far.
    pub fn key_count(&self) -> usize {
        self.keys.len()
    }

    /// Number of words added so far.
    pub fn entry_count(&self) -> usize {
        self.keys.values().map(BTreeMap::len).sum()
    }

    /// Builds the file contents.
    pub fn build(self) -> Result<Vec<u8>, DictError> {
        if self.pos_count == 0 || self.pos_count > u32::from(u16::MAX) + 1 {
            return Err(DictError::InvalidEntry("id count"));
        }
        struct Group<'a> {
            reading: &'a str,
            // cost, text, left id, right id: lowest cost first.
            words: Vec<(u16, &'a str, u16, u16)>,
        }
        let groups: Vec<Group<'_>> = self
            .keys
            .iter()
            .map(|(reading, words)| {
                let mut words: Vec<(u16, &str, u16, u16)> = words
                    .iter()
                    .map(|((text, left, right), cost)| (*cost, text.as_str(), *left, *right))
                    .collect();
                words.sort_unstable();
                Group { reading, words }
            })
            .collect();

        // Rank readings by their best word; equal costs in reading order.
        let best = |g: &Group<'_>| g.words.first().map_or(u16::MAX, |w| w.0);
        let mut by_rank: Vec<usize> = (0..groups.len()).collect();
        by_rank.sort_by(|&a, &b| {
            best(&groups[a])
                .cmp(&best(&groups[b]))
                .then_with(|| groups[a].reading.cmp(groups[b].reading))
        });
        let mut rank_of = vec![0u64; groups.len()];
        for (rank, &group) in by_rank.iter().enumerate() {
            rank_of[group] = rank as u64;
        }
        let key_count =
            u32::try_from(groups.len()).map_err(|_| DictError::TooLarge("too many readings"))?;

        let mut index = fst::MapBuilder::memory();
        for (i, group) in groups.iter().enumerate() {
            index
                .insert(group.reading, rank_of[i])
                .map_err(|_| DictError::Corrupt("index"))?;
        }
        let index = index
            .into_inner()
            .map_err(|_| DictError::Corrupt("index"))?;

        let mut group_table: Vec<u8> = Vec::with_capacity((groups.len() + 1) * GROUP_LEN);
        let mut entry_table: Vec<u8> = Vec::new();
        let mut strings: Vec<u8> = Vec::new();
        let mut interned: HashMap<&str, u32> = HashMap::new();
        let mut entry_count: u32 = 0;
        for &group in &by_rank {
            let group = &groups[group];
            group_table.extend_from_slice(&entry_count.to_le_bytes());
            let katakana = to_katakana(group.reading);
            for &(cost, text, left, right) in &group.words {
                let (offset, len) = if text == group.reading {
                    (0, TEXT_IS_READING)
                } else if text == katakana {
                    (0, TEXT_IS_KATAKANA)
                } else {
                    let offset = match interned.get(text) {
                        Some(&offset) => offset,
                        None => {
                            let offset = u32::try_from(strings.len())
                                .map_err(|_| DictError::TooLarge("text heap"))?;
                            strings.extend_from_slice(text.as_bytes());
                            interned.insert(text, offset);
                            offset
                        }
                    };
                    (offset, text.len() as u16)
                };
                entry_table.extend_from_slice(&offset.to_le_bytes());
                entry_table.extend_from_slice(&len.to_le_bytes());
                entry_table.extend_from_slice(&left.to_le_bytes());
                entry_table.extend_from_slice(&right.to_le_bytes());
                entry_table.extend_from_slice(&cost.to_le_bytes());
                entry_count = entry_count
                    .checked_add(1)
                    .ok_or(DictError::TooLarge("too many words"))?;
            }
        }
        group_table.extend_from_slice(&entry_count.to_le_bytes());
        if u32::try_from(strings.len()).is_err() {
            return Err(DictError::TooLarge("text heap"));
        }

        let mut file = Vec::with_capacity(
            HEADER_LEN + index.len() + group_table.len() + entry_table.len() + strings.len(),
        );
        file.extend_from_slice(&MAGIC);
        file.extend_from_slice(&JAPANESE_FORMAT_VERSION.to_le_bytes());
        file.extend_from_slice(&self.pos_count.to_le_bytes());
        file.extend_from_slice(&key_count.to_le_bytes());
        file.extend_from_slice(&entry_count.to_le_bytes());
        file.extend_from_slice(&(index.len() as u64).to_le_bytes());
        file.extend_from_slice(&(strings.len() as u64).to_le_bytes());
        file.resize(HEADER_LEN, 0);
        file.extend_from_slice(&index);
        file.extend_from_slice(&group_table);
        file.extend_from_slice(&entry_table);
        file.extend_from_slice(&strings);
        let checksum = file_checksum(&file).ok_or(DictError::TooShort)?;
        file[CHECKSUM_OFFSET..HEADER_LEN].copy_from_slice(&checksum.to_le_bytes());
        Ok(file)
    }
}
