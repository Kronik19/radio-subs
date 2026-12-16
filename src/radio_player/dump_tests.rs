use super::*;

#[test]
fn probe_stays_closed_without_dump_env() {
    if std::env::var_os("RADIO_SUBS_DUMP").is_some() {
        // Don't mutate the process-wide environment of a parallel test run.
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "radio_player::dump::tests::probe_stays_closed_without_dump_env"])
            .env_remove("RADIO_SUBS_DUMP")
            .output()
            .unwrap();
        assert!(output.status.success() && String::from_utf8_lossy(&output.stdout).contains("1 passed"),
            "{}", String::from_utf8_lossy(&output.stdout));
        return;
    }
    assert!(Probe::open().is_none());
    assert!(sender().is_none());
}

fn blocks(mut bytes: &[u8]) -> impl Iterator<Item = (u8, u64, &[u8])> {
    std::iter::from_fn(move || {
        if bytes.is_empty() || bytes.starts_with(b"END!") {
            return None;
        }
        let len = u32::from_le_bytes(bytes[9..13].try_into().unwrap()) as usize;
        let block = (bytes[0], word(bytes, 1), &bytes[13..13 + len]);
        bytes = &bytes[13 + len..];
        Some(block)
    })
}

#[test]
fn tracks_three_pointer_levels_and_deduplicates_cycles() {
    let mut track = vec![0u64; 0x100];
    let mut descriptor = vec![0u64; 0x100];
    let mut stream = vec![0u64; 0x100];
    let mut io = vec![0u64; 0x100];
    let (a, b, c, d) = (
        track.as_ptr() as u64,
        descriptor.as_ptr() as u64,
        stream.as_ptr() as u64,
        io.as_ptr() as u64,
    );
    track[0x2f8 / 8] = b;
    descriptor[1] = c;
    stream[2] = d;
    stream[3] = a; // Do not revisit the root.
    io[0] = 123;
    std::hint::black_box((&track, &descriptor, &stream, &io));
    let mut snapshot = Vec::new();
    assert!(!graph(
        &mut snapshot,
        State {
            track: Some(a),
            ..State::default()
        },
        0
    ));
    let entries: Vec<_> = blocks(&snapshot).collect();
    let edges: Vec<_> = entries
        .iter()
        .filter(|(tag, _, _)| *tag == 6)
        .map(|&(_, parent, data)| (parent, word(data, 0), data[16], data[17]))
        .collect();
    assert_eq!(
        edges,
        [(a, b, 1, 0), (b, c, 2, 0), (c, d, 3, 0), (c, a, 3, 2)]
    );
    assert!(
        entries
            .iter()
            .any(|&(tag, at, data)| tag == 7 && at == d && word(data, 0) == 123)
    );
}

#[test]
fn archive_offsets_follow_actual_pages_and_duplicates_are_unknown() {
    let mut pages = vec![0; 3 * 0x800];
    let first = 0x800;
    let next = 2 * 0x800;
    pages[first..first + 4].copy_from_slice(&[0x40, 1, 0xfc, 2]);
    pages[next..next + 4].copy_from_slice(&[0x40, 1, 0xfc, 3]);
    let payload = &pages[next + 2..next + 322];
    let key = (payload[..16].try_into().unwrap(), fnv1a64(payload));
    let mut map = Archive::new();
    index_bank(&mut map, &pages, 1242, 0xf000, 2).unwrap();
    let source = map[&key].unwrap();
    assert_eq!(
        (source.bank, source.index, source.absolute, source.relative),
        (1242, 1, 0x10002, 0x1002)
    );
    index_bank(&mut map, &pages, 1248, 0x30000, 2).unwrap();
    assert!(map[&key].is_none());
}

#[test]
fn pre_roll_is_monotonic_and_written_once() {
    let filename = format!(
        "radio-subs-test-{}-{}.bin",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    let path = std::env::temp_dir().join(filename);
    let file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&path)
        .unwrap();
    let (_tx, rx) = mpsc::sync_channel(QUEUE_CAP);
    let t0 = Instant::now();
    let mut probe = Probe {
        file,
        rx,
        t0,
        archive: Archive::new(),
        ring: VecDeque::new(),
        sparse_at: None,
        hot_until: None,
        previous: None,
        outgoing: None,
        bank: 0,
        streams: HashMap::new(),
    };
    for t_ms in (0..=5600).step_by(20) {
        probe
            .sample(
                t0 + Duration::from_millis(t_ms),
                if t_ms < 2500 { 0 } else { 1242 },
                0,
            )
            .unwrap();
    }
    drop(probe);
    let bytes = std::fs::read(&path).unwrap();
    std::fs::remove_file(path).unwrap();
    let mut ms = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        assert_eq!(&bytes[at..at + 4], b"RSD1");
        ms.push(word(&bytes, at + 4));
        at += 21;
        while &bytes[at..at + 4] != b"END!" {
            at += 13 + u32::from_le_bytes(bytes[at + 9..at + 13].try_into().unwrap()) as usize;
        }
        at += 4;
    }
    assert_eq!(
        ms,
        [vec![0, 260], (500..=5500).step_by(20).collect()].concat()
    );
}
