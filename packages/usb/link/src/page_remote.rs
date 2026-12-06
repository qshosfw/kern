//! P1 v2 Block 2 (`PAGE_REMOTE`): Live Remote Screen Viewport & Peer Control UI.
#![no_std]
#![no_main]

mod shared;

use kern_sdk::{
    ALIGN_CENTER, ALIGN_LEFT, COLOR_CLEAR, COLOR_FILL, FONT_TOMTHUMB, KrxApiTable, krx_entry,
    nth_packed_slice,
};
use shared::*;

#[inline(never)]
fn render_remote(api: &KrxApiTable, st: &mut LinkState) {
    const TABS: &[u8] = b"INFO\0CHAT\0SYNC\0REM\0";
    let mut i = 0u8;
    while i < 4 {
        let x = 2 + (i as i16) * 31;
        let sel = i == TAB_REMOTE;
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
    // Live peer screen viewport (64x32 centered at x=32, y=20)
    api.draw_rect(31, 19, 66, 33, COLOR_FILL);
    if st.remote_rows > 0 {
        let mut r = 0usize;
        while r < 32 {
            let mut b_i = 0usize;
            while b_i < 8 {
                let bits = byte_at(&st.remote_fb, r * 8 + b_i);
                if bits != 0 {
                    let mut bit = 0usize;
                    while bit < 8 {
                        if (bits & (1u8 << bit)) != 0 {
                            api.fill_rect(32 + (b_i * 8 + bit) as i16, 20 + r as i16, 1, 1, COLOR_FILL);
                        }
                        bit += 1;
                    }
                }
                b_i += 1;
            }
            r += 1;
        }
    } else {
        api.draw_text(64, 34, b"LIVE REMOTE", FONT_TOMTHUMB, COLOR_FILL, ALIGN_CENTER);
        api.draw_text(64, 43, b"Keys->Peer Radio", FONT_TOMTHUMB, COLOR_FILL, ALIGN_CENTER);
    }
    api.fill_rect(0, 53, 128, 11, COLOR_CLEAR);
    api.draw_line(0, 53, 128, 53, COLOR_FILL);
    api.draw_text(4, 61, b"Keys:Remote *:Tab", FONT_TOMTHUMB, COLOR_FILL, ALIGN_LEFT);
    draw_key_badge_right(api, 125, 55, b"EXIT", b"Back");
}

fn page_entry(_cmd: u32, api: &KrxApiTable, arg: *const ()) -> u32 {
    if arg.is_null() {
        return 0;
    }
    let st = unsafe { &mut *(arg as *mut LinkState) };
    render_remote(api, st);
    1
}

krx_entry!(page_entry);
