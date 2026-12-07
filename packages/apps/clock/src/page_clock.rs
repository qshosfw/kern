//! P1 Block 0 (`page_clock`): Spacious 13x21 Big-Digit Clock, Animated Sub-Sec Bar & Set UI.
#![no_std]
#![no_main]

mod shared;

use kern_sdk::{
    ALIGN_CENTER, ALIGN_LEFT, COLOR_CLEAR, COLOR_FILL, FONT_MUMATRIX, FONT_TOMTHUMB, KrxApiTable,
    krx_entry, nth_packed_slice,
};
use shared::*;

fn page_entry(_cmd: u32, api: &KrxApiTable, param: *const ()) -> u32 {
    if param.is_null() {
        return 0;
    }
    let st = unsafe { &*(param as *const State) };
    api.clear();
    let sx = st.slide_x;

    // Hero 13x21 big digits: HH : MM
    draw_big_pair(api, 12 + sx, 12, st.cur_hr);
    let colon_on = st.edit_mode != 0 || st.cur_ms < 620;
    draw_big_colon(api, 45 + sx, 12, colon_on);
    draw_big_pair(api, 52 + sx, 12, st.cur_min);

    // Active edit field underline on HH or MM
    if st.edit_mode != 0 && st.edit_field <= 1 {
        let ux = if st.edit_field == 0 { 12 } else { 52 };
        api.fill_rect(ux + sx, 34, 29, 2, COLOR_FILL);
    }

    // Right column: source/field pill + :SS readout
    let tag: &[u8] = if st.edit_mode != 0 {
        nth_packed_slice(b"HOUR\0MIN\0YEAR\0MON\0DAY\0", st.edit_field.min(4))
    } else if st.time_src != 0 {
        b"SET"
    } else {
        b"RTC"
    };
    let tw = api.measure_text(tag, FONT_TOMTHUMB) + 4;
    api.fill_rect(88 + sx, 12, tw as u8, 7, COLOR_FILL);
    api.clear_corners(88 + sx, 12, tw as u8, 7);
    api.draw_text(90 + sx, 17, tag, FONT_TOMTHUMB, COLOR_CLEAR, ALIGN_LEFT);

    let mut buf = [0u8; 24];
    set_byte(&mut buf, 0, b':');
    let p = push_2d(api, &mut buf, 1, st.cur_sec);
    api.draw_text(88 + sx, 32, subslice(&buf, 0, p), FONT_MUMATRIX, COLOR_FILL, ALIGN_LEFT);

    // Smooth animated sub-second sweep bar (y = 38..41)
    api.draw_rect(12 + sx, 38, 104, 3, COLOR_FILL);
    let sw = udiv(api, (st.cur_ms as u32) * 102, 1000).min(102) as u8;
    if sw > 0 {
        api.fill_rect(13 + sx, 39, sw, 1, COLOR_FILL);
    }

    // Spacious date line: `Mon  Dec 07, 2026`
    let p = copy_bytes(&mut buf, 0, nth_packed_slice(WEEKDAYS, st.cur_wday.min(6)));
    let p = copy_bytes(&mut buf, p, b"  ");
    let p = copy_bytes(&mut buf, p, nth_packed_slice(MONTHS, st.cur_mon.saturating_sub(1).min(11)));
    set_byte(&mut buf, p, b' ');
    let p = push_2d(api, &mut buf, p + 1, st.cur_day);
    let p = copy_bytes(&mut buf, p, b", ");
    let p = push_u16_dec(&mut buf, p, st.cur_year, 4);
    api.draw_text(64 + sx, 50, subslice(&buf, 0, p), FONT_TOMTHUMB, COLOR_FILL, ALIGN_CENTER);

    // Clean top clip & footer with animated 4-dot tab indicator
    api.fill_rect(0, 0, 128, 9, COLOR_CLEAR);
    api.fill_rect(0, 54, 128, 10, COLOR_CLEAR);
    api.draw_line(0, 54, 127, 54, COLOR_FILL);
    draw_key_badge(api, 2, 56, b"*", b"Tab");
    draw_tab_dots(api, st);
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
