//! P1 Block 3 (`page_insp`): Bitfield Inspector & Animated Slide-Up Data Inspector Sheet.
#![no_std]
#![no_main]

mod shared;

use kern_sdk::{
    ALIGN_LEFT, ALIGN_RIGHT, COLOR_CLEAR, COLOR_FILL, FONT_TOMTHUMB, KrxApiTable, krx_entry,
};
use shared::*;

#[inline(never)]
fn txt(api: &KrxApiTable, x: i16, y: i16, s: &[u8], col: u8, align: i16) {
    api.draw_text(x, y, s, FONT_TOMTHUMB, col, align);
}

#[inline(never)]
fn badge_r(api: &KrxApiTable, rx: i16, y: i16, k: &[u8], l: &[u8]) {
    draw_key_badge_right(api, rx, y, k, l);
}

fn draw_inspector_sheet(api: &KrxApiTable, st: &State, cur_in_page: usize, line: &mut [u8; 32]) {
    let iy = st.insp_y;
    if iy >= 64 {
        return;
    }
    api.fill_rect(0, iy, 128, (64 - iy) as u8, COLOR_CLEAR);
    api.draw_line(1, iy, 126, iy, COLOR_FILL);

    let i = cur_in_page.min(252);
    let b0 = byte_at(&st.page, i);
    let u16v = (b0 as u16) | ((byte_at(&st.page, i + 1) as u16) << 8);
    let p = copy_bytes(line, 0, b"u8:");
    let p = push_u16_dec(line, p, b0 as u16, 1);
    let p = copy_bytes(line, p, b" u16:");
    let p = push_u16_dec(line, p, u16v, 1);
    txt(api, 3, iy + 8, subslice(line, 0, p), COLOR_FILL, ALIGN_LEFT);

    if st.mark_active != 0 {
        let span = st.cursor.abs_diff(st.mark_off) + 1;
        let p = copy_bytes(line, 0, b"SEL:");
        let p = push_u16_dec(line, p, span.min(65535) as u16, 1);
        txt(api, 125, iy + 8, subslice(line, 0, p), COLOR_FILL, ALIGN_RIGHT);
    } else {
        let p = copy_bytes(line, 0, b"0x");
        let p = push_hex16(line, p, st.cursor as u16);
        let p = copy_bytes(line, p, b"/");
        let p = push_hex16(line, p, st.file_size as u16);
        txt(api, 125, iy + 8, subslice(line, 0, p), COLOR_FILL, ALIGN_RIGHT);
    }

    let mut p = copy_bytes(line, 0, b"u32:");
    let mut k = 4usize;
    while k > 0 {
        k -= 1;
        p = push_hex8(line, p, byte_at(&st.page, i + k));
    }
    txt(api, 3, iy + 16, subslice(line, 0, p), COLOR_FILL, ALIGN_LEFT);
    badge_r(api, 126, iy + 11, b"M", b"Hide");
}

fn page_entry(cmd: u32, api: &KrxApiTable, param: *const ()) -> u32 {
    if param.is_null() {
        return 0;
    }
    let st = unsafe { &*(param as *const State) };
    let cur_in_page = (st.cursor - st.page_base) as usize;
    let mut line = [0u8; 32];

    if cmd == 1 {
        api.clear();
        let sx = st.slide_x;
        let b = byte_at(&st.page, cur_in_page.min(255));
        let p = copy_bytes(&mut line, 0, b"0x");
        let p = push_hex16(&mut line, p, st.cursor as u16);
        let p = copy_bytes(&mut line, p, b"  HEX 0x");
        let p = push_hex8(&mut line, p, b);
        let p = copy_bytes(&mut line, p, b"  DEC ");
        let p = push_u16_dec(&mut line, p, b as u16, 1);
        txt(api, 4 + sx, 16, subslice(&line, 0, p), COLOR_FILL, ALIGN_LEFT);
        api.draw_line(2 + sx, 18, 125 + sx, 18, COLOR_FILL);

        let mut bit = 0u8;
        while bit < 8 {
            let bx = 4 + sx + (bit as i16) * 15;
            let on = (b & (1u8 << (7 - bit))) != 0;
            let fh = unsafe { *st.bit_h.get_unchecked(bit as usize) }.clamp(0, 14) as u8;
            api.draw_rect(bx, 22, 13, 14, COLOR_FILL);
            if fh > 0 {
                api.fill_rect(bx, 36 - fh as i16, 13, fh, COLOR_FILL);
            }
            api.clear_corners(bx, 22, 13, 14);
            txt(
                api,
                bx + 5,
                31,
                if on { b"1" } else { b"0" },
                if fh >= 7 { COLOR_CLEAR } else { COLOR_FILL },
                ALIGN_LEFT,
            );
            bit += 1;
        }
        txt(api, 4 + sx, 44, b"b7 b6 b5 b4 b3 b2 b1 b0", COLOR_FILL, ALIGN_LEFT);

        api.fill_rect(0, 0, 128, 9, COLOR_CLEAR);
        api.fill_rect(0, 54, 128, 10, COLOR_CLEAR);
        api.draw_line(0, 54, 127, 54, COLOR_FILL);
        draw_key_badge(api, 2, 56, b"*", b"Split");
        badge_r(api, 126, 56, b"M", b"Inspect");
    }

    draw_inspector_sheet(api, st, cur_in_page, &mut line);
    1
}

krx_entry!(page_entry);
