use super::*;

#[test]
fn vodkas_reading_table_is_unique_and_missing_matches_fail_closed() {
    let mut entries = std::array::from_fn::<_, 25, _>(|i| 100 + i);
    for i in UNSUPPORTED {
        entries[i] = 200;
    }
    let table = entries.into_iter().flat_map(usize::to_le_bytes).collect::<Vec<_>>();
    let mut bytes = vec![0; 8];
    bytes.extend(&table);
    let text = 100..201;
    assert_eq!(find_reading_table(&bytes, text.clone(), |p| p == 200), Ok(8));
    assert_eq!(find_reading_table(&bytes, text.clone(), |_| false), Err("no encontrada"));
    bytes.extend(&table);
    assert_eq!(find_reading_table(&bytes, text, |_| true), Err("ambigua"));
}

#[test]
fn neutral_vodka_pad_preserves_success_and_only_zeros_pad_state() {
    let mut storage = [0xAAu8; 32];
    unsafe { neutral_pad(true, true, storage.as_mut_ptr()) };
    assert_eq!(&storage[..28], &[0; 28]);
    assert_eq!(&storage[28..], &[0xAA; 4]);
    storage.fill(0xAA);
    unsafe { neutral_pad(false, true, storage.as_mut_ptr()) };
    unsafe { neutral_pad(true, false, storage.as_mut_ptr()) };
    assert_eq!(storage, [0xAA; 32]);
}

#[test]
fn reading_hook_neutralizes_game_but_menu_and_closed_calls_pass_through() {
    use super::super::{ACTIVE, DISCARDED, menu_input};

    unsafe extern "system" fn original(_: This, _: u32, _: *mut c_void) -> u32 { 4 }
    KEYS.store(original as *const () as usize, Ordering::Release);
    let read = || unsafe { key_state(std::ptr::null(), 8, std::ptr::null_mut()) };
    struct Close;
    impl Drop for Close {
        fn drop(&mut self) {
            ACTIVE.store(false, Ordering::Release);
            DISCARDED[0].store(0, Ordering::Relaxed);
            KEYS.store(0, Ordering::Release);
        }
    }
    let _close = Close;
    assert_eq!(read(), 4);
    ACTIVE.store(true, Ordering::Release);
    assert_eq!(read(), 0);
    assert_eq!(menu_input(|| menu_input(read)), 4);
    assert_eq!(read(), 0);
    assert_eq!(DISCARDED[0].load(Ordering::Relaxed), 2);
    ACTIVE.store(false, Ordering::Release);
    assert_eq!(read(), 4);
}

#[test]
fn matches_installed_vodka_pe_when_supplied() {
    let Some(path) = std::env::var_os("RADIO_SUBS_VODKA_EXE") else { return };
    let file = std::fs::read(path).unwrap();
    let word = |at| u16::from_le_bytes(file[at..at + 2].try_into().unwrap()) as usize;
    let dword = |at| u32::from_le_bytes(file[at..at + 4].try_into().unwrap()) as usize;
    let pe = dword(0x3c);
    let opt = pe + 24;
    let image_base = usize::from_le_bytes(file[opt + 24..opt + 32].try_into().unwrap());
    let secs = opt + word(pe + 20);
    let section = |name: &[u8]| {
        let at = (0..word(pe + 6)).map(|i| secs + 40 * i)
            .find(|&at| file[at..at + 8].starts_with(name)).unwrap();
        let raw = dword(at + 20);
        (dword(at + 12), &file[raw..raw + dword(at + 16)])
    };
    let (text_rva, text) = section(b".text\0");
    let (rdata_rva, rdata) = section(b".rdata\0");
    let text_base = image_base + text_rva;
    let at = find_reading_table(rdata, text_base..text_base + text.len(), |p| {
        is_zero_stub(text.get(p - text_base..).unwrap_or_default())
    }).expect("installed PE must have a unique compatible IGameInputReading table");
    println!("IGameInputReading RVA: {:#x}", rdata_rva + at);
}
