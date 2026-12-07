//! P1 v2 Block 6 (`PAGE_CON_UI`): Clean Terminal Console & 5-Line Code Editor Renderer.
#![no_std]
#![no_main]

mod shared;

use kern_sdk::{
    ALIGN_CENTER, ALIGN_LEFT, ALIGN_RIGHT, COLOR_CLEAR, COLOR_FILL, FONT_MUMATRIX, FONT_TOMTHUMB,
    KrxApiTable, krx_entry, nth_packed_slice, util::draw_key_badge,
};
use shared::*;

const VM_STATES: &[u8] = b"Ready\0Running\0Done\0Error\0";

#[inline(never)]
fn badge(api: &KrxApiTable, x: i16, y: i16, k: &[u8], l: &[u8]) {
    draw_key_badge(api, x, y, k, l);
}

#[inline(never)]
fn render_console(api: &KrxApiTable, st: &ScriptState) {
    if st.vm_state == VM_ERR && st.con_count == 0 {
        api.draw_text(64, 32, b"Script Error", FONT_MUMATRIX, COLOR_FILL, ALIGN_CENTER);
    } else if st.con_count == 0 {
        api.draw_text(
            64,
            32,
            if st.vm_state == VM_RUNNING { b"Running..." } else { b"(no output)" },
            FONT_TOMTHUMB,
            COLOR_FILL,
            ALIGN_CENTER,
        );
    } else {
        let top = (st.con_top as usize).min(st.con_count.saturating_sub(1) as usize);
        let vis = (st.con_count as usize).saturating_sub(top).min(6);
        let mut r = 0usize;
        while r < vis {
            let line = unsafe { st.con_lines.get_unchecked(top + r) };
            let len = cstr_len(line);
            api.draw_text(
                3,
                16 + (r as i16) * 7,
                subslice(line, 0, len.min(26)),
                FONT_TOMTHUMB,
                COLOR_FILL,
                ALIGN_LEFT,
            );
            r += 1;
        }
        if st.con_count > 6 {
            api.draw_scrollbar(
                125,
                10,
                42,
                (top as u16) * 7,
                (st.con_count as u16) * 7,
                42,
            );
        }
    }
    api.fill_rect(0, 54, 128, 10, COLOR_CLEAR);
    api.draw_line(0, 54, 127, 54, COLOR_FILL);
    let state_lbl = nth_packed_slice(VM_STATES, st.vm_state.min(3));
    api.draw_text(3, 61, state_lbl, FONT_TOMTHUMB, COLOR_FILL, ALIGN_LEFT);
    draw_key_badge_right(
        api,
        126,
        56,
        b"EXIT",
        if st.vm_state == VM_RUNNING { b"Stop" } else { b"Back" },
    );
}

#[inline(never)]
fn render_editor(api: &KrxApiTable, st: &ScriptState) {
    let top = st.edit_line.saturating_sub(2);
    let len = st.src_len as usize;
    let has_sb = st.edit_lines_total > 5;
    let code_w: u8 = if has_sb { 109 } else { 112 };

    let mut line_idx = 0u8;
    let mut pos = 0usize;
    let mut drawn = 0i16;
    while pos <= len && drawn < 5 {
        let s = pos;
        while pos < len && byte_at(&st.src, pos) != b'\n' {
            pos += 1;
        }
        let e = pos;
        if pos < len {
            pos += 1;
        }
        if line_idx >= top {
            let y = 10 + drawn * 9;
            let is_sel = line_idx == st.edit_line;
            let num = line_idx.saturating_add(1);
            let mut lbuf = [0u8; 2];
            let llen = if num >= 10 {
                let mut t = 0u8;
                let mut r = num;
                while r >= 10 {
                    r -= 10;
                    t += 1;
                }
                set_byte(&mut lbuf, 0, b'0' + (t % 10));
                set_byte(&mut lbuf, 1, b'0' + r);
                2
            } else {
                set_byte(&mut lbuf, 0, b'0' + num);
                1
            };
            api.draw_text(11, y + 6, subslice(&lbuf, 0, llen), FONT_TOMTHUMB, COLOR_FILL, ALIGN_RIGHT);

            if is_sel {
                api.fill_rect(14, y, code_w, 8, COLOR_FILL);
                api.clear_corners(14, y, code_w, 8);
            }
            let fg = if is_sel { COLOR_CLEAR } else { COLOR_FILL };
            api.draw_text(
                16,
                y + 6,
                subslice(&st.src, s, e.min(s + 24)),
                FONT_TOMTHUMB,
                fg,
                ALIGN_LEFT,
            );
            drawn += 1;
        }
        line_idx = line_idx.saturating_add(1);
        if pos >= len && e == len {
            break;
        }
    }

    api.fill_rect(0, 54, 128, 10, COLOR_CLEAR);
    if has_sb {
        api.draw_scrollbar(125, 10, 43, (top as u16) * 9, (st.edit_lines_total as u16) * 9, 45);
    }
    api.draw_line(0, 54, 127, 54, COLOR_FILL);
    badge(api, 2, 56, b"*", b"Add");
    badge(api, 40, 56, b"0", b"Run");
    draw_key_badge_right(api, 126, 56, b"M", b"Edit");
}

fn page_entry(_cmd: u32, api: &KrxApiTable, arg: *const ()) -> u32 {
    if arg.is_null() {
        return 0;
    }
    let st = unsafe { &*(arg as *const ScriptState) };
    if st.view == VIEW_EDIT {
        render_editor(api, st);
    } else {
        render_console(api, st);
    }
    1
}

krx_entry!(page_entry);
