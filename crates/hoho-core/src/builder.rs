use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use crate::error::DictError;
use crate::format::{
    cost_from_weight, file_checksum, Header, CHECKSUM_OFFSET, FORMAT_VERSION, HEADER_LEN,
    MAX_KEY_LEN,
};
use crate::kind::DictKind;

/// Collects entries and writes them as a dictionary file.
#[derive(Debug)]
pub struct DictBuilder {
    kind: DictKind,
    weight_total: Option<f64>,
    keys: BTreeMap<Vec<u8>, BTreeMap<String, f64>>,
}

struct Group<'a> {
    key: &'a [u8],
    entries: Vec<(&'a str, f64)>,
}

impl Group<'_> {
    fn best(&self) -> f64 {
        self.entries.first().map_or(0.0, |entry| entry.1)
    }
}

impl DictBuilder {
    /// Starts an empty dictionary of the given kind.
    pub fn new(kind: DictKind) -> DictBuilder {
        DictBuilder {
            kind,
            weight_total: None,
            keys: BTreeMap::new(),
        }
    }

    /// Sets the weight that corresponds to probability one.
    ///
    /// Without it the sum of all entry weights is used.
    pub fn weight_total(&mut self, total: f64) -> &mut DictBuilder {
        self.weight_total = Some(total);
        self
    }

    /// Adds `text` under `key`. Adding the same pair again keeps the larger weight.
    pub fn add(&mut self, key: &[u8], text: &str, weight: f64) -> Result<(), DictError> {
        if key.is_empty() {
            return Err(DictError::InvalidEntry("empty key"));
        }
        if key.len() > MAX_KEY_LEN {
            return Err(DictError::InvalidEntry("key too long"));
        }
        if text.is_empty() {
            return Err(DictError::InvalidEntry("empty text"));
        }
        if text.len() > usize::from(u16::MAX) {
            return Err(DictError::InvalidEntry("text too long"));
        }
        if !weight.is_finite() || weight < 0.0 {
            return Err(DictError::InvalidEntry("weight"));
        }
        let texts = self.keys.entry(key.to_vec()).or_default();
        let slot = texts.entry(text.to_owned()).or_insert(weight);
        if weight > *slot {
            *slot = weight;
        }
        Ok(())
    }

    /// Number of keys added so far.
    pub fn key_count(&self) -> usize {
        self.keys.len()
    }

    /// Number of entries added so far.
    pub fn entry_count(&self) -> usize {
        self.keys.values().map(BTreeMap::len).sum()
    }

    /// Builds the file contents.
    pub fn build(self) -> Result<Vec<u8>, DictError> {
        let total = match self.weight_total {
            Some(total) => total,
            None => {
                let sum: f64 = self.keys.values().flat_map(|texts| texts.values()).sum();
                if sum > 0.0 {
                    sum
                } else {
                    1.0
                }
            }
        };
        if !(total.is_finite() && total > 0.0) {
            return Err(DictError::InvalidEntry("weight total"));
        }

        // Entries of each key, heaviest first; equal weights in text order.
        let groups: Vec<Group<'_>> = self
            .keys
            .iter()
            .map(|(key, texts)| {
                let mut entries: Vec<(&str, f64)> =
                    texts.iter().map(|(t, w)| (t.as_str(), *w)).collect();
                entries.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(b.0)));
                Group { key, entries }
            })
            .collect();

        // Rank keys by their best entry; equal weights in key order.
        let mut by_rank: Vec<usize> = (0..groups.len()).collect();
        by_rank.sort_by(|&a, &b| {
            groups[b]
                .best()
                .total_cmp(&groups[a].best())
                .then_with(|| groups[a].key.cmp(groups[b].key))
        });
        let mut rank_of = vec![0u64; groups.len()];
        for (rank, &group) in by_rank.iter().enumerate() {
            rank_of[group] = rank as u64;
        }

        let key_count =
            u32::try_from(groups.len()).map_err(|_| DictError::TooLarge("too many keys"))?;

        let mut index = fst::MapBuilder::memory();
        for (i, group) in groups.iter().enumerate() {
            index
                .insert(group.key, rank_of[i])
                .map_err(|_| DictError::Corrupt("index"))?;
        }
        let index = index
            .into_inner()
            .map_err(|_| DictError::Corrupt("index"))?;

        let mut group_table: Vec<u8> = Vec::with_capacity((groups.len() + 1) * 4);
        let mut entry_table: Vec<u8> = Vec::new();
        let mut strings: Vec<u8> = Vec::new();
        let mut interned: HashMap<&str, u32> = HashMap::new();
        let mut entry_count: u32 = 0;
        for &group in &by_rank {
            group_table.extend_from_slice(&entry_count.to_le_bytes());
            for &(text, weight) in &groups[group].entries {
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
                entry_table.extend_from_slice(&offset.to_le_bytes());
                entry_table.extend_from_slice(&(text.len() as u16).to_le_bytes());
                entry_table.extend_from_slice(&0u16.to_le_bytes());
                entry_table.extend_from_slice(&cost_from_weight(weight, total).to_le_bytes());
                entry_count = entry_count
                    .checked_add(1)
                    .ok_or(DictError::TooLarge("too many entries"))?;
            }
        }
        group_table.extend_from_slice(&entry_count.to_le_bytes());
        if u32::try_from(strings.len()).is_err() {
            return Err(DictError::TooLarge("text heap"));
        }

        let header = Header {
            version: FORMAT_VERSION,
            kind: self.kind.code(),
            key_count,
            entry_count,
            fst_len: index.len() as u64,
            strings_len: strings.len() as u64,
            weight_total: total,
            checksum: 0,
        };
        let mut file = Vec::with_capacity(
            HEADER_LEN + index.len() + group_table.len() + entry_table.len() + strings.len(),
        );
        file.extend_from_slice(&header.encode());
        file.extend_from_slice(&index);
        file.extend_from_slice(&group_table);
        file.extend_from_slice(&entry_table);
        file.extend_from_slice(&strings);
        let checksum = file_checksum(&file).ok_or(DictError::TooShort)?;
        file[CHECKSUM_OFFSET..HEADER_LEN].copy_from_slice(&checksum.to_le_bytes());
        Ok(file)
    }

    /// Builds the dictionary and writes it to `path`.
    pub fn write(self, path: impl AsRef<Path>) -> Result<(), DictError> {
        let bytes = self.build()?;
        std::fs::write(path, bytes)?;
        Ok(())
    }
}
