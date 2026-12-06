//! P1 v2 Block 3 (`PAGE_UI`): List, Console, Line Editor & Permission Inspector Renderer.
#![no_std]
#![no_main]

mod shared;

use kern_sdk::{
    ALIGN_CENTER, ALIGN_LEFT, ALIGN_RIGHT, COLOR_CLEAR, COLOR_FILL, FONT_MUMATRIX, FONT_TOMTHUMB,
    KrxApiTable, krx_entry, nth_packed_slice,
};
use shared::*;

const PERM_NAMES: &[u8] =
    b"Console Output\0Graphics Canvas\0Keypad Input\0Audio & Torch\0System & Radio\0";
const VM_STATES: &[u8] = b"Idle\0Running...\0Finished\0Error\0";

#[inline(never)]
fn draw_footer(api: &KrxApiTable, left: &[u8], key: &[u8], right: &[u8]) {
    api.fill_rect(0, 53, 128, 11, COLOR_CLEAR);
    dither_rect(api, 0, 53, 128, 1, 8);
    api.draw_text(3, 61, left, FONT_TOMTHUMB, COLOR_FILL, ALIGN_LEFT);
    draw_key_badge_right(api, 125, 55, key, right);
}

#[inline(never)]
fn render_list(api: &KrxApiTable, st: &ScriptState) {
    if st.count == 0 {
        api.draw_text(64, 30, b"No scripts yet", FONT_MUMATRIX, COLOR_FILL, ALIGN_CENTER);
        draw_key_badge_right(api, 125, 55, b"M", b"New");
        return;
    }
    let has_sb = st.count > 3;
    let row_w: u8 = if has_sb { 120 } else { 124 };
    let mut i = 0u8;
    while i < st.count {
        let y = 10 + (i as i16) * 13 - st.cur_y;
        if y + 12 > 8 && y < 53 {
            let is_sel = i == st.sel;
            if is_sel {
                api.fill_rect(2, y - 1, row_w, 12, COLOR_FILL);
                api.clear_corners(2, y - 1, row_w, 12);
            }
            let fg = if is_sel { COLOR_CLEAR } else { COLOR_FILL };
            api.draw_text(5, y + 7, b">", FONT_TOMTHUMB, fg, ALIGN_LEFT);
            let nm = unsafe { st.names.get_unchecked(i as usize) };
            api.draw_text(11, y + 7, subslice(nm, 0, cstr_len(nm).min(16)), FONT_TOMTHUMB, fg, ALIGN_LEFT);
            let pm = unsafe { *st.perms.get_unchecked(i as usize) };
            let tag: &[u8] = if (pm & PERM_GFX) != 0 { b"GFX" } else { b"LUA" };
            api.draw_text((row_w as i16) - 2, y + 7, tag, FONT_TOMTHUMB, fg, ALIGN_RIGHT);
        }
        i += 1;
    }
    api.fill_rect(0, 0, 128, 8, COLOR_CLEAR);
    if has_sb {
        api.draw_scrollbar(125, 9, 43, st.cur_y.max(0) as u16, (st.count as u16) * 13, 42);
    }
    draw_footer(api, b"Hold M: Opts", b"M", b"Run");
}

#[inline(never)]
fn render_console(api: &KrxApiTable, st: &ScriptState) {
    if st.vm_state == VM_ERR && st.con_count == 0 {
        api.draw_text(64, 30, b"Lua Compile/VM Error", FONT_TOMTHUMB, COLOR_FILL, ALIGN_CENTER);
    } else {
        let mut r = 0usize;
        let cnt = (st.con_count as usize).min(MAX_CON_LINES);
        while r < cnt {
            let line = unsafe { st.con_lines.get_unchecked(r) };
            let len = cstr_len(line);
            api.draw_text(4, 15 + (r as i16) * 6, subslice(line, 0, len), FONT_TOMTHUMB, COLOR_FILL, ALIGN_LEFT);
            r += 1;
        }
    }
    draw_footer(api, nth_packed_slice(VM_STATES, st.vm_state.min(3)), b"E", b"Stop");
}

#[inline(never)]
fn render_editor(api: &KrxApiTable, st: &ScriptState) {
    let top = st.edit_line.saturating_sub(2);
    let len = st.src_len as usize;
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
            if is_sel {
                api.fill_rect(1, y - 1, 126, 9, COLOR_FILL);
            }
            let fg = if is_sel { COLOR_CLEAR } else { COLOR_FILL };
            api.draw_text(3, y + 6, subslice(&st.src, s, e.min(s + 26)), FONT_TOMTHUMB, fg, ALIGN_LEFT);
            drawn += 1;
        }
        line_idx = line_idx.saturating_add(1);
        if pos >= len && e == len {
            break;
        }
    }
    draw_footer(api, b"*:Add Line", b"M", b"Edit");
}

#[inline(never)]
fn render_perms(api: &KrxApiTable, st: &ScriptState) {
    let mut i = 0u8;
    while i < 5 {
        let y = 10 + (i as i16) * 9;
        let is_sel = i == st.perm_sel;
        if is_sel {
            api.fill_rect(2, y - 1, 124, 9, COLOR_FILL);
        }
        let fg = if is_sel { COLOR_CLEAR } else { COLOR_FILL };
        let on = (st.active_perms & (1u8 << i)) != 0;
        let lbl = nth_packed_slice(PERM_NAMES, i);
        api.draw_text(5, y + 6, lbl, FONT_TOMTHUMB, fg, ALIGN_LEFT);
        api.draw_text(123, y + 6, if on { b"ON" } else { b"OFF" }, FONT_TOMTHUMB, fg, ALIGN_RIGHT);
        i += 1;
    }
    draw_footer(api, b"Sandbox Caps", b"M", b"Toggle");
}

fn page_entry(_cmd: u32, api: &KrxApiTable, arg: *const ()) -> u32 {
    if arg.is_null() {
        return 0;
    }
    let st = unsafe { &*(arg as *const ScriptState) };
    match st.view {
        VIEW_LIST => render_list(api, st),
        VIEW_RUN => {
            if st.gfx_mode == 0 {
                render_console(api, st);
            }
        }
        VIEW_EDIT => render_editor(api, st),
        VIEW_PERMS => render_perms(api, st),
        _ => {}
    }
    1
}

krx_entry!(page_entry);
