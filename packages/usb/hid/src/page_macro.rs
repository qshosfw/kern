//! P1 v2 Block 0 (`PAGE_MACRO`): Universal Shortcut & Custom Macro Loader (`/user/hid_macros.txt`) + ASCII-to-HID Encoder.
#![no_std]
#![no_main]

mod shared;

use kern_sdk::{KrxApiTable, krx_entry};
use shared::*;

/// Universal built-in OS shortcut labels (used when `/user/hid_macros.txt` is absent).
const BUILTIN_LABELS: &[u8] = b"Copy (Ctrl+C)\0Paste (Ctrl+V)\0Undo (Ctrl+Z)\0Switch App\0Lock Screen\0Mute Mic\0";

#[inline(never)]
fn load_macros(api: &KrxApiTable, st: &mut HidState) {
    let mut raw = [0u8; 160];
    let n = api.read_file(b"/user/hid_macros.txt", &mut raw);
    st.macro_count = 0;
    st.custom_macros = 0;
    if n > 0 {
        let mut p = 0usize;
        while p < n && (st.macro_count as usize) < MAX_MACROS {
            let s = p;
            while p < n && byte_at(&raw, p) != b'\n' && byte_at(&raw, p) != b'\r' {
                p += 1;
            }
            if p > s {
                let idx = st.macro_count as usize;
                let dst = unsafe { st.macros.get_unchecked_mut(idx) };
                fill_bytes(dst, 0);
                let l = (p - s).min(MACRO_LEN - 1);
                let _ = copy_bytes(dst, 0, subslice(&raw, s, s + l));
                st.macro_count += 1;
            }
            while p < n && (byte_at(&raw, p) == b'\n' || byte_at(&raw, p) == b'\r') {
                p += 1;
            }
        }
        if st.macro_count > 0 {
            st.custom_macros = 1;
            return;
        }
    }
    // Load universal OS shortcut labels as built-in deck
    let mut p = 0usize;
    while p < BUILTIN_LABELS.len() && (st.macro_count as usize) < MAX_MACROS {
        let mut q = p;
        while q < BUILTIN_LABELS.len() && byte_at(BUILTIN_LABELS, q) != 0 {
            q += 1;
        }
        if q > p {
            let idx = st.macro_count as usize;
            let dst = unsafe { st.macros.get_unchecked_mut(idx) };
            fill_bytes(dst, 0);
            let _ = copy_bytes(dst, 0, subslice(BUILTIN_LABELS, p, q.min(p + MACRO_LEN - 1)));
            st.macro_count += 1;
        }
        p = q + 1;
    }
}

/// Returns `(modifier << 8) | usage_id` for an ASCII byte.
#[inline(never)]
fn ascii_to_hid(c: u8) -> u32 {
    if c >= b'a' && c <= b'z' {
        return (4 + (c - b'a')) as u32;
    }
    if c >= b'A' && c <= b'Z' {
        return (0x02 << 8) | (4 + (c - b'A')) as u32;
    }
    if c >= b'1' && c <= b'9' {
        return (0x1E + (c - b'1')) as u32;
    }
    match c {
        b'0' => 0x27,
        b'\n' => 0x28,
        b'\t' => 0x2B,
        b' ' => 0x2C,
        b'-' => 0x2D,
        b'_' => (0x02 << 8) | 0x2D,
        b'=' => 0x2E,
        b'+' => (0x02 << 8) | 0x2E,
        b'/' => 0x38,
        b'?' => (0x02 << 8) | 0x38,
        b'.' => 0x37,
        b',' => 0x36,
        b':' => (0x02 << 8) | 0x33,
        b';' => 0x33,
        b'!' => (0x02 << 8) | 0x1E,
        b'@' => (0x02 << 8) | 0x1F,
        b'#' => (0x02 << 8) | 0x20,
        _ => 0,
    }
}

fn page_entry(cmd: u32, api: &KrxApiTable, arg: *const ()) -> u32 {
    if arg.is_null() {
        return 0;
    }
    let st = unsafe { &mut *(arg as *mut HidState) };
    if cmd == 0 {
        load_macros(api, st);
        1
    } else {
        ascii_to_hid((cmd & 0xFF) as u8)
    }
}

krx_entry!(page_entry);
