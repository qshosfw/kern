//! P1 Block 1 (`page_watch`): Spacious 13x21 Big-Digit Stopwatch with Lap Splits.
#![no_std]
#![no_main]

mod shared;

use kern_sdk::{
    ALIGN_LEFT, ALIGN_RIGHT, COLOR_CLEAR, COLOR_FILL, FONT_MUMATRIX, FONT_TOMTHUMB, KrxApiTable,
    krx_entry,
};
use shared::*;

#[inline(never)]
fn badge(api: &KrxApiTable, x: i16, y: i16, k: &[u8], l: &[u8]) {
    draw_key_badge(api, x, y, k, l);
}

#[inline(never)]
fn fmt_mmss_cc(api: &KrxApiTable, dst: &mut [u8], ms: u32) -> usize {
    let total_cs = udiv(api, ms, 10);
    let total_s = udiv(api, total_cs, 100);
    let cs = (total_cs - total_s * 100) as u8;
    let mins = udiv(api, total_s, 60).min(99) as u8;
    let secs = (total_s - (mins as u32) * 60) as u8;
    let p = push_2d(api, dst, 0, mins);
    set_byte(dst, p, b':');
    let p = push_2d(api, dst, p + 1, secs);
    set_byte(dst, p, b'.');
    push_2d(api, dst, p + 1, cs)
}

fn page_entry(_cmd: u32, api: &KrxApiTable, param: *const ()) -> u32 {
    if param.is_null() {
        return 0;
    }
    let st = unsafe { &*(param as *const State) };
    api.clear();
    let sx = st.slide_x;
    let mut buf = [0u8; 20];

    let now_ms = api.ticks_ms();
    let cur = if st.sw_running != 0 {
        st.sw_accum_ms.wrapping_add(now_ms.wrapping_sub(st.sw_start_ms))
    } else {
        st.sw_accum_ms
    };
    let total_cs = udiv(api, cur, 10);
    let total_s = udiv(api, total_cs, 100);
    let cs = (total_cs - total_s * 100) as u8;
    let mins = udiv(api, total_s, 60).min(99) as u8;
    let secs = (total_s - (mins as u32) * 60) as u8;

    draw_big_pair(api, 10 + sx, 12, mins);
    draw_big_colon(api, 43 + sx, 12, st.sw_running == 0 || cs < 60);
    draw_big_pair(api, 50 + sx, 12, secs);

    let tag: &[u8] = if st.sw_running != 0 { b"RUN" } else { b"HOLD" };
    let tw = api.measure_text(tag, FONT_TOMTHUMB) + 4;
    api.fill_rect(86 + sx, 12, tw as u8, 7, COLOR_FILL);
    api.clear_corners(86 + sx, 12, tw as u8, 7);
    api.draw_text(88 + sx, 17, tag, FONT_TOMTHUMB, COLOR_CLEAR, ALIGN_LEFT);

    set_byte(&mut buf, 0, b'.');
    let p = push_2d(api, &mut buf, 1, cs);
    api.draw_text(86 + sx, 32, subslice(&buf, 0, p), FONT_MUMATRIX, COLOR_FILL, ALIGN_LEFT);

    api.draw_line(6 + sx, 36, 121 + sx, 36, COLOR_FILL);
    if st.sw_lap_cnt > 0 {
        let mut i = 0usize;
        while i < (st.sw_lap_cnt as usize).min(2) {
            let y = 44 + (i as i16) * 7;
            set_byte(&mut buf, 0, b'L');
            set_byte(&mut buf, 1, b'1' + i as u8);
            api.draw_text(10 + sx, y, subslice(&buf, 0, 2), FONT_TOMTHUMB, COLOR_FILL, ALIGN_LEFT);
            let lp = fmt_mmss_cc(api, &mut buf, unsafe { *st.sw_laps.get_unchecked(i) });
            api.draw_text(118 + sx, y, subslice(&buf, 0, lp), FONT_TOMTHUMB, COLOR_FILL, ALIGN_RIGHT);
            i += 1;
        }
    } else {
        badge(api, 18 + sx, 42, b"0", b"Lap");
        badge(api, 72 + sx, 42, b"F", b"Reset");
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
        if st.sw_running != 0 { b"Stop" } else { b"Start" },
    );
    1
}

krx_entry!(page_entry);
