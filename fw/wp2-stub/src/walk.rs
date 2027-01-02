//! A walk or a run that the watch itself noticed is recorded from where it began, not from the tap on its offer
//! (docs/recon.md "Workout detection"). The stock tells how much was walked, by the day; wp2_core::walk keeps it by the minute.
//! What came before the tap goes into what the stock shows and stores of the workout, never into the day's totals, which
//! have it already.
use core::mem::{size_of, transmute};
use core::ptr::{addr_of, addr_of_mut, null_mut};
use wp2_core::layout::stub_ram;
use wp2_core::stock::SYS_CLOCK_TICK_GET;
use wp2_core::walk::{averages, Before, Log, Sum};
use crate::stock::{alloc, free};

const USER: usize = 0x3800_77F8;
/// u32 each: the day's steps, kcal, metres, as the sensor's results leave them
const DAY: [usize; 3] = [USER + 0x34E4, USER + 0x3688, USER + 0x368C];
/// u8, 1 = miles
const MILES: usize = USER + 0x44;
/// the workout's summary (docs/abi-1.4.md "Exercise"): +0 start, +4 seconds, +0xE u16 kcal, +0x10 cal, +0x2C steps, +0x30 metres
const SUMMARY: usize = 0x3800_CAB0;
/// its clock: u8 1 = it runs, +4 uptime of the last start, +8 ms before that
const CLOCK: usize = 0x3801_9D9C;
/// u16: the kilometre or mile that the next "lap" box is for
const LAP: usize = 0x3800_25FC;
/// how long the offer's answer waits for the start: the countdown, the satellites
const ANSWER: u32 = 5 * 60_000;

#[repr(C)]
struct Walk {
    log: Log,
    /// of the workout that runs, or ran last
    before: Before,
    /// the sport picked on the offer and when, 0 = none
    sport: u32,
    at: u32,
    /// a workout was stored: the sensor's thread, whose the log is, starts it anew
    over: bool,
}

/// 128 bytes' alignment: 16 bits hold any place in the 8 MB of PSRAM, and StubRam has no more left.
const ALIGN: u32 = 0x80;
const PSRAM: u32 = 0x3800_0000;

/// Once per boot, UI thread. Without the memory the stock's way stays.
pub fn boot() {
    let p = alloc(size_of::<Walk>() as u32 + ALIGN);
    if p.is_null() {
        return;
    }
    let at = (p as u32).next_multiple_of(ALIGN);
    let Ok(n) = u16::try_from(at.wrapping_sub(PSRAM) / ALIGN) else { return free(p) };
    unsafe { core::ptr::write_bytes(at as *mut Walk, 0, 1) };
    stub_ram().open_new = n;
}

fn walk() -> *mut Walk {
    match stub_ram().open_new {
        0 => null_mut(),
        n => (PSRAM + u32::from(n) * ALIGN) as *mut Walk,
    }
}

fn uptime() -> u32 {
    unsafe { transmute::<usize, extern "C" fn() -> u32>(SYS_CLOCK_TICK_GET as usize)() }
}

fn word(at: usize) -> u32 {
    unsafe { (at as *const u32).read_volatile() }
}

fn day() -> Sum {
    let [steps, kcal, metres] = DAY.map(word);
    Sum { steps, metres, kcal }
}

/// Replaces `bl 0x100C85A8` ("a workout runs") at 0x100E2F8E: every result of the step counter (thread sensor_service).
pub extern "C" fn wp2_walk_steps() -> u32 {
    let w = walk();
    if !w.is_null() {
        let log = unsafe { &mut *addr_of_mut!((*w).log) };
        if unsafe { addr_of!((*w).over).read_volatile() } {
            unsafe { addr_of_mut!((*w).over).write_volatile(false) };
            log.forget();
        }
        log.sample(uptime(), day());
    }
    unsafe { transmute::<usize, extern "C" fn() -> u32>(0x100C_85A9)() }
}

/// Replaces `bl 0x1007F4B8` (the next workout's sport) at 0x1006C93A: a sport picked on the offer (UI thread).
pub extern "C" fn wp2_walk_pick(sport: u32) -> u32 {
    let w = walk();
    if !w.is_null() {
        unsafe { ((*w).sport, (*w).at) = (sport, uptime()) };
    }
    unsafe { transmute::<usize, extern "C" fn(u32) -> u32>(0x1007_F4B9)(sport) }
}

/// Replaces `bl 0x100C9434` at 0x100771F8: the workout starts (UI thread).
pub extern "C" fn wp2_walk_start(how: u32, sport: u32) {
    let w = walk();
    let mut before = Before::default();
    if !w.is_null() {
        unsafe { addr_of_mut!((*w).before).write_volatile(before) };
        let (picked, at) = unsafe { ((*w).sport, (*w).at) };
        unsafe { (*w).sport = 0 };
        let waited = uptime().wrapping_sub(at);
        // the two walks and the two runs, whose distance the stock counts
        if picked == sport && matches!(sport, 1 | 2 | 3 | 0x19) && waited < ANSWER {
            // a copy: the log is the sensor's thread's
            let mut log = core::mem::MaybeUninit::<Log>::uninit();
            unsafe { core::ptr::copy_nonoverlapping(addr_of!((*w).log) as *const u8, log.as_mut_ptr() as *mut u8, size_of::<Log>()) };
            let log = unsafe { log.assume_init_mut() };
            let now = uptime();
            log.sample(now, day());
            before = log.before(now, waited / 60_000 + 1);
        }
    }
    unsafe { transmute::<usize, extern "C" fn(u32, u32)>(0x100C_9435)(how, sport) };
    if before.ms == 0 {
        return;
    }
    let miles = unsafe { (MILES as *const u8).read_volatile() } == 1;
    unsafe {
        (LAP as *mut u16).write_volatile(1 + (before.sum.metres / if miles { 1609 } else { 1000 }) as u16);
        (SUMMARY as *mut u32).write_volatile(word(SUMMARY) - before.ms / 1000);
        // the screen has them before the first result
        ((SUMMARY + 0xE) as *mut u16).write_volatile(before.sum.kcal as u16);
        for (off, v) in [(0x10, before.sum.kcal * 1000), (0x2C, before.sum.steps), (0x30, before.sum.metres)] {
            ((SUMMARY + off) as *mut u32).write_volatile(v);
        }
        ((CLOCK + 8) as *mut u32).write_volatile(word(CLOCK + 8) + before.ms);
        addr_of_mut!((*w).before).write_volatile(before);
    }
}

/// Replaces `bl 0x100C85F0` (the workout's numbers out of the sensor's result) at 0x100E2FB4 (thread sensor_service). The
/// laps and the goal of the workout are checked in there, so the result has the whole walk for that long.
pub extern "C" fn wp2_walk_result(result: *mut u8) {
    let stock: extern "C" fn(*mut u8) = unsafe { transmute(0x100C_85F1usize) };
    let w = walk();
    let before = if w.is_null() { Before::default() } else { unsafe { addr_of!((*w).before).read_volatile() } };
    if before.ms == 0 {
        return stock(result);
    }
    let live = unsafe { result.add(0x88) as *mut [f32; 3] };
    let was = unsafe { live.read_volatile() };
    let add = [before.sum.steps, before.sum.metres, before.sum.kcal];
    unsafe { live.write_volatile(core::array::from_fn(|i| was[i] + add[i] as f32)) };
    stock(result);
    unsafe { live.write_volatile(was) };
}

/// Replaces `bl 0x100C8A50` at 0x100C9348 and the `b.w` at 0x100C8BCA (a treadmill's, after its distance): the workout is
/// stored. Its averages are of what the algorithm saw, so they are counted anew.
pub extern "C" fn wp2_walk_save(summary: *mut u8) {
    let w = walk();
    if !w.is_null() {
        if unsafe { addr_of!((*w).before.ms).read_volatile() } != 0 {
            let at = summary as usize;
            if let Some([step, pace, speed, cadence]) = averages(word(at + 4), word(at + 0x2C), word(at + 0x30)) {
                for (off, v) in [(0x16, step), (0x1A, pace), (0x1E, speed), (0x22, cadence)] {
                    unsafe { ((at + off) as *mut u16).write_volatile(v) };
                }
            }
        }
        unsafe { addr_of_mut!((*w).over).write_volatile(true) };
    }
    unsafe { transmute::<usize, extern "C" fn(*mut u8)>(0x100C_8A51)(summary) };
}

const _: () = assert!(size_of::<Walk>() <= 0x200);
