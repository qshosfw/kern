//! P1 v2 Block 3 (`PAGE_UI`): Kern-Standard Script List & Toggle-Switch Permissions Renderer.
#![no_std]
#![no_main]

mod shared;

use kern_sdk::{
    ALIGN_CENTER, ALIGN_LEFT, ALIGN_RIGHT, COLOR_CLEAR, COLOR_FILL, FONT_MUMATRIX, FONT_TOMTHUMB,
    KrxApiTable, krx_entry, nth_packed_slice,
};
use shared::*;

const PERM_NAMES: &[u8] = b"Console\0Graphics\0Keypad\0Audio & Torch\0System & IPC\0";

#[inline(never)]
fn draw_footer(api: &KrxApiTable, left: &[u8], key: &[u8], right: &[u8]) {
    api.fill_rect(0, 53, 128, 11, COLOR_CLEAR);
    dither_rect(api, 0, 53, 128, 1, 8);
    api.draw_text(3, 61, left, FONT_TOMTHUMB, COLOR_FILL, ALIGN_LEFT);
    draw_key_badge_right(api, 125, 55, key, right);
}

#[inline(never)]
fn draw_toggle_pill(api: &KrxApiTable, x: i16, y: i16, on: bool, fg: u8, bg: u8) {
    if on {
        api.fill_rect(x, y, 13, 7, fg);
        api.clear_corners(x, y, 13, 7);
        api.fill_rect(x + 8, y + 2, 3, 3, bg);
    } else {
        api.draw_rect(x, y, 13, 7, fg);
        api.fill_rect(x + 2, y + 2, 3, 3, fg);
    }
}

#[inline(never)]
fn render_list(api: &KrxApiTable, st: &ScriptState) {
    if st.count == 0 {
        api.draw_text(64, 28, b"No Scripts", FONT_MUMATRIX, COLOR_FILL, ALIGN_CENTER);
        api.draw_text(64, 39, b"Press M to create", FONT_TOMTHUMB, COLOR_FILL, ALIGN_CENTER);
        draw_footer(api, b"Lua Runtime", b"M", b"New");
        return;
    }
    let has_sb = st.count > 3;
    let row_w: u8 = if has_sb { 119 } else { 124 };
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
            if is_sel {
                api.fill_rect(6, y + 2, 1, 5, fg);
                api.fill_rect(7, y + 3, 1, 3, fg);
                api.fill_rect(8, y + 4, 1, 1, fg);
            } else {
                api.fill_rect(7, y + 4, 2, 2, fg);
            }
            let nm = unsafe { st.names.get_unchecked(i as usize) };
            let mut nlen = cstr_len(nm);
            if nlen > 4 && byte_at(nm, nlen - 4) == b'.' {
                nlen -= 4;
            }
            api.draw_text(13, y + 7, subslice(nm, 0, nlen.min(16)), FONT_TOMTHUMB, fg, ALIGN_LEFT);
            let pm = unsafe { *st.perms.get_unchecked(i as usize) };
            if (pm & PERM_GFX) != 0 {
                api.draw_text((row_w as i16) - 3, y + 7, b"GFX", FONT_TOMTHUMB, fg, ALIGN_RIGHT);
            }
        }
        i += 1;
    }
    api.fill_rect(0, 0, 128, 8, COLOR_CLEAR);
    if has_sb {
        api.draw_scrollbar(125, 9, 43, st.cur_y.max(0) as u16, (st.count as u16) * 13, 42);
    }
    draw_footer(api, b"Hold M: Menu", b"M", b"Run");
}

#[inline(never)]
fn render_perms(api: &KrxApiTable, st: &ScriptState) {
    let mut i = 0u8;
    while i < 5 {
        let y = 10 + (i as i16) * 9;
        let is_sel = i == st.perm_sel;
        if is_sel {
            api.fill_rect(2, y - 1, 124, 9, COLOR_FILL);
            api.clear_corners(2, y - 1, 124, 9);
        }
        let fg = if is_sel { COLOR_CLEAR } else { COLOR_FILL };
        let bg = if is_sel { COLOR_FILL } else { COLOR_CLEAR };
        let on = (st.active_perms & (1u8 << i)) != 0;
        api.draw_text(6, y + 6, nth_packed_slice(PERM_NAMES, i), FONT_TOMTHUMB, fg, ALIGN_LEFT);
        draw_toggle_pill(api, 110, y, on, fg, bg);
        i += 1;
    }
    draw_footer(api, b"Permissions", b"M", b"Toggle");
}

fn page_entry(_cmd: u32, api: &KrxApiTable, arg: *const ()) -> u32 {
    if arg.is_null() {
        return 0;
    }
    let st = unsafe { &*(arg as *const ScriptState) };
    if st.view == VIEW_PERMS {
        render_perms(api, st);
    } else {
        render_list(api, st);
    }
    1
}

krx_entry!(page_entry);
