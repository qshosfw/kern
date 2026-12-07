//! Zero-Zone-A-RAM Direct `LNG1` Localization Streamer.
//!
//! Keeps only `5 B` of static state (`ino`, `entry_count`, `flags`) and `0 B` of
//! `TRANSIENT_ARENA` (Zone A stays 100% free for background daemons and foreground
//! `.krx` apps). Streams translations directly from `/user/lang/<cc>.lng` via the
//! cached KernFS inode (`0` path walks per lookup) with raw UTF-8 and `FLAG_BPE`
//! decompression. Adding any new language costs `0 B` Flash and `0 B` RAM.

use gfx::media::{FILE_ID_LANG_PACK, LANG_PACK_FLAG_BPE, fnv1a_32};

#[repr(C)]
struct LeanLangState {
    ino: u16,
    entry_count: u16,
    flags: u8,
}

static mut LANG_STATE: LeanLangState = LeanLangState {
    ino: 0,
    entry_count: 0,
    flags: 0,
};

#[inline(always)]
pub fn zone_a_end_bytes() -> usize {
    0
}

#[inline(always)]
pub fn reset_arena_cache() {}

#[inline(always)]
pub fn bind_app<D: kernfs::BlockDevice>(_storage: &mut kernfs::KernFS<'_, D>, _path: &str) {}

#[inline(always)]
pub fn unbind_app() {}

#[cfg(not(test))]
#[inline(never)]
fn read_exact_ino(ino: u16, off: usize, dst: &mut [u8]) -> bool {
    crate::kern_fs().read_ino_at(ino, off, dst).unwrap_or(0) == dst.len()
}

#[cfg(not(test))]
#[inline(never)]
fn lookup_hash<'a>(key_hash: u32, out: &'a mut [u8]) -> Option<&'a str> {
    let st = unsafe { &*core::ptr::addr_of!(LANG_STATE) };
    let ino = st.ino;
    let count = st.entry_count as usize;
    let is_bpe = (st.flags & LANG_PACK_FLAG_BPE) != 0;
    let idx_base = if is_bpe {
        16 + utils::codec::BPE_DICT_BYTES
    } else {
        16
    };
    let mut lo = 0usize;
    let mut hi = count;
    let mut ent = [0u8; 8];
    let mut found = false;
    while lo < hi {
        let mid = (lo + hi) >> 1;
        if !read_exact_ino(ino, idx_base + (mid << 3), &mut ent) {
            return None;
        }
        let eh = u32::from_le_bytes([ent[0], ent[1], ent[2], ent[3]]);
        if eh == key_hash {
            found = true;
            break;
        } else if eh < key_hash {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    let slen = ent[7] as usize;
    if !found || slen == 0 {
        return None;
    }
    let soff = (u16::from_le_bytes([ent[4], ent[5]]) as usize) | ((ent[6] as usize) << 16);
    let pool_off = idx_base + (count << 3) + soff;
    let dec_len = if is_bpe {
        if slen > 64 {
            return None;
        }
        let sp = crate::services::staging_buf().as_mut_ptr();
        let dict_slice =
            unsafe { core::slice::from_raw_parts_mut(sp, utils::codec::BPE_DICT_BYTES) };
        let raw =
            unsafe { core::slice::from_raw_parts_mut(sp.add(utils::codec::BPE_DICT_BYTES), slen) };
        if !read_exact_ino(ino, 16, dict_slice) || !read_exact_ino(ino, pool_off, raw) {
            return None;
        }
        let dict: &[u8; utils::codec::BPE_DICT_BYTES] =
            unsafe { &*(sp as *const [u8; utils::codec::BPE_DICT_BYTES]) };
        utils::codec::bpe_expand(dict, raw, out)?
    } else {
        if slen > out.len()
            || !read_exact_ino(ino, pool_off, unsafe { out.get_unchecked_mut(..slen) })
        {
            return None;
        }
        slen
    };
    Some(unsafe { core::str::from_utf8_unchecked(out.get_unchecked(..dec_len)) })
}

fn stream_localize_hook<'a>(key: &str, prefer_short: bool, out: &'a mut [u8]) -> Option<&'a str> {
    #[cfg(not(test))]
    {
        let st = unsafe { &*core::ptr::addr_of!(LANG_STATE) };
        if st.ino < 2 || st.entry_count == 0 {
            return None;
        }
        let base_h = fnv1a_32(key.as_bytes());
        let short_h = (base_h ^ 0x1F).wrapping_mul(0x0100_0193);
        let hashes = if prefer_short {
            [short_h, base_h]
        } else {
            [base_h, 0]
        };
        for h in hashes {
            if h != 0
                && let Some(s) = lookup_hash(h, out)
            {
                return Some(s);
            }
        }
        None
    }
    #[cfg(test)]
    {
        let _ = (key, prefer_short, out, LANG_PACK_FLAG_BPE, fnv1a_32);
        None
    }
}

/// Bind or unbind `/user/lang/<cc>.lng` immediately (zero reboot, zero Zone A RAM).
#[inline(never)]
pub fn reload_os<D: kernfs::BlockDevice>(
    storage: &mut kernfs::KernFS<'_, D>,
    sys: &crate::config::SystemConfig,
) {
    let st = unsafe { &mut *core::ptr::addr_of_mut!(LANG_STATE) };
    st.ino = 0;
    let mut hook: Option<gfx::text::LocalizeHookFn> = None;
    if sys.lang_active != 0 {
        let path = sys.lang_path_str();
        let mut b = [0u8; 16];
        if !path.is_empty()
            && let Ok(ino) = storage.lookup_ino(path)
            && ino >= 2
            && storage.read_ino_at(ino, 0, &mut b).unwrap_or(0) == 16
            && u32::from_be_bytes([b[0], b[1], b[2], b[3]]) == FILE_ID_LANG_PACK
            && u16::from_le_bytes([b[4], b[5]]) >= 0x0100
        {
            st.ino = ino;
            st.entry_count = u16::from_le_bytes([b[6], b[7]]);
            st.flags = b[13];
            hook = Some(stream_localize_hook);
        }
    }
    gfx::text::set_localize_hook(hook);
}
