//! P1 Block 0: Instant + Gradual Batched Directory Scanner for `explorer.krx`.
#![no_std]
#![no_main]

mod shared;

use kern_sdk::{KrxApiTable, KrxDirEntry, icon, krx_entry, nth_packed_slice};
use shared::*;

const BATCH: usize = 4;

fn empty_entry() -> KrxDirEntry {
    KrxDirEntry {
        name: [0; 24],
        size: 0,
        is_dir: 0,
        reserved: [0; 3],
    }
}

/// Counts entries in a root folder using 4-entry batches (4x fewer SPI Flash walks).
fn count_dir_batched(api: &KrxApiTable, dir_name: &[u8]) -> u32 {
    let mut path = [0u8; 16];
    set_byte(&mut path, 0, b'/');
    let end = copy_bytes(&mut path, 1, dir_name);
    let p = subslice(&path, 0, end);
    let mut batch = [empty_entry(); BATCH];
    let mut off = 0u32;
    while off < 64 {
        let got = api.list_dir_page(p, off, &mut batch) as u32;
        off += got;
        if got < BATCH as u32 {
            break;
        }
    }
    off
}

/// Appends one 4-entry batch from `cur_dir` at `st.scan_pos` into `st.items`.
fn scan_sub_batch(api: &KrxApiTable, st: &mut State) {
    if st.scan_pos == SCAN_DONE || (st.count as usize) >= MAX_ITEMS {
        st.scan_pos = SCAN_DONE;
        return;
    }
    let dir = subslice(&st.cur_dir, 0, st.cur_dir_len as usize);
    let mut batch = [empty_entry(); BATCH];
    let got = api.list_dir_page(dir, st.scan_pos as u32, &mut batch);
    let mut bi = 0usize;
    while bi < got && (st.count as usize) < MAX_ITEMS {
        let ent = unsafe { batch.get_unchecked(bi) };
        let nm = cstr(&ent.name);
        let mut start = 0usize;
        let mut i = 0usize;
        while i < nm.len() {
            if byte_at(nm, i) == b'/' {
                start = i + 1;
            }
            i += 1;
        }
        let short = subslice(nm, start, nm.len());
        if !short.is_empty() {
            let idx = st.count as usize;
            let dst = unsafe { st.items.get_unchecked_mut(idx) };
            fill_bytes(&mut dst.name, 0);
            let _ = copy_bytes(&mut dst.name, 0, short);
            dst.size = ent.size;
            dst.is_dir = ent.is_dir;
            dst.icon_id = icon_for_entry(short, ent.is_dir != 0);
            st.total_bytes = st.total_bytes.saturating_add(ent.size);
            st.count += 1;
            // Bubble newly added folder ahead of files (preserving order)
            if ent.is_dir != 0 {
                let mut j = idx;
                while j > 0 && unsafe { st.items.get_unchecked(j - 1).is_dir } == 0 {
                    let cur = unsafe { *st.items.get_unchecked(j) };
                    let prev = unsafe { *st.items.get_unchecked(j - 1) };
                    unsafe {
                        *st.items.get_unchecked_mut(j) = prev;
                        *st.items.get_unchecked_mut(j - 1) = cur;
                    }
                    j -= 1;
                }
            }
        }
        bi += 1;
    }
    if got < BATCH || (st.count as usize) >= MAX_ITEMS {
        st.scan_pos = SCAN_DONE;
    } else {
        st.scan_pos = st.scan_pos.saturating_add(got as u8);
    }
}

fn scan_start(api: &KrxApiTable, st: &mut State) {
    st.count = 0;
    st.total_bytes = 0;
    st.sel = 0;
    st.top = 0;
    st.cur_y = 0;
    st.target_y = 0;

    if st.cur_dir_len == 0 {
        // Instant 0-I/O root populate; counts stream in gradually (1 folder/tick)
        let mut i = 0u8;
        while i < ROOT_DIR_COUNT {
            let nm = nth_packed_slice(ROOT_DIRS, i);
            let dst = unsafe { st.items.get_unchecked_mut(i as usize) };
            fill_bytes(&mut dst.name, 0);
            let _ = copy_bytes(&mut dst.name, 0, nm);
            dst.size = COUNT_PENDING;
            dst.is_dir = 1;
            dst.icon_id = icon::FILE_FOLDER;
            i += 1;
        }
        st.count = ROOT_DIR_COUNT;
        st.scan_pos = 0;
    } else {
        // Instant first screen (1 batched 4-entry SPI Flash pass); rest streams on ticks
        st.scan_pos = 0;
        scan_sub_batch(api, st);
    }
}

fn scan_step(api: &KrxApiTable, st: &mut State) {
    if st.scan_pos == SCAN_DONE {
        return;
    }
    if st.cur_dir_len == 0 {
        let i = st.scan_pos;
        if i < ROOT_DIR_COUNT {
            let nm = nth_packed_slice(ROOT_DIRS, i);
            let cnt = count_dir_batched(api, nm);
            unsafe {
                st.items.get_unchecked_mut(i as usize).size = cnt;
            }
            st.scan_pos = if i + 1 < ROOT_DIR_COUNT { i + 1 } else { SCAN_DONE };
        } else {
            st.scan_pos = SCAN_DONE;
        }
    } else {
        scan_sub_batch(api, st);
    }
}

fn page_entry(cmd: u32, api: &KrxApiTable, param: *const ()) -> u32 {
    if param.is_null() {
        return 0;
    }
    let st = unsafe { &mut *(param as *mut State) };
    if cmd == CMD_SCAN_STEP {
        scan_step(api, st);
    } else {
        scan_start(api, st);
    }
    1
}

krx_entry!(page_entry);
