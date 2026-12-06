//! P1 v2 Block 0 (`PAGE_INFO`): Peer Telemetry Dashboard & Quick Peer Chat UI.
#![no_std]
#![no_main]

mod shared;

use kern_sdk::{
    ALIGN_CENTER, ALIGN_LEFT, ALIGN_RIGHT, COLOR_CLEAR, COLOR_FILL, FONT_MUMATRIX, FONT_TOMTHUMB,
    KrxApiTable, krx_entry, nth_packed_slice, prop,
};
use shared::*;

const CHAT_PRESETS: &[u8] = b"Hello\0Ready\0OK\0Syncing now\0Done\0";

#[inline(never)]
fn draw_tabs(api: &KrxApiTable, active: u8) {
    const TABS: &[u8] = b"INFO\0CHAT\0SYNC\0REM\0";
    let mut i = 0u8;
    while i < 4 {
        let x = 2 + (i as i16) * 31;
        let sel = i == active;
        if sel {
            api.fill_rect(x, 9, 29, 9, COLOR_FILL);
            api.clear_corners(x, 9, 29, 9);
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
}

#[inline(never)]
fn draw_footer(api: &KrxApiTable, left: &[u8]) {
    api.fill_rect(0, 53, 128, 11, COLOR_CLEAR);
    api.draw_line(0, 53, 128, 53, COLOR_FILL);
    api.draw_text(4, 61, left, FONT_TOMTHUMB, COLOR_FILL, ALIGN_LEFT);
    api.draw_text(124, 61, b"E:Back", FONT_TOMTHUMB, COLOR_FILL, ALIGN_RIGHT);
}

#[inline(never)]
fn render_info(api: &KrxApiTable, st: &mut LinkState) {
    let conn = st.peer_online != 0;
    api.draw_text(
        64,
        28,
        if conn { b"Connected" } else { b"Waiting for Peer" },
        FONT_MUMATRIX,
        COLOR_FILL,
        ALIGN_CENTER,
    );
    if conn {
        let p = copy_bytes(&mut st.fmt, 0, b"Battery ");
        let p = push_u16_dec(&mut st.fmt, p, st.peer_batt_pct as u16, 1);
        let p = copy_bytes(&mut st.fmt, p, b"%  ");
        let p = push_u16_dec(&mut st.fmt, p, st.peer_batt_mv, 1);
        let p = copy_bytes(&mut st.fmt, p, b"mV");
        api.draw_text(64, 38, subslice(&st.fmt, 0, p), FONT_TOMTHUMB, COLOR_FILL, ALIGN_CENTER);
    } else {
        api.draw_text(64, 38, b"Connect USB-C cable", FONT_TOMTHUMB, COLOR_FILL, ALIGN_CENTER);
    }
    let p = copy_bytes(&mut st.fmt, 0, b"Sent ");
    let p = push_u16_dec(&mut st.fmt, p, st.tx_ok, 1);
    let p = copy_bytes(&mut st.fmt, p, b"  Recv ");
    let p = push_u16_dec(&mut st.fmt, p, st.rx_ok, 1);
    api.draw_text(64, 48, subslice(&st.fmt, 0, p), FONT_TOMTHUMB, COLOR_FILL, ALIGN_CENTER);

    draw_footer(api, b"*:Tab  M:Scan");
}

#[inline(never)]
fn render_chat(api: &KrxApiTable, st: &mut LinkState) {
    api.draw_text(4, 27, b"RX:", FONT_TOMTHUMB, COLOR_FILL, ALIGN_LEFT);
    let mut rlen = 0usize;
    while rlen < 20 && byte_at(&st.chat_rx, rlen) != 0 {
        rlen += 1;
    }
    api.draw_text(
        18,
        27,
        if rlen > 0 { subslice(&st.chat_rx, 0, rlen) } else { b"(none)" },
        FONT_TOMTHUMB,
        COLOR_FILL,
        ALIGN_LEFT,
    );
    api.draw_line(2, 31, 126, 31, COLOR_FILL);
    api.fill_rect(2, 34, 124, 11, COLOR_FILL);
    api.draw_text(
        6,
        42,
        nth_packed_slice(CHAT_PRESETS, st.sel % 5),
        FONT_TOMTHUMB,
        COLOR_CLEAR,
        ALIGN_LEFT,
    );
    api.draw_text(122, 42, b"SEND", FONT_TOMTHUMB, COLOR_CLEAR, ALIGN_RIGHT);

    draw_footer(api, b"U/D:Msg  M:Send");
}

fn page_entry(cmd: u32, api: &KrxApiTable, arg: *const ()) -> u32 {
    if arg.is_null() {
        return 0;
    }
    let st = unsafe { &mut *(arg as *mut LinkState) };
    if cmd == 1 {
        // Stage selected preset chat into st.chat_tx
        let msg = nth_packed_slice(CHAT_PRESETS, st.sel % 5);
        fill_bytes(&mut st.chat_tx, 0);
        let _ = copy_bytes(&mut st.chat_tx, 0, subslice(msg, 0, msg.len().min(23)));
        st.pending_act = ACT_SEND_CHAT;
        return 1;
    }
    draw_tabs(api, st.tab);
    if st.tab == TAB_CHAT {
        render_chat(api, st);
    } else {
        render_info(api, st);
    }
    1
}

krx_entry!(page_entry);
