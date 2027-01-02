//! Anti-sleeve 7-second sliding-window peak-hold filter for Watch 3 Pro auto-brightness (`als_w1160`).
//! Brightening is instantaneous; dimming holds the peak lux for 7 s, and history is discarded immediately
//! when the screen turns off.
use core::mem::transmute;
use wp2_core::als::PeakHold;
use wp2_core::model::WP3 as M;

const ALS_RAM_ADDR: u32 = M.stub_ram + 0xFB0;
const STOCK_ALS_CB: u32 = 0x100E_B831;
const STOCK_ALS_DISABLE: u32 = 0x1013_3571;
const IS_SCREEN_ON: u32 = 0x1015_5BD5;

const _: () = assert!(core::mem::size_of::<PeakHold>() <= 0x30);

fn state() -> &'static mut PeakHold {
    unsafe { &mut *(ALS_RAM_ADDR as *mut PeakHold) }
}

pub fn init_ram() {
    state().reset();
}

/// Replaces the `als_w1160` callback pointer stored at `0x100EB634`.
pub extern "C" fn wp3_als_cb(event: u32, lux_ptr: *const u32) {
    let stock_cb: extern "C" fn(u32, *const u32) = unsafe { transmute(STOCK_ALS_CB as usize) };
    if event != 0 || lux_ptr.is_null() {
        stock_cb(event, lux_ptr);
        return;
    }
    let screen_on: extern "C" fn() -> u32 = unsafe { transmute(IS_SCREEN_ON as usize) };
    if screen_on() == 0 {
        state().reset();
        stock_cb(event, lux_ptr);
        return;
    }
    let tick_fn: extern "C" fn() -> u64 = unsafe { transmute(M.sys_clock_tick_get as usize) };
    let now = tick_fn() as u32;
    let raw = unsafe { *lux_ptr };
    let filtered = state().feed(now, raw);
    stock_cb(0, &filtered);
}

/// Replaces `bl als_w1160_disable` (`0x10133570`) at `0x10133A6A` inside `als_w1160_suspend`.
pub extern "C" fn wp3_als_suspend() -> i32 {
    state().reset();
    let disable: extern "C" fn() -> i32 = unsafe { transmute(STOCK_ALS_DISABLE as usize) };
    disable()
}
