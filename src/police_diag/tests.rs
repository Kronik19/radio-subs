use super::*;

fn packet(epoch: u64, hash: u64, ms: u64) -> Packet {
    Packet {
        epoch,
        hash,
        at: UNIX_EPOCH + Duration::from_millis(ms),
        toc: 0x48,
        context: 42,
        sequence: 0,
        first_frame: 0,
        frame_count: 960,
    }
}

fn packet_toc(epoch: u64, hash: u64, ms: u64, toc: u8) -> Packet {
    let mut p = packet(epoch, hash, ms);
    p.toc = toc;
    p
}

/// Build a tiny valid `policia-huellas.bin` with one bank holding the given
/// clips: `(ordinal, [slot0, slot1], optional [slot2, slot3])`.
fn test_index(clips: &[(u32, [u64; 2], Option<[u64; 2]>)]) -> Index {
    let mut rows: Vec<(u64, u32)> = Vec::new();
    for &(ordinal, start, anchor) in clips {
        for (slot, hash) in start.into_iter().enumerate() {
            rows.push((hash, (ordinal << 2) | slot as u32));
        }
        if let Some(anchor) = anchor {
            for (i, hash) in anchor.into_iter().enumerate() {
                rows.push((hash, (ordinal << 2) | (i as u32 + 2)));
            }
        }
    }
    rows.sort_unstable();
    rows.dedup();
    let mut bytes = b"RSPOL001".to_vec();
    for n in [1u32, clips.len() as u32, rows.len() as u32, 0] {
        bytes.extend(n.to_le_bytes());
    }
    bytes.extend(0x1000u64.to_le_bytes());
    bytes.extend((clips.len() as u32).to_le_bytes());
    for (hash, key) in rows {
        bytes.extend(hash.to_le_bytes());
        bytes.extend(key.to_le_bytes());
    }
    Index::parse(bytes).expect("valid synthetic index")
}

fn unique(recognized: Option<Recognized>) -> (u32, u32, bool, u8, Origin, bool) {
    match recognized.expect("recognized a clip") {
        Recognized::Unique {
            bank,
            ordinal,
            anchor,
            slot,
            origin,
            boundary,
        } => (bank, ordinal, anchor, slot, origin, boundary),
        other => panic!("expected unique, got {other:?}"),
    }
}

#[test]
fn unit_bank_threshold_matches_catalog_split() {
    assert!(!is_unit_bank(0));
    assert!(!is_unit_bank(UNIT_BANK_MIN - 1));
    assert!(is_unit_bank(UNIT_BANK_MIN));
    assert!(is_unit_bank(1040));
}

#[test]
fn speaker_label_depends_on_the_clip_bank() {
    assert_eq!(speaker_for_bank(0), "CENTRALITA");
    assert_eq!(speaker_for_bank(UNIT_BANK_MIN - 1), "CENTRALITA");
    assert_eq!(speaker_for_bank(UNIT_BANK_MIN), "POLICÍA");
    assert_eq!(speaker_for_bank(1040), "POLICÍA");
}

#[test]
fn agreed_text_requires_every_candidate_to_share_the_same_text() {
    let candidates = [
        Candidate { bank: 0, ordinal: 1, anchor: false },
        Candidate { bank: 2, ordinal: 3, anchor: false },
    ];
    let same = ["Hola.", "Hola."];
    assert_eq!(
        agreed_text(&candidates, |c| {
            if c.bank == 0 { Some(same[0]) } else { Some(same[1]) }
        }),
        Some(("Hola.", candidates[0]))
    );
    assert_eq!(
        agreed_text(&candidates, |c| {
            if c.bank == 0 { Some("Hola.") } else { Some("Adiós.") }
        }),
        None
    );
    assert_eq!(
        agreed_text(&candidates, |c| {
            if c.bank == 0 { Some("Hola.") } else { None }
        }),
        None
    );
    assert_eq!(agreed_text(&[], |_| Some("Hola.")), None);
}

#[test]
fn tracks_only_adjacent_observations_without_queue_loss() {
    let mut track = Track::default();
    assert_eq!(track.advance(&packet(0, 10, 0)), None);
    assert_eq!(track.advance(&packet(0, 20, 20)), Some(10));
    assert_eq!(track.advance(&packet(1, 30, 40)), None);
    assert_eq!(track.advance(&packet(1, 40, 60)), Some(30));
    assert_eq!(track.advance(&packet(1, 50, 3000)), None);
}

#[test]
fn only_suppresses_anchor_at_the_expected_position_after_start() {
    let mut track = Track::default();
    track.advance(&packet(0, 20, 20));
    assert!(track.should_log(2, 1, false));
    for i in 1..=12 {
        track.advance(&packet(0, 20, 20 + i * 20));
    }
    assert!(!track.should_log(2, 1, true));
    assert!(track.should_log(2, 2, true));
    assert!(track.should_log(2, 1, false));
}

#[test]
fn vote_accepts_anchor_mid_clip_with_interleaved_packet() {
    let index = test_index(&[(0, [10, 11], Some([30, 31]))]);
    let mut matcher = ClipMatcher::default();
    let stream = (7, 1);
    let first = matcher
        .observe(stream, packet_toc(0, 30, 1000, 0xf8), &index)
        .unwrap();
    assert!(first.recognized.is_none());
    let filler = matcher
        .observe(stream, packet_toc(0, 999, 1020, 0xf8), &index)
        .unwrap();
    assert!(filler.recognized.is_none());
    let hit = matcher
        .observe(stream, packet_toc(0, 31, 1040, 0xf8), &index)
        .unwrap();
    assert_eq!(
        unique(hit.recognized),
        (0, 0, true, 3, Origin::Vote, true)
    );
}

#[test]
fn interleaved_two_streams_match_independently() {
    let index = test_index(&[
        (0, [10, 11], None),
        (1, [20, 21], None),
    ]);
    let mut matcher = ClipMatcher::default();
    let a = (1, 1);
    let b = (1, 2);
    let mut recorded = Vec::new();
    for (stream, p) in [
        (a, packet_toc(0, 10, 1000, 0xf8)),
        (b, packet_toc(0, 20, 1005, 0xf8)),
        (a, packet_toc(0, 11, 1020, 0xf8)),
        (b, packet_toc(0, 21, 1025, 0xf8)),
    ] {
        let feed = matcher.observe(stream, p, &index).unwrap();
        if let Some(rec) = feed.recognized {
            recorded.push(rec);
        }
    }
    assert_eq!(recorded.len(), 2);
    assert_eq!(
        unique(Some(recorded.remove(0))),
        (0, 0, false, 1, Origin::Pair, true)
    );
    assert_eq!(
        unique(Some(recorded.remove(0))),
        (0, 1, false, 1, Origin::Pair, true)
    );
}

#[test]
fn same_stream_interleaved_clips_vote_coherently() {
    let index = test_index(&[
        (0, [32, 33], Some([30, 31])),
        (1, [42, 43], Some([40, 41])),
    ]);
    let mut matcher = ClipMatcher::default();
    let stream = (2, 1);
    let mut recognized = Vec::new();
    for p in [
        packet_toc(0, 30, 1000, 0xf8),
        packet_toc(0, 40, 1020, 0xf8),
        packet_toc(0, 31, 1040, 0xf8),
        packet_toc(0, 41, 1060, 0xf8),
    ] {
        let feed = matcher.observe(stream, p, &index).unwrap();
        if let Some(rec) = feed.recognized {
            recognized.push(rec);
        }
    }
    assert_eq!(recognized.len(), 2);
    assert_eq!(
        unique(Some(recognized.remove(0))),
        (0, 0, true, 3, Origin::Vote, true)
    );
    assert_eq!(
        unique(Some(recognized.remove(0))),
        (0, 1, true, 3, Origin::Vote, true)
    );
}

#[test]
fn shared_silence_hashes_are_ignored_and_two_clip_ambiguity_still_reported() {
    let shared: Vec<_> = (0..6)
        .map(|o| (o, [100, 101], None))
        .collect();
    let index = test_index(&shared);
    let mut matcher = ClipMatcher::default();
    let stream = (3, 1);
    let first = matcher
        .observe(stream, packet_toc(0, 100, 1000, 0xf8), &index)
        .unwrap();
    assert!(first.shared);
    assert!(first.recognized.is_none());
    let second = matcher
        .observe(stream, packet_toc(0, 101, 1020, 0xf8), &index)
        .unwrap();
    assert!(second.shared);
    assert!(second.recognized.is_none());

    let pair = test_index(&[(0, [100, 101], None), (1, [100, 101], None)]);
    let mut matcher = ClipMatcher::default();
    let first = matcher
        .observe(stream, packet_toc(0, 100, 1000, 0xf8), &pair)
        .unwrap();
    assert!(first.recognized.is_none());
    let second = matcher
        .observe(stream, packet_toc(0, 101, 1020, 0xf8), &pair)
        .unwrap();
    assert!(matches!(
        second.recognized,
        Some(Recognized::Ambiguous { .. })
    ));
}

#[test]
fn a_single_loose_hit_shows_nothing() {
    let index = test_index(&[(0, [10, 11], Some([12, 13]))]);
    let mut matcher = ClipMatcher::default();
    let mut display = PoliceDisplay::default();
    let stream = (4, 1);
    for p in [
        packet_toc(0, 10, 1000, 0xf8),
        packet_toc(0, 555, 1020, 0xf8),
        packet_toc(0, 556, 1040, 0xf8),
    ] {
        let feed = matcher.observe(stream, p, &index).unwrap();
        if feed.recognized.is_some() {
            panic!("a lone indexed packet must not recognize a clip");
        }
    }
    assert!(!display.showing());
    assert!(!display.tick(Instant::now(), true, false, false).eq(&Action::Publish(Vec::new())));
}

#[test]
fn centralita_toc_0x48_pair_path_is_unchanged() {
    let index = test_index(&[(0, [10, 11], Some([12, 13]))]);
    let mut matcher = ClipMatcher::default();
    let start_stream = (5, 1);
    let first = matcher
        .observe(start_stream, packet_toc(0, 10, 1000, 0x48), &index)
        .unwrap();
    assert!(first.recognized.is_none());
    let second = matcher
        .observe(start_stream, packet_toc(0, 11, 1020, 0x48), &index)
        .unwrap();
    assert_eq!(
        unique(second.recognized),
        (0, 0, false, 1, Origin::Pair, true)
    );
    // Ten more packets, then the anchor pair: suppressed as a repeat of start.
    for i in 1..=10 {
        let feed = matcher
            .observe(
                start_stream,
                packet_toc(0, 500 + i, 1020 + i * 20, 0x48),
                &index,
            )
            .unwrap();
        assert!(feed.recognized.is_none());
    }
    let anchor_a = matcher
        .observe(start_stream, packet_toc(0, 12, 1250, 0x48), &index)
        .unwrap();
    assert!(anchor_a.recognized.is_none());
    let anchor_b = matcher
        .observe(start_stream, packet_toc(0, 13, 1270, 0x48), &index)
        .unwrap();
    assert_eq!(
        unique(anchor_b.recognized),
        (0, 0, true, 3, Origin::Pair, false)
    );

    // A stream that begins mid-clip still recognizes the anchor pair.
    let mid_stream = (5, 2);
    let first = matcher
        .observe(mid_stream, packet_toc(0, 12, 1000, 0x48), &index)
        .unwrap();
    assert!(first.recognized.is_none());
    let second = matcher
        .observe(mid_stream, packet_toc(0, 13, 1020, 0x48), &index)
        .unwrap();
    assert_eq!(
        unique(second.recognized),
        (0, 0, true, 3, Origin::Pair, true)
    );
}

#[test]
fn remaining_duration_subtracts_played_packets_and_adds_reading_margin() {
    assert_eq!(remaining_ms(1467, 0), 1467);
    assert_eq!(remaining_ms(1467, 1), 1447);
    assert_eq!(remaining_ms(1467, 2), 1227);
    assert_eq!(remaining_ms(1467, 3), 1207);
    assert_eq!(remaining_ms(100, 3), 0);

    let base = Instant::now();
    let mut display = PoliceDisplay::default();
    assert_eq!(
        display.clip(
            (9, 1),
            "CENTRALITA",
            Some("Aviso."),
            remaining_ms(1467, 3),
            0,
            base,
            false
        ),
        Action::Publish(vec![("CENTRALITA", "Aviso.".into())])
    );
    assert_eq!(
        display.tick(base + Duration::from_millis(1606), true, false, false),
        Action::None
    );
    assert_eq!(
        display.tick(base + Duration::from_millis(1607), true, false, false),
        Action::Clear
    );
}

/// Opt-in integration check: real catalog unit clip (bank 512, ordinal 0)
/// recognized from its anchor slots after starting mid-clip, with real text
/// and duration. Set `RADIO_SUBS_POLICE_STUDY` to the study folder.
#[test]
fn recognizes_real_unit_clip_mid_clip_from_catalog() {
    let Some(study) = std::env::var_os("RADIO_SUBS_POLICE_STUDY") else {
        return;
    };
    let study = std::path::PathBuf::from(study);
    let index = Index::read(&study.join("policia-huellas.bin")).unwrap();
    let texts = TextIndex::read(&study.join("policia-textos.bin")).unwrap();
    let [_h0, _h1, h2, h3] = index.clip_hashes(512, 0);
    let (h2, h3) = (h2.expect("unit start slot"), h3.expect("unit anchor slot"));
    let entry = texts.lookup(512, 0).expect("text entry for unit clip");
    assert!(entry.text(false).is_some());
    assert!(entry.text(true).is_some());
    let mut matcher = ClipMatcher::default();
    let stream = (0x1234, 7);
    let first = matcher
        .observe(stream, packet_toc(0, h2, 1000, 0xf8), &index)
        .unwrap();
    assert!(first.recognized.is_none());
    let filler = matcher
        .observe(stream, packet_toc(0, 0xdead_beef, 1020, 0xf8), &index)
        .unwrap();
    assert!(filler.recognized.is_none());
    let third = matcher
        .observe(stream, packet_toc(0, h3, 1040, 0xf8), &index)
        .unwrap();
    assert_eq!(
        unique(third.recognized),
        (512, 0, true, 3, Origin::Vote, true)
    );
    let remaining = remaining_ms(entry.dur_ms, 3);
    assert_eq!(remaining, entry.dur_ms.saturating_sub(260));
    assert!(remaining > 0);
}
