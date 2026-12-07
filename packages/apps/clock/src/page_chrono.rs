//! P1 Block 1 (`page_chrono`): Precision Stopwatch (with Laps) & Animated Countdown Timer.
#![no_std]
#![no_main]

mod shared;

use kern_sdk::{
    ALIGN_CENTER, ALIGN_LEFT, ALIGN_RIGHT, COLOR_CLEAR, COLOR_FILL, FONT_MUMATRIX, FONT_TOMTHUMB,
    KrxApiTable, krx_entry,
};
use shared::*;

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

fn page_entry(cmd: u32, api: &KrxApiTable, param: *const ()) -> u32 {
    if param.is_null() {
        return 0;
    }
    let st = unsafe { &*(param as *const State) };
    api.clear();
    let sx = st.slide_x;
    let mut buf = [0u8; 20];

    if cmd == 0 {
        // Stopwatch
        let now_ms = api.ticks_ms();
        let cur = if st.sw_running != 0 {
            st.sw_accum_ms.wrapping_add(now_ms.wrapping_sub(st.sw_start_ms))
        } else {
            st.sw_accum_ms
        };
        let p = fmt_mmss_cc(api, &mut buf, cur);
        api.draw_text(64 + sx, 30, subslice(&buf, 0, p), FONT_MUMATRIX, COLOR_FILL, ALIGN_CENTER);

        // Lap list (up to 3 recent laps)
        let mut i = 0usize;
        while i < (st.sw_lap_cnt as usize).min(3) {
            let y = 39 + (i as i16) * 7;
            set_byte(&mut buf, 0, b'L');
            set_byte(&mut buf, 1, b'1' + i as u8);
            api.draw_text(10 + sx, y, subslice(&buf, 0, 2), FONT_TOMTHUMB, COLOR_FILL, ALIGN_LEFT);
            let lap_ms = unsafe { *st.sw_laps.get_unchecked(i) };
            let lp = fmt_mmss_cc(api, &mut buf, lap_ms);
            api.draw_text(118 + sx, y, subslice(&buf, 0, lp), FONT_TOMTHUMB, COLOR_FILL, ALIGN_RIGHT);
            i += 1;
        }
        if st.sw_lap_cnt == 0 {
            api.draw_text(
                64 + sx,
                44,
                if st.sw_running != 0 { b"Press 0 for Lap" } else { b"F Reset  0 Lap" },
                FONT_TOMTHUMB,
                COLOR_FILL,
                ALIGN_CENTER,
            );
        }

        draw_tabs(api, st);
        api.fill_rect(0, 54, 128, 10, COLOR_CLEAR);
        api.draw_line(0, 54, 127, 54, COLOR_FILL);
        draw_key_badge(api, 2, 56, b"*", b"Tab");
        draw_key_badge(api, 34, 56, b"0", b"Lap");
        draw_key_badge_right(
            api,
            126,
            56,
            b"M",
            if st.sw_running != 0 { b"Stop" } else { b"Start" },
        );
    } else {
        // Countdown Timer
        let rem_s = udiv(api, st.tm_rem_ms + 999, 1000);
        let mins = udiv(api, rem_s, 60).min(99) as u8;
        let secs = (rem_s - (mins as u32) * 60) as u8;
        let p = push_2d(api, &mut buf, 0, mins);
        set_byte(&mut buf, p, b':');
        let p = push_2d(api, &mut buf, p + 1, secs);
        api.draw_text(64 + sx, 31, subslice(&buf, 0, p), FONT_MUMATRIX, COLOR_FILL, ALIGN_CENTER);

        // Animated proportional countdown progress bar
        api.draw_rect(10 + sx, 36, 108, 6, COLOR_FILL);
        api.clear_corners(10 + sx, 36, 108, 6);
        let fill = udiv(api, (st.tm_rem_ms >> 4) * 104, (st.tm_total_ms >> 4).max(1)).min(104) as u8;
        if fill > 0 {
            api.fill_rect(12 + sx, 38, fill, 2, COLOR_FILL);
        }

        api.draw_text(
            64 + sx,
            50,
            if st.tm_done != 0 {
                b"Time Up!"
            } else if st.tm_running != 0 {
                b"Counting Down..."
            } else {
                b"Up/Dn Adjust  F Reset"
            },
            FONT_TOMTHUMB,
            COLOR_FILL,
            ALIGN_CENTER,
        );

        draw_tabs(api, st);
        api.fill_rect(0, 54, 128, 10, COLOR_CLEAR);
        api.draw_line(0, 54, 127, 54, COLOR_FILL);
        draw_key_badge(api, 2, 56, b"*", b"Tab");
        draw_key_badge(api, 34, 56, b"F", b"Rst");
        draw_key_badge_right(
            api,
            126,
            56,
            b"M",
            if st.tm_running != 0 { b"Pause" } else { b"Start" },
        );
    }
    1
}

krx_entry!(page_entry);
