//! Proportional fast crown scroll for Watch 3 Pro (jx402_08 1.0.1.77).
//! Hooks the `knobencoder` raw callback pointer at `0x10157F4C` (`0x10157B39`) and pairs with the
//! inline app-list clamp removal (`0x10046A88`) and LVGL knob-divider accumulation (`0x101378F2` / `0x1013790E`).
use core::mem::transmute;
use wp2_core::crown::CrownScaler;
use wp2_core::model::WP3 as M;

const SCALER_ADDR: u32 = M.stub_ram + 0xFE0;
const STOCK_CROWN_RAW_CB: usize = 0x1015_7B39;
const STOCK_UPTIME_MS: usize = 0x101F_D081;
const ENC_DIFF_ADDR: usize = 0x3806_1266;
const ENC_DIFF_LIMIT: i16 = 24;

const _: () = assert!(core::mem::size_of::<wp2_core::layout::StubRam>() <= 0xE00);
const _: () = assert!(core::mem::size_of::<CrownScaler>() <= 0x20);

fn scaler() -> &'static mut CrownScaler {
    unsafe { &mut *(SCALER_ADDR as *mut CrownScaler) }
}

pub fn init_ram() {
    *scaler() = CrownScaler::new();
}

pub extern "C" fn wp3_crown_raw_cb(dev: *mut u8, val: *mut u8) {
    let raw_cb: extern "C" fn(*mut u8, *mut u8) = unsafe { transmute(STOCK_CROWN_RAW_CB) };
    if val.is_null() {
        raw_cb(dev, val);
        return;
    }
    let kind = unsafe { (val as *const u16).read_volatile() };
    let mag = unsafe { (val.add(2) as *const u16).read_volatile() };
    let code = unsafe { (val.add(4) as *const u32).read_volatile() };
    if kind != 0 || (code != 0x1E && code != 0x1F) {
        raw_cb(dev, val);
        return;
    }

    let uptime: extern "C" fn() -> u32 = unsafe { transmute(STOCK_UPTIME_MS) };
    let dir = if code == 0x1E { 1u8 } else { 2u8 };
    let steps = scaler().feed(uptime(), dir, mag);

    raw_cb(dev, val);

    if steps > 1 {
        let extra = (steps - 1) as i16;
        let signed = if code == 0x1E { extra } else { -extra };
        let diff_ptr = ENC_DIFF_ADDR as *mut i16;
        let cur = unsafe { diff_ptr.read_volatile() };
        let next = cur.saturating_add(signed).clamp(-ENC_DIFF_LIMIT, ENC_DIFF_LIMIT);
        unsafe { diff_ptr.write_volatile(next) };
    }
}
