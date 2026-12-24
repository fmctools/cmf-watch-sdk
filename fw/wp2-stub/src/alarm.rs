//! Alarms for apps (stub 28, docs/abi-1.4.md "Alarms"): one per slot, in RAM. The loader sets one through
//! `StubRam.alarm`, the stub keeps it: the loader block and the app are gone when it is due. One entry in the stock's
//! period_task table (docs/recon.md, "Period tasks") sets the hardware alarm that wakes the watch from deep sleep, as
//! the stock alarm clock's does. Due: the screen goes on for LIGHT_MS and the slot's bit in `alarm_due` is set; the
//! loader hands the app an ALARM event (fw/wp2-loader/src/alarm.rs). An app that does not run is opened first.

use core::ffi::c_void;
use core::mem::transmute;
use core::sync::atomic::Ordering;
use wp2_core::alarm::{due, next_ms};
use wp2_core::layout::{stub_ram, VIEW_ID};
use wp2_core::stock::{WAKE_LOCK, WAKE_UNLOCK};

const OPEN_VIEW: usize = 0x1018_98BD;
const REGISTER: usize = 0x101B_9F09;
const CLOCK_MS: usize = 0x100E_5B59; // u64 ms, counts through deep sleep
const LIGHT_ID: u32 = 0xF3; // ids 0xF0..0xF2 are the loader's
const LIGHT_MS: u32 = 5000;
const NONE: u8 = 0xFF;

#[repr(C)]
struct Ops {
    process: extern "C" fn(u32, u32, *mut c_void),
    check: extern "C" fn(u32, u32, *mut c_void) -> bool,
    timeout: extern "C" fn(u32, u32, *mut c_void) -> i32,
}

static OPS: Ops = Ops { process, check, timeout };

/// `StubRam.alarm`, any thread: the slot's alarm in `delay_ms`, 0 = none.
pub extern "C" fn wp2_alarm(slot: u8, delay_ms: u32) {
    if slot >= crate::SLOTS {
        return;
    }
    let ram = stub_ram();
    let bit = !(1 << slot);
    ram.alarm_due.fetch_and(bit, Ordering::AcqRel);
    ram.alarm_told.fetch_and(bit, Ordering::AcqRel);
    ram.alarms[usize::from(slot)] = if delay_ms == 0 { 0 } else { clock().wrapping_add(delay_ms) | 1 };
    arm();
}

// the stock finds the entry by its process fn and starts it anew, which also plans the next wake
fn arm() {
    let register: extern "C" fn(*const Ops, u32, u32) -> i32 = unsafe { transmute(REGISTER) };
    register(&OPS, 0, 0);
}

fn clock() -> u32 {
    let ms: extern "C" fn() -> u64 = unsafe { transmute(CLOCK_MS) };
    ms() as u32
}

extern "C" fn check(now: u32, _: u32, _: *mut c_void) -> bool {
    let ram = stub_ram();
    due(ram.alarm_light, now) || ram.alarms.iter().any(|&at| due(at, now))
}

extern "C" fn timeout(now: u32, _: u32, _: *mut c_void) -> i32 {
    let ram = stub_ram();
    next_ms(ram.alarms.iter().copied().chain([ram.alarm_light]), now)
}

// the stock's work queue, not the UI thread: no file I/O here
extern "C" fn process(now: u32, _: u32, _: *mut c_void) {
    let ram = stub_ram();
    if due(ram.alarm_light, now) {
        ram.alarm_light = 0;
        lock(WAKE_UNLOCK);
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
    let ram = stub_ram();
    ram.alarm_due.fetch_or(1 << slot, Ordering::AcqRel);
    if ram.alarm_light == 0 {
        lock(WAKE_LOCK);
    }
    ram.alarm_light = now.wrapping_add(LIGHT_MS) | 1;
    // the loader's tick takes it from here: its menu or an app is open, or the app is the face or the page shown
    let up = ram.loader_state == 1;
    if up && (ram.loader_view == VIEW_ID || (ram.running_slot == slot && ram.running_slot != NONE && ram.loader_focus != 0)) {
        return;
    }
    ram.launch = slot + 1;
    let open: extern "C" fn(u32, u32) -> i32 = unsafe { transmute(OPEN_VIEW) };
    open(VIEW_ID.into(), 0);
}

fn lock(f: u32) {
    let f: extern "C" fn(u32) = unsafe { transmute(f as usize) };
    f(LIGHT_ID);
}
