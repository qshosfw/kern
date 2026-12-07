//! Shared State & KernLink v2 Wire Protocol for `usb_link.mod` (`P1 v2`, `0 B` Flash).
#![allow(dead_code, unused_imports)]

pub use kern_sdk::util::{
    byte_at, call_paged, copy_bytes, draw_key_badge, draw_key_badge_right, fill_bytes,
    push_u16_dec, set_byte, set_status_title, subslice, subslice_mut,
};

pub const PIN_DATA: u8 = 5; // PA11 (USB_DM)
pub const PIN_CLK: u8 = 6;  // PA12 (USB_DP)

pub const PAGE_INFO: u8 = 0;
pub const PAGE_SYNC: u8 = 1;
pub const PAGE_REMOTE: u8 = 2;

pub const TAB_INFO: u8 = 0;
pub const TAB_CHAT: u8 = 1;
pub const TAB_SYNC: u8 = 2;
pub const TAB_REMOTE: u8 = 3;

// KernLink v2 synchronous framed packet types
pub const LK_SYNC: u8 = 0xA5;
pub const PKT_HELLO: u8 = 0x01;
pub const PKT_INFO_REQ: u8 = 0x02;
pub const PKT_INFO_RSP: u8 = 0x03;
pub const PKT_FILE_PUT: u8 = 0x10;
pub const PKT_CHAT: u8 = 0x20;
pub const PKT_REMOTE_KEY: u8 = 0x30;
pub const PKT_SCREEN_ROW: u8 = 0x31;
pub const PKT_ACK: u8 = 0x06;
pub const PKT_NACK: u8 = 0x15;

// Queued TX command from paged UI to main.rs PHY engine
pub const ACT_NONE: u8 = 0;
pub const ACT_PROBE: u8 = 1;
pub const ACT_SEND_CHAT: u8 = 2;
pub const ACT_PUSH_FILE: u8 = 3;
pub const ACT_REMOTE_KEY: u8 = 4;

#[repr(C, align(4))]
pub struct LinkState {
    pub tab: u8,
    pub peer_online: u8,
    pub role: u8, // 0=Scan, 1=Leader, 2=Follower
    pub sel: u8,
    pub seq: u8,
    pub pending_act: u8,
    pub pending_arg: u8,
    pub peer_batt_pct: u8,
    pub peer_batt_mv: u16,
    pub peer_procs: u8,
    pub peer_abi: u8,
    pub peer_last_key: u8,
    pub tx_ok: u16,
    pub rx_ok: u16,
    pub crc_err: u16,
    pub bytes_kb: u16,
    pub remote_rows: u8,
    pub chat_rx: [u8; 24],
    pub chat_tx: [u8; 24],
    pub remote_fb: [u8; 256], // 64x32 live peer viewport (8 bytes/row * 32 rows)
    pub tx_buf: [u8; 160],
    pub rx_buf: [u8; 160],
    pub fmt: [u8; 28],
}
