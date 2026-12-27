use super::*;

fn file(rows: &[(u64, u32)], clips: u32) -> Vec<u8> {
    let mut bytes = b"RSPOL001".to_vec();
    for n in [2u32, clips, rows.len() as u32, 0] {
        bytes.extend(n.to_le_bytes());
    }
    for (offset, count) in [(0x1000u64, clips - 1), (0x2000, 1)] {
        bytes.extend(offset.to_le_bytes());
        bytes.extend(count.to_le_bytes());
    }
    for &(hash, key) in rows {
        bytes.extend(hash.to_le_bytes());
        bytes.extend(key.to_le_bytes());
    }
    bytes
}

#[test]
fn finds_ordered_pair_from_start_or_anchor_not_single_or_reversed() {
    let clip = 4;
    let q = 1 << 21;
    let index = Index::parse(file(
        &[
            (10, clip),
            (20, clip + 1),
            (30, clip + 2),
            (40, clip + 3),
            (50, q),
            (60, q + 1),
            (70, 0),
            (80, 1),
        ],
        3,
    ))
    .unwrap();
    assert_eq!(
        index.pair(10, 20),
        Match::Unique {
            bank: 0,
            ordinal: 1,
            anchor: false
        }
    );
    assert_eq!(
        index.pair(30, 40),
        Match::Unique {
            bank: 0,
            ordinal: 1,
            anchor: true
        }
    );
    assert_eq!(
        index.pair(50, 60),
        Match::Unique {
            bank: 1,
            ordinal: 0,
            anchor: false
        }
    );
    for (a, b) in [(20, 10), (99, 20), (10, 40), (10, 60)] {
        assert_eq!(index.pair(a, b), Match::None);
    }
}

#[test]
fn shared_packet_can_resolve_but_shared_pair_returns_ambiguous() {
    let q = 1 << 21;
    let index = Index::parse(file(
        &[
            (10, 0),
            (10, q),
            (20, 1),
            (20, q + 1),
            (30, q + 2),
            (40, q + 3),
        ],
        2,
    ))
    .unwrap();
    assert_eq!(index.pair(10, 20), Match::Ambiguous);
    assert_eq!(
        index.candidates(10, 20),
        vec![
            Candidate { bank: 0, ordinal: 0, anchor: false },
            Candidate { bank: 1, ordinal: 0, anchor: false },
        ]
    );
    assert!(index.candidates(10, 30).is_empty());
    assert_eq!(
        index.pair(30, 40),
        Match::Unique {
            bank: 1,
            ordinal: 0,
            anchor: true
        }
    );
}

#[test]
fn rejects_bad_magic_truncation_trailing_unsorted_duplicate_and_bad_reference() {
    let valid = file(&[(10, 0), (20, 1), (30, 1 << 21), (40, (1 << 21) + 1)], 2);
    let mut bad = valid.clone();
    bad[0] = 0;
    assert!(Index::parse(bad).is_err());
    assert!(Index::parse(valid[..valid.len() - 1].to_vec()).is_err());
    let mut bad = valid;
    bad.push(0);
    assert!(Index::parse(bad).is_err());
    assert!(
        Index::parse(file(
            &[(20, 1), (10, 0), (30, 1 << 21), (40, (1 << 21) + 1)],
            2
        ))
        .is_err()
    );
    assert!(
        Index::parse(file(
            &[(10, 0), (10, 0), (30, 1 << 21), (40, (1 << 21) + 1)],
            2
        ))
        .is_err()
    );
    assert!(
        Index::parse(file(
            &[(10, 0), (20, 1), (30, 2 << 21), (40, (1 << 21) + 1)],
            2
        ))
        .is_err()
    );
    assert!(
        Index::parse(file(
            &[(10, 0), (20, 2), (30, 1 << 21), (40, (1 << 21) + 1)],
            2
        ))
        .is_err()
    );
}

/// Opt-in integration check against the actual generator output and independently
/// extracted study samples (one Opus packet per Ogg page, after the two headers).
#[test]
fn finds_real_study_packets_in_generated_index() {
    let Some(study) = std::env::var_os("RADIO_SUBS_POLICE_STUDY") else {
        return;
    };
    let study = std::path::PathBuf::from(study);
    let index = Index::read(&study.join("policia-huellas.bin")).unwrap();
    assert_eq!(index.stats(), (1041, 1068422, 4273688));
    let mut outcome = [[0; 3]; 2]; // unique / ambiguous / absent per start or anchor.
    let (mut positive, mut control) = (0, 0);
    for path in std::fs::read_dir(study.join("muestra"))
        .unwrap()
        .map(|f| f.unwrap().path())
    {
        if path.extension().and_then(|e| e.to_str()) != Some("ogg") {
            continue;
        }
        let (offset, ordinal) = path
            .file_stem()
            .unwrap()
            .to_str()
            .unwrap()
            .split_once('_')
            .unwrap();
        let offset = u64::from_str_radix(offset.strip_prefix("0x").unwrap(), 16).unwrap();
        let ordinal = ordinal.parse::<u32>().unwrap();
        let in_index = index.banks.iter().any(|&(off, _)| off == offset);
        if in_index {
            positive += 1
        } else {
            control += 1
        }
        let data = std::fs::read(path).unwrap();
        let mut pages = Vec::new();
        let mut rest = data.as_slice();
        while !rest.is_empty() && pages.len() < 16 {
            assert!(rest.starts_with(b"OggS"));
            let start = 27 + rest[26] as usize;
            let end = start + rest[27..start].iter().map(|&b| b as usize).sum::<usize>();
            pages.push(crate::radio::fnv1a64(&rest[start..end]));
            rest = &rest[end..];
        }
        for (pair, first) in [2, 14].into_iter().enumerate() {
            if first + 1 >= pages.len() {
                assert!(!in_index);
                continue;
            }
            let hit = index.pair(pages[first], pages[first + 1]);
            if !in_index {
                assert_eq!(hit, Match::None, "control {offset:#x}/{ordinal}");
                continue;
            }
            match hit {
                Match::Unique {
                    bank,
                    ordinal: found,
                    ..
                } => {
                    assert_eq!((index.offset(bank), found), (offset, ordinal));
                    outcome[pair][0] += 1;
                }
                Match::Ambiguous => outcome[pair][1] += 1,
                Match::None => outcome[pair][2] += 1,
            }
        }
    }
    println!("sample pairs (unique/ambiguous/absent): {outcome:?}; controls={control}");
    assert_eq!((positive, control), (29, 9));
    assert!(
        outcome
            .iter()
            .all(|[unique, _, absent]| *unique > 0 && *absent == 0)
    );
    let mut keys = vec![[0u64; 4]; index.clips];
    for i in 0..index.rows {
        let (hash, key) = index.row(i);
        let (bank, ordinal, slot) = decode(key);
        keys[index.banks[bank as usize].1 + ordinal as usize][slot as usize] = hash;
    }
    let mut coverage = [0; 4]; // Neither pair unique, start only, anchor only, both.
    for bank in 0..index.banks.len() - 1 {
        let (start, end) = (index.banks[bank].1, index.banks[bank + 1].1);
        for (ordinal, &[a, b, c, d]) in keys[start..end].iter().enumerate() {
            let flag = |x, y| match index.pair(x, y) {
                Match::Unique {
                    bank: hit_bank,
                    ordinal: hit_ordinal,
                    ..
                } => {
                    assert_eq!((hit_bank as usize, hit_ordinal as usize), (bank, ordinal));
                    1
                }
                Match::Ambiguous => 0,
                Match::None => panic!("missing generated pair {bank}/{ordinal}"),
            };
            coverage[flag(a, b) | (flag(c, d) << 1)] += 1;
        }
    }
    println!("corpus unique pairs (neither/start only/anchor only/both): {coverage:?}");
    assert_eq!(coverage.iter().sum::<usize>(), index.clips);
}
