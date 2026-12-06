//! P1 v2 Block 2 (`PAGE_VM`): Sandboxed Permission-Gated Bytecode Runner (Console + Graphical).
#![no_std]
#![no_main]

mod shared;

use kern_sdk::{ALIGN_LEFT, COLOR_FILL, FONT_TOMTHUMB, KrxApiTable, Op, krx_entry, prop, sub};
use shared::*;

const STR_TAG: i32 = 0x4000_0000;

#[inline(never)]
fn read_u16(st: &mut ScriptState) -> u16 {
    let p = st.pc as usize;
    st.pc = (p + 2) as u16;
    (byte_at(&st.code, p) as u16) | ((byte_at(&st.code, p + 1) as u16) << 8)
}

#[inline(never)]
fn push(st: &mut ScriptState, v: i32) {
    let sp = st.sp as usize;
    if sp < MAX_STACK {
        unsafe { *st.stack.get_unchecked_mut(sp) = v };
        st.sp = (sp + 1) as u8;
    } else {
        st.vm_state = VM_ERR;
    }
}

#[inline(never)]
fn pop(st: &mut ScriptState) -> i32 {
    if st.sp > 0 {
        st.sp -= 1;
        unsafe { *st.stack.get_unchecked(st.sp as usize) }
    } else {
        0
    }
}

#[inline(never)]
fn str_arg<'a>(pool: &'a [u8], v: i32) -> &'a [u8] {
    if (v & STR_TAG) != 0 {
        let off = ((v >> 8) & 0xFF) as usize;
        let end = (off + ((v & 0xFF) as usize)).min(MAX_STRS);
        subslice(pool, off, end)
    } else {
        b""
    }
}

#[inline(never)]
fn val_slice<'a>(api: &KrxApiTable, pool: &'a [u8], v: i32, tmp: &'a mut [u8; 12]) -> &'a [u8] {
    if (v & STR_TAG) != 0 {
        str_arg(pool, v)
    } else {
        let mut p = 12usize;
        let mut u = v.unsigned_abs();
        loop {
            p -= 1;
            let (q, r) = udiv_mod(api, u, 10);
            set_byte(tmp, p, b'0' + (r as u8));
            u = q;
            if u == 0 || p <= 1 {
                break;
            }
        }
        if v < 0 {
            p -= 1;
            set_byte(tmp, p, b'-');
        }
        subslice(tmp, p, 12)
    }
}

#[inline(never)]
fn udiv_mod(api: &KrxApiTable, num: u32, den: u32) -> (u32, u32) {
    if den == 0 {
        return (0, 0);
    }
    let q = api.call_op(Op::SysDiv, num as usize, den as usize, 0) as u32;
    (q, num.wrapping_sub(q.wrapping_mul(den)))
}

const BI_PERM: [u8; 20] = [
    PERM_CONSOLE, PERM_CONSOLE,
    PERM_GFX, PERM_GFX, PERM_GFX, PERM_GFX, PERM_GFX, PERM_GFX,
    PERM_INPUT, 0,
    PERM_AUDIO, PERM_AUDIO,
    PERM_SYS, PERM_SYS, PERM_SYS, 0,
    PERM_SYS, PERM_SYS, PERM_SYS, PERM_SYS,
];

#[inline(never)]
fn exec_builtin(api: &KrxApiTable, st: &mut ScriptState, bi: u8, argc: u8) {
    let mut args = [0i32; 5];
    let n = (argc as usize).min(5);
    let mut k = n;
    while k > 0 {
        k -= 1;
        unsafe { *args.get_unchecked_mut(k) = pop(st) };
    }
    if bi >= 20 {
        return;
    }
    let req = unsafe { *BI_PERM.get_unchecked(bi as usize) };
    if req != 0 && (st.active_perms & req) == 0 {
        st.vm_state = VM_ERR;
        return;
    }
    if req == PERM_GFX {
        st.gfx_mode = 1;
    }
    let mut ret: i32 = 0;
    let (a0, a1, a2) = (args[0], args[1], args[2]);
    match bi {
        BI_PRINT => {
            if (st.con_count as usize) >= MAX_CON_LINES {
                st.con_count = 0;
            }
            let row = st.con_count as usize;
            st.con_count += 1;
            let dst = unsafe { st.con_lines.get_unchecked_mut(row) };
            let mut tmp = [0u8; 12];
            let s = val_slice(api, &st.str_pool, a0, &mut tmp);
            let p = copy_bytes(dst, 0, subslice(s, 0, s.len().min(CON_COLS - 1)));
            set_byte(dst, p, 0);
        }
        BI_CLS => {
            st.con_count = 0;
            st.gfx_mode = 0;
        }
        BI_CLEAR => api.clear(),
        BI_PIXEL | BI_RECT | BI_FILL | BI_LINE => {
            const DRAW_OPS: [u8; 4] = [
                sub::gfx_draw::FILL_RECT,
                sub::gfx_draw::RECT,
                sub::gfx_draw::FILL_RECT,
                sub::gfx_draw::LINE,
            ];
            let s_op = unsafe { *DRAW_OPS.get_unchecked((bi - BI_PIXEL) as usize) };
            let (p2, p3, c) = if bi == BI_PIXEL {
                (1u16, 1u16, a2)
            } else {
                (a2 as u16, args[3] as u16, args[4])
            };
            let _ = api.call_op(
                Op::GfxDraw,
                (s_op as usize) | (((c & 1) as usize) << 8),
                (a0 as u16 as usize) | ((a1 as u16 as usize) << 16),
                (p2 as usize) | ((p3 as usize) << 16),
            );
        }
        BI_TEXT => {
            let mut tmp = [0u8; 12];
            let slice = val_slice(api, &st.str_pool, a2, &mut tmp);
            api.draw_text(a0 as i16, a1 as i16, slice, FONT_TOMTHUMB, COLOR_FILL, ALIGN_LEFT);
        }
        BI_KEY => {
            ret = st.last_key as i32;
            st.last_key = 0;
        }
        BI_WAIT => st.wait_ms = (a0 as u16).min(5000),
        BI_BEEP => api.play_beep(a0 as u8),
        BI_TORCH | BI_PROP_SET => {
            let (pid, val) = if bi == BI_TORCH {
                (prop::FLASHLIGHT, u8::from(a0 != 0))
            } else {
                (a0 as u8, a1 as u8)
            };
            ret = i32::from(api.prop_set(pid, val));
        }
        BI_PROP | BI_BATT => {
            ret = api.prop_get(if bi == BI_BATT { prop::BATT_PCT } else { a0 as u8 }) as i32;
        }
        BI_TICK => ret = st.tick_ctr as i32,
        BI_RAND => {
            st.rng_state = st.rng_state.wrapping_mul(1664525).wrapping_add(1013904223);
            ret = udiv_mod(api, st.rng_state, a0 as u32).1 as i32;
        }
        BI_LAUNCH => ret = i32::from(api.launch_pkg(str_arg(&st.str_pool, a0))),
        BI_HANDOFF => ret = i32::from(api.ipc_handoff_put(a0 as u8, str_arg(&st.str_pool, a1))),
        _ => {}
    }
    push(st, ret);
}

fn step_vm(api: &KrxApiTable, st: &mut ScriptState) -> u32 {
    if st.vm_state != VM_RUNNING || st.wait_ms > 0 {
        return 0;
    }
    let mut budget = 160u16;
    let clen = st.code_len as usize;
    while budget > 0 && st.vm_state == VM_RUNNING && st.wait_ms == 0 {
        budget -= 1;
        let pc = st.pc as usize;
        if pc >= clen {
            st.vm_state = VM_DONE;
            break;
        }
        let op = byte_at(&st.code, pc);
        st.pc = (pc + 1) as u16;
        match op {
            OP_HALT => st.vm_state = VM_DONE,
            OP_PUSH_I16 => {
                let v = read_u16(st);
                push(st, v as i16 as i32);
            }
            OP_PUSH_STR => {
                let w = read_u16(st);
                push(st, STR_TAG | (((w & 0xFF) as i32) << 8) | ((w >> 8) as i32));
            }
            OP_LOAD | OP_STORE => {
                let slot = byte_at(&st.code, st.pc as usize) as usize;
                st.pc += 1;
                if op == OP_LOAD {
                    push(st, unsafe { *st.vars.get_unchecked(slot) });
                } else {
                    let v = pop(st);
                    unsafe { *st.vars.get_unchecked_mut(slot) = v };
                }
            }
            OP_POP => {
                let _ = pop(st);
            }
            OP_NEG | OP_NOT => {
                let a = pop(st);
                push(st, if op == OP_NEG { a.wrapping_neg() } else { i32::from(a == 0) });
            }
            OP_ADD | OP_SUB | OP_MUL | OP_DIV | OP_MOD | OP_AND | OP_OR | OP_EQ | OP_NE | OP_LT
            | OP_GT | OP_LE | OP_GE => {
                let b = pop(st);
                let a = pop(st);
                let r = match op {
                    OP_ADD => a.wrapping_add(b),
                    OP_SUB => a.wrapping_sub(b),
                    OP_MUL => a.wrapping_mul(b),
                    OP_DIV | OP_MOD => {
                        let (q, r) = udiv_mod(api, a.unsigned_abs(), b.unsigned_abs());
                        let v = if op == OP_DIV { q as i32 } else { r as i32 };
                        if (op == OP_DIV && ((a < 0) ^ (b < 0))) || (op == OP_MOD && a < 0) {
                            v.wrapping_neg()
                        } else {
                            v
                        }
                    }
                    OP_AND => i32::from(a != 0 && b != 0),
                    OP_OR => i32::from(a != 0 || b != 0),
                    OP_EQ => i32::from(a == b),
                    OP_NE => i32::from(a != b),
                    OP_LT => i32::from(a < b),
                    OP_GT => i32::from(a > b),
                    OP_LE => i32::from(a <= b),
                    _ => i32::from(a >= b),
                };
                push(st, r);
            }
            OP_JMP | OP_JZ => {
                let tgt = read_u16(st);
                if op == OP_JMP || pop(st) == 0 {
                    st.pc = tgt;
                }
            }
            OP_CALL => {
                let w = read_u16(st);
                exec_builtin(api, st, (w & 0xFF) as u8, (w >> 8) as u8);
            }
            OP_UCALL => {
                let w = read_u16(st);
                let fi = (w & 0xFF) as usize;
                let argc = (w >> 8) as usize;
                let base = unsafe { *st.func_param_base.get_unchecked(fi) } as usize;
                let pcnt = unsafe { *st.func_param_cnt.get_unchecked(fi) } as usize;
                let mut k = argc;
                while k > 0 {
                    k -= 1;
                    let v = pop(st);
                    if k < pcnt && base + k < MAX_VARS {
                        unsafe { *st.vars.get_unchecked_mut(base + k) = v };
                    }
                }
                let d = st.call_depth as usize;
                if d < MAX_CALL_DEPTH {
                    unsafe { *st.ret_pcs.get_unchecked_mut(d) = st.pc };
                    st.call_depth = (d + 1) as u8;
                    st.pc = unsafe { *st.func_pcs.get_unchecked(fi) };
                } else {
                    st.vm_state = VM_ERR;
                }
            }
            OP_RET => {
                if st.call_depth > 0 {
                    st.call_depth -= 1;
                    st.pc = unsafe { *st.ret_pcs.get_unchecked(st.call_depth as usize) };
                } else {
                    st.vm_state = VM_DONE;
                }
            }
            _ => st.vm_state = VM_ERR,
        }
    }
    1
}

fn page_entry(_cmd: u32, api: &KrxApiTable, arg: *const ()) -> u32 {
    if arg.is_null() {
        return 0;
    }
    let st = unsafe { &mut *(arg as *mut ScriptState) };
    step_vm(api, st)
}

krx_entry!(page_entry);
