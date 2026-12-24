//! Stub 38: the stock's firmware upgrade screen (an arc and the percent, with our own line under it) while a host replaces the
//! loader or the app on the face or an app page that is in view. The screen takes the focus from that view, so it is
//! the case of a page behind the face (ble.rs `end`): when it closes, the view's FOCUS loads the new files.

use core::ffi::c_void;
use core::mem::transmute;
use wp2_core::layout::{stub_ram, StubRam, LOADER_SLOT};
use wp2_core::stock::{LV_LABEL_SET_TEXT, LV_TIMER_CREATE, LV_TIMER_DEL, MSGBOX_POPUP, SYS_CLOCK_TICK_GET, WAKE_LOCK, WAKE_UNLOCK};

// docs/recon.md, "Upgrade screen". It takes the button and the swipe back, so only this module closes it.
const SCREEN: u32 = 0x114;
const MSGBOX_CLOSE: u32 = 0x101B_9EF7;
const SET_PERCENT: u32 = 0x1006_B39D;
// LVGL's timer list (_lv_ll_t {node size, head, tail}, a node's next at size + 4); the screen's paint timer has its
// data as user_data, the label of the text line is in there
const TIMERS: u32 = 0x3802_B0D8;
const PAINT: u32 = 0x101A_E017;
const TIMER_CB: u32 = 8;
const TIMER_DATA: u32 = 0xC;
const LABEL: u32 = 0x1C;
const LIGHT_ID: u32 = 0xF4; // ids 0xF0..0xF3 are the loader's and the alarms'
/// the host went silent (out of range, its app killed): the screen closes
const QUIET_MS: u32 = 15_000;

fn call(f: u32, a: u32, b: u32) {
    let f: extern "C" fn(u32, u32) = unsafe { transmute(f as usize) };
    f(a, b);
}

fn now() -> u32 {
    let tick: extern "C" fn() -> u64 = unsafe { transmute(SYS_CLOCK_TICK_GET as usize) };
    tick() as u32
}

fn rd(a: u32) -> u32 {
    unsafe { (a as *const u32).read_volatile() }
}

/// The stock's "Upgrading..." reads as a firmware upgrade: ours says what it is.
fn caption(ram: &StubRam) {
    let mut t = rd(TIMERS + 4);
    while t != 0 {
        if rd(t + TIMER_CB) == PAINT {
            let label = rd(rd(t + TIMER_DATA) + LABEL);
            let text: &[u8] =
                if ram.xfer_slot == LOADER_SLOT { b"Updating loader...\0" } else { b"Updating app...\0" };
            return call(LV_LABEL_SET_TEXT, label, text.as_ptr() as u32);
        }
        t = rd(t + rd(TIMERS) + 4);
    }
}

/// BLE thread, as `percent`
pub fn open(ram: &mut StubRam) {
    ram.update_at = now() | 1;
    call(SET_PERCENT, 0, 0);
    call(WAKE_LOCK, LIGHT_ID, 0);
    call(MSGBOX_POPUP, SCREEN, 0);
}

pub fn percent(ram: &mut StubRam, percent: u32) {
    if ram.update_at != 0 {
        ram.update_at = now() | 1;
        call(SET_PERCENT, percent, 0);
    }
}

/// any thread
pub fn close(ram: &mut StubRam) {
    if ram.update_at != 0 {
        ram.update_at = 0;
        call(MSGBOX_CLOSE, SCREEN, 0);
        call(WAKE_UNLOCK, LIGHT_ID, 0);
    }
}

/// UI thread, the view under the screen lost the focus (the screen is laid out by then): sets its text and looks after a silent host until the screen is closed.
pub fn watch(ram: &mut StubRam) {
    caption(ram);
    let create: extern "C" fn(extern "C" fn(*mut c_void), u32, *mut c_void) -> *mut c_void =
        unsafe { transmute(LV_TIMER_CREATE as usize) };
    if create(tick, 1000, core::ptr::null_mut()).is_null() {
        close(ram); // nobody would close it if the host went away
    }
}

extern "C" fn tick(timer: *mut c_void) {
    let ram = stub_ram();
    let at = ram.update_at;
    if at == 0 {
        call(SET_PERCENT, 0, 0); // a firmware upgrade starts from it
        call(LV_TIMER_DEL, timer as u32, 0);
    } else if now().wrapping_sub(at) as i32 > QUIET_MS as i32 {
        close(ram);
    }
}
