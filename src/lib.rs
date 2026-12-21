//! Configurable Stash Bag Capacity mod for PengVIn ModLoader ABI v1.6.
//!
//! Hooks `ITEMDATABASE::_ITEMDATABASE_DOES_ITEM_HAVE_ANY_TAG` (`0x03E8CA20`, build 1.0.2.1)
//! through PengVIn's shared detour chain (`host.raw().detours`) and scales down the returned
//! volume category index (`0..=18`) for the 19-entry stash bag loot volume query (`args[2] == 0x13`).

use std::mem::{offset_of, size_of};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64, AtomicUsize, Ordering};

use pengvin_mod::config::ConfigId;
use pengvin_mod::detours::{DetourDesc, DetoursApi, HOOK_OK};
use pengvin_mod::{Host, HostApi, LogLevel, NativeMod, declare_mod};

const TITLE_TIMESTAMP_1_0_2_1: u32 = 1_794_606_036;
const TAG_LOOKUP_HANDLER_RVA: usize = 0x03E8_CA20;
const STASH_VOLUME_TAG_COUNT: i32 = 0x13;
const MAX_VOLUME_BUCKET: i32 = 18;

const MODE_VANILLA: u32 = 0;
const MODE_LIGHT: u32 = 1;
const MODE_MEDIUM: u32 = 2;
const MODE_LARGE: u32 = 3;
const MODE_MAX: u32 = 4;
const MODE_CUSTOM: u32 = 5;

const MODE_OPTIONS: &[&str] = &[
    "Vanilla (Normal)",
    "Increased (~2x)",
    "High (~3x)",
    "Very High (~5x)",
    "Maximum (Near-Unlimited)",
    "Custom (Use Sliders Below)",
];

static HOST_PTR: AtomicUsize = AtomicUsize::new(0);
static ORIG_HANDLER: AtomicUsize = AtomicUsize::new(0);
static DETOUR_HANDLE: AtomicU64 = AtomicU64::new(0);

static CFG_ENABLED: AtomicBool = AtomicBool::new(true);
static CFG_MODE: AtomicU32 = AtomicU32::new(MODE_MAX);
static CFG_MAX_BUCKET: AtomicI32 = AtomicI32::new(0);
static CFG_REDUCE_BY: AtomicI32 = AtomicI32::new(0);

type TagLookupFn = unsafe extern "win64" fn(*mut u8);

#[inline]
fn is_readable(addr: usize, len: usize) -> bool {
    let host = HOST_PTR.load(Ordering::Acquire) as *const HostApi;
    if host.is_null() || addr == 0 {
        return false;
    }
    // SAFETY: `HOST_PTR` is valid from `init` until `shutdown`.
    unsafe { ((*host).memory.is_readable)(addr, len) }
}

#[inline]
fn adjust_bucket(orig: i32) -> i32 {
    let clamped = orig.clamp(0, MAX_VOLUME_BUCKET);
    match CFG_MODE.load(Ordering::Relaxed) {
        MODE_VANILLA => clamped,
        MODE_LIGHT => clamped / 2,
        MODE_MEDIUM => clamped / 3,
        MODE_LARGE => clamped / 5,
        MODE_MAX => 0,
        MODE_CUSTOM => {
            let cap = CFG_MAX_BUCKET.load(Ordering::Relaxed).clamp(0, MAX_VOLUME_BUCKET);
            let sub = CFG_REDUCE_BY.load(Ordering::Relaxed).clamp(0, MAX_VOLUME_BUCKET);
            clamped.saturating_sub(sub).min(cap).max(0)
        }
        _ => clamped,
    }
}

unsafe extern "win64" fn tag_lookup_detour(ctx: *mut u8) {
    let orig_addr = ORIG_HANDLER.load(Ordering::Acquire);
    if orig_addr == 0 {
        return;
    }
    // SAFETY: `orig_addr` is the Win64 trampoline populated by PengVIn's detour chain.
    let orig: TagLookupFn = unsafe { std::mem::transmute(orig_addr) };

    let mut out_index: *mut i32 = std::ptr::null_mut();
    let active = CFG_ENABLED.load(Ordering::Relaxed) && CFG_MODE.load(Ordering::Relaxed) != MODE_VANILLA;
    if active && is_readable(ctx as usize, 16) {
        // SAFETY: `ctx` readability checked above; `ctx[0]` holds the argument array pointer.
        let args = unsafe { *(ctx as *const usize) };
        if args >= 0x10000 && is_readable(args, 32) {
            // SAFETY: 4 u64 argument cells checked readable.
            let tag_count = unsafe { (*(args as *const u64).add(2) as u32) as i32 };
            let out_ptr = unsafe { *(args as *const u64).add(3) as usize };
            if tag_count == STASH_VOLUME_TAG_COUNT && out_ptr >= 0x10000 && is_readable(out_ptr, 4) {
                out_index = out_ptr as *mut i32;
            }
        }
    }

    // SAFETY: forward the exact native context to the original handler.
    unsafe { orig(ctx) };

    if !out_index.is_null() && is_readable(ctx as usize + 8, 8) {
        // SAFETY: `ctx + 8` holds the return array pointer.
        let results = unsafe { *((ctx as usize + 8) as *const usize) };
        if results >= 0x10000 && is_readable(results, 8) {
            // SAFETY: `results[0]` is the BOOL return value of `_ITEMDATABASE_DOES_ITEM_HAVE_ANY_TAG`.
            let matched = unsafe { *(results as *const u64) } != 0;
            if matched && is_readable(out_index as usize, 4) {
                // SAFETY: `out_index` points to the script's matched-tag index output cell.
                let orig_bucket = unsafe { *out_index };
                if (0..=MAX_VOLUME_BUCKET).contains(&orig_bucket) {
                    let new_bucket = adjust_bucket(orig_bucket);
                    unsafe { *out_index = new_bucket };
                }
            }
        }
    }
}

unsafe extern "C" fn on_enabled_change(_user: usize, _id: ConfigId, val: bool) {
    CFG_ENABLED.store(val, Ordering::Relaxed);
}

unsafe extern "C" fn on_mode_change(_user: usize, _id: ConfigId, idx: u32) {
    CFG_MODE.store(idx, Ordering::Relaxed);
}

unsafe extern "C" fn on_max_bucket_change(_user: usize, _id: ConfigId, val: i64) {
    CFG_MAX_BUCKET.store(val.clamp(0, MAX_VOLUME_BUCKET as i64) as i32, Ordering::Relaxed);
}

unsafe extern "C" fn on_reduce_by_change(_user: usize, _id: ConfigId, val: i64) {
    CFG_REDUCE_BY.store(val.clamp(0, MAX_VOLUME_BUCKET as i64) as i32, Ordering::Relaxed);
}

fn has_detours_api(raw: *const HostApi) -> bool {
    if raw.is_null() {
        return false;
    }
    let need = offset_of!(HostApi, detours) + size_of::<DetoursApi>();
    // SAFETY: `raw` is provided by PengVIn and always has `size` at offset 4.
    unsafe { (*raw).size as usize >= need }
}

struct StashBagMod {
    host: Host,
}

impl NativeMod for StashBagMod {
    fn init(host: Host) -> Result<Self, String> {
        let raw: *const HostApi = host.raw();
        HOST_PTR.store(raw as usize, Ordering::Release);

        let ts = host.title_timestamp();
        if ts != TITLE_TIMESTAMP_1_0_2_1 {
            host.log(
                LogLevel::Warn,
                &format!(
                    "Stash Bag Capacity: unsupported title timestamp {ts} (expected {TITLE_TIMESTAMP_1_0_2_1}); inactive"
                ),
            );
            return Ok(Self { host });
        }
        if !has_detours_api(raw) {
            host.log(
                LogLevel::Warn,
                "Stash Bag Capacity: PengVIn ABI 1.6 detours API unavailable; inactive",
            );
            return Ok(Self { host });
        }

        let target = host.title_base().wrapping_add(TAG_LOOKUP_HANDLER_RVA);
        let desc = DetourDesc {
            size: size_of::<DetourDesc>() as u32,
            flags: 0,
            target,
            expected: std::ptr::null(),
            expected_len: 0,
            detour: tag_lookup_detour as *const () as usize,
            out_original: ORIG_HANDLER.as_ptr(),
        };
        let mut handle: u64 = 0;
        let st = unsafe { ((*raw).detours.install)((*raw).detours.ctx, &desc, &mut handle) };
        if st != HOOK_OK || handle == 0 {
            host.log(
                LogLevel::Warn,
                &format!("Stash Bag Capacity: detour install failed at 0x{target:x} (status={st})"),
            );
            return Ok(Self { host });
        }

        DETOUR_HANDLE.store(handle, Ordering::Release);
        host.log(
            LogLevel::Info,
            "Stash Bag Capacity 1.0.0 ready (ABI 1.6 detour installed)",
        );
        Ok(Self { host })
    }

    fn register(&self, host: Host) -> Result<(), String> {
        let cfg = host.config();
        if let Some(id) = cfg.register_bool(
            "enabled",
            "Enable Stash Bag Capacity",
            "Toggle stash bag volume reduction on or off live without restarting.",
            true,
            Some(on_enabled_change),
            0,
        ) {
            CFG_ENABLED.store(cfg.get_bool(id), Ordering::Relaxed);
        }

        if let Some(id) = cfg.register_choice(
            "mode",
            "Capacity Mode",
            "How much extra loot fits in a stash bag. Maximum makes every item take the smallest possible space.",
            MODE_OPTIONS,
            MODE_MAX,
            Some(on_mode_change),
            0,
        ) {
            CFG_MODE.store(cfg.get_choice(id), Ordering::Relaxed);
        }

        if let Some(id) = cfg.register_int(
            "max_bucket",
            "Custom Max Item Size",
            "Custom mode only: caps how big any loot item can count as (0 = tiniest / fits the most, 18 = normal max size).",
            0,
            0,
            MAX_VOLUME_BUCKET as i64,
            1,
            Some(on_max_bucket_change),
            0,
        ) {
            CFG_MAX_BUCKET.store(cfg.get_int(id).clamp(0, MAX_VOLUME_BUCKET as i64) as i32, Ordering::Relaxed);
        }

        if let Some(id) = cfg.register_int(
            "reduce_by",
            "Custom Size Reduction",
            "Custom mode only: shrinks every loot item by this many size tiers (0 = no change, higher = more loot fits).",
            0,
            0,
            MAX_VOLUME_BUCKET as i64,
            1,
            Some(on_reduce_by_change),
            0,
        ) {
            CFG_REDUCE_BY.store(cfg.get_int(id).clamp(0, MAX_VOLUME_BUCKET as i64) as i32, Ordering::Relaxed);
        }

        Ok(())
    }

    fn shutdown(&self) {
        let handle = DETOUR_HANDLE.swap(0, Ordering::AcqRel);
        let raw = self.host.raw();
        if handle != 0 && has_detours_api(raw) {
            // SAFETY: `handle` is live and owned by this mod.
            unsafe { ((*raw).detours.remove)((*raw).detours.ctx, handle) };
        }
        HOST_PTR.store(0, Ordering::Release);
    }
}

declare_mod!(StashBagMod);
