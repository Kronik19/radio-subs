//! Compact little-endian index; keep the rows packed on disk and in memory.

use std::io::{self, Read};
use std::ops::Range;
use std::path::Path;

const MAGIC: &[u8; 8] = b"RSPOL001";
const HEADER: usize = 24;
const ROW: usize = 12;
const MAX_BYTES: usize = 128 * 1024 * 1024;
const BANK_SHIFT: u32 = 21;
const MAX_ORDINALS: usize = 1 << (BANK_SHIFT - 2);

pub(super) struct Index {
    bytes: Vec<u8>,
    banks: Vec<(u64, usize)>, // AWC offset and flat base ordinal.
    start: usize,
    rows: usize,
    clips: usize,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Match {
    None,
    Ambiguous,
    Unique {
        bank: u32,
        ordinal: u32,
        anchor: bool,
    },
}

/// One indexed fingerprint occurrence: its clip and which sampled packet slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Hit {
    pub bank: u32,
    pub ordinal: u32,
    pub slot: u8,
}

/// One clip that a packet pair could belong to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Candidate {
    pub bank: u32,
    pub ordinal: u32,
    pub anchor: bool,
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}

fn u64_at(b: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(b[at..at + 8].try_into().unwrap())
}

fn decode(key: u32) -> (u32, u32, u32) {
    (
        key >> BANK_SHIFT,
        (key >> 2) & (MAX_ORDINALS as u32 - 1),
        key & 3,
    )
}

impl Index {
    pub(super) fn read(path: &Path) -> io::Result<Self> {
        let file = std::fs::File::open(path)?;
        let size = file.metadata()?.len();
        if size > MAX_BYTES as u64 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "index too large",
            ));
        }
        let mut bytes = Vec::with_capacity(size as usize);
        file.take(MAX_BYTES as u64 + 1).read_to_end(&mut bytes)?;
        Self::parse(bytes).map_err(|why| io::Error::new(io::ErrorKind::InvalidData, why))
    }

    pub(super) fn parse(bytes: Vec<u8>) -> Result<Self, &'static str> {
        if bytes.len() < HEADER
            || bytes.len() > MAX_BYTES
            || !bytes.starts_with(MAGIC)
            || u32_at(&bytes, 20) != 0
        {
            return Err("invalid police index header");
        }
        let (banks, clips, rows) = (
            u32_at(&bytes, 8) as usize,
            u32_at(&bytes, 12) as usize,
            u32_at(&bytes, 16) as usize,
        );
        if !(1..=2048).contains(&banks)
            || rows > MAX_BYTES / ROW
            || clips < banks
            || clips > rows / 2
            || rows > 4 * clips
        {
            return Err("invalid police index counts");
        }
        let start = HEADER + banks * ROW;
        if start + rows * ROW != bytes.len() {
            return Err("invalid police index length");
        }
        let mut table = Vec::with_capacity(banks + 1);
        let mut total = 0;
        for i in 0..banks {
            let at = HEADER + i * ROW;
            let off = u64_at(&bytes, at);
            let n = u32_at(&bytes, at + 8) as usize;
            if off == 0
                || table.last().is_some_and(|&(prev, _)| prev >= off)
                || !(1..=MAX_ORDINALS).contains(&n)
            {
                return Err("invalid police bank directory");
            }
            table.push((off, total));
            total += n;
        }
        if total != clips {
            return Err("police clip count mismatch");
        }
        table.push((0, total)); // End boundary of the last bank.
        let index = Self {
            bytes,
            banks: table,
            start,
            rows,
            clips,
        };
        let mut slots = vec![0u8; clips];
        let mut prev = None;
        for i in 0..rows {
            let row = index.row(i);
            if prev.is_some_and(|p| p >= row) {
                return Err("police index rows out of order or duplicated");
            }
            prev = Some(row);
            let (bank, ordinal, slot) = decode(row.1);
            let bank = bank as usize;
            if bank >= banks || index.banks[bank].1 + ordinal as usize >= index.banks[bank + 1].1 {
                return Err("invalid police clip reference");
            }
            let flags = &mut slots[index.banks[bank].1 + ordinal as usize];
            let bit = 1 << slot;
            if *flags & bit != 0 {
                return Err("duplicate police packet slot");
            }
            *flags |= bit;
        }
        if slots.iter().any(|&s| s != 3 && s != 15) {
            return Err("incomplete police clip pair");
        }
        Ok(index)
    }

    pub(super) fn stats(&self) -> (usize, usize, usize) {
        (self.banks.len() - 1, self.clips, self.rows)
    }

    pub(super) fn offset(&self, bank: u32) -> u64 {
        self.banks[bank as usize].0
    }

    fn row(&self, i: usize) -> (u64, u32) {
        let at = self.start + i * ROW;
        (u64_at(&self.bytes, at), u32_at(&self.bytes, at + 8))
    }

    fn bound(&self, range: Range<usize>, before: impl Fn((u64, u32)) -> bool) -> usize {
        let (mut lo, mut hi) = (range.start, range.end);
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            if before(self.row(mid)) {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        lo
    }

    fn hash_rows(&self, hash: u64) -> Range<usize> {
        let lo = self.bound(0..self.rows, |r| r.0 < hash);
        if lo == self.rows || self.row(lo).0 != hash {
            return lo..lo;
        }
        lo..self.bound(lo..self.rows, |r| r.0 <= hash)
    }

    pub(super) fn pair(&self, a: u64, b: u64) -> Match {
        let left = self.hash_rows(a);
        if left.is_empty() {
            return Match::None;
        }
        let right = self.hash_rows(b);
        let reverse = right.len() < left.len();
        let (small, big) = if reverse {
            (right, left)
        } else {
            (left, right)
        };
        let mut found: Option<u32> = None;
        for i in small {
            let key = self.row(i).1;
            if (key & 1 != 0) != reverse {
                continue;
            }
            let other = key ^ 1;
            let j = self.bound(big.clone(), |r| r.1 < other);
            if j == big.end || self.row(j).1 != other {
                continue;
            }
            if let Some(prev) = found {
                if prev >> 2 != key >> 2 {
                    return Match::Ambiguous;
                }
                found = Some(prev.min(key)); // Prefer start if both pairs of one clip are equal.
            } else {
                found = Some(key);
            }
        }
        match found.map(decode) {
            Some((bank, ordinal, slot)) => Match::Unique {
                bank,
                ordinal,
                anchor: slot >= 2,
            },
            None => Match::None,
        }
    }

    /// Every indexed row whose hash is `hash` (usually zero or one row; shared
    /// packets have a few). Used by the TOC 0xf8 voting matcher.
    pub(super) fn hits(&self, hash: u64) -> Vec<Hit> {
        let range = self.hash_rows(hash);
        let mut out = Vec::with_capacity(range.len());
        for i in range {
            let (bank, ordinal, slot) = decode(self.row(i).1);
            out.push(Hit {
                bank,
                ordinal,
                slot: slot as u8,
            });
        }
        out
    }

    /// Which sampled slots (0..3) this clip owns and their stored hashes.
    /// Test-only helper for the opt-in real-data recognition check.
    #[cfg(test)]
    pub(super) fn clip_hashes(&self, bank: u32, ordinal: u32) -> [Option<u64>; 4] {
        let mut out = [None; 4];
        for i in 0..self.rows {
            let (hash, key) = self.row(i);
            let (b, o, slot) = decode(key);
            if b == bank && o == ordinal {
                out[slot as usize] = Some(hash);
            }
        }
        out
    }

    /// Every distinct clip whose start or anchor packet pair is `(a, b)`.
    /// Used to resolve/diagnose `Match::Ambiguous`; never on the unique fast path.
    pub(super) fn candidates(&self, a: u64, b: u64) -> Vec<Candidate> {
        let left = self.hash_rows(a);
        if left.is_empty() {
            return Vec::new();
        }
        let right = self.hash_rows(b);
        if right.is_empty() {
            return Vec::new();
        }
        let reverse = right.len() < left.len();
        let (small, big) = if reverse { (right, left) } else { (left, right) };
        let mut out: Vec<(u32, u32, u32)> = Vec::new();
        for i in small {
            let key = self.row(i).1;
            if (key & 1 != 0) != reverse {
                continue;
            }
            let other = key ^ 1;
            let j = self.bound(big.clone(), |r| r.1 < other);
            if j == big.end || self.row(j).1 != other {
                continue;
            }
            let (bank, ordinal, slot) = decode(key);
            if !out.iter().any(|&(b, o, _)| b == bank && o == ordinal) {
                out.push((bank, ordinal, slot));
            }
        }
        out.into_iter()
            .map(|(bank, ordinal, slot)| Candidate {
                bank,
                ordinal,
                anchor: slot >= 2,
            })
            .collect()
    }
}

#[cfg(test)]
mod tests;
