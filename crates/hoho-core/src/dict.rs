use std::ops::Range;
use std::path::Path;
use std::sync::{Arc, OnceLock};

use crate::error::DictError;
use crate::format::{read_u16, read_u32, Header, ENTRY_LEN, GROUP_LEN, HEADER_LEN};
use crate::kind::DictKind;
use crate::storage::{KeyIndex, Storage};

/// A read-only dictionary: a map from a key to entries sorted best first.
pub struct Dict {
    storage: Arc<Storage>,
    index: KeyIndex,
    kind_code: u32,
    key_count: u32,
    entry_count: u32,
    weight_total: f64,
    groups_at: usize,
    entries_at: usize,
    strings: Range<usize>,
    short: OnceLock<Box<[ShortSlot]>>,
}

impl std::fmt::Debug for Dict {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Dict")
            .field("kind_code", &self.kind_code)
            .field("key_count", &self.key_count)
            .field("entry_count", &self.entry_count)
            .finish()
    }
}

// A fixed, lazily filled index of the top 20 completions for each
// one- and two-letter prefix. Only immutable dictionary keys and offsets
// are retained, never the user's selections, settings or surrounding text.
type ShortSlot = OnceLock<Box<[ShortKey]>>;

struct ShortKey {
    key: Box<[u8]>,
    start: u32,
    end: u32,
}

fn short_slot(prefix: &[u8]) -> Option<usize> {
    let offset = |c: &u8| usize::from(*c - b'a');
    match prefix {
        [a] if a.is_ascii_lowercase() => Some(offset(a)),
        [a, b] if a.is_ascii_lowercase() && b.is_ascii_lowercase() => {
            Some(26 + 26 * offset(a) + offset(b))
        }
        _ => None,
    }
}

/// One text under a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry<'a> {
    /// The text this entry produces.
    pub text: &'a str,
    /// Fixed-point `-ln(probability)`; lower is more frequent.
    pub cost: u32,
}

/// The entries under one key, lowest cost first.
#[derive(Clone, Copy, Debug)]
pub struct Entries<'a> {
    dict: &'a Dict,
    start: u32,
    end: u32,
}

/// A key found by [`Dict::completions`] together with its entries.
#[derive(Clone, Debug)]
pub struct KeyMatch<'a> {
    /// The full key.
    pub key: Vec<u8>,
    /// The entries under the key.
    pub entries: Entries<'a>,
}

impl Dict {
    /// Maps a dictionary file into memory and checks its header and checksum.
    pub fn open(path: impl AsRef<Path>) -> Result<Dict, DictError> {
        Dict::open_path(path.as_ref(), true)
    }

    /// Like [`Dict::open`] but skips the checksum, which reads the whole file.
    ///
    /// Use only for files that were verified before, for example when they
    /// were installed. Header and section bounds are still checked.
    pub fn open_trusted(path: impl AsRef<Path>) -> Result<Dict, DictError> {
        Dict::open_path(path.as_ref(), false)
    }

    /// Reads a dictionary from memory and checks its header and checksum.
    pub fn from_bytes(bytes: Vec<u8>) -> Result<Dict, DictError> {
        Dict::from_storage(Storage::Owned(bytes), true)
    }

    fn open_path(path: &Path, verify: bool) -> Result<Dict, DictError> {
        Dict::from_storage(Storage::open(path)?, verify)
    }

    fn from_storage(storage: Storage, verify: bool) -> Result<Dict, DictError> {
        let bytes = storage.bytes();
        let header = Header::decode(bytes)?;

        let fst_len =
            usize::try_from(header.fst_len).map_err(|_| DictError::Corrupt("index length"))?;
        let strings_len =
            usize::try_from(header.strings_len).map_err(|_| DictError::Corrupt("text length"))?;
        let groups_len = (header.key_count as usize)
            .checked_add(1)
            .and_then(|n| n.checked_mul(GROUP_LEN))
            .ok_or(DictError::Corrupt("key count"))?;
        let entries_len = (header.entry_count as usize)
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
        if !(header.weight_total.is_finite() && header.weight_total > 0.0) {
            return Err(DictError::Corrupt("weight total"));
        }
        if verify {
            storage.verify(header.checksum)?;
        }

        let storage = Arc::new(storage);
        let index = KeyIndex::new(&storage, fst_at..groups_at, header.key_count)?;

        Ok(Dict {
            storage,
            index,
            kind_code: header.kind,
            key_count: header.key_count,
            entry_count: header.entry_count,
            weight_total: header.weight_total,
            groups_at,
            entries_at,
            strings: strings_at..end,
            short: OnceLock::new(),
        })
    }

    /// The kind of table, if this build knows the code in the header.
    pub fn kind(&self) -> Option<DictKind> {
        DictKind::from_code(self.kind_code)
    }

    /// The raw kind code from the header.
    pub fn kind_code(&self) -> u32 {
        self.kind_code
    }

    /// Number of keys.
    pub fn key_count(&self) -> usize {
        self.key_count as usize
    }

    /// Number of entries over all keys.
    pub fn entry_count(&self) -> usize {
        self.entry_count as usize
    }

    /// The weight that corresponds to probability one.
    pub fn weight_total(&self) -> f64 {
        self.weight_total
    }

    /// Size of the file in bytes.
    pub fn byte_len(&self) -> usize {
        self.storage.bytes().len()
    }

    /// The entries whose key equals `key`.
    pub fn get(&self, key: &[u8]) -> Option<Entries<'_>> {
        self.group(self.index.rank(key)?)
    }

    /// Calls `visit` for every prefix of `input` that is a key, shortest first.
    ///
    /// `visit` receives the length of the prefix in bytes and its entries.
    pub fn for_each_prefix<'a>(&'a self, input: &[u8], mut visit: impl FnMut(usize, Entries<'a>)) {
        self.index.for_each_prefix(input, |len, rank| {
            if let Some(entries) = self.group(rank) {
                visit(len, entries);
            }
        });
    }

    /// Every prefix of `input` that is a key, shortest first.
    pub fn prefixes(&self, input: &[u8]) -> Vec<(usize, Entries<'_>)> {
        let mut found = Vec::new();
        self.for_each_prefix(input, |len, entries| found.push((len, entries)));
        found
    }

    /// Up to `limit` keys that start with `prefix` and are longer than it.
    ///
    /// Keys come in order of their best entry, lowest cost first.
    pub fn completions(&self, prefix: &[u8], limit: usize) -> Vec<KeyMatch<'_>> {
        let mut found = Vec::new();
        self.index.completions(prefix, limit, |key, rank| {
            let Some(entries) = self.group(rank) else {
                return false;
            };
            found.push(KeyMatch { key, entries });
            true
        });
        found
    }

    /// Use a dictionary-local prefix index for the common menu size.
    /// Other limits retain the exact budget and ordering of the FST walk.
    pub(crate) fn menu_completions(&self, prefix: &[u8], limit: usize) -> Vec<KeyMatch<'_>> {
        const MENU: usize = 20;
        if limit != MENU {
            return self.completions(prefix, limit);
        }
        let Some(i) = short_slot(prefix) else {
            return self.completions(prefix, limit);
        };
        let slots = self
            .short
            .get_or_init(|| (0..(26 + 26 * 26)).map(|_| OnceLock::new()).collect());
        let found = slots[i].get_or_init(|| {
            self.completions(prefix, MENU)
                .into_iter()
                .map(|m| ShortKey {
                    key: m.key.into_boxed_slice(),
                    start: m.entries.start,
                    end: m.entries.end,
                })
                .collect()
        });
        found
            .iter()
            .map(|m| KeyMatch {
                key: m.key.to_vec(),
                entries: Entries {
                    dict: self,
                    start: m.start,
                    end: m.end,
                },
            })
            .collect()
    }

    /// First word of the best longer key. Composition uses the text and
    /// cost only; the full key is unnecessary.
    pub(crate) fn first_completion(&self, prefix: &[u8]) -> Option<Entry<'_>> {
        let rank = self.index.best_descendant(prefix)?;
        self.group(rank)?.first()
    }

    /// First entries of dictionary keys one insertion, adjacent swap or
    /// neighbouring-key substitution from the given lowercase letters.
    pub(crate) fn first_edits<'a>(
        &'a self,
        key: &[u8],
        neighbours: &[&[u8]; 26],
        same_length: bool,
        insert: bool,
        mut visit: impl FnMut(Entry<'a>),
    ) {
        if !key.iter().all(u8::is_ascii_lowercase) {
            return;
        }
        let index = &self.index;
        let mut prefix = index.root();
        let mut check = |at, suffix: &[u8]| {
            if let Some(word) = index
                .step(at, suffix)
                .and_then(|end| index.rank_at(end))
                .and_then(|rank| self.group(rank)?.first())
            {
                visit(word);
            }
        };
        for i in 0..=key.len() {
            let mut next = None;
            let current = key.get(i).copied();
            index.children(prefix, |byte, at| {
                if !byte.is_ascii_lowercase() {
                    return;
                }
                if insert && (i == 0 || key[i - 1] != byte) {
                    check(at, &key[i..]);
                }
                let Some(typed) = current else { return };
                if byte == typed {
                    next = Some(at);
                } else if same_length {
                    if neighbours[usize::from(typed - b'a')].contains(&byte) {
                        check(at, &key[i + 1..]);
                    }
                    if key.get(i + 1) == Some(&byte) {
                        if let Some(swapped) = index.step(at, &[typed]) {
                            check(swapped, &key[i + 2..]);
                        }
                    }
                }
            });
            // All later edits require the same unmodified prefix.
            let Some(at) = next else { break };
            prefix = at;
        }
    }

    /// A previously learned suggestion may no longer be among the first
    /// completions. Visit just this prefix and stop at the first match.
    pub(crate) fn has_completion(&self, prefix: &[u8], text: &str) -> bool {
        let mut found = false;
        self.index.completions(prefix, 1, |_, rank| {
            found = self
                .group(rank)
                .is_some_and(|entries| entries.iter().any(|e| e.text == text));
            found
        });
        found
    }

    /// Calls `visit` for every key in byte order.
    pub fn for_each_key(&self, visit: impl FnMut(&[u8])) {
        self.index.for_each_key(visit);
    }

    /// Visits each key whose entries include this exact text, in byte order.
    pub(crate) fn for_each_code(&self, text: &str, mut visit: impl FnMut(&str)) {
        let ranks: Vec<_> = (0..u64::from(self.key_count))
            .filter(|&rank| {
                self.group(rank)
                    .is_some_and(|entries| entries.iter().any(|e| e.text == text))
            })
            .collect();
        self.index.keys_for_ranks(&ranks, |key| {
            if let Ok(code) = std::str::from_utf8(key) {
                visit(code);
            }
        });
    }

    fn group(&self, rank: u64) -> Option<Entries<'_>> {
        if rank >= u64::from(self.key_count) {
            return None;
        }
        let bytes = self.storage.bytes();
        let at = self
            .groups_at
            .checked_add((rank as usize).checked_mul(GROUP_LEN)?)?;
        let start = read_u32(bytes, at)?;
        let end = read_u32(bytes, at.checked_add(GROUP_LEN)?)?;
        if start > end || end > self.entry_count {
            return None;
        }
        Some(Entries {
            dict: self,
            start,
            end,
        })
    }

    fn entry(&self, index: u32) -> Option<Entry<'_>> {
        if index >= self.entry_count {
            return None;
        }
        let bytes = self.storage.bytes();
        let at = self
            .entries_at
            .checked_add((index as usize).checked_mul(ENTRY_LEN)?)?;
        let text_off = read_u32(bytes, at)? as usize;
        let text_len = read_u16(bytes, at.checked_add(4)?)? as usize;
        let cost = read_u32(bytes, at.checked_add(8)?)?;
        let start = self.strings.start.checked_add(text_off)?;
        let end = start.checked_add(text_len)?;
        if end > self.strings.end {
            return None;
        }
        let text = std::str::from_utf8(bytes.get(start..end)?).ok()?;
        Some(Entry { text, cost })
    }
}

impl<'a> Entries<'a> {
    /// Number of entry slots under the key.
    pub fn len(&self) -> usize {
        (self.end - self.start) as usize
    }

    /// Whether the key has no entries.
    pub fn is_empty(&self) -> bool {
        self.start == self.end
    }

    /// The entry at `index`, or `None` when out of range or unreadable.
    pub fn get(&self, index: usize) -> Option<Entry<'a>> {
        let index = u32::try_from(index).ok()?;
        let at = self.start.checked_add(index)?;
        if at >= self.end {
            return None;
        }
        self.dict.entry(at)
    }

    /// The best entry.
    pub fn first(&self) -> Option<Entry<'a>> {
        self.iter().next()
    }

    /// Iterates the entries, lowest cost first.
    pub fn iter(&self) -> EntriesIter<'a> {
        EntriesIter {
            dict: self.dict,
            next: self.start,
            end: self.end,
        }
    }
}

impl<'a> IntoIterator for Entries<'a> {
    type Item = Entry<'a>;
    type IntoIter = EntriesIter<'a>;

    fn into_iter(self) -> EntriesIter<'a> {
        self.iter()
    }
}

/// Iterator over [`Entries`].
#[derive(Clone, Debug)]
pub struct EntriesIter<'a> {
    dict: &'a Dict,
    next: u32,
    end: u32,
}

impl<'a> Iterator for EntriesIter<'a> {
    type Item = Entry<'a>;

    fn next(&mut self) -> Option<Entry<'a>> {
        while self.next < self.end {
            let at = self.next;
            self.next += 1;
            if let Some(entry) = self.dict.entry(at) {
                return Some(entry);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DictBuilder;
    #[test]
    fn prefix_index_preserves_order_and_other_limits() {
        let mut builder = DictBuilder::new(DictKind::Quick);
        for i in 0..128 {
            let key = format!("ab{i}");
            builder.add(key.as_bytes(), &key, (i % 7) as f64).unwrap();
        }
        let dict = Dict::from_bytes(builder.build().unwrap()).unwrap();
        let entries = |rows: Vec<KeyMatch<'_>>| {
            rows.into_iter()
                .map(|m| (m.key, m.entries.first().unwrap().text.to_owned()))
                .collect::<Vec<_>>()
        };
        for prefix in ["a", "ab", "ab1", "z", "zz", "-", ""] {
            for limit in [20, 20, 1, 0, 30] {
                assert_eq!(
                    entries(dict.menu_completions(prefix.as_bytes(), limit)),
                    entries(dict.completions(prefix.as_bytes(), limit))
                );
            }
        }
    }

    #[test]
    fn single_completion_matches_the_full_priority_queue() {
        let mut builder = DictBuilder::new(DictKind::Quick);
        for i in 1..=2048 {
            let key = format!("{i:b}");
            builder
                .add(key.as_bytes(), &key, ((i * 29) % 71) as f64)
                .unwrap();
        }
        builder.add(b"z", "prefix", 990.).unwrap();
        let long = vec![b'z'; crate::MAX_KEY_LEN];
        builder.add(&long, "long", 2.).unwrap();
        let dict = Dict::from_bytes(builder.build().unwrap()).unwrap();
        let compare = |prefix: &[u8]| {
            let expected = dict
                .completions(prefix, 1)
                .first()
                .and_then(|m| m.entries.first());
            assert_eq!(dict.first_completion(prefix), expected, "{prefix:?}");
        };
        compare(b"");
        compare(b"unmatched");
        dict.for_each_key(compare);
        for n in 1..long.len() {
            compare(&long[..n]);
        }
    }
}
