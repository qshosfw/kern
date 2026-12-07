//! P1 Block 2 (`page_cal`): Full 6-Row Monthly Gregorian Calendar Grid (Month in Status Bar).
#![no_std]
#![no_main]

mod shared;

use kern_sdk::{
    ALIGN_CENTER, COLOR_CLEAR, COLOR_FILL, FONT_TOMTHUMB, KrxApiTable, krx_entry, nth_packed_slice,
};
use shared::*;

fn page_entry(_cmd: u32, api: &KrxApiTable, param: *const ()) -> u32 {
    if param.is_null() {
        return 0;
    }
    let st = unsafe { &*(param as *const State) };
    api.clear();
    let sx = st.slide_x;

    // Weekday header (`y = 15`) + clean separator (`y = 17`)
    let mut col = 0u8;
    while col < 7 {
        let cx = 10 + sx + (col as i16) * 18;
        let wd = nth_packed_slice(b"Su\0Mo\0Tu\0We\0Th\0Fr\0Sa\0", col);
        api.draw_text(cx, 15, wd, FONT_TOMTHUMB, COLOR_FILL, ALIGN_CENTER);
        col += 1;
    }
    api.draw_line(2 + sx, 17, 125 + sx, 17, COLOR_FILL);

    // Full 6-row calendar grid (6px pitch: y = 23, 29, 35, 41, 47, 53)
    let first_wd = weekday_of(api, st.cal_year, st.cal_mon, 1);
    let dim = days_in_mon(api, st.cal_year, st.cal_mon);
    let is_cur_mon = st.cal_year == st.cur_year && st.cal_mon == st.cur_mon;

    let mut day = 1u8;
    let mut cell = first_wd;
    let mut row = 0i16;
    while day <= dim && row < 6 {
        let cx = 10 + sx + (cell as i16) * 18;
        let y = 23 + row * 6;
        let is_sel = day == st.cal_day;
        let is_today = is_cur_mon && day == st.cur_day;
        if is_sel {
            api.fill_rect(cx - 5, y - 5, 11, 6, COLOR_FILL);
            api.clear_corners(cx - 5, y - 5, 11, 6);
        } else if is_today {
            api.draw_rect(cx - 5, y - 5, 11, 6, COLOR_FILL);
        }
        let mut db = [0u8; 2];
        let dn = if day >= 10 {
            push_2d(api, &mut db, 0, day)
        } else {
            set_byte(&mut db, 0, b'0' + day);
            1
        };
        api.draw_text(
            cx,
            y,
            subslice(&db, 0, dn),
            FONT_TOMTHUMB,
            if is_sel { COLOR_CLEAR } else { COLOR_FILL },
            ALIGN_CENTER,
        );
        day += 1;
        cell += 1;
        if cell >= 7 {
            cell = 0;
            row += 1;
        }
    }

    api.fill_rect(0, 0, 128, 9, COLOR_CLEAR);
    api.fill_rect(0, 54, 128, 10, COLOR_CLEAR);
    api.draw_line(0, 54, 127, 54, COLOR_FILL);
    draw_key_badge(api, 2, 56, b"*", b"Tab");
    draw_tab_dots(api, st);
    draw_key_badge_right(api, 126, 56, b"0", b"Today");
    1
}

krx_entry!(page_entry);
