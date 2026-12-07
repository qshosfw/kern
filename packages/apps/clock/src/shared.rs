//! Shared zero-heap state, 13x21 big-digit renderer & Gregorian helpers for `clock.krx` (`P1 v2`).
#![allow(dead_code, unused_imports)]

pub use kern_sdk::util::{
    byte_at, copy_bytes, draw_key_badge, draw_key_badge_right, fill_bytes, push_u16_dec, set_byte,
    set_status_title as set_title, subslice,
};
use kern_sdk::{COLOR_CLEAR, COLOR_FILL, KrxApiTable, Op};

pub const TAB_CLOCK: u8 = 0;
pub const TAB_WATCH: u8 = 1;
pub const TAB_TIMER: u8 = 2;
pub const TAB_CAL: u8 = 3;

pub const TAB_TITLES: &[u8] = b"Clock\0Stopwatch\0Timer\0Calendar\0";
pub const WEEKDAYS: &[u8] = b"Sun\0Mon\0Tue\0Wed\0Thu\0Fri\0Sat\0";
pub const MONTHS: &[u8] = b"Jan\0Feb\0Mar\0Apr\0May\0Jun\0Jul\0Aug\0Sep\0Oct\0Nov\0Dec\0";

/// 7-segment bitmask for digits 0..=9 (`a=0, b=1, c=2, d=3, e=4, f=5, g=6`).
const SEG7: [u8; 10] = [0x3F, 0x06, 0x5B, 0x4F, 0x66, 0x6D, 0x7D, 0x07, 0x7F, 0x6F];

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

    // Tabs, key-repeat & kinetic UI animation
    pub tab: u8,
    pub held_key: u8,
    pub repeat_steps: u8,
    pub _pad: u8,
    pub repeat_ms: u16,
    pub dot_x: i16,
    pub dot_tx: i16,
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

/// Draws a crisp 13x21 px DeltaFW / VFO-style rounded 7-segment digit (`0..=9`).
#[inline(never)]
pub fn draw_big_digit(api: &KrxApiTable, x: i16, y: i16, d: u8) {
    let m = byte_at(&SEG7, (d as usize).min(9));
    // Horizontal bars (a=top, g=mid, d=bot): 9x3 centered with 2px side inset
    if (m & 0x01) != 0 {
        api.fill_rect(x + 2, y, 9, 3, COLOR_FILL);
    }
    if (m & 0x40) != 0 {
        api.fill_rect(x + 2, y + 9, 9, 3, COLOR_FILL);
    }
    if (m & 0x08) != 0 {
        api.fill_rect(x + 2, y + 18, 9, 3, COLOR_FILL);
    }
    // Vertical bars (f=top-L, b=top-R, e=bot-L, c=bot-R): 3x8
    if (m & 0x20) != 0 {
        api.fill_rect(x, y + 2, 3, 8, COLOR_FILL);
    }
    if (m & 0x02) != 0 {
        api.fill_rect(x + 10, y + 2, 3, 8, COLOR_FILL);
    }
    if (m & 0x10) != 0 {
        api.fill_rect(x, y + 11, 3, 8, COLOR_FILL);
    }
    if (m & 0x04) != 0 {
        api.fill_rect(x + 10, y + 11, 3, 8, COLOR_FILL);
    }
}

/// Draws a 2-digit big pair (`00..=99`, total width `29 px`: 13 + 3 + 13).
#[inline(never)]
pub fn draw_big_pair(api: &KrxApiTable, x: i16, y: i16, v: u8) {
    let tens = udiv(api, v as u32, 10) as u8;
    let ones = v - tens * 10;
    draw_big_digit(api, x, y, tens);
    draw_big_digit(api, x + 16, y, ones);
}

/// Draws a pulsing 3x21 big colon between two big digit pairs.
#[inline(never)]
pub fn draw_big_colon(api: &KrxApiTable, x: i16, y: i16, on: bool) {
    if on {
        api.fill_rect(x, y + 5, 3, 3, COLOR_FILL);
        api.fill_rect(x, y + 13, 3, 3, COLOR_FILL);
    }
}

/// Draws the animated 4-dot gliding tab indicator centered in the footer (`x = 50..78, y = 58`).
#[inline(never)]
pub fn draw_tab_dots(api: &KrxApiTable, st: &State) {
    let mut i = 0i16;
    while i < 4 {
        api.draw_rect(51 + i * 7, 58, 3, 3, COLOR_FILL);
        i += 1;
    }
    api.fill_rect(st.dot_x, 57, 7, 5, COLOR_FILL);
    api.clear_corners(st.dot_x, 57, 7, 5);
}
