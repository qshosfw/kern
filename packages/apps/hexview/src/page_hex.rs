//! P1 Block 2 (`page_hex`): Split Hex+ASCII, Dense Hex, Bitfield & Data Inspector for `hexview.krx`.
#![no_std]
#![no_main]

mod shared;

use kern_sdk::{
    ALIGN_LEFT, ALIGN_RIGHT, COLOR_CLEAR, COLOR_FILL, FONT_TOMTHUMB, KrxApiTable, Op, krx_entry,
    nth_packed_slice,
};
use shared::*;

#[inline(never)]
fn txt(api: &KrxApiTable, x: i16, y: i16, s: &[u8], col: u8, align: i16) {
    api.draw_text(x, y, s, FONT_TOMTHUMB, col, align);
}

fn page_entry(_cmd: u32, api: &KrxApiTable, param: *const ()) -> u32 {
    if param.is_null() {
        return 0;
    }
    let st = unsafe { &*(param as *const State) };
    api.clear();

    let mut line = [0u8; 32];
    let cur_in_page = (st.cursor - st.page_base) as usize;
    let vis_rows: usize = if st.inspector != 0 { 5 } else { 6 };

    if st.mode == 2 {
        let b = byte_at(&st.page, cur_in_page.min(255));
        let p = copy_bytes(&mut line, 0, b"OFF 0x");
        let p = push_hex16(&mut line, p, st.cursor as u16);
        let p = copy_bytes(&mut line, p, b"  VAL 0x");
        let p = push_hex8(&mut line, p, b);
        txt(api, 4, 17, subslice(&line, 0, p), COLOR_FILL, ALIGN_LEFT);
        let mut bit = 0u8;
        while bit < 8 {
            let bx = 4 + (bit as i16) * 15;
            let on = (b & (1u8 << (7 - bit))) != 0;
            if on {
                api.fill_rect(bx, 24, 13, 13, COLOR_FILL);
                api.clear_corners(bx, 24, 13, 13);
            } else {
                api.draw_rect(bx, 24, 13, 13, COLOR_FILL);
            }
            txt(api, bx + 5, 33, if on { b"1" } else { b"0" }, if on { COLOR_CLEAR } else { COLOR_FILL }, ALIGN_LEFT);
            bit += 1;
        }
        txt(api, 4, 46, b"b7 b6 b5 b4 b3 b2 b1 b0", COLOR_FILL, ALIGN_LEFT);
    } else {
        let col_shift: usize = if st.mode == 1 { 3 } else { 2 };
        let cols: usize = 1usize << col_shift;
        let cur_row = cur_in_page >> col_shift;
        let start_row = cur_row.saturating_sub(vis_rows >> 1);
        let mut r = 0usize;
        while r < vis_rows {
            let off_in_page = (start_row + r) << col_shift;
            let abs_off = st.page_base + off_in_page as u32;
            if abs_off >= st.file_size {
                break;
            }
            let y = 14 + (r as i16) * 7;
            let p = push_hex16(&mut line, 0, abs_off as u16);
            txt(api, 2, y, subslice(&line, 0, p), COLOR_FILL, ALIGN_LEFT);

            let mut c = 0usize;
            while c < cols && (abs_off + c as u32) < st.file_size && off_in_page + c < 256 {
                let b = byte_at(&st.page, off_in_page + c);
                let byte_off = abs_off + c as u32;
                let is_sel = byte_off == st.cursor
                    || (st.mark_active != 0
                        && byte_off >= st.mark_off.min(st.cursor)
                        && byte_off <= st.mark_off.max(st.cursor));
                let hx = 22 + (c as i16) * (if cols == 8 { 12 } else { 15 });
                if is_sel {
                    api.fill_rect(hx - 1, y - 5, 10, 6, COLOR_FILL);
                }
                let _ = push_hex8(&mut line, 0, b);
                txt(
                    api,
                    hx,
                    y,
                    subslice(&line, 0, 2),
                    if is_sel { COLOR_CLEAR } else { COLOR_FILL },
                    ALIGN_LEFT,
                );
                if cols == 4 {
                    let ch = if (0x20..=0x7E).contains(&b) { b } else { b'.' };
                    set_byte(&mut line, 0, ch);
                    let ax = 88 + (c as i16) * 7;
                    if is_sel {
                        api.fill_rect(ax - 1, y - 5, 6, 6, COLOR_FILL);
                    }
                    txt(
                        api,
                        ax,
                        y,
                        subslice(&line, 0, 1),
                        if is_sel { COLOR_CLEAR } else { COLOR_FILL },
                        ALIGN_LEFT,
                    );
                }
                c += 1;
            }
            r += 1;
        }
    }

    if st.file_size > 24 && st.mode != 2 {
        let sb_h: u32 = if st.inspector != 0 { 30 } else { 36 };
        let ty = api.call_op(
            Op::SysDiv,
            (st.cursor.min(st.file_size) * sb_h) as usize,
            st.file_size.max(1) as usize,
            0,
        ) as i16;
        api.draw_line(126, 9, 126, 9 + sb_h as i16 + 5, COLOR_FILL);
        api.fill_rect(125, 9 + ty, 3, 6, COLOR_FILL);
    }

    if st.inspector != 0 {
        api.fill_rect(0, 47, 128, 17, COLOR_CLEAR);
        api.draw_line(0, 47, 127, 47, COLOR_FILL);
        let i = cur_in_page.min(252);
        let b0 = byte_at(&st.page, i);
        let u16v = (b0 as u16) | ((byte_at(&st.page, i + 1) as u16) << 8);
        let p = copy_bytes(&mut line, 0, b"u8:");
        let p = push_u16_dec(&mut line, p, b0 as u16, 1);
        let p = copy_bytes(&mut line, p, b" u16:");
        let p = push_u16_dec(&mut line, p, u16v, 1);
        txt(api, 2, 55, subslice(&line, 0, p), COLOR_FILL, ALIGN_LEFT);

        let mut p = copy_bytes(&mut line, 0, b"u32:");
        let mut k = 4usize;
        while k > 0 {
            k -= 1;
            p = push_hex8(&mut line, p, byte_at(&st.page, i + k));
        }
        txt(api, 2, 62, subslice(&line, 0, p), COLOR_FILL, ALIGN_LEFT);

        let p = copy_bytes(&mut line, 0, b"0x");
        let p = push_hex16(&mut line, p, st.cursor as u16);
        let p = copy_bytes(&mut line, p, b"/");
        let p = push_hex16(&mut line, p, st.file_size as u16);
        txt(api, 126, 62, subslice(&line, 0, p), COLOR_FILL, ALIGN_RIGHT);
    } else {
        api.draw_line(0, 53, 127, 53, COLOR_FILL);
        let next_mode = nth_packed_slice(b"*:Dense\0*:Bits\0*:Split\0", st.mode.min(2));
        txt(api, 3, 61, next_mode, COLOR_FILL, ALIGN_LEFT);
        txt(api, 125, 61, b"M:Inspect", COLOR_FILL, ALIGN_RIGHT);
    }
    api.fill_rect(0, 0, 128, 7, COLOR_CLEAR);
    1
}

krx_entry!(page_entry);
