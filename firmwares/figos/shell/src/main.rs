//! The figOS image's entry: opens the direct display and the memory arena, then runs figOS (platform/, C) on its
//! coroutine scheduler. The `wp2_*` functions are the loader's services as platform/wp2.h declares them.
#![no_std]
#![no_main]

use cmf_wp2_app::{Api, BUTTON, Display, Frame, memory::Memory};
use core::{ffi::c_void, ptr::null_mut};

cmf_wp2_app::entry!(main);
// the direct display and the memory service are the Watch Pro 2 loader's (docs/abi-1.4.md)
cmf_wp2_app::app_features!(0, cmf_wp2_app::MODEL_WP2);

// the C heap: as much of the RES heap as the memory service grants, at least MIN (figOS's own needs, measured in
// stage 3; docs/specs/2026-12-19-figos-firmware-design.md, "Measured")
const ARENA_MIN: usize = 2560 * 1024; // figOS: two RGB888 frames (1.3 MB), the text cache, a transition snapshot
const ARENA_MAX: usize = 3584 * 1024;
const TASK_STACK: u32 = 16 * 1024;

unsafe extern "C" {
    fn wp2_figos_main(arg: *mut c_void);
    fn wp2_rtos_run();
    fn xTaskCreate(f: unsafe extern "C" fn(*mut c_void), name: *const u8, stack: u32, arg: *mut c_void, prio: u32,
                   out: *mut c_void) -> i32;
}

// Everything below runs on the app thread only (the C side has no other), so these statics are never shared.
static mut API: Option<&'static Api> = None;
static mut DISPLAY: Option<Display<'static>> = None;
static mut FRAME: Option<Frame<'static>> = None;
static mut ARENA: (*mut u8, usize) = (null_mut(), 0);

fn api() -> &'static Api {
    unsafe { API.unwrap() }
}

// the fonts this image was linked against, on NOR from the figOS firmware (build.rs fonts)
fn fonts_match() -> bool {
    let at = const_u32(env!("FIGOS_FONTS_AT")) as *const u32;
    let head = unsafe { [at.read_volatile(), at.add(1).read_volatile(), at.add(3).read_volatile()] };
    head == [u32::from_le_bytes(*b"figO"), u32::from_le_bytes(*b"Sfnt"), const_u32(env!("FIGOS_FONTS_HASH"))]
}

const fn const_u32(s: &str) -> u32 {
    let (b, mut i, mut n) = (s.as_bytes(), 0, 0u32);
    while i < b.len() {
        n = n * 10 + (b[i] - b'0') as u32;
        i += 1;
    }
    n
}

fn main(api: &'static Api) -> i32 {
    unsafe { API = Some(api) };
    if !fonts_match() {
        return -2; // another firmware: figOS would draw text from whatever lies there
    }
    let display = loop {
        match api.display() {
            Ok(d) => break d,
            Err(cmf_wp2_app::DisplayError::Paused) => {
                if matches!(api.event(100), Some(e) if e.kind == BUTTON) {
                    return 0;
                }
            }
            Err(_) => return -95,
        }
    };
    let Ok(memory) = Memory::open(api) else { return -95 };
    let Ok(arena) = memory.take(ARENA_MIN..=ARENA_MAX) else { return -12 };
    unsafe {
        DISPLAY = Some(display);
        ARENA = arena.into_raw_parts();
    }
    api.touch_moves(true);
    api.own_back(true);
    api.status_bar(false);
    unsafe {
        if xTaskCreate(wp2_figos_main, c"main".as_ptr().cast(), TASK_STACK, null_mut(), 1, null_mut()) != 1 {
            return -12;
        }
        wp2_rtos_run();
    }
    0
}

#[repr(C)]
pub struct Wp2Event {
    kind: u8,
    pad: u8,
    x: i16,
    y: i16,
    delta: i16,
}

#[unsafe(no_mangle)]
extern "C" fn wp2_millis() -> u32 {
    api().now()
}

#[unsafe(no_mangle)]
extern "C" fn wp2_event(timeout_ms: u32, out: &mut Wp2Event) -> bool {
    match api().event(timeout_ms) {
        Some(e) => {
            *out = Wp2Event { kind: e.kind, pad: 0, x: e.x, y: e.y, delta: e.delta };
            true
        }
        None => false,
    }
}

#[unsafe(no_mangle)]
extern "C" fn wp2_unix_time() -> i64 {
    let Some(t) = api().time() else { return -1 };
    // days from civil (Howard Hinnant's algorithm), the stock clock's local time back to UTC
    let (y, m) = if t.month <= 2 { (t.year as i64 - 1, t.month as i64 + 9) } else { (t.year as i64, t.month as i64 - 3) };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * m + 2) / 5 + t.day as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    days * 86400 + t.hour as i64 * 3600 + t.minute as i64 * 60 + t.second as i64 - t.utc_offset_min as i64 * 60
}

#[unsafe(no_mangle)]
extern "C" fn wp2_battery(charger: &mut bool, charging: &mut bool) -> i32 {
    match api().battery() {
        Some(b) => {
            *charger = b.charger;
            *charging = b.charging;
            b.percent as i32
        }
        None => -1,
    }
}

#[unsafe(no_mangle)]
extern "C" fn wp2_vibrate(duty_permille: u16) {
    api().vibrate(duty_permille, 0);
}

#[unsafe(no_mangle)]
extern "C" fn wp2_keep_screen_on(on: bool) {
    api().keep_screen_on(on);
}

// the screen sleeps into figOS's always-on display (StubRam aod: the figOS stub's AOD hook, cleared at late-resume)
#[unsafe(no_mangle)]
extern "C" fn wp2_ambient() -> bool {
    unsafe { core::ptr::read_volatile(&wp2_core::layout::stub_ram().aod) != 0 }
}

#[unsafe(no_mangle)]
extern "C" fn wp2_frame() -> *mut u16 {
    unsafe {
        let frames = &mut *core::ptr::addr_of_mut!(FRAME);
        if frames.is_none() {
            let Some(display) = (*core::ptr::addr_of_mut!(DISPLAY)).as_mut() else { return null_mut() };
            // the frame borrows the display, which lives in a static for the whole run
            match display.acquire() {
                Ok(f) => *frames = Some(core::mem::transmute::<Frame<'_>, Frame<'static>>(f)),
                Err(_) => return null_mut(),
            }
        }
        frames.as_mut().map_or(null_mut(), |f| f.pixels().as_mut_ptr())
    }
}

/// figOS's RGB888 frame posted as is (board.c board_lcd_frame): 0 posted, 1 the last one still on its way, -1 not
/// shown (paused, or a loader without it: the RGB565 path then)
#[unsafe(no_mangle)]
extern "C" fn wp2_present_rgb(px: *const u8, x0: i32, y0: i32, x1: i32, y1: i32) -> i32 {
    let Some(display) = (unsafe { (*core::ptr::addr_of_mut!(DISPLAY)).as_mut() }) else { return -1 };
    match display.present_rgb(px, [x0 as i16, y0 as i16, x1 as i16, y1 as i16]) {
        Ok(true) => 0,
        Ok(false) => 1,
        Err(cmf_wp2_app::display::DisplayError::Paused) => -1,
        Err(_) => -2,
    }
}

#[unsafe(no_mangle)]
extern "C" fn wp2_rgb_busy() -> bool {
    unsafe { (*core::ptr::addr_of_mut!(DISPLAY)).as_mut() }.is_some_and(|d| d.rgb_busy())
}

#[unsafe(no_mangle)]
extern "C" fn wp2_present() {
    if let Some(f) = unsafe { (*core::ptr::addr_of_mut!(FRAME)).take() } {
        let _ = f.present();
    }
}

#[unsafe(no_mangle)]
extern "C" fn wp2_arena(bytes: &mut usize) -> *mut u8 {
    let (p, n) = unsafe { ARENA };
    *bytes = n;
    p
}

#[unsafe(no_mangle)]
extern "C" fn wp2_exit(code: i32) -> ! {
    (api().exit)(code)
}
