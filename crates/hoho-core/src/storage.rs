//! The bytes of a dictionary file, mapped or owned, and the key index that
//! every dictionary format shares.

use std::cmp::Ordering;
use std::collections::BinaryHeap;
use std::fs::File;
use std::ops::Range;
use std::path::Path;
use std::sync::Arc;

use fst::raw::{CompiledAddr, Fst};
use fst::Streamer;
use memmap2::Mmap;

use crate::error::DictError;
use crate::format::{file_checksum, HEADER_LEN, MAX_KEY_LEN};

pub(crate) enum Storage {
    Mapped(Mmap),
    Owned(Vec<u8>),
}

impl Storage {
    /// Maps a file into memory. Fails when it is shorter than a header.
    pub(crate) fn open(path: &Path) -> Result<Storage, DictError> {
        let file = File::open(path)?;
        let len = file.metadata()?.len();
        if len < HEADER_LEN as u64 {
            return Err(DictError::TooShort);
        }
        Ok(Storage::Mapped(map_file(&file)?))
    }

    pub(crate) fn bytes(&self) -> &[u8] {
        match self {
            Storage::Mapped(map) => map,
            Storage::Owned(vec) => vec,
        }
    }

    /// Compares the checksum stored in the header with the file contents.
    pub(crate) fn verify(&self, stored: u64) -> Result<(), DictError> {
        if file_checksum(self.bytes()) == Some(stored) {
            Ok(())
        } else {
            Err(DictError::ChecksumMismatch)
        }
    }
}

// The single place that needs `unsafe`: mapping a file into memory.
#[allow(unsafe_code)]
fn map_file(file: &File) -> Result<Mmap, DictError> {
    // SAFETY: the map is read-only and private to this process. Dictionary
    // files are replaced by renaming a new file into place, never rewritten,
    // so the mapped bytes do not change while the map is alive.
    let map = unsafe { Mmap::map(file) }?;
    Ok(map)
}

struct IndexBytes {
    storage: Arc<Storage>,
    range: Range<usize>,
}

impl AsRef<[u8]> for IndexBytes {
    fn as_ref(&self) -> &[u8] {
        self.storage.bytes().get(self.range.clone()).unwrap_or(&[])
    }
}

/// A place in the index reached by following some bytes from the root.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Cursor {
    addr: CompiledAddr,
    out: u64,
}

/// The key index of a dictionary file: an fst map from a key to its rank.
///
/// Ranks order the keys by their best entry, so that the sum of the outputs
/// on the way to a node never exceeds the rank of any key below it.
pub(crate) struct KeyIndex {
    fst: Fst<IndexBytes>,
}

impl KeyIndex {
    /// Reads the index stored in `range` of `storage`.
    pub(crate) fn new(
        storage: &Arc<Storage>,
        range: Range<usize>,
        key_count: u32,
    ) -> Result<KeyIndex, DictError> {
        let fst = Fst::new(IndexBytes {
            storage: Arc::clone(storage),
            range,
        })
        .map_err(|_| DictError::Corrupt("index"))?;
        if fst.len() != key_count as usize {
            return Err(DictError::Corrupt("key count"));
        }
        Ok(KeyIndex { fst })
    }

    /// The rank of `key`.
    pub(crate) fn rank(&self, key: &[u8]) -> Option<u64> {
        self.fst.get(key).map(|out| out.value())
    }

    /// The start of every key.
    pub(crate) fn root(&self) -> Cursor {
        Cursor {
            addr: self.fst.root().addr(),
            out: 0,
        }
    }

    /// Follows `bytes` from `from`. `None` when no key continues that way.
    pub(crate) fn step(&self, from: Cursor, bytes: &[u8]) -> Option<Cursor> {
        let mut node = self.fst.node(from.addr);
        let mut out = from.out;
        for &byte in bytes {
            let transition = node.transition(node.find_input(byte)?);
            out = out.saturating_add(transition.out.value());
            node = self.fst.node(transition.addr);
        }
        Some(Cursor {
            addr: node.addr(),
            out,
        })
    }

    /// The rank of the key that ends at `at`, if one does.
    pub(crate) fn rank_at(&self, at: Cursor) -> Option<u64> {
        let node = self.fst.node(at.addr);
        node.is_final()
            .then(|| at.out.saturating_add(node.final_output().value()))
    }

    /// Visit only outgoing edges of this prefix. The cursor is a partial
    /// rank, so following a proposed edit never has to rescan the prefix.
    pub(crate) fn children(&self, at: Cursor, mut visit: impl FnMut(u8, Cursor)) {
        for edge in self.fst.node(at.addr).transitions() {
            visit(
                edge.inp,
                Cursor {
                    addr: edge.addr,
                    out: at.out.saturating_add(edge.out.value()),
                },
            );
        }
    }

    /// The best rank strictly below this prefix. The FST builder factors
    /// the minimum output of each branch onto its first edge. Follow a
    /// zero-output path to verify that the bound is attained. No key
    /// reconstruction or priority queue is needed when only one entry is wanted.
    pub(crate) fn best_descendant(&self, prefix: &[u8]) -> Option<u64> {
        let start = self.step(self.root(), prefix)?;
        let mut node = self.fst.node(start.addr);
        let edge = node.transitions().min_by_key(|t| t.out.value())?;
        node = self.fst.node(edge.addr);
        for _ in prefix.len()..MAX_KEY_LEN {
            if node.is_final() && node.final_output().value() == 0 {
                return Some(start.out.saturating_add(edge.out.value()));
            }
            node = self
                .fst
                .node(node.transitions().find(|t| t.out.value() == 0)?.addr);
        }
        None
    }

    /// Calls `visit` with the length and rank of every prefix of `input`
    /// that is a key, shortest first.
    pub(crate) fn for_each_prefix(&self, input: &[u8], mut visit: impl FnMut(usize, u64)) {
        let mut node = self.fst.root();
        let mut rank = 0u64;
        for (i, &byte) in input.iter().enumerate() {
            let Some(t) = node.find_input(byte) else {
                return;
            };
            let transition = node.transition(t);
            rank = rank.saturating_add(transition.out.value());
            node = self.fst.node(transition.addr);
            if node.is_final() {
                visit(i + 1, rank.saturating_add(node.final_output().value()));
            }
        }
    }

    /// Finds keys that start with `prefix` and are longer than it, in rank
    /// order. `visit` gets each key and rank and tells whether it took the
    /// key; the search stops after `limit` keys were taken.
    pub(crate) fn completions(
        &self,
        prefix: &[u8],
        limit: usize,
        visit: impl FnMut(Vec<u8>, u64) -> bool,
    ) {
        self.completions_of(&[prefix], false, limit, visit);
    }

    /// Like [`KeyIndex::completions`] for several prefixes at once: the keys
    /// come in rank order whichever prefix they start with. With
    /// `with_prefix` a prefix that is a key itself is found too. No prefix
    /// may be the beginning of another one.
    pub(crate) fn completions_of(
        &self,
        prefixes: &[&[u8]],
        with_prefix: bool,
        limit: usize,
        mut visit: impl FnMut(Vec<u8>, u64) -> bool,
    ) {
        if limit == 0 {
            return;
        }

        // Best-first search on the lower bound of the ranks below a node.
        const ROOT: u32 = u32::MAX;
        let mut trail: Vec<(u32, u8)> = Vec::new();
        let mut heap = BinaryHeap::new();
        let mut seq = 0u64;
        for (root, prefix) in prefixes.iter().enumerate() {
            if prefix.len() >= MAX_KEY_LEN {
                continue;
            }
            let Some(start) = self.step(self.root(), prefix) else {
                continue;
            };
            seq += 1;
            heap.push(Frontier {
                bound: start.out,
                seq,
                addr: start.addr,
                root,
                trail: ROOT,
                depth: 0,
                done: false,
            });
        }
        let mut budget = limit.saturating_mul(1024).saturating_add(65_536);
        let mut taken = 0;

        while let Some(item) = heap.pop() {
            if budget == 0 {
                break;
            }
            budget -= 1;
            let Some(prefix) = prefixes.get(item.root) else {
                continue;
            };
            if item.done {
                let mut key = Vec::with_capacity(prefix.len() + item.depth);
                key.extend_from_slice(prefix);
                let mut at = item.trail;
                while at != ROOT {
                    let Some(&(parent, byte)) = trail.get(at as usize) else {
                        break;
                    };
                    key.push(byte);
                    at = parent;
                }
                key[prefix.len()..].reverse();
                if visit(key, item.bound) {
                    taken += 1;
                    if taken >= limit {
                        break;
                    }
                }
                continue;
            }
            let node = self.fst.node(item.addr);
            if node.is_final() && (item.depth > 0 || with_prefix) {
                seq += 1;
                heap.push(Frontier {
                    bound: item.bound.saturating_add(node.final_output().value()),
                    seq,
                    addr: item.addr,
                    root: item.root,
                    trail: item.trail,
                    depth: item.depth,
                    done: true,
                });
            }
            let max_depth = MAX_KEY_LEN.saturating_sub(prefix.len());
            if item.depth >= max_depth || trail.len() >= ROOT as usize - 256 {
                continue;
            }
            for transition in node.transitions() {
                let at = trail.len() as u32;
                trail.push((item.trail, transition.inp));
                seq += 1;
                heap.push(Frontier {
                    bound: item.bound.saturating_add(transition.out.value()),
                    seq,
                    addr: transition.addr,
                    root: item.root,
                    trail: at,
                    depth: item.depth + 1,
                    done: false,
                });
            }
        }
    }

    /// Calls `visit` for every key in byte order.
    pub(crate) fn for_each_key(&self, mut visit: impl FnMut(&[u8])) {
        let mut stream = self.fst.stream();
        while let Some((key, _)) = stream.next() {
            visit(key);
        }
    }

    /// Finds a short sorted list of ranks in byte order. Outputs only increase
    /// down each path, so common codes can skip almost all the index.
    pub(crate) fn keys_for_ranks(&self, ranks: &[u64], mut visit: impl FnMut(&[u8])) {
        if let Some(&max) = ranks.last() {
            self.visit_below(self.root(), &mut Vec::new(), max, &mut |key, rank| {
                if ranks.binary_search(&rank).is_ok() {
                    visit(key);
                }
            });
        }
    }

    fn visit_below(
        &self,
        at: Cursor,
        key: &mut Vec<u8>,
        max: u64,
        visit: &mut impl FnMut(&[u8], u64),
    ) {
        let node = self.fst.node(at.addr);
        if node.is_final() {
            visit(key, at.out.saturating_add(node.final_output().value()));
        }
        if key.len() == MAX_KEY_LEN {
            return;
        }
        for tr in node.transitions() {
            let out = at.out.saturating_add(tr.out.value());
            if out <= max {
                key.push(tr.inp);
                self.visit_below(Cursor { addr: tr.addr, out }, key, max, visit);
                key.pop();
            }
        }
    }
}

struct Frontier {
    bound: u64,
    seq: u64,
    addr: CompiledAddr,
    /// Which prefix the search below this node started from.
    root: usize,
    trail: u32,
    depth: usize,
    done: bool,
}

impl PartialEq for Frontier {
    fn eq(&self, other: &Self) -> bool {
        self.bound == other.bound && self.seq == other.seq
    }
}

impl Eq for Frontier {}

impl PartialOrd for Frontier {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Frontier {
    // Reversed so that the max-heap pops the lowest bound first.
    fn cmp(&self, other: &Self) -> Ordering {
        (other.bound, other.seq).cmp(&(self.bound, self.seq))
    }
}
