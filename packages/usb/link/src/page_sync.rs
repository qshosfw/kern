//! P1 v2 Block 1 (`PAGE_SYNC`): Bidirectional KernFS File & Profile Sync UI.
#![no_std]
#![no_main]

mod shared;

use kern_sdk::{
    ALIGN_CENTER, ALIGN_LEFT, ALIGN_RIGHT, COLOR_CLEAR, COLOR_FILL, FONT_TOMTHUMB, KrxApiTable,
    krx_entry, nth_packed_slice,
};
use shared::*;

const SYNC_ITEMS: &[u8] =
    b"Push Channels\0Push Contacts\0Push Zones\0Push Display Cfg\0Push Audio Cfg\0Push Macros\0";

#[inline(never)]
fn render_sync(api: &KrxApiTable, st: &mut LinkState) {
    const TABS: &[u8] = b"INFO\0CHAT\0SYNC\0REM\0";
    let mut i = 0u8;
    while i < 4 {
        let x = 2 + (i as i16) * 31;
        let sel = i == TAB_SYNC;
        if sel {
            api.fill_rect(x, 9, 29, 9, COLOR_FILL);
        } else {
            api.draw_rect(x, 9, 29, 9, COLOR_FILL);
        }
        api.draw_text(
            x + 14,
            16,
            nth_packed_slice(TABS, i),
            FONT_TOMTHUMB,
            if sel { COLOR_CLEAR } else { COLOR_FILL },
            ALIGN_CENTER,
        );
        i += 1;
    }
    let start = st.sel.saturating_sub(1).min(3);
    let mut row = 0u8;
    while row < 3 {
        let idx = start + row;
        if idx >= 6 {
            break;
        }
        let y = 21 + (row as i16) * 10;
        let is_sel = idx == st.sel;
        if is_sel {
            api.fill_rect(2, y - 1, 124, 9, COLOR_FILL);
        }
        let fg = if is_sel { COLOR_CLEAR } else { COLOR_FILL };
        api.draw_text(5, y + 6, nth_packed_slice(SYNC_ITEMS, idx), FONT_TOMTHUMB, fg, ALIGN_LEFT);
        if is_sel {
            api.draw_text(122, y + 6, b"PUSH", FONT_TOMTHUMB, fg, ALIGN_RIGHT);
        }
        row += 1;
    }
    api.fill_rect(0, 53, 128, 11, COLOR_CLEAR);
    api.draw_line(0, 53, 128, 53, COLOR_FILL);
    let p = copy_bytes(&mut st.fmt, 0, b"Xfer:");
    let p = push_u16_dec(&mut st.fmt, p, st.bytes_kb, 1);
    let p = copy_bytes(&mut st.fmt, p, b"B");
    api.draw_text(4, 61, subslice(&st.fmt, 0, p), FONT_TOMTHUMB, COLOR_FILL, ALIGN_LEFT);
    draw_key_badge_right(api, 125, 55, b"M", b"Sync");
}

fn page_entry(_cmd: u32, api: &KrxApiTable, arg: *const ()) -> u32 {
    if arg.is_null() {
        return 0;
    }
    let st = unsafe { &mut *(arg as *mut LinkState) };
    render_sync(api, st);
    1
}

krx_entry!(page_entry);
