//! P1 Block 2 (`page_timer`): Spacious 13x21 Big-Digit Animated Countdown Timer.
#![no_std]
#![no_main]

mod shared;

use kern_sdk::{
    ALIGN_CENTER, COLOR_CLEAR, COLOR_FILL, FONT_TOMTHUMB, KrxApiTable, krx_entry,
};
use shared::*;

#[inline(never)]
fn badge(api: &KrxApiTable, x: i16, y: i16, k: &[u8], l: &[u8]) {
    draw_key_badge(api, x, y, k, l);
}

fn page_entry(_cmd: u32, api: &KrxApiTable, param: *const ()) -> u32 {
    if param.is_null() {
        return 0;
    }
    let st = unsafe { &*(param as *const State) };
    api.clear();
    let sx = st.slide_x;

    let rem_s = udiv(api, st.tm_rem_ms + 999, 1000);
    let mins = udiv(api, rem_s, 60).min(99) as u8;
    let secs = (rem_s - (mins as u32) * 60) as u8;
    let sub = (st.tm_rem_ms & 0x3FF) as u16;

    draw_big_pair(api, 38 + sx, 14, mins);
    draw_big_colon(api, 63 + sx, 14, st.tm_running == 0 || sub > 380);
    draw_big_pair(api, 68 + sx, 14, secs);

    api.draw_rect(10 + sx, 37, 108, 6, COLOR_FILL);
    api.clear_corners(10 + sx, 37, 108, 6);
    let fill =
        udiv(api, (st.tm_rem_ms >> 4) * 104, (st.tm_total_ms >> 4).max(1)).min(104) as u8;
    if fill > 0 {
        api.fill_rect(12 + sx, 39, fill, 2, COLOR_FILL);
    }

    if st.tm_done != 0 {
        api.fill_rect(38 + sx, 45, 52, 8, COLOR_FILL);
        api.clear_corners(38 + sx, 45, 52, 8);
        api.draw_text(64 + sx, 51, b"TIME UP!", FONT_TOMTHUMB, COLOR_CLEAR, ALIGN_CENTER);
    } else if st.tm_running != 0 {
        api.draw_text(64 + sx, 51, b"Counting Down", FONT_TOMTHUMB, COLOR_FILL, ALIGN_CENTER);
    } else {
        badge(api, 14 + sx, 45, b"U/D", b"Adjust");
        badge(api, 74 + sx, 45, b"F", b"Reset");
    }

    api.fill_rect(0, 0, 128, 9, COLOR_CLEAR);
    api.fill_rect(0, 54, 128, 10, COLOR_CLEAR);
    api.draw_line(0, 54, 127, 54, COLOR_FILL);
    badge(api, 2, 56, b"*", b"Tab");
    draw_tab_dots(api, st);
    draw_key_badge_right(
        api,
        126,
        56,
        b"M",
        if st.tm_running != 0 { b"Pause" } else { b"Start" },
    );
    1
}

krx_entry!(page_entry);
