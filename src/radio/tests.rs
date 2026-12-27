use super::*;

#[test]
fn ignores_malformed_lines_and_sorts_cues() {
    let input = b"V\t1\r\nB\t7\t1d8608000\t50\nB\t8\tnot-hex\t9\n\
        C\t7\t250\t300\tadi\xc3\xb3s\nC\t7\t0\t40\thola\nC\t7\t3\t2\tbad\n\
        C\t7\t80\t100\t\xff\nC\t8\t0\t100\tunknown bank\n\
        H\taf63dc4c8601ec8c\t7\t0\nH\t1\t7\t0\nH\t0000000000000002\t7\t50\n\
        H\t0000000000000003\t8\t0\nH\t0000000000000004\t7\t1\nH\t0000000000000005\t7\t0\textra\n";
    let data = Index::read(&input[..]).unwrap();
    assert_eq!(data.hashes, HashMap::from([(0xaf63dc4c8601ec8c, (7, 0))]));
    assert_eq!(
        data.cue(7, 0).map(|(i, c)| (i, c.text.as_str())),
        Some((0, "hola"))
    );
    assert_eq!(
        data.cue(7, 280).map(|(i, c)| (i, c.text.as_str())),
        Some((1, "adiós"))
    );
    assert_eq!(data.cue(7, 90).map(|(i, c)| (i, c.text.as_str())), None);
    assert_eq!(data.cue(8, 0).map(|(i, c)| (i, c.text.as_str())), None);
    assert!(Index::read(&b"V\t3\n"[..]).is_err());
}

#[test]
fn computes_fnv1a64() {
    assert_eq!(fnv1a64(b"a"), 0xaf63dc4c8601ec8c);
}

#[test]
fn tracks_packets_skips_unsampled_positions_and_loses_three_bad_checks() {
    let frames: Vec<_> = (0..=70).map(|i| [0xfc, i]).collect();
    let mut tsv = String::from("V\t1\nB\t9\t1234\t80\n");
    for i in [0, 10, 30, 40, 50, 60, 70] {
        use std::fmt::Write;
        writeln!(tsv, "H\t{:016x}\t9\t{i}", fnv1a64(&frames[i])).unwrap();
    }
    let index = Index::read(tsv.as_bytes()).unwrap();
    let now = Instant::now();
    let mut stream = Stream::default();
    let bad = [0xfc, 0xff];
    stream.receive(&index, &bad, now);
    assert!(stream.0.is_none());
    for (n, frame) in frames.iter().enumerate().take(61) {
        let packet = if matches!(n, 10 | 40 | 50 | 60) {
            &bad
        } else {
            frame
        };
        stream.receive(&index, packet, now);
        if n < 60 {
            let sync = stream.0.expect("still synchronized");
            assert_eq!((sync.bank, sync.packet), (9, n as u32));
        }
    }
    assert!(stream.0.is_none());
    stream.receive(&index, &frames[70], now);
    assert_eq!(stream.0.unwrap().packet, 70);
    stream.reset();
    assert!(stream.0.is_none());
}

#[test]
fn selects_recent_stream_and_inclusive_cues_even_with_overlaps() {
    let data = Index::read(&b"V\t1\nB\t1\t0\t250\nC\t1\t20\t100\tlong\nC\t1\t40\t60\tshort\nC\t1\t140\t180\tlast\n"[..]).unwrap();
    let now = Instant::now();
    let old = Sync {
        bank: 1,
        packet: 2,
        last: now - Duration::from_millis(100),
    };
    let new = Sync {
        bank: 1,
        packet: 3,
        last: now,
    };
    let packet = latest([new, old].into_iter(), now).unwrap().packet;
    assert_eq!(
        data.cue(1, u64::from(packet) * 20)
            .map(|(i, c)| (i, c.text.as_str())),
        Some((1, "short"))
    );
    assert_eq!(
        data.cue(1, 100).map(|(i, c)| (i, c.text.as_str())),
        Some((0, "long"))
    );
    assert_eq!(data.cue(1, 19).map(|(i, c)| (i, c.text.as_str())), None);
    assert_eq!(data.cue(1, 101).map(|(i, c)| (i, c.text.as_str())), None);
    assert_eq!(
        data.cue(1, 140).map(|(i, c)| (i, c.text.as_str())),
        Some((2, "last"))
    );
}

#[test]
fn a_decoder_pause_does_not_drop_the_stream_after_300_ms() {
    let now = Instant::now();
    let sync = Sync {
        bank: 1,
        packet: 25,
        last: now,
    };
    assert!(latest([sync].into_iter(), now + Duration::from_millis(1499)).is_some());
    assert!(latest([sync].into_iter(), now + Duration::from_millis(1501)).is_none());
}

#[test]
fn v2_accepts_named_generic_and_missing_speakers_and_rejects_bad_rows() {
    let input = "\u{feff}V\t2\r\nB\t7\t0\t200\nC\t7\t0\t40\tÁmber\t¿Hola?\nC\t7\t60\t80\t\tSin nombre\nC\t7\t100\t120\tOYENTE\tDime\nC\t7\t140\t160\tFalta una columna\n";
    let index = Index::read(input.as_bytes()).unwrap();
    let line = |ms| {
        index
            .cue(7, ms)
            .map(|(_, c)| (c.speaker.as_str(), c.text.as_str()))
    };
    assert_eq!(line(20), Some(("ÁMBER", "¿Hola?")));
    assert_eq!(line(60), Some(("", "Sin nombre")));
    assert_eq!(line(100), Some(("OYENTE", "Dime")));
    assert_eq!(line(140), None);
}

fn display_index() -> Index {
    Index::read(&b"V\t2\nB\t7\t0\t200\nC\t7\t0\t400\tAMBER\tuno dos tres cuatro cinco seis siete ocho nueve diez once doce trece catorce\nC\t7\t1300\t1600\t\tdos\nC\t7\t2600\t2900\tANUNCIO\ttres\n"[..]).unwrap()
}

fn at(now: Instant, ms: u64) -> Sync {
    Sync {
        bank: 7,
        packet: (ms / PACKET_MS) as u32,
        last: now,
    }
}

#[test]
fn holds_in_short_authoring_gap_but_not_in_a_one_second_gap() {
    let index = display_index();
    let mut d = live::Display::default();
    let now = Instant::now();
    d.update(&index, Some(at(now, 0)), now).unwrap();
    let t = now + Duration::from_millis(1200);
    assert!(d.update(&index, Some(at(t, 900)), t).is_none());
    assert_eq!(
        d.update(&index, Some(at(t, 1300)), t)
            .unwrap()
            .0
            .unwrap()
            .text,
        "dos"
    );
    let t = t + Duration::from_millis(1200);
    assert!(d.update(&index, Some(at(t, 1800)), t).unwrap().0.is_none());
}

#[test]
fn next_cue_replaces_immediately_and_survives_temporary_desync() {
    let index = display_index();
    let mut d = live::Display::default();
    let now = Instant::now();
    d.update(&index, Some(at(now, 0)), now).unwrap();
    let t = now + Duration::from_millis(700);
    assert_eq!(
        d.update(&index, Some(at(t, 1300)), t)
            .unwrap()
            .0
            .unwrap()
            .text,
        "dos"
    );
    assert!(
        d.update(&index, None, t + Duration::from_millis(1499))
            .is_none()
    );
    assert_eq!(
        d.update(&index, None, t + Duration::from_millis(1501))
            .unwrap()
            .1,
        "packet_timeout"
    );
}

#[test]
fn a_silent_bank_does_not_delay_the_first_caption() {
    let index = Index::read(&b"V\t2\nB\t7\t0\t200\nB\t8\t0\t200\nC\t8\t0\t4000\t\tprimero\n"[..]).unwrap();
    let mut display = live::Display::default();
    let start = Instant::now();
    assert!(display.update(&index, Some(at(start, 0)), start).is_none());
    let now = start + Duration::from_millis(20);
    let incoming = Sync { bank: 8, ..at(now, 20) };
    assert_eq!(display.update(&index, Some(incoming), now).unwrap().0.unwrap().text, "primero");
}

#[test]
fn alternating_banks_do_not_interleave_but_a_sustained_switch_works() {
    let index = Index::read(&b"V\t2\nB\t7\t0\t200\nB\t8\t0\t200\nC\t7\t0\t4000\t\tprimero\nC\t8\t0\t4000\t\tsegundo\n"[..]).unwrap();
    let mut display = live::Display::default();
    let start = Instant::now();
    let mut step = |ms, bank| {
        let t = start + Duration::from_millis(ms);
        display.update(&index, Some(Sync { bank, ..at(t, ms) }), t)
            .and_then(|(cue, _, _)| cue.map(|c| c.text.as_str()))
    };
    assert_eq!(step(0, 7), Some("primero"));
    for i in 1..=30 {
        assert_eq!(step(i * 20, if i % 2 == 0 { 7 } else { 8 }), None);
    }
    assert_eq!(step(620, 8), None);
    assert_eq!(step(860, 8), None);
    assert_eq!(step(880, 8), Some("segundo"));
}

#[test]
fn split_index_shares_fingerprints_and_reads_utf8_translation() {
    let hashes = b"V\t1\nB\t7\t0\t200\nH\taf63dc4c8601ec8c\t7\t0\nC\t7\t20\t40\tignore me\n";
    let cues = "\u{feff}banco\tinicio_ms\tfin_ms\thablante\ttexto\r\n7\t0\t10\tlocutor\t¡Sí!\n7\t5\t10\t\t\n8\t0\t10\t\tBanco inexistente\n";
    let index = Index::read_split(&hashes[..], cues.as_bytes()).unwrap();
    assert_eq!(index.hashes[&0xaf63dc4c8601ec8c], (7, 0));
    let (_, cue) = index.cue(7, 0).unwrap();
    assert_eq!((&*cue.speaker, &*cue.text), ("LOCUTOR", "¡Sí!"));
    assert!(index.cue(7, 30).is_none());
    assert!(index.cue(8, 0).is_none());
}

#[test]
fn portable_lookup_is_opt_in_selects_language_and_respects_override() {
    use std::{ffi::OsStr, fs};
    let sandbox = std::env::temp_dir().join(format!("vodka-radio-test-{}", std::process::id()));
    fs::create_dir(&sandbox).unwrap();
    struct Clean(std::path::PathBuf);
    impl Drop for Clean {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let _clean = Clean(sandbox.clone());
    let exe = sandbox.join("vodka.exe");
    let dir = sandbox.join("radio-subs");
    let lookup = || live::Source::find(None, Some(&exe));
    assert!(
        lookup()
            .unwrap_err()
            .to_string()
            .contains("carpeta no encontrada")
    );
    fs::create_dir(&dir).unwrap();
    assert_eq!(lookup().unwrap().path, dir.join("es.txt"));
    fs::write(
        dir.join("config.ini"),
        "\u{feff}; comentario\n[radio]\nidioma = pt-BR\n",
    )
    .unwrap();
    fs::write(
        dir.join("huellas.txt"),
        b"V\t1\nB\t7\t0\t200\nH\taf63dc4c8601ec8c\t7\t0\n",
    )
    .unwrap();
    fs::write(
        dir.join("pt-BR.txt"),
        "banco\tinicio_ms\tfin_ms\thablante\ttexto\n7\t0\t10\t\tOlá!\n",
    )
    .unwrap();
    let source = lookup().unwrap();
    assert_eq!(source.path, dir.join("pt-BR.txt"));
    assert_eq!(source.hashes, Some(dir.join("huellas.txt")));
    assert_eq!(source.load().unwrap().cue(7, 0).unwrap().1.text, "Olá!");
    fs::write(
        &source.path,
        "banco\tinicio_ms\tfin_ms\thablante\ttexto\n7\t0\t10\t\tOlá!\n7\tx\t10\t\tRota\n",
    )
    .unwrap();
    let error = source
        .load()
        .err()
        .expect("la traducción mal formada debe fallar");
    assert!(error.to_string().contains("pt-BR.txt:3"), "{error}");
    assert!(source.yield_native, "ceder ante nativos viene activado de serie");
    fs::write(dir.join("config.ini"), "idioma=pt-BR\nceder_nativos = 0\n").unwrap();
    assert!(!lookup().unwrap().yield_native);
    fs::write(dir.join("config.ini"), "ceder_nativos=quizá").unwrap();
    assert!(lookup().unwrap_err().to_string().contains("config.ini:1"));
    fs::write(dir.join("config.ini"), "idioma=../otro").unwrap();
    assert!(lookup().unwrap_err().to_string().contains("config.ini:1"));
    assert!(live::Source::find(Some(OsStr::new("")), Some(&exe)).is_err());
    let explicit = live::Source::find(Some(OsStr::new("old.txt")), Some(&exe)).unwrap();
    assert_eq!(explicit.path.to_str(), Some("old.txt"));
    assert!(explicit.hashes.is_none());
}

#[test]
fn warns_once_after_sustained_radio_opus_then_reports_first_sync() {
    use live::{Health, HealthEvent};
    let now = Instant::now();
    let mut health = Health::default();
    // UI/dialogue Opus does not start the radio timer. A quiet break resets it.
    assert_eq!(health.observe(false, None, now), None);
    assert_eq!(
        health.observe(true, None, now + Duration::from_secs(119)),
        None
    );
    let resumed = now + Duration::from_secs(122);
    for seconds in 0..120 {
        assert_eq!(
            health.observe(true, None, resumed + Duration::from_secs(seconds)),
            None
        );
    }
    let threshold = resumed + Duration::from_secs(120);
    assert_eq!(
        health.observe(true, None, threshold),
        Some(HealthEvent::NoSync)
    );
    assert_eq!(health.observe(true, None, threshold), None);
    assert_eq!(
        health.observe(true, Some(7), threshold),
        Some(HealthEvent::FirstSync(7))
    );
    assert_eq!(health.observe(true, Some(9), threshold), None);
}

#[test]
fn synchronization_before_timeout_suppresses_warning() {
    use live::{Health, HealthEvent};
    let now = Instant::now();
    let mut health = Health::default();
    assert_eq!(
        health.observe(true, Some(9), now),
        Some(HealthEvent::FirstSync(9))
    );
    for seconds in 1..=121 {
        assert_eq!(
            health.observe(true, None, now + Duration::from_secs(seconds)),
            None
        );
    }
}

fn bank(b: u32, last: Instant) -> Sync {
    Sync { bank: b, packet: 0, last }
}

#[test]
fn player_gate_never_captions_first_sync_of_bank_2238() {
    let index = Index::read(&b"V\t2\nB\t2238\t0\t3000\nC\t2238\t48000\t50000\t\tworld radio\n"[..]).unwrap();
    let now = Instant::now();
    let mut health = live::Health::default();
    let mut gate = live::PlayerGate::default();
    let mut display = live::Display::default();
    assert_eq!(health.observe(true, Some(2238), now), Some(live::HealthEvent::FirstSync(2238)));
    // The fingerprint can lock before player state is available, then keep
    // decoding while the manager reports off and when the player gets in.
    for (ms, radio, seated) in [
        (0, None, false),
        (1_221, Some((0, false)), false),
        (36_738, Some((0, false)), true),
        (36_778, Some((0xa000, true)), true),
    ] {
        let t = now + Duration::from_millis(ms);
        let packet = Sync { bank: 2238, packet: 2400, last: t };
        let active = gate.pick(radio, seated, &[packet], t);
        assert!(display.update(&index, active, t).and_then(|(cue, _, _)| cue).is_none(),
            "bank 2238 produced a caption at {ms} ms");
    }
}

/// Timeline seen in game: background banks play before the player
/// tunes; only the bank that starts right after tuning is followed.
#[test]
fn player_gate_follows_the_bank_started_by_tuning() {
    let t0 = Instant::now();
    let s = |ms: u64| t0 + Duration::from_millis(ms);
    let mut gate = live::PlayerGate::default();
    let radio = Some((0x2f2a_8c60, true));
    // Background streams before the player tunes: nothing (radio off).
    assert!(gate.pick(Some((0, false)), true, &[bank(350, s(0)), bank(1461, s(0))], s(0)).is_none());
    // 2238 can start after a tune too; only a podcast is eligible.
    assert!(gate.pick(radio, true, &[bank(350, s(10_000)), bank(1461, s(10_000)), bank(2238, s(10_000))], s(10_000)).is_none());
    let got = gate.pick(radio, true, &[bank(350, s(10_300)), bank(1461, s(10_300)), bank(1233, s(10_300))], s(10_300));
    assert_eq!(got.map(|x| x.bank), Some(1233));
    // A world radio starting later does not steal the caption.
    let got = gate.pick(radio, true, &[bank(1233, s(12_000)), bank(1322, s(12_000))], s(12_000));
    assert_eq!(got.map(|x| x.bank), Some(1233));
    let got = gate.pick(radio, true, &[bank(1233, s(20_000)), bank(1322, s(20_000))], s(20_000));
    assert_eq!(got.map(|x| x.bank), Some(1233));
    // Radio off: nothing, even with 1233 still decoding.
    assert!(gate.pick(Some((0x2f2a_8c60, false)), true, &[bank(1233, s(21_000))], s(21_000)).is_none());
}

#[test]
fn player_gate_hides_on_foot_and_retunes() {
    let t0 = Instant::now();
    let s = |ms: u64| t0 + Duration::from_millis(ms);
    let mut gate = live::PlayerGate::default();
    let a = Some((0xa000, true));
    let b = Some((0xb000, true));
    assert!(gate.pick(Some((0, false)), true, &[], s(0)).is_none());
    assert_eq!(gate.pick(a, true, &[bank(1252, s(100))], s(100)).map(|x| x.bank), Some(1252));
    assert!(gate.pick(a, false, &[bank(1252, s(200))], s(200)).is_none());
    assert_eq!(gate.pick(a, true, &[bank(1252, s(27_000))], s(27_000)).map(|x| x.bank), Some(1252));
    assert_eq!(gate.pick(a, true, &[bank(1252, s(28_900))], s(28_900)).map(|x| x.bank), Some(1252));
    // New station: 1252 keeps decoding in the background, 1242 starts.
    assert!(gate.pick(b, true, &[bank(1252, s(30_000))], s(30_000)).is_none());
    let got = gate.pick(b, true, &[bank(1252, s(30_500)), bank(1242, s(30_500))], s(30_500));
    assert_eq!(got.map(|x| x.bank), Some(1242));
}

/// Seen in game (20-dic): on foot, headphones on -> `on=1` + station with no
/// vehicle; a retune changed the station; taking them off cleared it.
#[test]
fn player_gate_follows_headphones_on_foot() {
    let t0 = Instant::now();
    let s = |ms: u64| t0 + Duration::from_millis(ms);
    let mut gate = live::PlayerGate::default();
    gate.set_headphones(true);
    assert!(gate.pick(Some((0, false)), false, &[bank(462, s(0))], s(0)).is_none());
    // Putting them on is the player's tune: its podcast is followed at once.
    let got = gate.pick(Some((0xa000, true)), false, &[bank(462, s(100)), bank(1236, s(400))], s(400));
    assert_eq!(got.map(|x| x.bank), Some(1236));
    // Retune on the headphones.
    assert!(gate.pick(Some((0xb000, true)), false, &[bank(1236, s(5_000))], s(5_000)).is_none());
    let got = gate.pick(Some((0xb000, true)), false, &[bank(1236, s(5_400)), bank(1242, s(5_400))], s(5_400));
    assert_eq!(got.map(|x| x.bank), Some(1242));
    // Off: the manager drops the station.
    assert!(gate.pick(Some((0, false)), false, &[bank(1242, s(6_000))], s(6_000)).is_none());
}

/// Seen in game: `Seated` 61 ms before the car radio comes on by itself. The
/// headphones' podcast must not come back on the car's automatic tune.
#[test]
fn getting_in_with_a_late_automatic_tune_shows_nothing() {
    let t0 = Instant::now();
    let s = |ms: u64| t0 + Duration::from_millis(ms);
    let mut gate = live::PlayerGate::default();
    let mut display = live::Display::default();
    gate.set_headphones(true);
    gate.pick_for_display(Some((0, false)), false, &[], s(0), &mut display);
    let got = gate.pick_for_display(Some((0xa000, true)), false, &[bank(1236, s(300))], s(300), &mut display);
    assert_eq!(got.map(|x| x.bank), Some(1236));
    // Gets in: seat first, the car's radio 61 ms later on the same and on another station.
    for station in [0xa000_u64, 0xb000] {
        let mut g = live::PlayerGate::default();
        let mut d = live::Display::default();
        g.set_headphones(true);
        g.pick_for_display(Some((0, false)), false, &[], s(0), &mut d);
        assert!(g.pick_for_display(Some((0xa000, true)), false, &[bank(1236, s(300))], s(300), &mut d).is_some());
        g.set_headphones(false);
        assert!(g.pick_for_display(Some((0, false)), true, &[bank(1236, s(10_000))], s(10_000), &mut d).is_none());
        for ms in [10_061, 12_000, 30_000, 60_000] {
            let got = g.pick_for_display(Some((station, true)), true, &[bank(1236, s(ms))], s(ms), &mut d);
            assert!(got.is_none(), "station {station:#x} at {ms}");
        }
    }
}

/// Car -> headphones keeping the station pointer: the new podcast is followed.
#[test]
fn car_to_headphones_follows_the_new_podcast() {
    let t0 = Instant::now();
    let s = |ms: u64| t0 + Duration::from_millis(ms);
    let mut gate = live::PlayerGate::default();
    let mut display = live::Display::default();
    gate.pick_for_display(Some((0, false)), true, &[], s(0), &mut display);
    gate.pick_for_display(Some((0, false)), true, &[], s(5_000), &mut display);
    let got = gate.pick_for_display(Some((0xa000, true)), true, &[bank(1236, s(5_300))], s(5_300), &mut display);
    assert_eq!(got.map(|x| x.bank), Some(1236));
    // Out of the car with the radio still reported on, then headphones on.
    gate.set_headphones(true);
    let mut followed = None;
    for ms in (6_000..40_000).step_by(500) {
        let fresh = [bank(1242, s(ms))];
        if let Some(x) = gate.pick_for_display(Some((0xa000, true)), false, &fresh, s(ms), &mut display) {
            followed = Some((x.bank, ms));
            break;
        }
    }
    assert_eq!(followed.map(|(b, _)| b), Some(1242));
}

/// Seen in game 21-dic: podcast X in the car, get out, same X on the
/// headphones: its bank keeps decoding, so it must be resumed, not searched.
#[test]
fn car_then_headphones_on_the_same_podcast_resumes_it() {
    let t0 = Instant::now();
    let s = |ms: u64| t0 + Duration::from_millis(ms);
    let x = 0xa000_u64;
    let mut gate = live::PlayerGate::default();
    let mut display = live::Display::default();
    gate.pick_for_display(Some((0, false)), true, &[], s(0), &mut display);
    gate.pick_for_display(Some((0, false)), true, &[], s(5_000), &mut display);
    let got = gate.pick_for_display(Some((x, true)), true, &[bank(1238, s(5_300))], s(5_300), &mut display);
    assert_eq!(got.map(|b| b.bank), Some(1238));
    // Out: radio off, bank 1238 keeps decoding in the background.
    assert!(gate.pick_for_display(Some((0, false)), false, &[bank(1238, s(7_000))], s(7_000), &mut display).is_none());
    gate.set_headphones(true);
    assert!(gate.pick_for_display(Some((0x9000, true)), false, &[bank(1238, s(9_000))], s(9_000), &mut display).is_none());
    let got = gate.pick_for_display(Some((x, true)), false, &[bank(1238, s(11_000)), bank(1242, s(11_000))], s(11_000), &mut display);
    assert_eq!(got.map(|b| b.bank), Some(1238));
}

/// Seen in game 21-dic: resuming 1238 at packet 4100 (82.0 s) fell inside the
/// cue 81.23-86.35 s and was skipped as a "tail"; the player changed podcast.
#[test]
fn resuming_a_remembered_podcast_shows_the_sentence_under_way() {
    let index = Index::read(&b"V\t2\nB\t1238\t0\t500\nC\t1238\t81230\t86350\t\tfrase\n"[..]).unwrap();
    let t0 = Instant::now();
    let s = |ms: u64| t0 + Duration::from_millis(ms);
    let x = 0xa000_u64;
    let p = |ms, pos| Sync { bank: 1238, packet: pos, last: s(ms) };
    let mut gate = live::PlayerGate::default();
    let mut d = live::Display::default();
    // In the car (as in the log: seat, then the player's tune).
    gate.pick_for_display(Some((0, false)), true, &[], s(0), &mut d);
    gate.pick_for_display(Some((0, false)), true, &[], s(100), &mut d);
    assert!(gate.pick_for_display(Some((x, true)), true, &[p(300, 3800)], s(300), &mut d).is_some());
    // Out with the radio on; it drops; headphones on another station, then x.
    assert!(gate.pick_for_display(Some((0, false)), false, &[], s(1_000), &mut d).is_none());
    d.mute();
    gate.set_headphones(true);
    assert!(gate.pick_for_display(Some((0x9000, true)), false, &[], s(5_000), &mut d).is_none());
    let active = gate.pick_for_display(Some((x, true)), false, &[p(20_000, 4100)], s(20_000), &mut d);
    let shown = d.update(&index, active, s(20_000));
    assert_eq!(shown.and_then(|(c, _, _)| c).map(|c| c.text.as_str()), Some("frase"));
}

/// Seen in game 21-dic 11:06: seat 17.51, station set 17.58 with on=0, the
/// player turned it on at 19.14 and skipped to another episode: followed.
#[test]
fn radio_turned_on_by_the_player_after_getting_in_is_followed() {
    let t0 = Instant::now();
    let s = |ms: u64| t0 + Duration::from_millis(ms);
    let st = 0xa000_u64;
    let mut gate = live::PlayerGate::default();
    let mut d = live::Display::default();
    gate.pick_for_display(Some((0, false)), false, &[], s(0), &mut d);
    gate.pick_for_display(Some((0, false)), true, &[], s(17_510), &mut d);
    gate.pick_for_display(Some((st, false)), true, &[], s(17_580), &mut d);
    let got = gate.pick_for_display(Some((st, true)), true, &[bank(1238, s(19_270))], s(19_270), &mut d);
    assert_eq!(got.map(|b| b.bank), Some(1238));
}

/// Seen in game 21-dic 11:06: 1242 played in the car, then the same podcast
/// was picked on the headphones and restarted from packet 0: follow at once.
#[test]
fn a_bank_restarting_from_zero_counts_as_new() {
    let t0 = Instant::now();
    let s = |ms: u64| t0 + Duration::from_millis(ms);
    let p = |ms, pos| Sync { bank: 1242, packet: pos, last: s(ms) };
    let mut gate = live::PlayerGate::default();
    gate.set_headphones(true);
    assert!(gate.pick(Some((0, false)), false, &[p(0, 900)], s(0)).is_none());
    for ms in (500..6_000).step_by(500) {
        gate.pick(Some((0, false)), false, &[p(ms, 900 + ms as u32 / 20)], s(ms));
    }
    assert!(gate.pick(Some((0xb000, true)), false, &[p(6_000, 1200)], s(6_000)).is_none());
    let got = gate.pick(Some((0xb000, true)), false, &[p(6_400, 0)], s(6_400));
    assert_eq!(got.map(|b| b.bank), Some(1242));
}

/// Without headphones (a vehicle in the manager), on foot never shows.
#[test]
fn player_gate_on_foot_without_headphones_stays_hidden() {
    let t0 = Instant::now();
    let s = |ms: u64| t0 + Duration::from_millis(ms);
    let mut gate = live::PlayerGate::default();
    gate.set_headphones(false);
    assert!(gate.pick(Some((0xa000, true)), false, &[bank(1236, s(100))], s(100)).is_none());
    assert!(gate.pick(Some((0xa000, true)), false, &[bank(1236, s(20_000))], s(20_000)).is_none());
}

/// Seen in game: getting in sets "on" and a station at once while the car
/// is silent; only a tune made while seated starts captions.
#[test]
fn player_gate_ignores_the_tune_made_by_getting_in() {
    let t0 = Instant::now();
    let s = |ms: u64| t0 + Duration::from_millis(ms);
    let mut gate = live::PlayerGate::default();
    assert!(gate.pick(Some((0, false)), false, &[bank(462, s(0))], s(0)).is_none());
    assert!(gate.pick(Some((0xa000, true)), true, &[bank(462, s(100))], s(100)).is_none());
    assert!(gate.pick(Some((0xa000, true)), true, &[bank(462, s(500)), bank(657, s(500))], s(500)).is_none());
    assert!(gate.pick(Some((0xb000, true)), true, &[bank(462, s(9_000))], s(9_000)).is_none());
    let got = gate.pick(Some((0xb000, true)), true, &[bank(462, s(9_500)), bank(1242, s(9_500))], s(9_500));
    assert_eq!(got.map(|x| x.bank), Some(1242));
}

/// Tuning in mid-sentence skips that sentence and opens on the next one.
#[test]
fn tuning_in_mid_sentence_skips_the_tail() {
    let index = Index::read(&b"V\t2\nB\t7\t0\t200\nC\t7\t0\t3000\t\tcola\nC\t7\t3200\t5000\t\tsiguiente\n"[..]).unwrap();
    let now = Instant::now();
    let mut d = live::Display::default();
    let first = d.update(&index, Some(at(now, 2000)), now);
    assert!(first.is_none_or(|(cue, _, _)| cue.is_none()));
    let t = now + Duration::from_millis(1300);
    let next = d.update(&index, Some(at(t, 3300)), t);
    assert_eq!(next.and_then(|(cue, _, _)| cue).map(|c| c.text.as_str()), Some("siguiente"));
}

/// Seen in game: another podcast picked on "on demand" keeps the tuned pointer; the
/// new episode starts as the old one stops, among background starts.
#[test]
fn player_gate_follows_a_new_podcast_on_the_same_station() {
    let t0 = Instant::now();
    let s = |ms: u64| t0 + Duration::from_millis(ms);
    let mut gate = live::PlayerGate::default();
    let on = Some((0xa000, true));
    assert!(gate.pick(Some((0, false)), true, &[], s(0)).is_none());
    let got = gate.pick(on, true, &[bank(1242, s(300))], s(300));
    assert_eq!(got.map(|x| x.bank), Some(1242));
    for ms in (1_000..20_000).step_by(500) {
        let all = if ms >= 17_000 { vec![bank(1242, s(ms)), bank(1819, s(ms))] } else { vec![bank(1242, s(ms))] };
        assert_eq!(gate.pick(on, true, &all, s(ms)).map(|x| x.bank), Some(1242));
    }
    // 1242 stops at 20 s; 1248 starts at once; 1552 and 1975 start later.
    let mut last = None;
    for ms in (20_000..26_000).step_by(250) {
        let mut all = vec![bank(1248, s(ms)), bank(1819, s(ms))];
        if ms >= 22_000 { all.push(bank(1552, s(ms))); }
        if ms >= 23_000 { all.push(bank(1975, s(ms))); }
        last = gate.pick(on, true, &all, s(ms)).map(|x| x.bank);
    }
    assert_eq!(last, Some(1248));
}

/// Seen in game: the second podcast took 9 s to load and a background bank that
/// started when the first one ended was followed instead.
#[test]
fn player_gate_prefers_a_podcast_that_loads_late() {
    let t0 = Instant::now();
    let s = |ms: u64| t0 + Duration::from_millis(ms);
    let mut gate = live::PlayerGate::default();
    let on = Some((0xa000, true));
    assert!(gate.pick(Some((0, false)), true, &[], s(0)).is_none());
    assert_eq!(gate.pick(on, true, &[bank(1242, s(300))], s(300)).map(|x| x.bank), Some(1242));
    for ms in (500..10_000).step_by(500) {
        gate.pick(on, true, &[bank(1242, s(ms))], s(ms));
    }
    // 1242 stops at 10 s; 1512 starts at once; 1248 only at 19 s.
    let mut last = None;
    for ms in (10_000..25_000).step_by(250) {
        let mut all = vec![bank(1512, s(ms))];
        if ms >= 19_000 { all.push(bank(1248, s(ms))); }
        last = gate.pick(on, true, &all, s(ms)).map(|x| x.bank);
    }
    assert_eq!(last, Some(1248));
}

#[test]
fn player_mute_clears_a_fresh_caption_immediately() {
    let index = Index::read(&b"V\t2\nB\t7\t0\t200\nC\t7\t0\t3000\t\tfrase\n"[..]).unwrap();
    let now = Instant::now();
    let mut display = live::Display::default();
    assert!(matches!(display.update(&index, Some(at(now, 0)), now), Some((Some(_), _, _))));
    assert!(matches!(display.mute(), Some((None, "player_muted", _))));
    assert!(display.mute().is_none());
}

/// Seen in game: after pausing the game the sentence under way came back only at
/// the next one.
#[test]
fn pause_and_resume_keeps_the_sentence() {
    let index = Index::read(&b"V\t2\nB\t7\t0\t200\nC\t7\t0\t3000\t\tfrase\nC\t7\t3200\t5000\t\tsiguiente\n"[..]).unwrap();
    let now = Instant::now();
    let mut d = live::Display::default();
    let shown = d.update(&index, Some(at(now, 200)), now);
    assert_eq!(shown.and_then(|(cue, _, _)| cue).map(|c| c.text.as_str()), Some("frase"));
    let mut t = now;
    for _ in 0..20 {
        t += Duration::from_millis(500);
        d.update(&index, None, t);
    }
    t += Duration::from_millis(500);
    let back = d.update(&index, Some(at(t, 1000)), t);
    assert_eq!(back.and_then(|(cue, _, _)| cue).map(|c| c.text.as_str()), Some("frase"));
}

/// Seen in game: the seat disappeared one poll before the pause byte rose.
#[test]
fn first_podcast_packet_after_pause_restores_the_current_cue() {
    let index = Index::read(&b"V\t2\nB\t1248\t0\t500\nC\t1248\t0\t5000\t\tfrase\n"[..]).unwrap();
    let t0 = Instant::now();
    let s = |ms| t0 + Duration::from_millis(ms);
    let on = Some((0xa000, true));
    let packet = |ms, pos| Sync { bank: 1248, packet: pos, last: s(ms) };
    let mut gate = live::PlayerGate::default();
    let mut display = live::Display::default();
    assert!(gate.pick_for_display(None, true, &[], s(0), &mut display).is_none());
    let active = gate.pick_for_display(on, true, &[packet(0, 0)], s(0), &mut display);
    assert!(matches!(display.update(&index, active, s(0)), Some((Some(_), _, _))));
    for (ms, pos) in [(1000, 50), (2000, 100)] {
        let active = gate.pick_for_display(on, true, &[packet(ms, pos)], s(ms), &mut display);
        display.update(&index, active, s(ms));
    }
    assert!(gate.pick_for_display(on, false, &[], s(2020), &mut display).is_none());
    assert!(matches!(display.mute(), Some((None, "player_muted", _))));
    gate.pause(s(2040));
    gate.resume(s(10_000));
    display.forget_shown();
    let other = bank(1242, s(10_420));
    assert!(gate.pick_for_display(on, true, &[other], s(10_420), &mut display).is_none());
    let active = gate.pick_for_display(on, true, &[other, packet(10_440, 101)], s(10_440), &mut display);
    let back = display.update(&index, active, s(10_440));
    assert_eq!(back.and_then(|(cue, _, _)| cue).map(|c| c.text.as_str()), Some("frase"));
}

/// Seen in game: a 38.238 s decoder gap without a pause edge advanced only 60 ms.
#[test]
fn first_podcast_packet_after_seat_drop_restores_the_current_cue() {
    let index = Index::read(&b"V\t2\nB\t1242\t0\t17000\nC\t1242\t330890\t334150\t\tfrase\n"[..]).unwrap();
    let t0 = Instant::now();
    let s = |ms| t0 + Duration::from_millis(ms);
    let on = Some((0xa000, true));
    let packet = |ms, pos| Sync { bank: 1242, packet: pos, last: s(ms) };
    let mut gate = live::PlayerGate::default();
    let mut display = live::Display::default();
    gate.pick_for_display(None, true, &[], s(0), &mut display);
    let active = gate.pick_for_display(on, true, &[packet(0, 16545)], s(0), &mut display);
    assert!(matches!(display.update(&index, active, s(0)), Some((Some(_), _, _))));
    let old = packet(760, 16583);
    let active = gate.pick_for_display(on, true, &[old], s(760), &mut display);
    display.update(&index, active, s(760));
    assert!(gate.pick_for_display(on, false, &[old], s(786), &mut display).is_none());
    assert!(matches!(display.mute(), Some((None, "player_muted", _))));
    assert!(gate.pick_for_display(on, false, &[], s(38_900), &mut display).is_none());
    // The seat can return before the player bank, with another podcast active.
    let early = s(38_980);
    assert!(gate.pick_for_display(on, true, &[bank(1248, early)], early, &mut display).is_none());
    let now = s(38_998);
    let active = gate.pick_for_display(on, true, &[bank(1492, now), packet(38_998, 16586)], now, &mut display);
    let back = display.update(&index, active, now);
    assert_eq!(
        back.map(|(cue, _, p)| (cue.map(|c| c.text.as_str()), p.bank, p.packet)),
        Some((Some("frase"), 1242, 16586)),
    );
}

#[test]
fn seat_drop_waits_for_a_new_packet_of_the_followed_bank() {
    let t0 = Instant::now();
    let s = |ms| t0 + Duration::from_millis(ms);
    let on = Some((0xa000, true));
    let mut gate = live::PlayerGate::default();
    let mut display = live::Display::default();
    gate.pick_for_display(None, true, &[], s(0), &mut display);
    let old = bank(1242, s(100));
    assert!(gate.pick_for_display(on, true, &[old], s(100), &mut display).is_some());
    assert!(gate.pick_for_display(on, false, &[old], s(120), &mut display).is_none());
    let other = bank(1248, s(140));
    assert!(gate.pick_for_display(on, true, &[old, other], s(140), &mut display).is_none());
    let fresh = bank(1242, s(150));
    let active = gate.pick_for_display(on, true, &[other, fresh], s(160), &mut display);
    assert_eq!(active.map(|p| (p.bank, p.last)), Some((1242, s(150))));
}

#[test]
fn seat_drop_does_not_resume_after_radio_change_or_position_jump() {
    let index = Index::read(&b"V\t2\nB\t1242\t0\t500\nC\t1242\t0\t9000\t\tfrase\n"[..]).unwrap();
    let t0 = Instant::now();
    let s = |ms| t0 + Duration::from_millis(ms);
    let on = Some((0xa000, true));
    let packet = |ms, pos| Sync { bank: 1242, packet: pos, last: s(ms) };
    for (intermediate, position) in [
        (None, 101),
        (Some((0xa000, false)), 101),
        (Some((0xb000, true)), 101),
        (on, 99),
        (on, 176),
    ] {
        let mut gate = live::PlayerGate::default();
        let mut display = live::Display::default();
        gate.pick_for_display(None, true, &[], s(0), &mut display);
        let active = gate.pick_for_display(on, true, &[packet(0, 0)], s(0), &mut display);
        assert!(matches!(display.update(&index, active, s(0)), Some((Some(_), _, _))));
        for (ms, position) in [(1000, 50), (2000, 100)] {
            let active = gate.pick_for_display(on, true, &[packet(ms, position)], s(ms), &mut display);
            display.update(&index, active, s(ms));
        }
        assert!(gate.pick_for_display(on, false, &[], s(2020), &mut display).is_none());
        assert!(matches!(display.mute(), Some((None, "player_muted", _))));
        assert!(gate.pick_for_display(intermediate, false, &[], s(3000), &mut display).is_none());
        let now = s(40_000);
        let active = gate.pick_for_display(on, true, &[packet(40_000, position)], now, &mut display);
        assert_eq!(active.map(|p| p.packet), Some(position));
        assert!(display.update(&index, active, now).is_none(), "{intermediate:?} at {position}");
    }
}

#[test]
fn a_short_pause_waits_for_a_new_podcast_packet() {
    let t0 = Instant::now();
    let s = |ms| t0 + Duration::from_millis(ms);
    let on = Some((0xa000, true));
    let mut gate = live::PlayerGate::default();
    let mut display = live::Display::default();
    gate.pick_for_display(None, true, &[], s(0), &mut display);
    let old = bank(1248, s(100));
    assert!(gate.pick_for_display(on, true, &[old], s(100), &mut display).is_some());
    gate.pause(s(120));
    gate.resume(s(400));
    let other = bank(1242, s(400));
    assert!(gate.pick_for_display(on, true, &[old, other], s(400), &mut display).is_none());
    let fresh = bank(1248, s(420));
    let active = gate.pick_for_display(on, true, &[fresh, other], s(420), &mut display);
    assert_eq!(active.map(|p| p.bank), Some(1248));
}

/// Seen in game: switching podcasts fast left gaps in which background banks were
/// followed; on an "on demand" station only podcasts follow.
#[test]
fn player_gate_waits_for_the_next_podcast() {
    let t0 = Instant::now();
    let s = |ms: u64| t0 + Duration::from_millis(ms);
    let mut gate = live::PlayerGate::default();
    let on = Some((0xa000, true));
    assert!(gate.pick(Some((0, false)), true, &[], s(0)).is_none());
    assert_eq!(gate.pick(on, true, &[bank(1248, s(300))], s(300)).map(|x| x.bank), Some(1248));
    gate.pick(on, true, &[bank(1248, s(3000))], s(3000));
    for ms in (3250..25_000).step_by(250) {
        let mut all = vec![bank(1283, s(ms))];
        if ms >= 22_000 { all.push(bank(1242, s(ms))); }
        let got = gate.pick(on, true, &all, s(ms)).map(|x| x.bank);
        assert_ne!(got, Some(1283), "background bank followed at {ms} ms");
        if ms >= 22_500 { assert_eq!(got, Some(1242)); }
    }
}

/// Seen in game: right after a resume the podcast came back late and an advert on
/// another bank was followed.
#[test]
fn player_gate_waits_for_the_podcast_after_a_pause() {
    let t0 = Instant::now();
    let s = |ms: u64| t0 + Duration::from_millis(ms);
    let mut gate = live::PlayerGate::default();
    let on = Some((0xa000, true));
    assert!(gate.pick(Some((0, false)), true, &[], s(0)).is_none());
    assert_eq!(gate.pick(on, true, &[bank(1242, s(300))], s(300)).map(|x| x.bank), Some(1242));
    gate.pick(on, true, &[bank(1242, s(3000))], s(3000));
    gate.resume(s(8000));
    for ms in (8000..11_000).step_by(250) {
        let got = gate.pick(on, true, &[bank(1435, s(ms))], s(ms)).map(|x| x.bank);
        assert_ne!(got, Some(1435), "advert followed at {ms} ms");
    }
    assert_eq!(gate.pick(on, true, &[bank(1435, s(11_000)), bank(1242, s(11_000))], s(11_000)).map(|x| x.bank), Some(1242));
}

#[test]
fn yield_combinations_gate_native_subtitles() {
    // Shared by podcast (YIELD_PODCAST) and police (YIELD_POLICE):
    // game Subtitles option off always hides; a native subtitle only hides
    // when that overlay's own toggle is on.
    for (enabled, active, game_off, expected) in [
        (true, true, false, true),
        (true, false, false, false),
        (false, true, false, false),
        (false, false, false, false),
        (true, true, true, true),
        (true, false, true, true),
        (false, true, true, true),
        (false, false, true, true),
    ] {
        assert_eq!(
            super::yields_to_native(enabled, active, game_off),
            expected,
            "enabled={enabled} active={active} game_off={game_off}"
        );
    }
}

#[test]
fn native_subtitle_edges_hide_then_restore() {
    use live::{NativeEdge, NativeYield};
    let mut y = NativeYield::default();
    assert_eq!(y.step(false), NativeEdge::None);
    assert_eq!(y.step(true), NativeEdge::Started);
    assert_eq!(y.step(true), NativeEdge::None);
    assert_eq!(y.step(false), NativeEdge::Ended);
    assert_eq!(y.step(false), NativeEdge::None);
}

/// Seen in game: four fast-forwards on a podcast heard for 40 s. Each one resets
/// the decoder (bank gone ~100 ms) and the lock was dropped for good.
#[test]
fn player_gate_keeps_the_podcast_across_fast_forward() {
    let t0 = Instant::now();
    let s = |ms: u64| t0 + Duration::from_millis(ms);
    let mut gate = live::PlayerGate::default();
    let on = Some((0xa000, true));
    assert!(gate.pick(Some((0, false)), true, &[], s(0)).is_none());
    assert_eq!(gate.pick(on, true, &[bank(1242, s(300))], s(300)).map(|x| x.bank), Some(1242));
    for ms in (500..40_000).step_by(100) {
        gate.pick(on, true, &[bank(1242, s(ms))], s(ms));
    }
    let mut last = None;
    for ms in (40_000..60_000).step_by(50) {
        // gaps of 150 ms at each press, a 0-packet jingle of another bank
        let gap = [40_000, 41_000, 41_300, 45_000].iter().any(|&p| (p..p + 150).contains(&ms));
        let all = if gap { vec![bank(1880, s(ms))] } else { vec![bank(1242, s(ms))] };
        last = gate.pick(on, true, &all, s(ms)).map(|x| x.bank);
        if !gap && ms > 45_200 {
            assert_eq!(last, Some(1242), "at {ms}");
        }
    }
    assert_eq!(last, Some(1242));
}

/// huellas.bin must yield exactly the index huellas.txt does (same encoder
/// as tools/huellas-bin.py), and a flipped byte must be rejected.
#[test]
fn packed_fingerprints_match_text() {
    let text = "V\t2\nB\t7\t00000000000000aa\t500\nB\t9\t00000000000000bb\t40\n\
H\t0000000000000001\t7\t0\nH\t0000000000000002\t7\t10\nH\t0000000000000003\t7\t30\n\
H\t0000000000000004\t9\t0\nH\t0000000000000001\t9\t10\nH\t0000000000000005\t7\t900\n";
    let cues = "banco\tinicio_ms\tfin_ms\thablante\ttexto\n7\t0\t900\tA\thola\n";
    let from_text = super::Index::read_split(text.as_bytes(), cues.as_bytes()).unwrap();
    let mut b = b"RSH1".to_vec();
    let banks = [(7u32, 0xaau64, 500u32), (9, 0xbb, 40)];
    let runs = [(7u32, 0u32, 2u32), (7, 30, 1), (9, 0, 2), (7, 900, 1)];
    let hashes = [1u64, 2, 3, 4, 1, 5];
    for v in [banks.len() as u32, runs.len() as u32, hashes.len() as u32] {
        b.extend(v.to_le_bytes());
    }
    for (i, h, k) in banks {
        b.extend(i.to_le_bytes()); b.extend(h.to_le_bytes()); b.extend(k.to_le_bytes());
    }
    for (x, y, z) in runs {
        b.extend(x.to_le_bytes()); b.extend(y.to_le_bytes()); b.extend(z.to_le_bytes());
    }
    for h in hashes { b.extend(h.to_le_bytes()); }
    let fnv = b.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &x| (h ^ u64::from(x)).wrapping_mul(0x100_0000_01b3));
    b.extend(fnv.to_le_bytes());
    let from_bin = super::Index::read_split_binary_checked(&b, cues.as_bytes(), None).unwrap();
    assert_eq!(from_bin.hashes, from_text.hashes);
    assert_eq!(from_bin.hashes.len(), 4); // packet 900 >= 500 dropped by both
    for (id, bank) in &from_text.banks {
        assert_eq!(from_bin.banks[id].sampled, bank.sampled);
        assert_eq!(from_bin.banks[id].packets, bank.packets);
    }
    b[20] ^= 1;
    assert!(super::Index::read_split_binary_checked(&b, cues.as_bytes(), None).is_err());
}

/// Seen in game: the fast-forward hold delayed every podcast change by
/// ~1.4 s. A different podcast starting after the lock vanished wins at once.
#[test]
fn player_gate_switches_podcast_without_waiting() {
    let t0 = Instant::now();
    let s = |ms: u64| t0 + Duration::from_millis(ms);
    let mut gate = live::PlayerGate::default();
    let on = Some((0xa000, true));
    assert!(gate.pick(Some((0, false)), true, &[], s(0)).is_none());
    for ms in (300..20_000).step_by(100) {
        gate.pick(on, true, &[bank(1242, s(ms))], s(ms));
    }
    // 1242 reset at 20 000, 1238 from 20 120.
    let mut got = None;
    for ms in (20_120..20_600).step_by(20) {
        if let Some(x) = gate.pick(on, true, &[bank(1238, s(ms))], s(ms)) {
            got = Some((x.bank, ms));
            break;
        }
    }
    assert_eq!(got.map(|g| g.0), Some(1238));
    assert!(got.unwrap().1 <= 20_200, "{got:?}");
}

/// Seen in game: switching podcasts very fast left captions off until the
/// radio was cycled. After the tune window, the only podcast playing wins.
#[test]
fn player_gate_recovers_after_fast_retuning() {
    let t0 = Instant::now();
    let s = |ms: u64| t0 + Duration::from_millis(ms);
    let mut gate = live::PlayerGate::default();
    assert!(gate.pick(Some((0, false)), true, &[], s(0)).is_none());
    // Rapid tunes; the podcast that finally plays started before the last tune.
    for (i, st) in [0xa000u64, 0xb000, 0xc000, 0xd000].iter().enumerate() {
        let _ = gate.pick(Some((*st, true)), true, &[bank(1242, s(100 + i as u64 * 300))], s(100 + i as u64 * 300));
    }
    let d = Some((0xd000, true));
    let mut got = None;
    for ms in (4_000..25_000).step_by(500) {
        got = gate.pick(d, true, &[bank(1248, s(ms))], s(ms)).or(got);
    }
    assert_eq!(got.map(|x| x.bank), Some(1248));
}
