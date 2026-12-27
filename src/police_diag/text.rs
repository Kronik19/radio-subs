//! The police subtitle text index: `policia-textos.bin`, a compact zlib-packed
//! UTF-8 string table plus a (bank, ordinal)-keyed index. Loaded on the worker
//! thread, never on the APU thread; lookups are binary searches over a byte
//! slice, so nothing is parsed or allocated per clip.

use std::io::{self, Read};
use std::path::Path;

const MAGIC: &[u8; 8] = b"RSPOLTXT";
const VERSION: u32 = 2;
const HEADER: usize = 32;
const ROW: usize = 16;
const BANK_SHIFT: u32 = 19;
const MAX_ORDINALS: u32 = 1 << BANK_SHIFT;
const ABSENT: u32 = u32::MAX;
const MAX_FILE_BYTES: u64 = 256 * 1024 * 1024;
const MAX_DECOMPRESSED_BYTES: usize = 256 * 1024 * 1024;

pub(super) struct TextIndex {
    bytes: Vec<u8>,
    /// Length of the string table; the (bank, ordinal) index follows at this offset.
    strings: usize,
    entries: usize,
    banks: u32,
}

pub(super) struct Entry<'a> {
    es: Option<&'a str>,
    en: Option<&'a str>,
    pub dur_ms: u32,
}

impl<'a> Entry<'a> {
    /// The text for the requested language, without cross-language fallback:
    /// an untranslated clip simply has no Spanish subtitle. The returned `&str`
    /// borrows the index's string table, not the `Entry` itself.
    pub(super) fn text(&self, english: bool) -> Option<&'a str> {
        if english { self.en } else { self.es }
    }
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}

fn cstr<'a>(b: &'a [u8], off: u32) -> Option<&'a str> {
    if off == ABSENT {
        return None;
    }
    let off = off as usize;
    let end = b.get(off..)?.iter().position(|&c| c == 0)?;
    std::str::from_utf8(&b[off..off + end]).ok()
}

impl TextIndex {
    pub(super) fn read(path: &Path) -> io::Result<Self> {
        let file = std::fs::File::open(path)?;
        let size = file.metadata()?.len();
        if size > MAX_FILE_BYTES {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "text index too large"));
        }
        let mut raw = Vec::with_capacity(size as usize);
        file.take(MAX_FILE_BYTES + 1).read_to_end(&mut raw)?;
        Self::parse(raw).map_err(|why| io::Error::new(io::ErrorKind::InvalidData, why))
    }

    fn parse(raw: Vec<u8>) -> Result<Self, &'static str> {
        if raw.len() < HEADER || !raw.starts_with(MAGIC) || u32_at(&raw, 8) != VERSION {
            return Err("invalid police text index header");
        }
        let banks = u32_at(&raw, 12);
        let entries = u32_at(&raw, 16) as usize;
        let strings = u32_at(&raw, 20) as usize;
        let index = u32_at(&raw, 24) as usize;
        let payload = u32_at(&raw, 28) as usize;
        if !(1..=2048).contains(&banks)
            || entries == 0
            || index != entries * ROW
            || strings > MAX_DECOMPRESSED_BYTES
            || index > MAX_DECOMPRESSED_BYTES
            || strings.saturating_add(index) > MAX_DECOMPRESSED_BYTES
            || HEADER + payload != raw.len()
        {
            return Err("invalid police text index counts");
        }
        let decoded = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(
            &raw[HEADER..],
            strings + index,
        )
        .map_err(|_| "police text index decompression failed")?;
        if decoded.len() != strings + index {
            return Err("police text index size mismatch");
        }
        if decoded.get(strings + index - 1).is_none_or(|&last| last != 0) {
            return Err("police text index table not terminated");
        }
        let mut prev = None;
        for i in 0..entries {
            let at = strings + i * ROW;
            let key = u32_at(&decoded, at);
            let es = u32_at(&decoded, at + 4);
            let en = u32_at(&decoded, at + 8);
            let dur = u32_at(&decoded, at + 12);
            if prev.is_some_and(|p| p >= key)
                || dur == 0
                || (es != ABSENT && es as usize >= strings)
                || (en != ABSENT && en as usize >= strings)
                || (es == ABSENT && en == ABSENT)
            {
                return Err("invalid police text index row");
            }
            prev = Some(key);
        }
        Ok(Self {
            bytes: decoded,
            strings,
            entries,
            banks,
        })
    }

    pub(super) fn stats(&self) -> (usize, usize) {
        (self.banks as usize, self.entries)
    }

    pub(super) fn lookup(&self, bank: u32, ordinal: u32) -> Option<Entry<'_>> {
        if bank >= self.banks || ordinal >= MAX_ORDINALS {
            return None;
        }
        let key = (bank << BANK_SHIFT) | ordinal;
        let (mut lo, mut hi) = (0, self.entries);
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let at = self.strings + mid * ROW;
            if u32_at(&self.bytes, at) < key {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        let at = self.strings + lo * ROW;
        let found = u32_at(&self.bytes, at);
        if found != key {
            return None;
        }
        Some(Entry {
            es: cstr(&self.bytes, u32_at(&self.bytes, at + 4)),
            en: cstr(&self.bytes, u32_at(&self.bytes, at + 8)),
            dur_ms: u32_at(&self.bytes, at + 12),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build(entries: &[((u32, u32), Option<&str>, Option<&str>, u32)]) -> Vec<u8> {
        let mut strings: Vec<u8> = Vec::new();
        let mut index = Vec::new();
        // No dedup here: the loader does not require it, and it keeps the test
        // table builder free of lifetime gymnastics.
        let intern = |s: &str, strings: &mut Vec<u8>| -> u32 {
            let o = strings.len() as u32;
            strings.extend_from_slice(s.as_bytes());
            strings.push(0);
            o
        };
        for ((bank, ordinal), es, en, dur) in entries {
            let key = (bank << BANK_SHIFT) | ordinal;
            let es_off = es.map_or(ABSENT, |s| intern(s, &mut strings));
            let en_off = en.map_or(ABSENT, |s| intern(s, &mut strings));
            for v in [key, es_off, en_off, *dur] {
                index.extend(v.to_le_bytes());
            }
        }
        let payload = miniz_oxide::deflate::compress_to_vec_zlib(&[strings.clone(), index.clone()].concat(), 6);
        let mut out = MAGIC.to_vec();
        for v in [VERSION, 2u32, entries.len() as u32, strings.len() as u32, index.len() as u32, payload.len() as u32] {
            out.extend(v.to_le_bytes());
        }
        out.extend(payload);
        out
    }

    #[test]
    fn looks_up_es_and_en_and_rejects_absent_keys() {
        let raw = build(&[
            ((0, 5), Some("Atención."), Some("Please be advised."), 600),
            ((1, 0), None, Some("Fugitive spotted."), 1240),
        ]);
        let index = TextIndex::parse(raw).unwrap();
        assert_eq!(index.stats(), (2, 2));
        let e = index.lookup(0, 5).unwrap();
        assert_eq!(e.es, Some("Atención."));
        assert_eq!(e.en, Some("Please be advised."));
        assert_eq!(e.dur_ms, 600);
        assert_eq!(e.text(false), Some("Atención."));
        assert_eq!(e.text(true), Some("Please be advised."));
        let e = index.lookup(1, 0).unwrap();
        assert_eq!(e.es, None);
        assert_eq!(e.en, Some("Fugitive spotted."));
        // ES mode must not fall back to EN for an untranslated clip.
        assert_eq!(e.text(false), None);
        assert_eq!(e.text(true), Some("Fugitive spotted."));
        assert!(index.lookup(0, 6).is_none());
        assert!(index.lookup(2, 0).is_none());
        assert!(index.lookup(0, MAX_ORDINALS).is_none());
    }

    #[test]
    fn rejects_bad_header_truncation_and_unsorted() {
        let good = build(&[((0, 0), Some("a"), Some("b"), 1), ((0, 1), Some("c"), Some("d"), 2)]);
        assert!(TextIndex::parse(good.clone()).is_ok());
        let mut bad = good.clone();
        bad[0] = 0;
        assert!(TextIndex::parse(bad).is_err());
        assert!(TextIndex::parse(good[..good.len() - 1].to_vec()).is_err());
        let unsorted = build(&[((0, 1), Some("c"), Some("d"), 2), ((0, 0), Some("a"), Some("b"), 1)]);
        assert!(TextIndex::parse(unsorted).is_err());
    }

    /// Opt-in: load the real generated `policia-textos.bin` and check stats plus
    /// a known ES/EN lookup. Set `RADIO_SUBS_POLICE_TEXT` to the study folder.
    #[test]
    fn loads_real_generated_text_index() {
        let Some(study) = std::env::var_os("RADIO_SUBS_POLICE_TEXT") else {
            return;
        };
        let study = std::path::PathBuf::from(study);
        let start = std::time::Instant::now();
        let index = TextIndex::read(&study.join("policia-textos.bin")).unwrap();
        println!("loaded {} bytes in {:?}", study.join("policia-textos.bin").metadata().unwrap().len(), start.elapsed());
        assert_eq!(index.stats(), (1041, 1_067_536));
        // "0x58d3f000:1806" from cobertura.json priority list: banco 156, ordinal 1806.
        let e = index.lookup(156, 1806).unwrap();
        assert_eq!(e.es, Some("Atención."));
        assert_eq!(e.en, Some("Please be advised."));
        assert_eq!(e.dur_ms, 599);
        assert_eq!(e.text(false), Some("Atención."));
        assert_eq!(e.text(true), Some("Please be advised."));
    }
}
