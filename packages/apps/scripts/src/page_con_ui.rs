//! P1 v2 Block 6 (`PAGE_CON_UI`): Framed Terminal Console & Gutter Line-Number Code Editor Renderer.
#![no_std]
#![no_main]

mod shared;

use kern_sdk::{
    ALIGN_CENTER, ALIGN_LEFT, COLOR_CLEAR, COLOR_FILL, FONT_MUMATRIX, FONT_TOMTHUMB, KrxApiTable,
    krx_entry, nth_packed_slice, util::draw_key_badge,
};
use shared::*;

const VM_STATES: &[u8] = b"Ready\0Running\0Done\0Error\0";

#[inline(never)]
fn draw_footer_bar(api: &KrxApiTable) {
    api.fill_rect(0, 53, 128, 11, COLOR_CLEAR);
    dither_rect(api, 0, 53, 128, 1, 8);
}

#[inline(never)]
fn draw_footer(api: &KrxApiTable, left: &[u8], key: &[u8], right: &[u8]) {
    draw_footer_bar(api);
    api.draw_text(3, 61, left, FONT_TOMTHUMB, COLOR_FILL, ALIGN_LEFT);
    draw_key_badge_right(api, 125, 55, key, right);
}

#[inline(never)]
fn render_console(api: &KrxApiTable, st: &ScriptState) {
    api.draw_rect(2, 9, 124, 42, COLOR_FILL);
    api.clear_corners(2, 9, 124, 42);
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
        let mut r = 0usize;
        let cnt = (st.con_count as usize).min(6);
        while r < cnt {
            let line = unsafe { st.con_lines.get_unchecked(r) };
            let len = cstr_len(line);
            api.draw_text(
                5,
                16 + (r as i16) * 6,
                subslice(line, 0, len.min(25)),
                FONT_TOMTHUMB,
                COLOR_FILL,
                ALIGN_LEFT,
            );
            r += 1;
        }
    }
    let state_lbl = nth_packed_slice(VM_STATES, st.vm_state.min(3));
    draw_footer(api, state_lbl, b"E", if st.vm_state == VM_RUNNING { b"Stop" } else { b"Back" });
}

#[inline(never)]
fn render_editor(api: &KrxApiTable, st: &ScriptState) {
    let top = st.edit_line.saturating_sub(2);
    let len = st.src_len as usize;
    let has_sb = st.edit_lines_total > 4;
    let code_w: u8 = if has_sb { 107 } else { 110 };
    api.draw_line(14, 9, 14, 52, COLOR_FILL);

    let mut line_idx = 0u8;
    let mut pos = 0usize;
    let mut drawn = 0i16;
    while pos <= len && drawn < 4 {
        let s = pos;
        while pos < len && byte_at(&st.src, pos) != b'\n' {
            pos += 1;
        }
        let e = pos;
        if pos < len {
            pos += 1;
        }
        if line_idx >= top {
            let y = 10 + drawn * 10;
            let is_sel = line_idx == st.edit_line;
            let mut lnum = [b'0'; 2];
            let mut tens = 0u8;
            let mut rem = line_idx.saturating_add(1);
            while rem >= 10 {
                rem -= 10;
                tens += 1;
            }
            set_byte(&mut lnum, 0, b'0' + (tens % 10));
            set_byte(&mut lnum, 1, b'0' + rem);
            api.draw_text(2, y + 7, &lnum, FONT_TOMTHUMB, COLOR_FILL, ALIGN_LEFT);

            if is_sel {
                api.fill_rect(16, y, code_w, 9, COLOR_FILL);
                api.clear_corners(16, y, code_w, 9);
            }
            let fg = if is_sel { COLOR_CLEAR } else { COLOR_FILL };
            api.draw_text(
                18,
                y + 7,
                subslice(&st.src, s, e.min(s + 22)),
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
    if has_sb {
        api.draw_scrollbar(125, 9, 43, (top as u16) * 10, (st.edit_lines_total as u16) * 10, 40);
    }
    draw_footer_bar(api);
    draw_key_badge(api, 2, 55, b"*", b"New Line");
    draw_key_badge_right(api, 125, 55, b"M", b"Edit");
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
