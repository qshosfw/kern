//! P1 Block 2 (`page_cal`): Interactive Monthly Gregorian Calendar Grid.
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

    // Month + Year header (`< Dec 2026 >`)
    let mut hdr = [0u8; 16];
    let p = copy_bytes(&mut hdr, 0, b"< ");
    let p = copy_bytes(&mut hdr, p, nth_packed_slice(MONTHS, st.cal_mon.saturating_sub(1).min(11)));
    set_byte(&mut hdr, p, b' ');
    let p = push_u16_dec(&mut hdr, p + 1, st.cal_year, 4);
    let p = copy_bytes(&mut hdr, p, b" >");
    api.draw_text(64 + sx, 24, subslice(&hdr, 0, p), FONT_TOMTHUMB, COLOR_FILL, ALIGN_CENTER);

    // Weekday column header
    let mut col = 0u8;
    while col < 7 {
        let cx = 11 + sx + (col as i16) * 17;
        let wd = nth_packed_slice(b"Su\0Mo\0Tu\0We\0Th\0Fr\0Sa\0", col);
        api.draw_text(cx, 30, wd, FONT_TOMTHUMB, COLOR_FILL, ALIGN_CENTER);
        col += 1;
    }

    // Calendar days (up to 6 rows; 5px row pitch fits cleanly in y = 31..53)
    let first_wd = weekday_of(api, st.cal_year, st.cal_mon, 1);
    let dim = days_in_mon(api, st.cal_year, st.cal_mon);
    let is_cur_mon = st.cal_year == st.cur_year && st.cal_mon == st.cur_mon;

    let mut day = 1u8;
    let mut cell = first_wd;
    let mut row = 0i16;
    while day <= dim && row < 5 {
        let cx = 11 + sx + (cell as i16) * 17;
        let y = 36 + row * 5;
        let today = is_cur_mon && day == st.cur_day;
        if today {
            api.fill_rect(cx - 5, y - 5, 11, 6, COLOR_FILL);
            api.clear_corners(cx - 5, y - 5, 11, 6);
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
            if today { COLOR_CLEAR } else { COLOR_FILL },
            ALIGN_CENTER,
        );
        day += 1;
        cell += 1;
        if cell >= 7 {
            cell = 0;
            row += 1;
        }
    }

    draw_tabs(api, st);
    api.fill_rect(0, 54, 128, 10, COLOR_CLEAR);
    api.draw_line(0, 54, 127, 54, COLOR_FILL);
    draw_key_badge(api, 2, 56, b"*", b"Tab");
    draw_key_badge_right(api, 126, 56, b"0", b"Today");
    1
}

krx_entry!(page_entry);
