//! `usb_link.mod` — State-of-the-Art C-to-C Synchronous Peer Link (`P1 v2`, `0 B` Flash).
//!
//! - Detaches USB PHY (`usb_attach(1)`) to drive `PA12` (CLK) + `PA11` (DATA) directly.
//! - Registers a **distinct Dual-Radio Link icon** (`KRX_ICON_CUSTOM_0`) in the OS status bar
//!   tray when a peer radio is detected!
//! - Supports Live Peer Telemetry, Peer Chat (with IPC handoff from Lua scripts), Fast KernFS
//!   Sync (`channels`, `contacts`, `zones`, `prefs`, `macros`), and Live Remote Control!
#![no_std]
#![no_main]

mod shared;

use kern_sdk::{
    KRX_EV_ENCODER, KRX_EV_KEY, KRX_EV_TICK, KRX_ICON_CUSTOM_0, KRX_ICON_NONE, KRX_OP_EVENT,
    KRX_OP_EXIT, KRX_OP_RENDER, KRX_OP_START, KrxApiTable, KrxEvent, KrxStatusBar, Op, key,
    krx_entry, nth_packed_slice, prop, sub,
};
use shared::*;

/// Distinct 8x7 Dual-Radio Link status bar tray glyph (twin antennas + link dot).
const RADIO_LINK_GLYPH: [u8; 8] = [
    0b1000_0010,
    0b1100_0110,
    0b1101_0110,
    0b1100_0110,
    0b1100_0110,
    0b0000_0000,
    0b0000_0000,
    0b0000_0000,
];

const SYNC_PATHS: &[u8] =
    b"/user/channels.ch\0/user/contacts.ct\0/user/zones.zn\0/pref/display.cfg\0/pref/audio.cfg\0/user/hid_macros.txt\0";

static mut STATE: core::mem::MaybeUninit<LinkState> = core::mem::MaybeUninit::uninit();

#[inline(never)]
fn set_peer_tray(api: &KrxApiTable, online: bool) {
    let mut sb_u = core::mem::MaybeUninit::<KrxStatusBar>::uninit();
    let sb = unsafe { sb_u.assume_init_mut() };
    let raw = unsafe {
        core::slice::from_raw_parts_mut(
            sb as *mut KrxStatusBar as *mut u8,
            core::mem::size_of::<KrxStatusBar>(),
        )
    };
    fill_bytes(raw, 0);
    let _ = copy_bytes(&mut sb.title, 0, if online { b"Link: Peer OK" } else { b"Radio Link" });
    let _ = copy_bytes(&mut sb.custom_icon_0, 0, &RADIO_LINK_GLYPH);
    sb.tray_icon_id = if online { KRX_ICON_CUSTOM_0 } else { KRX_ICON_NONE };
    let _ = api.set_status_bar(sb);
}

#[inline(never)]
fn gpio_rd(api: &KrxApiTable, pin: u8) -> bool {
    api.call_op(Op::IoBus, (sub::io_bus::GPIO_GET as usize) | ((pin as usize) << 8), 0, 0) != 0
}

#[inline(never)]
fn gpio_wr(api: &KrxApiTable, pin: u8, high: bool) {
    let a0 = (sub::io_bus::GPIO_SET as usize)
        | ((pin as usize) << 8)
        | ((u8::from(high) as usize) << 16);
    let _ = api.call_op(Op::IoBus, a0, 0, 0);
}

#[inline(always)]
fn spin(n: u32) {
    let mut i = 0u32;
    while i < n {
        unsafe { core::ptr::read_volatile(&i) };
        i += 1;
    }
}

#[inline(never)]
fn tx_byte(api: &KrxApiTable, b: u8) {
    let mut mask = 0x80u8;
    while mask != 0 {
        gpio_wr(api, PIN_DATA, (b & mask) != 0);
        spin(2);
        gpio_wr(api, PIN_CLK, true);
        spin(4);
        gpio_wr(api, PIN_CLK, false);
        spin(2);
        mask >>= 1;
    }
}

#[inline(never)]
fn rx_byte(api: &KrxApiTable, timeout: u32) -> i16 {
    let mut val = 0u8;
    let mut bit = 0u8;
    while bit < 8 {
        let mut t = timeout;
        while !gpio_rd(api, PIN_CLK) {
            if t == 0 {
                return -1;
            }
            t -= 1;
        }
        val = (val << 1) | u8::from(gpio_rd(api, PIN_DATA));
        let mut t2 = timeout;
        while gpio_rd(api, PIN_CLK) {
            if t2 == 0 {
                return -1;
            }
            t2 -= 1;
        }
        bit += 1;
    }
    val as i16
}

#[inline(never)]
fn send_frame(api: &KrxApiTable, st: &mut LinkState, kind: u8, payload: &[u8]) {
    let len = payload.len().min(128) as u8;
    let crc = api.crc32(payload);
    tx_byte(api, LK_SYNC);
    tx_byte(api, kind);
    tx_byte(api, st.seq);
    tx_byte(api, len);
    let mut i = 0usize;
    while i < len as usize {
        tx_byte(api, byte_at(payload, i));
        i += 1;
    }
    tx_byte(api, (crc & 0xFF) as u8);
    tx_byte(api, ((crc >> 8) & 0xFF) as u8);
    tx_byte(api, ((crc >> 16) & 0xFF) as u8);
    tx_byte(api, ((crc >> 24) & 0xFF) as u8);
    // Release bus lines to Hi-Z input
    let _ = gpio_rd(api, PIN_CLK);
    let _ = gpio_rd(api, PIN_DATA);
    st.seq = st.seq.wrapping_add(1);
    st.tx_ok = st.tx_ok.wrapping_add(1);
}

#[inline(never)]
fn recv_frame(api: &KrxApiTable, st: &mut LinkState, timeout: u32) -> (u8, usize) {
    let sync = rx_byte(api, timeout);
    if sync != LK_SYNC as i16 {
        return (0, 0);
    }
    let kind = rx_byte(api, 120);
    let _seq = rx_byte(api, 120);
    let len = rx_byte(api, 120);
    if kind < 0 || len < 0 || (len as usize) > 128 {
        return (0, 0);
    }
    let n = len as usize;
    let mut i = 0usize;
    while i < n {
        let b = rx_byte(api, 120);
        if b < 0 {
            return (0, 0);
        }
        set_byte(&mut st.rx_buf, i, b as u8);
        i += 1;
    }
    let mut rx_crc = 0u32;
    let mut c = 0u32;
    while c < 4 {
        let b = rx_byte(api, 120);
        if b < 0 {
            return (0, 0);
        }
        rx_crc |= (b as u32) << (c * 8);
        c += 1;
    }
    if api.crc32(subslice(&st.rx_buf, 0, n)) != rx_crc {
        st.crc_err = st.crc_err.wrapping_add(1);
        return (0, 0);
    }
    st.rx_ok = st.rx_ok.wrapping_add(1);
    if st.peer_online == 0 {
        st.peer_online = 1;
        set_peer_tray(api, true);
        api.play_beep(2);
    }
    (kind as u8, n)
}

#[inline(never)]
fn handle_rx(api: &KrxApiTable, st: &mut LinkState, kind: u8, n: usize) {
    match kind {
        PKT_HELLO | PKT_INFO_REQ => {
            let mv = api.prop_get(prop::BATT_MV) as u16;
            let rsp = [
                api.prop_get(prop::BATT_PCT),
                (mv & 0xFF) as u8,
                (mv >> 8) as u8,
                api.proc_count(),
                5, // ABI v5
            ];
            send_frame(api, st, PKT_INFO_RSP, &rsp);
        }
        PKT_INFO_RSP if n >= 5 => {
            st.peer_batt_pct = byte_at(&st.rx_buf, 0);
            st.peer_batt_mv = (byte_at(&st.rx_buf, 1) as u16) | ((byte_at(&st.rx_buf, 2) as u16) << 8);
            st.peer_procs = byte_at(&st.rx_buf, 3);
            st.peer_abi = byte_at(&st.rx_buf, 4);
        }
        PKT_CHAT if n > 0 => {
            fill_bytes(&mut st.chat_rx, 0);
            let _ = copy_bytes(&mut st.chat_rx, 0, subslice(&st.rx_buf, 0, n.min(23)));
            api.play_beep(1);
        }
        PKT_FILE_PUT if n >= 2 => {
            let idx = byte_at(&st.rx_buf, 0);
            let path = nth_packed_slice(SYNC_PATHS, idx % 6);
            let _ = api.write_file(path, subslice(&st.rx_buf, 1, n));
            st.bytes_kb = st.bytes_kb.wrapping_add((n - 1) as u16);
            send_frame(api, st, PKT_ACK, &[idx]);
        }
        PKT_REMOTE_KEY if n >= 1 => {
            let rk = byte_at(&st.rx_buf, 0);
            st.peer_last_key = rk;
            if rk == key::KEY0 {
                let cur = api.prop_get(prop::FLASHLIGHT);
                let _ = api.prop_set(prop::FLASHLIGHT, u8::from(cur == 0));
            } else {
                api.play_beep(1);
            }
        }
        PKT_SCREEN_ROW if n >= 9 => {
            let row = (byte_at(&st.rx_buf, 0) as usize).min(31);
            let _ = copy_bytes(&mut st.remote_fb, row * 8, subslice(&st.rx_buf, 1, 9));
            if st.remote_rows < 32 {
                st.remote_rows += 1;
            }
        }
        _ => {}
    }
}

#[inline(never)]
fn exec_pending(api: &KrxApiTable, st: &mut LinkState) {
    let act = st.pending_act;
    st.pending_act = ACT_NONE;
    match act {
        ACT_PROBE => {
            let req = [api.prop_get(prop::BATT_PCT)];
            send_frame(api, st, PKT_INFO_REQ, &req);
            let (k, n) = recv_frame(api, st, 800);
            if k != 0 {
                handle_rx(api, st, k, n);
            }
        }
        ACT_SEND_CHAT => {
            let mut l = 0usize;
            while l < 23 && byte_at(&st.chat_tx, l) != 0 {
                l += 1;
            }
            if l > 0 {
                let mut tmp = [0u8; 24];
                let _ = copy_bytes(&mut tmp, 0, subslice(&st.chat_tx, 0, l));
                send_frame(api, st, PKT_CHAT, subslice(&tmp, 0, l));
            }
        }
        ACT_PUSH_FILE => {
            let idx = st.pending_arg % 6;
            let path = nth_packed_slice(SYNC_PATHS, idx);
            set_byte(&mut st.tx_buf, 0, idx);
            let n = api.read_file(path, subslice_mut(&mut st.tx_buf, 1, 128));
            if n > 0 {
                let mut pkt = [0u8; 129];
                let _ = copy_bytes(&mut pkt, 0, subslice(&st.tx_buf, 0, n + 1));
                send_frame(api, st, PKT_FILE_PUT, subslice(&pkt, 0, n + 1));
                st.bytes_kb = st.bytes_kb.wrapping_add(n as u16);
                let (k, rn) = recv_frame(api, st, 1200);
                if k != 0 {
                    handle_rx(api, st, k, rn);
                }
            }
        }
        ACT_REMOTE_KEY => {
            let pkt = [st.pending_arg];
            send_frame(api, st, PKT_REMOTE_KEY, &pkt);
        }
        _ => {}
    }
}

#[inline(never)]
fn on_event(api: &KrxApiTable, st: &mut LinkState, ev: &KrxEvent) -> u32 {
    if ev.kind == KRX_EV_TICK {
        if st.pending_act != ACT_NONE {
            exec_pending(api, st);
            return 1;
        }
        if gpio_rd(api, PIN_CLK) {
            let (k, n) = recv_frame(api, st, 200);
            if k != 0 {
                handle_rx(api, st, k, n);
                return 1;
            }
        }
        return 0;
    }
    if ev.kind == KRX_EV_ENCODER {
        let d = if (ev.payload as i32) < 0 { -1i16 } else { 1i16 };
        if st.tab == TAB_CHAT {
            st.sel = ((st.sel as i16 + d + 5) % 5) as u8;
        } else if st.tab == TAB_SYNC {
            st.sel = ((st.sel as i16 + d + 6) % 6) as u8;
        } else if st.tab == TAB_REMOTE {
            st.pending_arg = if d < 0 { key::UP } else { key::DOWN };
            st.pending_act = ACT_REMOTE_KEY;
        }
        return 1;
    }
    if ev.kind != KRX_EV_KEY {
        return 0;
    }
    let k = ev.key;
    let rel = ev.payload == key::STATE_RELEASED;
    if k == key::EXIT {
        if rel {
            set_peer_tray(api, false);
            api.usb_detach();
        }
        return 0;
    }
    if rel {
        return 0;
    }
    if k == key::STAR || k == key::F {
        st.tab = (st.tab + 1) & 3;
        st.sel = 0;
        return 1;
    }
    match st.tab {
        TAB_INFO => {
            if k == key::MENU || k == key::KEY5 {
                st.pending_act = ACT_PROBE;
            }
        }
        TAB_CHAT => {
            if k == key::UP {
                st.sel = (st.sel + 4) % 5;
            } else if k == key::DOWN {
                st.sel = (st.sel + 1) % 5;
            } else if k == key::MENU || k == key::KEY5 {
                let _ = call_paged(api, PAGE_INFO, st, 1);
            }
        }
        TAB_SYNC => {
            if k == key::UP {
                st.sel = (st.sel + 5) % 6;
            } else if k == key::DOWN {
                st.sel = (st.sel + 1) % 6;
            } else if k == key::MENU || k == key::KEY5 {
                st.pending_arg = st.sel;
                st.pending_act = ACT_PUSH_FILE;
            }
        }
        _ => {
            st.pending_arg = k;
            st.pending_act = ACT_REMOTE_KEY;
        }
    }
    1
}

fn app_entry(op: u32, api: &KrxApiTable, param: *const ()) -> u32 {
    let st = unsafe { (*core::ptr::addr_of_mut!(STATE)).assume_init_mut() };
    match op {
        KRX_OP_START => {
            let raw = unsafe {
                core::slice::from_raw_parts_mut(
                    st as *mut LinkState as *mut u8,
                    core::mem::size_of::<LinkState>(),
                )
            };
            fill_bytes(raw, 0);
            // Release USB PHY to GPIO mode (sentinel 1)
            let _ = api.call_op(Op::IoSerial, sub::io_serial::USB_ATTACH as usize, 1, 0);
            let _ = gpio_rd(api, PIN_CLK);
            let _ = gpio_rd(api, PIN_DATA);
            // If Lua script / app staged a peer chat message (handoff kind=3), send immediately!
            let hn = api.ipc_handoff_take(3, &mut st.chat_tx);
            if hn > 0 {
                st.tab = TAB_CHAT;
                st.pending_act = ACT_SEND_CHAT;
            } else {
                st.pending_act = ACT_PROBE;
            }
            set_peer_tray(api, false);
            1
        }
        KRX_OP_EVENT => {
            if param.is_null() {
                0
            } else {
                on_event(api, st, unsafe { &*(param as *const KrxEvent) })
            }
        }
        KRX_OP_RENDER => {
            api.clear();
            let pg = if st.tab == TAB_SYNC {
                PAGE_SYNC
            } else if st.tab == TAB_REMOTE {
                PAGE_REMOTE
            } else {
                PAGE_INFO
            };
            let _ = call_paged(api, pg, st, 0);
            1
        }
        KRX_OP_EXIT => {
            set_peer_tray(api, false);
            api.usb_detach();
            1
        }
        _ => 0,
    }
}

krx_entry!(app_entry);
