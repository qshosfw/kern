//! `usb_hid.mod` — USB HID Input Controller (Pointer, Media, Shortcut/Macro Deck, Keypad).
#![no_std]
#![no_main]

mod shared;

use kern_sdk::{
    ALIGN_CENTER, ALIGN_LEFT, ALIGN_RIGHT, COLOR_CLEAR, COLOR_FILL, FONT_MUMATRIX, FONT_TOMTHUMB,
    KRX_EV_ENCODER, KRX_EV_KEY, KRX_EV_TICK, KRX_OP_EVENT, KRX_OP_EXIT, KRX_OP_RENDER,
    KRX_OP_START, KrxApiTable, KrxEvent, key, krx_entry, nth_packed_slice, prop, types::KrxUsbExt,
};
use shared::*;

/// Composite USB Config: CDC (IF 0+1) + Multi-Report HID (IF 2, EP4 IN 0x84).
const COMP_HID_CFG: [u8; 100] = [
    9, 2, 100, 0, 3, 1, 0, 0x80, 100,
    8, 11, 0, 2, 0x02, 0x02, 0x01, 0,
    9, 4, 0, 0, 1, 0x02, 0x02, 0x01, 0,
    5, 0x24, 0x00, 0x10, 0x01,
    5, 0x24, 0x01, 0x00, 0x01,
    4, 0x24, 0x02, 0x02,
    5, 0x24, 0x06, 0x00, 0x01,
    7, 5, 0x83, 0x03, 8, 0, 16,
    9, 4, 1, 0, 2, 0x0A, 0x00, 0x00, 0,
    7, 5, 0x02, 0x02, 64, 0, 0,
    7, 5, 0x81, 0x02, 64, 0, 0,
    9, 4, 2, 0, 1, 0x03, 0x00, 0x00, 0,
    9, 0x21, 0x11, 0x01, 0x00, 1, 0x22, 126, 0,
    7, 5, 0x84, 0x03, 16, 0, 8,
];

/// 3-in-1 HID Report Descriptor (126 B): Keyboard (ID 1), Consumer Control (ID 2), Mouse+Wheel (ID 3).
const HID_REP_DESC: [u8; 126] = [
    0x05, 0x01, 0x09, 0x06, 0xA1, 0x01, 0x85, 0x01,
    0x05, 0x07, 0x19, 0xE0, 0x29, 0xE7, 0x15, 0x00,
    0x25, 0x01, 0x75, 0x01, 0x95, 0x08, 0x81, 0x02,
    0x95, 0x01, 0x75, 0x08, 0x81, 0x01,
    0x95, 0x06, 0x75, 0x08, 0x15, 0x00, 0x25, 0x65,
    0x05, 0x07, 0x19, 0x00, 0x29, 0x65, 0x81, 0x00,
    0xC0,
    0x05, 0x0C, 0x09, 0x01, 0xA1, 0x01, 0x85, 0x02,
    0x15, 0x00, 0x26, 0xFF, 0x03, 0x19, 0x00, 0x2A,
    0xFF, 0x03, 0x75, 0x10, 0x95, 0x01, 0x81, 0x00,
    0xC0,
    0x05, 0x01, 0x09, 0x02, 0xA1, 0x01, 0x85, 0x03,
    0x09, 0x01, 0xA1, 0x00,
    0x05, 0x09, 0x19, 0x01, 0x29, 0x03, 0x15, 0x00,
    0x25, 0x01, 0x95, 0x03, 0x75, 0x01, 0x81, 0x02,
    0x95, 0x01, 0x75, 0x05, 0x81, 0x01,
    0x05, 0x01, 0x09, 0x30, 0x09, 0x31, 0x09, 0x38,
    0x15, 0x81, 0x25, 0x7F, 0x75, 0x08, 0x95, 0x03,
    0x81, 0x06,
    0xC0, 0xC0,
];

/// Built-in universal OS shortcut combos: `(modifier, keycode)`.
/// Copy (Ctrl+C), Paste (Ctrl+V), Undo (Ctrl+Z), Switch App (Alt+Tab), Lock (GUI+L), Mute Mic (Ctrl+Shift+M).
const BUILTIN_COMBOS: [(u8, u8); 6] = [
    (0x01, 0x06),
    (0x01, 0x19),
    (0x01, 0x1D),
    (0x04, 0x2B),
    (0x08, 0x0F),
    (0x03, 0x10),
];

static mut STATE: core::mem::MaybeUninit<HidState> = core::mem::MaybeUninit::uninit();

#[inline(never)]
fn send_kbd(api: &KrxApiTable, st: &mut HidState, mods: u8, kc: u8) {
    let mut rep_u = core::mem::MaybeUninit::<[u8; 9]>::uninit();
    let rep = unsafe { rep_u.assume_init_mut() };
    fill_bytes(rep, 0);
    set_byte(rep, 0, 1);
    set_byte(rep, 1, mods);
    set_byte(rep, 3, kc);
    let _ = api.usb_ep_io(4, true, rep.as_mut_ptr(), 9);
    if kc != 0 {
        st.tx_count = st.tx_count.wrapping_add(1);
    }
}

#[inline(never)]
fn send_media(api: &KrxApiTable, st: &mut HidState, usage: u16) {
    let mut rep = [0u8; 3];
    set_byte(&mut rep, 0, 2);
    set_byte(&mut rep, 1, (usage & 0xFF) as u8);
    set_byte(&mut rep, 2, (usage >> 8) as u8);
    let _ = api.usb_ep_io(4, true, rep.as_mut_ptr(), 3);
    if usage != 0 {
        st.tx_count = st.tx_count.wrapping_add(1);
    }
}

#[inline(never)]
fn send_mouse(api: &KrxApiTable, st: &mut HidState, btn: u8, dx: i8, dy: i8, wh: i8) {
    let mut rep = [0u8; 5];
    set_byte(&mut rep, 0, 3);
    set_byte(&mut rep, 1, btn);
    set_byte(&mut rep, 2, dx as u8);
    set_byte(&mut rep, 3, dy as u8);
    set_byte(&mut rep, 4, wh as u8);
    let _ = api.usb_ep_io(4, true, rep.as_mut_ptr(), 5);
    st.tx_count = st.tx_count.wrapping_add(1);
}

#[inline(never)]
fn pump_hid(api: &KrxApiTable, st: &mut HidState) -> bool {
    let mut setup_u = core::mem::MaybeUninit::<[u8; 8]>::uninit();
    let setup = unsafe { setup_u.assume_init_mut() };
    while api.usb_poll_setup(setup) {
        let req = byte_at(setup, 1);
        if req == 0x01 {
            let mut z_u = core::mem::MaybeUninit::<[u8; 9]>::uninit();
            let z = unsafe { z_u.assume_init_mut() };
            fill_bytes(z, 0);
            set_byte(z, 0, 1);
            api.usb_ep0_reply(z.as_ptr(), 9);
        } else if req == 0x0A || req == 0x0B {
            api.usb_ep0_reply(core::ptr::null(), 0);
        } else {
            api.usb_ep0_reply(1 as *const u8, 0);
        }
    }
    if st.typing != 0 {
        if st.type_release != 0 {
            send_kbd(api, st, 0, 0);
            st.type_release = 0;
        } else {
            let p = st.type_pos as usize;
            let c = if p < MACRO_LEN { byte_at(&st.type_buf, p) } else { 0 };
            if c == 0 {
                st.typing = 0;
            } else {
                let code = call_paged(api, 0, st, c);
                send_kbd(api, st, (code >> 8) as u8, (code & 0xFF) as u8);
                st.type_pos += 1;
                st.type_release = 1;
            }
        }
        return true;
    }
    false
}

#[inline(never)]
fn trigger_macro(api: &KrxApiTable, st: &mut HidState, idx: u8) {
    if st.macro_count == 0 {
        return;
    }
    let i = (idx as usize).min((st.macro_count - 1) as usize);
    if st.custom_macros == 0 && i < BUILTIN_COMBOS.len() {
        let (mods, kc) = unsafe { *BUILTIN_COMBOS.get_unchecked(i) };
        send_kbd(api, st, mods, kc);
        send_kbd(api, st, 0, 0);
        return;
    }
    let src = unsafe { st.macros.get_unchecked(i) };
    let _ = copy_bytes(&mut st.type_buf, 0, src);
    st.type_pos = 0;
    st.type_release = 0;
    st.typing = 1;
}

#[inline(never)]
fn on_event(api: &KrxApiTable, st: &mut HidState, ev: &KrxEvent) -> u32 {
    if ev.kind == KRX_EV_TICK {
        return u32::from(pump_hid(api, st));
    }
    if ev.kind == KRX_EV_ENCODER {
        let d = if (ev.payload as i32) < 0 { -1i8 } else { 1i8 };
        match st.mode {
            MODE_MOUSE => send_mouse(api, st, st.mouse_btn, 0, 0, -d * 2),
            MODE_MEDIA => {
                send_media(api, st, if d > 0 { 0x00E9 } else { 0x00EA });
                send_media(api, st, 0);
            }
            MODE_MACRO if st.macro_count > 0 => {
                st.macro_sel = ((st.macro_sel as i16 + d as i16 + st.macro_count as i16)
                    % (st.macro_count as i16)) as u8;
            }
            _ => {}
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
            api.usb_detach();
        }
        return 0;
    }
    if !rel && (k == key::STAR || k == key::F) {
        st.mode = (st.mode + 1) & 3;
        return 1;
    }
    match st.mode {
        MODE_MOUSE => {
            if rel {
                if k == key::MENU || k == key::KEY5 || k == key::SIDE1 || k == key::SIDE2 {
                    st.mouse_btn = 0;
                    send_mouse(api, st, 0, 0, 0, 0);
                }
            } else {
                let (dx, dy) = match k {
                    key::UP | key::KEY2 => (0, -10),
                    key::DOWN | key::KEY8 => (0, 10),
                    key::KEY4 => (-10, 0),
                    key::KEY6 => (10, 0),
                    _ => (0, 0),
                };
                if k == key::MENU || k == key::KEY5 {
                    st.mouse_btn |= 1;
                } else if k == key::SIDE1 {
                    st.mouse_btn |= 2;
                } else if k == key::SIDE2 {
                    st.mouse_btn |= 4;
                }
                send_mouse(api, st, st.mouse_btn, dx, dy, 0);
            }
        }
        MODE_MEDIA => {
            if rel {
                send_media(api, st, 0);
                send_kbd(api, st, 0, 0);
            } else {
                match k {
                    key::MENU | key::KEY5 => send_media(api, st, 0x00CD),
                    key::UP => send_media(api, st, 0x00B5),
                    key::DOWN => send_media(api, st, 0x00B6),
                    key::KEY1 => send_media(api, st, 0x00E2),
                    key::KEY4 => send_kbd(api, st, 0, 0x50),
                    key::KEY6 => send_kbd(api, st, 0, 0x4F),
                    key::KEY3 => send_kbd(api, st, 0, 0x3E),
                    _ => {}
                }
            }
        }
        MODE_MACRO => {
            if !rel {
                if k == key::MENU || k == key::KEY5 {
                    trigger_macro(api, st, st.macro_sel);
                } else if k == key::UP && st.macro_count > 0 {
                    st.macro_sel = (st.macro_sel + st.macro_count - 1) % st.macro_count;
                } else if k == key::DOWN && st.macro_count > 0 {
                    st.macro_sel = (st.macro_sel + 1) % st.macro_count;
                } else if k >= key::KEY1 && k <= key::KEY8 {
                    trigger_macro(api, st, k - key::KEY1);
                }
            }
        }
        _ => {
            if rel {
                st.ptt_held = 0;
                send_kbd(api, st, 0, 0);
            } else if k == key::PTT {
                st.ptt_held = 1;
                send_kbd(api, st, 0, 0x68);
            } else if k == key::HASH {
                send_kbd(api, st, 0, 0x28);
            } else if k >= key::KEY0 && k <= key::KEY9 {
                let kc = if k == key::KEY0 { 0x62 } else { 0x59 + (k - key::KEY1) };
                send_kbd(api, st, 0, kc);
            }
        }
    }
    1
}

#[inline(never)]
fn render(api: &KrxApiTable, st: &mut HidState) {
    const TABS: &[u8] = b"PTR\0MED\0KEY\0NUM\0";
    const HINTS: &[u8] = b"2468:Move Enc:Scroll\0Enc:Vol M:Play 4/6:Sld\0\00-9:Pad #:Ret PTT:F13\0";
    api.clear();
    let mut i = 0u8;
    while i < 4 {
        let x = 2 + (i as i16) * 31;
        let sel = i == (st.mode & 3);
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

    if st.mode == MODE_MACRO && st.macro_count > 0 {
        let idx = (st.macro_sel as usize).min((st.macro_count - 1) as usize);
        let m = unsafe { st.macros.get_unchecked(idx) };
        let mut l = 0usize;
        while l < 18 && byte_at(m, l) != 0 && byte_at(m, l) != b'\n' {
            l += 1;
        }
        api.fill_rect(3, 24, 122, 12, COLOR_FILL);
        api.clear_corners(3, 24, 122, 12);
        api.draw_text(7, 32, subslice(m, 0, l), FONT_TOMTHUMB, COLOR_CLEAR, ALIGN_LEFT);
        api.draw_text(121, 32, b"RUN", FONT_TOMTHUMB, COLOR_CLEAR, ALIGN_RIGHT);
    } else {
        api.draw_text(64, 31, nth_packed_slice(HINTS, st.mode & 3), FONT_TOMTHUMB, COLOR_FILL, ALIGN_CENTER);
    }

    let conn = api.prop_get(prop::USB_CONNECTED) != 0;
    let p = copy_bytes(&mut st.fmt, 0, if conn { b"Connected  Sent:" } else { b"Plug in USB-C  Sent:" });
    let p = push_u16_dec(&mut st.fmt, p, st.tx_count, 1);
    api.draw_text(64, 46, subslice(&st.fmt, 0, p), FONT_TOMTHUMB, COLOR_FILL, ALIGN_CENTER);

    api.fill_rect(0, 53, 128, 11, COLOR_CLEAR);
    api.draw_line(0, 53, 128, 53, COLOR_FILL);
    api.draw_text(4, 61, b"*:Mode", FONT_TOMTHUMB, COLOR_FILL, ALIGN_LEFT);
    draw_key_badge_right(api, 125, 55, b"EXIT", b"Back");
}

fn app_entry(op: u32, api: &KrxApiTable, param: *const ()) -> u32 {
    let st = unsafe { (*core::ptr::addr_of_mut!(STATE)).assume_init_mut() };
    match op {
        KRX_OP_START => {
            let raw = unsafe {
                core::slice::from_raw_parts_mut(
                    st as *mut HidState as *mut u8,
                    core::mem::size_of::<HidState>(),
                )
            };
            fill_bytes(raw, 0);
            let _ = copy_bytes(&mut st.cfg, 0, &COMP_HID_CFG);
            let _ = copy_bytes(&mut st.rep, 0, &HID_REP_DESC);
            st.ext = KrxUsbExt {
                cfg_ptr: st.cfg.as_ptr(),
                rep_ptr: st.rep.as_ptr(),
                cfg_len: 100,
                rep_len: 126,
                in_ep_mask: 1 << 4,
                out_ep_mask: 0,
                _pad: [0; 2],
            };
            let _ = call_paged(api, 0, st, 0);
            let hn = api.ipc_handoff_take(1, &mut st.type_buf);
            if hn > 0 {
                if hn < MACRO_LEN {
                    set_byte(&mut st.type_buf, hn, 0);
                }
                st.mode = MODE_MACRO;
                st.typing = 1;
            }
            let _ = api.usb_attach(&st.ext);
            set_status_title(api, b"USB Input");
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
            render(api, st);
            1
        }
        KRX_OP_EXIT => {
            api.usb_detach();
            1
        }
        _ => 0,
    }
}

krx_entry!(app_entry);
