//! "Custom" in the stock's Haptic (stub 54, header version 26; wp2_core::vibration): the user's strength and frequency for
//! every vibration of the stock. `wp2_motor` replaces the `bl` in the pattern player at 0x100FB398, the only stock call that
//! switches the motor on (docs/recon.md "Motor switch-on"); it may run from the player's timer, so the setting is read
//! from RAM alone. The pattern of a message: notes.rs.
//!
//! Haptic (setvib_view) is one roller whose rows are FORMAT; `wp2_haptic_*` take the place of its reads and writes of the
//! level (docs/recon.md "Vibration settings screen"). Its check button on "Custom" opens the loader's screen.

use core::mem::transmute;
use wp2_core::fs;
use wp2_core::layout::{stub_ram, DIR, LAUNCH_VIBRATION, STUB_MAGIC};
use wp2_core::pwm::STOCK_CLOCK;
use wp2_core::stock::{CMU_PWMCLK, MOTOR_OURS, MOTOR_PATTERNS, MOTOR_PLAY};
use wp2_core::vibration::{plain, Vibration, BYTES, ON, PATH, SAMPLE};

const STOCK_MOTOR: usize = 0x100F_B4B5;
const GET_LEVEL: usize = 0x100B_B6B9;
const SET_LEVEL: usize = 0x100B_B6F5;
const POP_VIEW: usize = 0x1018_97FD;
const OPEN_VIEW: usize = 0x1018_98BD;
const LOADER_VIEW: u32 = 0xF0;
// the strength of each level, 4 with "Weak" (firmware.py WEAK_TABLE)
const LEVELS: *const [u32; 4] = 0x1025_9E80 as *const _;
const OFF: u32 = 2;

/// The roller's rows, of the stock's Strong, Standard and Off; the level of each, "Weak" being 3 and Off the stock's 2.
pub static FORMAT: [u8; 21] = *b"%s\n%s\nWeak\nCustom\n%s\0";
const CUSTOM: u32 = 3;
const LEVEL: [u32; 5] = [0, 1, 3, 0, OFF];

macro_rules! stock {
    ($addr:expr, fn($($t:ty),*) $(-> $r:ty)?) => {
        unsafe { transmute::<usize, extern "C" fn($($t),*) $(-> $r)?>($addr) }
    };
}

/// (_, channel, period, pulse = the level's strength of 255, flags); pulse 0 = off: the Haptic level Off stays silent.
pub extern "C" fn wp2_motor(dev: u32, channel: u32, period: u32, pulse: u32, flags: u32) -> i32 {
    let ram = stub_ram();
    // the buzz of a cold boot may come before wp2_boot cleared StubRam
    let ours = if ram.magic == STUB_MAGIC { ram.vibration.motor(pulse) } else { None };
    let (clock, period, pulse) = ours.unwrap_or((STOCK_CLOCK, period, pulse));
    unsafe { (CMU_PWMCLK as *mut u32).write_volatile(clock) };
    stock!(STOCK_MOTOR, fn(u32, u32, u32, u32, u32) -> i32)(dev, channel, period, pulse, flags)
}

/// ui_service, once the stock mounted its volumes.
pub fn boot() {
    let mut raw = [0; BYTES + 1];
    let n = crate::stock::read_file(PATH, &mut raw);
    stub_ram().vibration = Vibration::decode(&raw[..n]);
}

/// "Custom" is what vibrates: not with the level at Off, which the phone can set.
pub fn custom() -> bool {
    stub_ram().vibration.flags & ON != 0 && level() != OFF
}

fn level() -> u32 {
    stock!(GET_LEVEL, fn() -> u32)()
}

/// The roller's row at its creation.
pub extern "C" fn wp2_haptic_get() -> u32 {
    if custom() {
        return CUSTOM;
    }
    let level = level();
    LEVEL.iter().position(|&l| l == level).unwrap_or(0) as u32
}

/// A turn of the roller to `row`: its vibration once, the stock's patterns for its levels (0x100E17CC).
pub extern "C" fn wp2_haptic_preview(row: u32) {
    let (strength, pattern) = if row == CUSTOM {
        let p = stub_ram().vibration.pattern();
        unsafe { ((MOTOR_PATTERNS + 12 * MOTOR_OURS) as *mut [u16; 6]).write_volatile(p) };
        (SAMPLE, MOTOR_OURS)
    } else {
        let level = LEVEL[(row as usize).min(LEVEL.len() - 1)];
        (plain(unsafe { (*LEVELS)[level as usize] }), if level == 0 { 2 } else { 0 })
    };
    stock!(MOTOR_PLAY as usize, fn(u32, u32, u32) -> i32)(0, strength, pattern);
}

/// The check button: the level and back to Settings, as the stock does, or "Custom" and its screen.
pub extern "C" fn wp2_haptic_pick(row: u32) {
    let ram = stub_ram();
    let flags = if row == CUSTOM { ON } else { 0 };
    if ram.vibration.flags != flags {
        ram.vibration.flags = flags;
        save();
    }
    if row != CUSTOM {
        stock!(SET_LEVEL, fn(u32))(LEVEL[(row as usize).min(LEVEL.len() - 1)]);
        return stock!(POP_VIEW, fn())();
    }
    if level() == OFF {
        stock!(SET_LEVEL, fn(u32))(0);
    }
    ram.launch = LAUNCH_VIBRATION;
    stock!(OPEN_VIEW, fn(u32, u32) -> i32)(LOADER_VIEW, 0);
}

fn save() {
    fs::mkdir(DIR); // a new watch has none before its first app
    crate::stock::write_file(PATH, &stub_ram().vibration.encode());
}
