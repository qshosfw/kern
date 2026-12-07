//! Shared zero-heap state & Gregorian calendar helpers for `clock.krx` (`P1 v2`).
#![allow(dead_code, unused_imports)]

pub use kern_sdk::util::{
    byte_at, copy_bytes, draw_key_badge, draw_key_badge_right, fill_bytes, push_u16_dec, set_byte,
    set_status_title as set_title, subslice,
};
use kern_sdk::{
    ALIGN_CENTER, COLOR_CLEAR, COLOR_FILL, FONT_TOMTHUMB, KrxApiTable, Op, nth_packed_slice,
};

pub const TAB_CLOCK: u8 = 0;
pub const TAB_WATCH: u8 = 1;
pub const TAB_TIMER: u8 = 2;
pub const TAB_CAL: u8 = 3;

pub const TAB_NAMES: &[u8] = b"Clock\0Watch\0Timer\0Cal\0";
pub const WEEKDAYS: &[u8] = b"Sun\0Mon\0Tue\0Wed\0Thu\0Fri\0Sat\0";
pub const MONTHS: &[u8] = b"Jan\0Feb\0Mar\0Apr\0May\0Jun\0Jul\0Aug\0Sep\0Oct\0Nov\0Dec\0";

#[repr(C, align(4))]
pub struct State {
    // Wall-clock anchor (synced from kernel RTC_GET or manual Set Time)
    pub base_ticks_ms: u32,
    pub base_day_secs: u32,
    pub base_year: u16,
    pub base_mon: u8,
    pub base_day: u8,

    // Live computed wall-clock (updated every tick)
    pub cur_year: u16,
    pub cur_mon: u8,
    pub cur_day: u8,
    pub cur_hr: u8,
    pub cur_min: u8,
    pub cur_sec: u8,
    pub cur_wday: u8,
    pub cur_ms: u16,
    pub time_src: u8,   // 0=RTC, 1=Manual
    pub edit_mode: u8,  // 0=View, 1=Editing
    pub edit_field: u8, // 0=Hr, 1=Min, 2=Yr, 3=Mon, 4=Day

    // Stopwatch
    pub sw_running: u8,
    pub sw_lap_cnt: u8,
    pub tm_running: u8,
    pub sw_start_ms: u32,
    pub sw_accum_ms: u32,
    pub sw_laps: [u32; 3],

    // Countdown Timer
    pub tm_total_ms: u32,
    pub tm_rem_ms: u32,
    pub tm_last_ms: u32,
    pub tm_done: u8,

    // Calendar browser
    pub cal_mon: u8,
    pub cal_year: u16,

    // Tabs & kinetic UI animation
    pub tab: u8,
    pub _pad: u8,
    pub tab_x: i16,
    pub tab_tx: i16,
    pub slide_x: i16,
}

#[inline]
pub fn udiv(api: &KrxApiTable, n: u32, d: u32) -> u32 {
    api.call_op(Op::SysDiv, n as usize, d.max(1) as usize, 0) as u32
}

#[inline]
pub fn is_leap(api: &KrxApiTable, y: u16) -> bool {
    if (y & 3) != 0 {
        return false;
    }
    let y100 = udiv(api, y as u32, 100);
    if y100 * 100 != y as u32 {
        return true;
    }
    let y400 = udiv(api, y as u32, 400);
    y400 * 400 == y as u32
}

#[inline]
pub fn days_in_mon(api: &KrxApiTable, y: u16, m: u8) -> u8 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap(api, y) {
                29
            } else {
                28
            }
        }
        _ => 30,
    }
}

/// Sakamoto's weekday algorithm using hardware `Op::SysDiv` (`0 = Sun .. 6 = Sat`).
pub fn weekday_of(api: &KrxApiTable, y: u16, m: u8, d: u8) -> u8 {
    const T: [u8; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let yy = (if m < 3 { y.saturating_sub(1) } else { y }) as u32;
    let t = byte_at(&T, (m.saturating_sub(1) as usize).min(11)) as u32;
    let sum = yy + (yy >> 2) - udiv(api, yy, 100) + udiv(api, yy, 400) + t + d as u32;
    let q = udiv(api, sum, 7);
    (sum - q * 7) as u8
}

#[inline]
pub fn push_2d(api: &KrxApiTable, dst: &mut [u8], off: usize, v: u8) -> usize {
    let tens = udiv(api, v as u32, 10) as u8;
    let ones = v - tens * 10;
    set_byte(dst, off, b'0' + tens);
    set_byte(dst, off + 1, b'0' + ones);
    off + 2
}

/// Shared animated 4-tab top strip (`y = 9..17`).
#[inline(never)]
pub fn draw_tabs(api: &KrxApiTable, st: &State) {
    api.fill_rect(0, 0, 128, 18, COLOR_CLEAR);
    api.draw_line(0, 17, 127, 17, COLOR_FILL);
    api.fill_rect(st.tab_x, 9, 30, 8, COLOR_FILL);
    api.clear_corners(st.tab_x, 9, 30, 8);
    let mut i = 0u8;
    while i < 4 {
        let tx = 1 + (i as i16) * 32;
        let sel = i == st.tab;
        api.draw_text(
            tx + 15,
            15,
            nth_packed_slice(TAB_NAMES, i),
            FONT_TOMTHUMB,
            if sel { COLOR_CLEAR } else { COLOR_FILL },
            ALIGN_CENTER,
        );
        i += 1;
    }
}
