//! KERN Streaming Binary & Hex Inspector (`/apps/hexview.krx`, P1 v2 Paged).
#![no_std]
#![no_main]

mod shared;

use kern_sdk::{
    KRX_EV_ENCODER, KRX_EV_KEY, KRX_EV_TICK, KRX_OP_EVENT, KRX_OP_EXIT, KRX_OP_RENDER,
    KRX_OP_START, KrxApiTable, KrxEvent, Op, key, krx_entry, nth_packed_slice, prop, sub,
};
use shared::*;

static mut STATE: core::mem::MaybeUninit<State> = core::mem::MaybeUninit::uninit();

#[inline(never)]
fn call_block(api: &KrxApiTable, blk: usize, cmd: u32, st: *const State) {
    let addr = api.call_op(Op::ProcExec, sub::proc_exec::PAGED_FAULT as usize, blk, 0);
    if addr != 0 {
        let f: extern "C" fn(u32, &KrxApiTable, *const ()) -> u32 =
            unsafe { core::mem::transmute(addr) };
        let _ = f(cmd, api, st as *const ());
    }
}

#[inline(never)]
fn load_page(api: &KrxApiTable, st: &mut State, base: u32) {
    st.page_base = base & !0xFFu32;
    fill_bytes(&mut st.page, 0);
    let path = subslice(&st.cur_path, 0, st.cur_path_len as usize);
    let _ = api.read_file_at(path, st.page_base, &mut st.page);
}

fn move_cursor(api: &KrxApiTable, st: &mut State, delta: i32) {
    if st.file_size == 0 {
        return;
    }
    let max_off = st.file_size.saturating_sub(1) as i32;
    let raw_next = st.cursor as i32 + delta;
    let next = if raw_next < 0 {
        0
    } else if raw_next > max_off {
        max_off
    } else {
        raw_next
    } as u32;
    st.cursor = next;
    let want_base = next & !0xFFu32;
    if want_base != st.page_base {
        load_page(api, st, want_base);
    }
}

fn clamp_picker(api: &KrxApiTable, st: &mut State, anim: bool) {
    if st.sel < st.top {
        st.top = st.sel;
    } else if st.sel >= st.top + 4 {
        st.top = st.sel - 3;
    }
    st.target_y = (st.top as i16) * 11;
    if !anim || api.prop_get(prop::UI_ANIMATIONS) == 0 {
        st.cur_y = st.target_y;
    }
}

fn step_key(api: &KrxApiTable, st: &mut State, k: u8) -> bool {
    let flip = api.prop_get(prop::NAV_LAYOUT) != 0;
    let d: i32 = if k == key::UP {
        if flip { 1 } else { -1 }
    } else if k == key::DOWN {
        if flip { -1 } else { 1 }
    } else if k == key::KEY2 {
        -1
    } else if k == key::KEY8 {
        1
    } else {
        0
    };
    if st.view == 0 {
        if d != 0 && st.file_count > 0 {
            st.sel = if d < 0 {
                if st.sel == 0 { st.file_count - 1 } else { st.sel - 1 }
            } else if st.sel + 1 >= st.file_count {
                0
            } else {
                st.sel + 1
            };
            clamp_picker(api, st, true);
            return true;
        }
        return false;
    }
    let stride = if st.mode == 1 { 8 } else if st.mode == 0 { 4 } else { 1 };
    if d != 0 {
        move_cursor(api, st, d * stride);
        true
    } else if k == key::KEY4 {
        move_cursor(api, st, -1);
        true
    } else if k == key::KEY6 {
        move_cursor(api, st, 1);
        true
    } else if k == key::KEY1 {
        move_cursor(api, st, -64);
        true
    } else if k == key::KEY7 {
        move_cursor(api, st, 64);
        true
    } else {
        false
    }
}

#[inline(never)]
fn on_event(api: &KrxApiTable, st: &mut State, ev: &KrxEvent) -> u32 {
    match ev.kind {
        KRX_EV_TICK => {
            let mut redraw = false;
            let diff = st.target_y - st.cur_y;
            if diff != 0 {
                st.cur_y += if diff > 0 { (diff + 3) >> 2 } else { (diff - 3) >> 2 };
                redraw = true;
            }
            if st.held_key != 0 {
                let dt = (ev.payload as u16).max(16);
                if st.repeat_ms > dt {
                    st.repeat_ms -= dt;
                } else {
                    if step_key(api, st, st.held_key - 1) {
                        redraw = true;
                    }
                    let mut ms = 30u16 + (api.prop_get(prop::REPEAT_RATE).min(3) as u16) * 25;
                    if api.prop_get(prop::FAST_SCROLL) != 0 && st.repeat_steps >= 4 {
                        ms = (ms >> 1).max(20);
                    }
                    st.repeat_steps = st.repeat_steps.saturating_add(1);
                    st.repeat_ms = ms;
                }
            }
            u32::from(redraw)
        }
        KRX_EV_ENCODER => {
            let d = if (ev.payload as i32) < 0 { -1 } else { 1 };
            if st.view == 0 {
                if st.file_count > 0 {
                    st.sel = if d < 0 {
                        if st.sel == 0 { st.file_count - 1 } else { st.sel - 1 }
                    } else if st.sel + 1 >= st.file_count {
                        0
                    } else {
                        st.sel + 1
                    };
                    clamp_picker(api, st, true);
                }
            } else {
                let stride = if st.mode == 1 { 8 } else if st.mode == 0 { 4 } else { 1 };
                move_cursor(api, st, d * stride);
            }
            1
        }
        KRX_EV_KEY => {
            if ev.payload == key::STATE_RELEASED {
                st.held_key = 0;
                if ev.key == key::EXIT {
                    if st.view == 1 {
                        st.view = 0;
                        set_title(api, nth_packed_slice(DIRS, st.dir_idx));
                        return 1;
                    }
                    return 0;
                }
                return 0;
            }
            if ev.payload != key::STATE_PRESSED {
                return 0;
            }
            let k = ev.key;
            if k == key::EXIT {
                st.held_key = 0;
                return u32::from(st.view == 1);
            }
            if step_key(api, st, k) {
                st.held_key = k.wrapping_add(1);
                st.repeat_steps = 0;
                st.repeat_ms = 250 + (api.prop_get(prop::HOLD_DELAY).min(3) as u16) * 125;
                return 1;
            }
            if st.view == 0 {
                if k == key::STAR {
                    st.dir_idx = if st.dir_idx >= 4 { 0 } else { st.dir_idx + 1 };
                    call_block(api, 0, CMD_SCAN_DIR, st as *const State);
                    return 1;
                }
                if k == key::MENU || k == key::KEY5 {
                    call_block(api, 0, CMD_OPEN_SEL, st as *const State);
                    return 1;
                }
            } else {
                if k == key::STAR {
                    st.mode = if st.mode >= 2 { 0 } else { st.mode + 1 };
                    return 1;
                }
                if k == key::KEY0 {
                    st.mark_active ^= 1;
                    st.mark_off = st.cursor;
                    return 1;
                }
                if k == key::MENU || k == key::KEY5 || k == key::F {
                    st.inspector ^= 1;
                    return 1;
                }
            }
            0
        }
        _ => 0,
    }
}

fn app_entry(op: u32, api: &KrxApiTable, param: *const ()) -> u32 {
    let st = unsafe { (*core::ptr::addr_of_mut!(STATE)).assume_init_mut() };
    match op {
        KRX_OP_START => {
            fill_bytes(
                unsafe {
                    core::slice::from_raw_parts_mut(
                        st as *mut State as *mut u8,
                        core::mem::size_of::<State>(),
                    )
                },
                0,
            );
            // If Explorer or a Lua script handed off [sz_le4, path...] (kind=4), open it directly!
            let mut hbuf = [0u8; 40];
            let hn = api.ipc_handoff_take(4, &mut hbuf);
            if hn > 4 {
                let sz = (byte_at(&hbuf, 0) as u32)
                    | ((byte_at(&hbuf, 1) as u32) << 8)
                    | ((byte_at(&hbuf, 2) as u32) << 16)
                    | ((byte_at(&hbuf, 3) as u32) << 24);
                let plen = copy_bytes(&mut st.cur_path, 0, subslice(&hbuf, 4, hn));
                st.cur_path_len = plen as u8;
                st.file_size = sz.max(1);
                st.cursor = 0;
                st.page_base = 0;
                st.view = 1;
                load_page(api, st, 0);
                let path = subslice(&st.cur_path, 0, plen);
                let mut s = 0usize;
                let mut i = 0usize;
                while i < path.len() {
                    if byte_at(path, i) == b'/' {
                        s = i + 1;
                    }
                    i += 1;
                }
                set_title(api, subslice(path, s, path.len()));
                return 1;
            }
            call_block(api, 0, CMD_SCAN_DIR, st as *const State);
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
            call_block(api, if st.view == 0 { 1 } else { 2 }, 0, st as *const State);
            1
        }
        KRX_OP_EXIT => 1,
        _ => 0,
    }
}

krx_entry!(app_entry);
