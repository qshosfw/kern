//! P1 v2 Block 4 (`PAGE_EDIT`): Line Editor, Permission Header & TextInput Handoff.
#![no_std]
#![no_main]

mod shared;

use kern_sdk::{KrxApiTable, krx_entry};
use shared::*;

#[inline(never)]
fn count_lines(st: &ScriptState) -> u8 {
    let mut n = 1u8;
    let mut i = 0usize;
    let len = st.src_len as usize;
    while i < len {
        if byte_at(&st.src, i) == b'\n' && i + 1 < len {
            n = n.saturating_add(1);
        }
        i += 1;
    }
    n
}

#[inline(never)]
fn save_selected(api: &KrxApiTable, st: &mut ScriptState) {
    if st.count == 0 {
        return;
    }
    let idx = (st.sel as usize).min(MAX_SCRIPTS - 1);
    let plen = build_script_path(st, idx);
    let _ = api.write_file(
        subslice(&st.path_buf, 0, plen),
        subslice(&st.src, 0, st.src_len as usize),
    );
    st.src_dirty = 0;
}

#[inline(never)]
fn line_bounds(st: &ScriptState) -> (usize, usize) {
    let mut line = 0u8;
    let mut s = 0usize;
    let len = st.src_len as usize;
    while s < len && line < st.edit_line {
        if byte_at(&st.src, s) == b'\n' {
            line += 1;
        }
        s += 1;
    }
    let mut e = s;
    while e < len && byte_at(&st.src, e) != b'\n' {
        e += 1;
    }
    (s, e)
}

#[inline(never)]
fn splice_src(st: &mut ScriptState, s: usize, e: usize, rep: &[u8]) {
    let len = st.src_len as usize;
    let old_w = e - s;
    let new_w = rep.len().min(MAX_SRC - (len - old_w));
    let tail = len - e;
    if new_w > old_w {
        let mut k = tail;
        while k > 0 {
            k -= 1;
            let b = byte_at(&st.src, e + k);
            set_byte(&mut st.src, s + new_w + k, b);
        }
    } else if new_w < old_w {
        let mut k = 0usize;
        while k < tail {
            let b = byte_at(&st.src, e + k);
            set_byte(&mut st.src, s + new_w + k, b);
            k += 1;
        }
    }
    let _ = copy_bytes(&mut st.src, s, subslice(rep, 0, new_w));
    st.src_len = (len - old_w + new_w) as u16;
    st.edit_lines_total = count_lines(st);
}

#[inline(never)]
fn update_perm_header(st: &mut ScriptState, new_perm: u8) {
    let mut end = 0usize;
    let len = st.src_len as usize;
    if len >= 7
        && (byte_at(&st.src, 0) == b'#' || byte_at(&st.src, 0) == b'-')
        && (byte_at(&st.src, 1) == b'@' || byte_at(&st.src, 2) == b'@')
    {
        while end < len && byte_at(&st.src, end) != b'\n' {
            end += 1;
        }
        if end < len {
            end += 1;
        }
    }
    let mut hdr = [0u8; 16];
    let p = copy_bytes(&mut hdr, 0, b"--@perm ");
    let p = push_u16_dec(&mut hdr, p, new_perm as u16, 1);
    set_byte(&mut hdr, p, b'\n');
    splice_src(st, 0, end, subslice(&hdr, 0, p + 1));
    st.active_perms = new_perm;
    let idx = (st.sel as usize).min(MAX_SCRIPTS - 1);
    unsafe { *st.perms.get_unchecked_mut(idx) = new_perm };
}

fn page_entry(cmd: u32, api: &KrxApiTable, arg: *const ()) -> u32 {
    if arg.is_null() {
        return 0;
    }
    let st = unsafe { &mut *(arg as *mut ScriptState) };
    match cmd {
        0 => {
            save_selected(api, st);
            1
        }
        1 => {
            let new_p = st.active_perms ^ (1u8 << (st.perm_sel & 7));
            update_perm_header(st, new_p);
            save_selected(api, st);
            1
        }
        2 => {
            let (s, e) = line_bounds(st);
            let _ = kern_sdk::textinput::launch_at_path(
                api,
                b"/apps/textinput.mod",
                &mut st.scratch,
                MODAL_EDIT_LINE,
                b"Edit Line",
                subslice(&st.src, s, e),
                60,
                kern_sdk::textinput::FLAG_SINGLE_LINE,
                b"",
            );
            1
        }
        3 => {
            let len = st.src_len as usize;
            if len + 1 < MAX_SRC {
                set_byte(&mut st.src, len, b'\n');
                st.src_len = (len + 1) as u16;
                st.edit_lines_total = count_lines(st);
                st.edit_line = st.edit_lines_total.saturating_sub(1);
                st.src_dirty = 1;
            }
            1
        }
        4 => {
            let mut out = [0u8; 64];
            if let Some((tag, confirmed, n)) =
                kern_sdk::textinput::take_result_with_scratch(api, &mut st.scratch, &mut out)
            {
                if tag == MODAL_EDIT_LINE && confirmed {
                    let (s, e) = line_bounds(st);
                    splice_src(st, s, e, subslice(&out, 0, n));
                    save_selected(api, st);
                    return 1;
                }
            }
            0
        }
        _ => 0,
    }
}

krx_entry!(page_entry);
