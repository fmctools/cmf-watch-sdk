// Deep-sleep hardware app alarms for Watch 3 Pro (jx402_08 1.0.1.77), ported from fw/wp2-stub/src/alarm.rs.
// Registers a monotonic (`is_tod = 0`) entry in the stock `period_task` table (`0x100E_1F8D`) so native Rust apps
// can wake the watch from deep sleep via `StubRam.alarm`.
// Persists alarms across reboots in `/NAND:/wp2apps/alarm.cfg` (u32 UTC seconds per slot, 0 = none).
use crate::{ble, fs};
use core::ffi::c_void;
use core::mem::transmute;
use core::sync::atomic::Ordering;
use wp2_core::alarm::{due, next_ms, restore, TAKEN};
use wp2_core::layout::{DIR, SLOTS_MAX};
use wp2_core::model::WP3 as M;

const PERIOD_SUBTASK_INSERT: usize = 0x100E_1F8D;
const CLOCK_MS: usize = 0x100E_1B31; // monotonic u64 ms across deep sleep (is_tod = 0)
const LIGHT_ID: u32 = 0x0148; // free wake-lock id after WP3_VIEW_ID (0x147)
const LIGHT_MS: u32 = 5_000;
const NONE: u8 = 0xFF;
const FILE: &[u8] = b"/NAND:/wp2apps/alarm.cfg\0";
// 1-byte boot flag in the unused tail of the 4 KiB StubRam reservation (StubRam itself is asserted <= 0xE00 bytes).
const ALARMS_RESTORED_ADDR: u32 = M.stub_ram + 0xFF8;
type Kept = [u8; 4 * SLOTS_MAX as usize];

#[repr(C)]
struct Ops {
    process: extern "C" fn(u32, u32, *mut c_void),
    check: extern "C" fn(u32, u32, *mut c_void) -> bool,
    timeout: extern "C" fn(u32, u32, *mut c_void) -> i32,
}

static OPS: Ops = Ops { process, check, timeout };

macro_rules! stock {
    ($addr:expr, fn($($t:ty),*) -> $r:ty) => {
        unsafe { transmute::<usize, extern "C" fn($($t),*) -> $r>($addr as usize) }
    };
}

pub fn init_ram() {
    unsafe { (ALARMS_RESTORED_ADDR as *mut u8).write_volatile(0) };
}

fn alarms_already_restored() -> bool {
    unsafe { (ALARMS_RESTORED_ADDR as *const u8).read_volatile() != 0 }
}

fn mark_alarms_restored() {
    unsafe { (ALARMS_RESTORED_ADDR as *mut u8).write_volatile(1) };
}

fn utc() -> u32 {
    stock!(M.utc_now.unwrap(), fn() -> u32)()
}

fn put(kept: &mut Kept, slot: u8, at: u32) {
    let i = 4 * usize::from(slot);
    kept[i..i + 4].copy_from_slice(&at.to_le_bytes());
}

fn read_kept() -> Kept {
    let mut f: fs::File = [0; 0x2C];
    let mut kept: Kept = [0; 4 * SLOTS_MAX as usize];
    if fs::open(&mut f, FILE, fs::READ) >= 0 {
        if !fs::read_exact(&mut f, &mut kept) {
            kept.fill(0);
        }
        fs::close(&mut f);
    }
    kept
}

fn write_kept(kept: &Kept) {
    let _ = fs::mkdir(DIR);
    let mut f: fs::File = [0; 0x2C];
    if fs::open(&mut f, FILE, fs::WRITE | fs::CREATE) >= 0 {
        let _ = fs::write(&mut f, kept);
        let _ = fs::sync(&mut f);
        fs::close(&mut f);
    }
}

/// Restores saved alarms from `/NAND:/wp2apps/alarm.cfg` once per boot after NAND is mounted.
pub fn boot() {
    if alarms_already_restored() {
        return;
    }
    let find: extern "C" fn(*mut u32, *const u8, *mut usize) -> i32 =
        unsafe { transmute(M.fs_find_mount as usize) };
    let mut mp = 0u32;
    if find(&mut mp, FILE.as_ptr(), core::ptr::null_mut()) < 0 || mp == 0 {
        return;
    }
    mark_alarms_restored();
    let mut kept = read_kept();
    let (old, now, ram) = (kept, utc(), ble::ram());
    let mut any = false;
    for slot in 0..crate::SLOTS {
        let i = 4 * usize::from(slot);
        let at = u32::from_le_bytes([kept[i], kept[i + 1], kept[i + 2], kept[i + 3]]);
        let Some((ms, missed)) = restore(at, now) else { continue };
        if missed {
            put(&mut kept, slot, 0);
        }
        ram.alarms[usize::from(slot)] = clock().wrapping_add(ms) | 1;
        any = true;
    }
    if kept != old {
        write_kept(&kept);
    }
    if any {
        arm();
    }
}

/// `StubRam.alarm`: schedule `slot`'s alarm in `delay_ms` (0 = cancel, `TAKEN` = delivered).
pub extern "C" fn wp3_alarm(slot: u8, delay_ms: u32) {
    if slot >= crate::SLOTS {
        return;
    }
    let ram = ble::ram();
    let set = delay_ms != 0 && delay_ms != TAKEN;
    if delay_ms != TAKEN {
        let bit = !(1u32 << slot);
        ram.alarm_due.fetch_and(bit, Ordering::AcqRel);
        ram.alarm_told.fetch_and(bit, Ordering::AcqRel);
        ram.alarms[usize::from(slot)] = if set {
            clock().wrapping_add(delay_ms) | 1
        } else {
            0
        };
        arm();
    } else if ram.alarms[usize::from(slot)] != 0 {
        // Match WP2: don't wipe an alarm the app already rescheduled before TAKEN arrived.
        return;
    }
    let mut kept = read_kept();
    let old = kept;
    let at = if set { utc().saturating_add(delay_ms.div_ceil(1000)) } else { 0 };
    put(&mut kept, slot, at);
    if kept != old {
        write_kept(&kept);
    }
}

fn arm() {
    let insert = stock!(PERIOD_SUBTASK_INSERT, fn(usize, *const Ops, u32, u32, u32, u32) -> i32);
    let _ = insert(0, &OPS, 0, 0, 0, 0);
}

pub fn clock() -> u32 {
    stock!(CLOCK_MS, fn() -> u64)() as u32
}

extern "C" fn check(now: u32, _: u32, _: *mut c_void) -> bool {
    let ram = ble::ram();
    due(ram.alarm_light, now) || ram.alarms.iter().any(|&at| due(at, now))
}

extern "C" fn timeout(now: u32, _: u32, _: *mut c_void) -> i32 {
    let ram = ble::ram();
    next_ms(ram.alarms.iter().copied().chain([ram.alarm_light]), now)
}

extern "C" fn process(now: u32, _: u32, _: *mut c_void) {
    let ram = ble::ram();
    if due(ram.alarm_light, now) {
        ram.alarm_light = 0;
        stock!(M.wake_unlock, fn(u32) -> ())(LIGHT_ID);
    }
    for slot in 0..crate::SLOTS {
        let at = &mut ram.alarms[usize::from(slot)];
        if due(*at, now) {
            *at = 0;
            ring(slot, now);
        }
    }
}

fn ring(slot: u8, now: u32) {
    let ram = ble::ram();
    ram.alarm_due.fetch_or(1 << slot, Ordering::AcqRel);
    // Always acquire the 5 s screen wake lock even if the app is already running.
    if ram.alarm_light == 0 {
        stock!(M.wake_lock, fn(u32) -> ())(LIGHT_ID);
    }
    ram.alarm_light = now.wrapping_add(LIGHT_MS) | 1;
    let up = ram.loader_state == 1;
    if up
        && (ram.loader_view == M.menu_view as u16
            || (ram.running_slot == slot && ram.running_slot != NONE && ram.loader_focus != 0))
    {
        return;
    }
    ram.launch = (slot + 1) | wp2_core::layout::LAUNCH_BACK;
    stock!(M.view_open, fn(u32, u32) -> i32)(M.menu_view, 0);
}
