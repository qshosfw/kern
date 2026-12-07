//! Shared State for `usb_hid.mod` — Full Composite USB 2.0 HID Engine
//! (Keyboard + Consumer Media + Mouse/Wheel + `/user/hid_macros.txt` Deck + Simultaneous CDC).
#![allow(dead_code, unused_imports)]

pub use kern_sdk::util::{
    byte_at, call_paged, copy_bytes, draw_key_badge, draw_key_badge_right, fill_bytes, push_u16_dec,
    set_byte, set_status_title, subslice,
};
use kern_sdk::types::KrxUsbExt;

pub const MODE_MOUSE: u8 = 0;
pub const MODE_MEDIA: u8 = 1;
pub const MODE_MACRO: u8 = 2;
pub const MODE_BRIDGE: u8 = 3;

pub const MAX_MACROS: usize = 8;
pub const MACRO_LEN: usize = 32;

#[repr(C, align(4))]
pub struct HidState {
    pub ext: KrxUsbExt,
    pub cfg: [u8; 100],
    pub rep: [u8; 126],
    pub mode: u8,
    pub macro_sel: u8,
    pub macro_count: u8,
    pub custom_macros: u8,
    pub typing: u8,
    pub type_pos: u8,
    pub type_release: u8,
    pub mouse_btn: u8,
    pub ptt_held: u8,
    pub tx_count: u16,
    pub macros: [[u8; MACRO_LEN]; MAX_MACROS],
    pub type_buf: [u8; MACRO_LEN],
    pub fmt: [u8; 28],
}
