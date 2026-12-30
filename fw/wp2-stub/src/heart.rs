//! The heart rate's algorithm in a sport's mode while an app, the stock Heart Rate or a workout has the sensor
//! (docs/recon-health.md, "Heart rate").
use core::mem::transmute;
use wp2_core::heart;
use wp2_core::stock::HR_OWNER;

const DRIVER: usize = 0x1010_4B8D;
/// u8, read at every frame of the sensor (0x101050DC); the stock writes it (0x10105150) at a sport's start and end
const MODE: *mut u8 = 0x2FFA_B1F3 as *mut u8;

/// Replaces `bl 0x10104B8C` at 0x101050E4 (thread sensor_service): (the algorithm's mode, what the driver has to do).
pub extern "C" fn wp2_heart(mode: u32, what: u32) {
    let sport = heart::mode(mode as u8, unsafe { (HR_OWNER as *const u8).read_volatile() });
    if sport != mode as u8 {
        unsafe { MODE.write_volatile(sport) };
    }
    let driver: extern "C" fn(u32, u32) = unsafe { transmute(DRIVER) };
    driver(sport as u32, what);
}
