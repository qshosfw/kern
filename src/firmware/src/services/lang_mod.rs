//! Ultra-Lean Bridge for Zero-Flash-Overhead Modular Localization (`/apps/lang.mod`).
//!
//! When `feature = "i18n"` is disabled, this compact bridge lets `/apps/lang.mod`
//! (a Zone A `service` stored on 2 MiB SPI NOR Flash) supply live `LNG1` translations
//! via `gfx::text::set_localize_hook`. When English is active or `/apps/lang.mod` is
//! absent, zero Zone A SRAM and zero SPI reads are used.

use core::sync::atomic::{AtomicU8, Ordering};

const IFACE_SVC_I18N: u16 = 0x4931;
const KRX_OP_I18N_LOC: u32 = 0x4C4F;
const KRX_OP_I18N_RELOAD: u32 = 0x4C52;

static I18N_SLOT: AtomicU8 = AtomicU8::new(0xFF);

#[repr(C)]
struct KrxLocReq {
    key_ptr: *const u8,
    out_ptr: *mut u8,
    key_len: u16,
    out_cap: u16,
    flags: u8,
}

#[repr(C)]
struct KrxPathReq {
    path_ptr: *const u8,
    path_len: u16,
}

#[inline(always)]
pub fn zone_a_end_bytes() -> usize {
    0
}

pub fn reset_arena_cache() {
    I18N_SLOT.store(0xFF, Ordering::Release);
    gfx::text::set_localize_hook(None);
}

#[inline(always)]
pub fn bind_app<D: kernfs::BlockDevice>(_storage: &mut kernfs::KernFS<'_, D>, _path: &str) {}

#[inline(always)]
pub fn unbind_app() {}

fn find_provider_pid() -> Option<kernel::proc::Pid> {
    crate::runtime::syscall::service_registry_mut()
        .entries
        .iter()
        .find(|e| e.provider_pid.0 != 0 && e.interface_id == IFACE_SVC_I18N)
        .map(|e| e.provider_pid)
}

fn resolve_i18n_slot() -> Option<usize> {
    let cached = I18N_SLOT.load(Ordering::Acquire);
    if cached != 0xFF {
        return Some(cached as usize);
    }
    let pid = find_provider_pid()?;
    let idx = crate::runtime::background::BgManager::find_slot_by_pid(pid.0)?;
    I18N_SLOT.store(idx as u8, Ordering::Release);
    Some(idx)
}

fn mod_localize_hook<'a>(key: &str, prefer_short: bool, out: &'a mut [u8]) -> Option<&'a str> {
    let slot = resolve_i18n_slot()?;
    let req = KrxLocReq {
        key_ptr: key.as_ptr(),
        out_ptr: out.as_mut_ptr(),
        key_len: key.len() as u16,
        out_cap: out.len() as u16,
        flags: u8::from(prefer_short),
    };
    let n = crate::runtime::background::BgManager::invoke_slot_op(
        slot,
        KRX_OP_I18N_LOC,
        &raw const req as *const (),
    ) as usize;
    if n == 0 || n > out.len() {
        return None;
    }
    // `LNG1` packs are validated NFC UTF-8 on creation; avoid pulling `utf8_str` into ROM.
    Some(unsafe { core::str::from_utf8_unchecked(out.get_unchecked(..n)) })
}

/// Reload or unload `/apps/lang.mod` when `SystemConfig::lang_active` / `lang_path` changes.
#[inline(never)]
pub fn reload_os<D: kernfs::BlockDevice>(
    _storage: &mut kernfs::KernFS<'_, D>,
    sys: &crate::config::SystemConfig,
) {
    if sys.lang_active == 0 {
        if let Some(pid) = find_provider_pid() {
            let _ = crate::runtime::background::BgManager::stop_pid(pid);
            crate::runtime::syscall::service_registry_mut().unbind_provider(pid);
        }
        reset_arena_cache();
        return;
    }

    if resolve_i18n_slot().is_none() {
        let _ = crate::runtime::launch_krx_package("/apps/lang.mod", 0);
    }

    let Some(slot) = resolve_i18n_slot() else {
        reset_arena_cache();
        return;
    };
    let path = sys.lang_path_str();
    let req = KrxPathReq {
        path_ptr: path.as_ptr(),
        path_len: path.len() as u16,
    };
    let ok = crate::runtime::background::BgManager::invoke_slot_op(
        slot,
        KRX_OP_I18N_RELOAD,
        &raw const req as *const (),
    );
    gfx::text::set_localize_hook((ok != 0).then_some(mod_localize_hook));
}
