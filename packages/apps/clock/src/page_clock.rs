//! P1 Block 0 (`page_clock`): Live Digital Clock, Animated Sub-Second Bar & Set Time UI.
#![no_std]
#![no_main]

mod shared;

use kern_sdk::{
    ALIGN_CENTER, ALIGN_LEFT, ALIGN_RIGHT, COLOR_CLEAR, COLOR_FILL, FONT_MUMATRIX, FONT_TOMTHUMB,
    KrxApiTable, krx_entry, nth_packed_slice,
};
use shared::*;

fn page_entry(_cmd: u32, api: &KrxApiTable, param: *const ()) -> u32 {
    if param.is_null() {
        return 0;
    }
    let st = unsafe { &*(param as *const State) };
    api.clear();
    let sx = st.slide_x;

    // Large HH:MM:SS readout
    let mut buf = [0u8; 24];
    let p = push_2d(api, &mut buf, 0, st.cur_hr);
    set_byte(&mut buf, p, b':');
    let p = push_2d(api, &mut buf, p + 1, st.cur_min);
    set_byte(&mut buf, p, b':');
    let p = push_2d(api, &mut buf, p + 1, st.cur_sec);
    api.draw_text(64 + sx, 31, subslice(&buf, 0, p), FONT_MUMATRIX, COLOR_FILL, ALIGN_CENTER);

    // Smooth animated sub-second sweep bar (0..104 px across 1000 ms)
    api.draw_rect(12 + sx, 35, 104, 4, COLOR_FILL);
    let sw = udiv(api, (st.cur_ms as u32) * 102, 1000).min(102) as u8;
    if sw > 0 {
        api.fill_rect(13 + sx, 36, sw, 2, COLOR_FILL);
    }

    // Date + Weekday + Source badge
    let wd = nth_packed_slice(WEEKDAYS, st.cur_wday.min(6));
    let p = copy_bytes(&mut buf, 0, wd);
    set_byte(&mut buf, p, b' ');
    let p = push_u16_dec(&mut buf, p + 1, st.cur_year, 4);
    set_byte(&mut buf, p, b'-');
    let p = push_2d(api, &mut buf, p + 1, st.cur_mon);
    set_byte(&mut buf, p, b'-');
    let p = push_2d(api, &mut buf, p + 1, st.cur_day);
    api.draw_text(6 + sx, 49, subslice(&buf, 0, p), FONT_TOMTHUMB, COLOR_FILL, ALIGN_LEFT);

    let src_lbl: &[u8] = if st.edit_mode != 0 {
        nth_packed_slice(b"SET HR\0SET MIN\0SET YR\0SET MON\0SET DAY\0", st.edit_field.min(4))
    } else if st.time_src != 0 {
        b"SET"
    } else {
        b"RTC"
    };
    let bw = api.measure_text(src_lbl, FONT_TOMTHUMB) + 4;
    let bx = 122 + sx - bw;
    api.fill_rect(bx, 43, bw as u8, 7, COLOR_FILL);
    api.clear_corners(bx, 43, bw as u8, 7);
    api.draw_text(120 + sx, 49, src_lbl, FONT_TOMTHUMB, COLOR_CLEAR, ALIGN_RIGHT);

    draw_tabs(api, st);
    api.fill_rect(0, 54, 128, 10, COLOR_CLEAR);
    api.draw_line(0, 54, 127, 54, COLOR_FILL);
    draw_key_badge(api, 2, 56, b"*", b"Tab");
    draw_key_badge_right(
        api,
        126,
        56,
        b"M",
        if st.edit_mode != 0 { b"Next" } else { b"Set" },
    );
    1
}

krx_entry!(page_entry);
