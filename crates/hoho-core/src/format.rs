//! On-disk layout of a dictionary file. All integers are little-endian.
//!
//! ```text
//! header   64 bytes
//! index    fst_len bytes            fst map: key -> rank
//! groups   (key_count + 1) * 4      u32 entry index where each rank starts
//! entries  entry_count * 12         text_off u32, text_len u16, reserved u16, cost u32
//! strings  strings_len bytes        UTF-8 text heap
//! ```

use crate::error::DictError;

/// The format version this build reads and writes.
pub const FORMAT_VERSION: u32 = 1;

/// Cost units per nat. A cost is `-ln(probability)` in fixed point.
pub const COST_PER_NAT: u32 = 1 << 16;

/// The largest cost an entry can carry (64 nats).
pub const MAX_COST: u32 = 64 * COST_PER_NAT;

/// The longest key, in bytes.
pub const MAX_KEY_LEN: usize = 255;

pub(crate) const MAGIC: [u8; 8] = *b"HOHODICT";
pub(crate) const HEADER_LEN: usize = 64;
pub(crate) const CHECKSUM_OFFSET: usize = 56;
pub(crate) const ENTRY_LEN: usize = 12;
pub(crate) const GROUP_LEN: usize = 4;

/// Converts a weight into a fixed-point cost: `-ln(weight / total)`.
///
/// Weights that are zero, negative or not finite get [`MAX_COST`].
pub fn cost_from_weight(weight: f64, total: f64) -> u32 {
    if !(weight.is_finite() && total.is_finite()) || weight <= 0.0 || total <= 0.0 {
        return MAX_COST;
    }
    let cost = -(weight / total).ln() * f64::from(COST_PER_NAT);
    if cost <= 0.0 {
        0
    } else if cost >= f64::from(MAX_COST) {
        MAX_COST
    } else {
        cost.round() as u32
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Header {
    pub version: u32,
    pub kind: u32,
    pub key_count: u32,
    pub entry_count: u32,
    pub fst_len: u64,
    pub strings_len: u64,
    pub weight_total: f64,
    pub checksum: u64,
}

impl Header {
    pub(crate) fn encode(&self) -> [u8; HEADER_LEN] {
        let mut out = [0u8; HEADER_LEN];
        out[0..8].copy_from_slice(&MAGIC);
        out[8..12].copy_from_slice(&self.version.to_le_bytes());
        out[12..16].copy_from_slice(&self.kind.to_le_bytes());
        out[16..20].copy_from_slice(&self.key_count.to_le_bytes());
        out[20..24].copy_from_slice(&self.entry_count.to_le_bytes());
        out[24..32].copy_from_slice(&self.fst_len.to_le_bytes());
        out[32..40].copy_from_slice(&self.strings_len.to_le_bytes());
        out[40..48].copy_from_slice(&self.weight_total.to_le_bytes());
        out[CHECKSUM_OFFSET..HEADER_LEN].copy_from_slice(&self.checksum.to_le_bytes());
        out
    }

    /// Parses the header. Checks the magic and the version, nothing else.
    pub(crate) fn decode(bytes: &[u8]) -> Result<Header, DictError> {
        if bytes.len() < HEADER_LEN {
            return Err(DictError::TooShort);
        }
        if bytes[0..8] != MAGIC {
            return Err(DictError::BadMagic);
        }
        let version = read_u32(bytes, 8).ok_or(DictError::TooShort)?;
        if version != FORMAT_VERSION {
            return Err(DictError::UnsupportedVersion(version));
        }
        let field32 = |at| read_u32(bytes, at).ok_or(DictError::TooShort);
        let field64 = |at| read_u64(bytes, at).ok_or(DictError::TooShort);
        Ok(Header {
            version,
            kind: field32(12)?,
            key_count: field32(16)?,
            entry_count: field32(20)?,
            fst_len: field64(24)?,
            strings_len: field64(32)?,
            weight_total: f64::from_bits(field64(40)?),
            checksum: field64(CHECKSUM_OFFSET)?,
        })
    }
}

pub(crate) fn read_u16(bytes: &[u8], at: usize) -> Option<u16> {
    let end = at.checked_add(2)?;
    let slice = bytes.get(at..end)?;
    Some(u16::from_le_bytes([slice[0], slice[1]]))
}

pub(crate) fn read_u32(bytes: &[u8], at: usize) -> Option<u32> {
    let end = at.checked_add(4)?;
    let slice = bytes.get(at..end)?;
    Some(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

pub(crate) fn read_u64(bytes: &[u8], at: usize) -> Option<u64> {
    let end = at.checked_add(8)?;
    let slice = bytes.get(at..end)?;
    let mut word = [0u8; 8];
    word.copy_from_slice(slice);
    Some(u64::from_le_bytes(word))
}

const HASH_SEED: u64 = 0x9E37_79B9_7F4A_7C15;
const HASH_MUL: u64 = 0x517C_C1B7_2722_0A95;

fn hash_bytes(seed: u64, bytes: &[u8]) -> u64 {
    let mut h = seed ^ (bytes.len() as u64).wrapping_mul(HASH_SEED);
    let mut chunks = bytes.chunks_exact(8);
    for chunk in &mut chunks {
        let mut word = [0u8; 8];
        word.copy_from_slice(chunk);
        h = (h ^ u64::from_le_bytes(word))
            .wrapping_mul(HASH_MUL)
            .rotate_left(29);
    }
    let rest = chunks.remainder();
    let mut word = [0u8; 8];
    word[..rest.len()].copy_from_slice(rest);
    h = (h ^ u64::from_le_bytes(word))
        .wrapping_mul(HASH_MUL)
        .rotate_left(29);
    h ^= h >> 30;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 27;
    h = h.wrapping_mul(0x94D0_49BB_1331_11EB);
    h ^ (h >> 31)
}

/// Checksum of a whole file, skipping the checksum field itself.
///
/// Returns `None` when the file is shorter than a header.
pub(crate) fn file_checksum(file: &[u8]) -> Option<u64> {
    let head = file.get(..CHECKSUM_OFFSET)?;
    let body = file.get(HEADER_LEN..)?;
    Some(hash_bytes(hash_bytes(HASH_SEED, head), body))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cost_is_monotonic_and_clamped() {
        assert_eq!(cost_from_weight(10.0, 10.0), 0);
        assert_eq!(cost_from_weight(20.0, 10.0), 0);
        assert_eq!(cost_from_weight(0.0, 10.0), MAX_COST);
        assert_eq!(cost_from_weight(-1.0, 10.0), MAX_COST);
        assert_eq!(cost_from_weight(f64::NAN, 10.0), MAX_COST);
        assert_eq!(cost_from_weight(1e-300, 1.0), MAX_COST);
        let one_nat = cost_from_weight(1.0, std::f64::consts::E);
        assert_eq!(one_nat, COST_PER_NAT);
        assert!(cost_from_weight(5.0, 100.0) < cost_from_weight(4.0, 100.0));
    }

    #[test]
    fn header_round_trips() {
        let header = Header {
            version: FORMAT_VERSION,
            kind: 3,
            key_count: 7,
            entry_count: 9,
            fst_len: 123,
            strings_len: 456,
            weight_total: 1e6,
            checksum: 0xDEAD_BEEF,
        };
        assert_eq!(Header::decode(&header.encode()).unwrap(), header);
    }

    #[test]
    fn checksum_sees_every_byte() {
        let mut file = vec![0u8; HEADER_LEN + 37];
        for (i, b) in file.iter_mut().enumerate() {
            *b = (i * 7) as u8;
        }
        let base = file_checksum(&file).unwrap();
        for i in 0..file.len() {
            if (CHECKSUM_OFFSET..HEADER_LEN).contains(&i) {
                continue;
            }
            file[i] ^= 1;
            assert_ne!(file_checksum(&file).unwrap(), base, "byte {i}");
            file[i] ^= 1;
        }
        assert_eq!(file_checksum(&file[..HEADER_LEN - 1]), None);
    }
}
