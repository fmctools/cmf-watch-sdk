//! "Continuous tracking" (stub 62, docs/recon-health.md "Beat intervals"), off until its row in Settings (settings.rs) or a
//! host turns it on: the heart rate sensor stays on, and the VC9202's raw samples with the accelerometer, 25 a second, and
//! the stock's bpm go into a file. The stock's own beat intervals are whole samples (40 ms) plus noise it adds itself, no
//! good for heart rate variability. Wraps the driver's step `0x101048A0`, which gets every frame of the sensor (thread
//! sensor_service). Off, nothing is recorded, whoever has the sensor. Heart data: it stays on the watch until the owner's
//! host reads it.
//!
//! Two files: ppg.rec grows; at half the room, or at a host's Cut, it becomes ppg.out, which a host reads and clears.
use core::ffi::c_void;
use core::mem::transmute;
use core::sync::atomic::{AtomicU32, Ordering};
use wp2_core::fs::{self, File};
use wp2_core::layout::{apps_dir, stub_ram, DIR, PPG_REC, TRACK_PATH, VOLUME_MOUNTED};
use wp2_core::ppg::{record, session, RECORD, SAMPLES, SESSION};
use wp2_core::proto::{Goals, PpgOp, Status, DAY, MAX_DATA};
use wp2_core::stock::{FS_SEEK, FS_TELL, HR_OWNER, HR_WEAR, OS_SLEEP, SYS_CLOCK_TICK_GET, UTC_NOW};
use crate::stock::{alloc, free, read_file, write_file};

const STEP: usize = 0x1010_48A1;
/// (algorithm, 0): one more or one less user of it; 5 = heart rate. The stock's stress test asks this way too
const ALGO_ON: usize = 0x1019_64C9;
const ALGO_OFF: usize = 0x1019_6511;
const HEART: u32 = 5;
/// i8: its users now
const USERS: *const i8 = (0x3804_8D16 + HEART as usize) as *const i8;
/// check_hb_is_exceptional's minutes: at 5 the stock drops every user of the heart rate
const HR_CHECKS: *mut u32 = 0x3801_A5D4 as *mut u32;
/// a write every 3 minutes at rest, every 40 s in a workout
const BLOCK: usize = 8192;
/// a longer pause of the sensor starts a new session, with the clock read again
const GAP_MS: u32 = 10_000;

/// The stock's own background checks: each has its switch in the user block, which only a phone sets.
struct Check {
    /// u8: the phone's switch
    flag: usize,
    /// sets the check's timer up once; puts it in the period tasks only by the flag
    enable: usize,
    /// takes it out, and ends one that runs
    disable: usize,
    /// what `enable` registers
    process: usize,
    of: usize,
    period: u32,
}
const CHECKS: [Check; 3] = [
    // the heart rate: fills the stock's day
    Check { flag: USER + 0x38, enable: 0x100E_6079, disable: 0x100E_644D, process: 0x100E_6495, of: 0x3801_B1B8, period: 300_000 },
    Check { flag: USER + 0x39, enable: 0x100E_6E49, disable: 0x100E_70B1, process: 0x100E_71DD, of: SPO2, period: 1_800_000 },
    Check { flag: USER + 0x64, enable: 0x100E_82B1, disable: 0x100E_8275, process: 0x100E_834D, of: 0, period: 1_800_000 },
];
const USER: usize = 0x3800_77F8;
/// u8 a check of SpO2 is on, u8 it has the sensor
const SPO2: usize = 0x3801_B3D8;
const PERIODIC: usize = 0x101B_9F37;

/// With tracking come all of them, and with it they go. The phone's switches stay as they are, and a check that one of them
/// has on is the stock's business.
// ponytail: a phone that switches one on and off again meanwhile ends it, until tracking or the watch starts anew
fn checks(on: bool) {
    for c in &CHECKS {
        if unsafe { (c.flag as *const u8).read_volatile() } != 0 {
            continue;
        }
        let call = |at: usize| unsafe { transmute::<usize, extern "C" fn() -> i32>(at)() };
        if on {
            call(c.enable);
            let register: extern "C" fn(usize, usize, u32) -> i32 = unsafe { transmute(PERIODIC) };
            register(c.process, c.of, c.period);
        } else {
            call(c.disable);
        }
    }
}

/// A check of SpO2 waits for the sensor, 2 minutes at most: it does not start while the heart rate is on.
fn spo2_waits() -> bool {
    let [on, has] = unsafe { (SPO2 as *const [u8; 2]).read_volatile() };
    on != 0 && has == 0
}

struct Rec {
    /// the last frame's ms
    last: u32,
    /// in `buf`
    len: usize,
    /// the next frame starts a session
    fresh: bool,
    /// the last write did not go through
    failed: bool,
    buf: [u8; BLOCK],
}

/// PPG_REC: 0 = off, BUSY = a thread has it, else on, the Rec
const BUSY: u32 = 1;

fn cell() -> &'static AtomicU32 {
    unsafe { &*(PPG_REC as *const AtomicU32) }
}

/// None: another thread has it. NULL: tracking is off. `put` gives it back.
fn take() -> Option<*mut Rec> {
    let p = cell().load(Ordering::Acquire);
    (p != BUSY && cell().compare_exchange(p, BUSY, Ordering::AcqRel, Ordering::Relaxed).is_ok()).then_some(p as *mut Rec)
}

fn put(rec: *mut Rec) {
    cell().store(rec as u32, Ordering::Release);
}

/// The UI's and the BLE thread's: waits for the other ones, which have it for a write at most.
fn take_wait() -> Option<*mut Rec> {
    let sleep: extern "C" fn(u32) = unsafe { transmute(OS_SLEEP) };
    for _ in 0..3000 {
        if let Some(rec) = take() {
            return Some(rec);
        }
        sleep(1);
    }
    None
}

/// Turned on, by the row in Settings or by a host. The UI's.
pub fn on() -> bool {
    let Some(rec) = take_wait() else { return true };
    put(rec);
    !rec.is_null()
}

fn algo(at: usize) {
    let f: extern "C" fn(u32, u32) = unsafe { transmute(at) };
    f(HEART, 0)
}

fn users() -> i8 {
    unsafe { USERS.read_volatile() }
}

fn worn() -> bool {
    unsafe { (HR_WEAR as *const u8).read_volatile() != 0 }
}

/// The row in Settings, which asks `on` then: there may be no memory for it.
pub fn set(on: bool) {
    if let Some(rec) = take_wait() {
        put(switch(rec, on));
    }
}

/// The switch, kept over a reboot. Returns the new block, NULL = off.
fn switch(rec: *mut Rec, on: bool) -> *mut Rec {
    if rec.is_null() != on {
        return rec;
    }
    let mut now = core::ptr::null_mut();
    if on {
        now = block();
        if now.is_null() {
            return now;
        }
        algo(ALGO_ON);
        watch();
        checks(true);
    } else {
        checks(false);
        // the stock may have dropped us (check_hb_is_exceptional), then there is nothing to take back
        if users() > 0 {
            algo(ALGO_OFF);
        }
        flush(unsafe { &mut *rec });
        free(rec);
    }
    fs::mkdir(DIR); // a new watch has none before its first app
    write_file(TRACK_PATH, &[on as u8]);
    now
}

fn block() -> *mut Rec {
    let rec = alloc(core::mem::size_of::<Rec>() as u32) as *mut Rec;
    if !rec.is_null() {
        unsafe {
            core::ptr::write_bytes(rec, 0, 1);
            (*rec).fresh = true;
        }
    }
    rec
}

/// Once per boot, UI thread, after the mounts. The sensor's service may not run yet: `ask` turns it on.
pub fn boot() {
    let mut on = [0];
    if crate::has_ppg() && read_file(TRACK_PATH, &mut on) == 1 && on[0] == 1 {
        put(block());
        watch();
        checks(true);
    }
}

#[repr(C)]
struct Ops {
    process: extern "C" fn(u32, u32, *mut c_void),
    check: extern "C" fn(u32, u32, *mut c_void) -> bool,
    timeout: extern "C" fn(u32, u32, *mut c_void) -> i32,
}

/// An entry of the stock's period_task table (docs/recon.md, "Period tasks"). The stock drops every user of the heart rate
/// after 5 minutes without a reading (off the wrist): a look every minute whether the watch is worn again and we have to ask.
/// And whether SpO2 waits: then we let go, and a later look asks again.
static OPS: Ops = Ops { process: ask, check: due, timeout: next };
const LOOK_MS: i32 = 60_000;
const REGISTER: usize = 0x101B_9F09;

fn watch() {
    let register: extern "C" fn(*const Ops, u32, u32) -> i32 = unsafe { transmute(REGISTER) };
    register(&OPS, 0, 0);
}

// also called once by `watch`: `switch` still has the block then and has asked itself
extern "C" fn ask(_: u32, _: u32, _: *mut c_void) {
    if dropped() {
        algo(ALGO_ON);
    } else if lends() {
        algo(ALGO_OFF);
    }
}

extern "C" fn due(_: u32, _: u32, _: *mut c_void) -> bool {
    dropped() || lends()
}

fn tracks() -> bool {
    cell().load(Ordering::Acquire) > BUSY && worn()
}

fn dropped() -> bool {
    tracks() && users() == 0 && unsafe { (SPO2 as *const u8).read_volatile() } == 0
}

/// Nobody else has the heart rate, a workout for one.
fn lends() -> bool {
    tracks() && users() == 1 && spo2_waits()
}

extern "C" fn next(_: u32, _: u32, _: *mut c_void) -> i32 {
    if cell().load(Ordering::Acquire) != 0 { LOOK_MS } else { -1 }
}

fn now() -> u32 {
    let tick: extern "C" fn() -> u64 = unsafe { transmute(SYS_CLOCK_TICK_GET as usize) };
    tick() as u32
}

/// By the zone in the watch, which may be wrong or not set (+24 hours): a host compares its own clock.
fn utc() -> u32 {
    let f: extern "C" fn() -> u32 = unsafe { transmute(UTC_NOW as usize) };
    f()
}

/// (the growing file, the one for a host, the first one's limit): over a day and a half at rest
/// each on /NAND2:, less on /NAND:, which has little room.
fn files() -> (&'static [u8], &'static [u8], u32) {
    if stub_ram().volume == VOLUME_MOUNTED {
        (b"/NAND2:/wp2apps/ppg.rec\0", b"/NAND2:/wp2apps/ppg.out\0", 6 << 20)
    } else {
        (b"/NAND:/wp2apps/ppg.rec\0", b"/NAND:/wp2apps/ppg.out\0", 3 << 19)
    }
}

fn tell(f: &mut File) -> u32 {
    let tell: extern "C" fn(*mut File) -> i32 = unsafe { transmute(FS_TELL as usize) };
    tell(f).max(0) as u32
}

/// 0 without the file.
fn size(path: &[u8]) -> u32 {
    let mut f: File = [0; 0x2C];
    if fs::open(&mut f, path, fs::READ) < 0 {
        return 0;
    }
    let seek: extern "C" fn(*mut File, i32, i32) -> i32 = unsafe { transmute(FS_SEEK as usize) };
    let n = if seek(&mut f, 0, 2) < 0 { 0 } else { tell(&mut f) };
    fs::close(&mut f);
    n
}

/// Replaces the two `bl 0x101048A0` (0x10104C2E, 0x10104D96): the last bpm, the frame (samples from +0x1C), their count,
/// the accelerometer over it (x, y, z from +4, 0x140 B apart), the algorithm's mode. Returns the new bpm.
pub extern "C" fn wp2_ppg(last: u32, frame: *const u8, count: u32, accel: *const u8, mode: u32) -> u32 {
    let step: extern "C" fn(u32, *const u8, u32, *const u8, u32) -> u32 = unsafe { transmute(STEP) };
    let bpm = step(last, frame, count, accel, mode);
    let n = (count as usize).min(SAMPLES);
    // off the wrist the stock's limit turns the sensor off, `dropped` turns it on again
    if n == 0 || cell().load(Ordering::Acquire) == 0 || !worn() {
        return bpm;
    }
    let Some(rec) = take() else { return bpm };
    if !rec.is_null() {
        unsafe { HR_CHECKS.write_volatile(0) };
        let ppg = unsafe { core::slice::from_raw_parts(frame.add(0x1C) as *const u32, n) };
        let axis = |i: usize| unsafe { core::slice::from_raw_parts(accel.add(4 + 0x140 * i) as *const i32, n) };
        // a workout or an app has the sensor: with all of the accelerometer
        let full = unsafe { (HR_OWNER as *const u8).read_volatile() } != 0;
        let (ms, mut out) = (now(), [0; RECORD]);
        let len = record(&mut out, ms, mode as u8, bpm.min(255) as u8, full, ppg, [axis(0), axis(1), axis(2)]);
        keep(unsafe { &mut *rec }, ms, &out[..len]);
    }
    put(rec);
    bpm
}

fn keep(rec: &mut Rec, ms: u32, frame: &[u8]) {
    if rec.len + SESSION + frame.len() > BLOCK {
        flush(rec);
    }
    if rec.fresh || ms.wrapping_sub(rec.last) > GAP_MS {
        rec.buf[rec.len..rec.len + SESSION].copy_from_slice(&session(ms, utc()));
        rec.len += SESSION;
        rec.fresh = false;
    }
    rec.buf[rec.len..rec.len + frame.len()].copy_from_slice(frame);
    rec.len += frame.len();
    rec.last = ms;
}

/// The block to the end of ppg.rec. A failed write loses it, the next one tries again.
fn flush(rec: &mut Rec) {
    if rec.len == 0 {
        return;
    }
    let (path, _, limit) = files();
    let mut f: File = [0; 0x2C];
    let mut end = 0;
    fs::mkdir(apps_dir(0));
    let mut ok = fs::open(&mut f, path, fs::WRITE | fs::CREATE | fs::APPEND) >= 0;
    if ok {
        ok = fs::write(&mut f, &rec.buf[..rec.len]) == rec.len as i32;
        end = tell(&mut f);
        ok &= fs::close(&mut f) >= 0;
    }
    rec.len = 0;
    if end >= limit {
        ok &= cut();
        rec.fresh = true;
    }
    rec.failed = !ok;
    // after half a record a reader goes on at the next session
    rec.fresh |= !ok;
}

/// ppg.rec becomes ppg.out, in place of an older one.
fn cut() -> bool {
    let (path, out, _) = files();
    fs::unlink(out);
    fs::rename(path, out) >= 0
}

/// The stock's records of today (address, length), one after the other from DAY on (docs/recon-health.md, "Sleep"): the night
/// and naps, then stress; from stub 65 activity, its goals and SpO2. A host knows the older ones by where they end.
const RECORDS: [(usize, usize); 5] =
    [(0x3800_AED0, 0x3C4), (0x3800_BC14, 0x80), (0x3800_ACDC, 0x1F4), (GOALS, 0x1C), (0x3800_B9C0, 0x70)];
const GOALS: usize = USER + 0x10C;
/// Brings the activity up to date: asks sensor_service and waits, as the stock's own replies to a phone do on this thread
const ACTIVITY: usize = 0x100C_7205;
/// (the new goals, by value): a goal that went up may be reached once more today
const GOALS_RAISED: usize = 0x100C_9B45;

// the stock may write a night while a host reads it: the host checks that it adds up
fn day(at: usize, out: &mut [u8]) -> usize {
    let bytes = RECORDS.iter().flat_map(|&(base, len)| base..base + len).skip(at);
    out.iter_mut().zip(bytes).map(|(to, from)| *to = unsafe { (from as *const u8).read_volatile() }).count()
}

/// As the stock's handler of a phone's goals (`0x100CE544`) leaves them, without the distance and the switches of its reminders.
fn goals(g: Goals) {
    let at = GOALS as *mut [u32; 7];
    let mut all = unsafe { at.read_volatile() };
    (all[0], all[2], all[3]) = (g.steps, g.kcal, g.exercise as u32);
    all[6] = all[6] & !0xFF | g.stand as u32;
    let raised: extern "C" fn(u32, u32, u32, u32, u32, u32, u32) = unsafe { transmute(GOALS_RAISED) };
    raised(all[0], all[1], all[2], all[3], all[4], all[5], all[6]);
    unsafe { at.write_volatile(all) };
}

/// Up to `count` replies of the same form: all but the last go out by `send`, which waits for room up to a second; where it
/// gives up the host asks again. The last one is the caller's to send.
fn read(mut at: u32, count: u8, out: &mut [u8], mut send: impl FnMut(&[u8]) -> bool) -> usize {
    let mut f: File = [0; 0x2C];
    let file = at < DAY;
    if !file {
        unsafe { transmute::<usize, extern "C" fn()>(ACTIVITY)() };
    }
    if file && fs::open(&mut f, files().1, fs::READ) < 0 {
        out[0] = Status::Io as u8;
        return 1;
    }
    let there = file && fs::seek(&mut f, at) >= 0;
    let mut left = count;
    let size = loop {
        let data = &mut out[5..1 + MAX_DATA];
        let n = if !file {
            day((at - DAY) as usize, data)
        } else if there {
            fs::read(&mut f, data).max(0) as usize
        } else {
            0
        };
        // the offset again, then the data: a host that gave up on a reply must not take it for the next one's
        out[1..5].copy_from_slice(&at.to_le_bytes());
        out[0] = Status::Ok as u8;
        left = left.saturating_sub(1);
        if left == 0 || n < MAX_DATA - 4 || !send(&out[..5 + n]) {
            break 5 + n;
        }
        at += n as u32;
    };
    if file {
        fs::close(&mut f);
    }
    size
}

/// A host's request (ble.rs); the reply's length in `out`. `send`: a reply before it.
pub fn request(op: PpgOp, out: &mut [u8], send: impl FnMut(&[u8]) -> bool) -> usize {
    if let PpgOp::Read(at, count) = op {
        return read(at, count, out, send);
    }
    let number = match op {
        PpgOp::Status | PpgOp::Read(..) => 0,
        PpgOp::Hold => 1,
        PpgOp::Release => 2,
        PpgOp::Clear => 3,
        PpgOp::Cut => 4,
        PpgOp::Goals(_) => 5,
    };
    let Some(mut rec) = take_wait() else {
        out[0] = Status::Full as u8;
        return 1;
    };
    match op {
        PpgOp::Hold | PpgOp::Release => rec = switch(rec, op == PpgOp::Hold),
        PpgOp::Goals(g) => goals(g),
        PpgOp::Clear => {
            fs::unlink(files().1);
        }
        // one that a host has not cleared yet stays: it is the older part
        PpgOp::Cut if size(files().1) == 0 => {
            if let Some(rec) = unsafe { rec.as_mut() } {
                flush(rec);
                rec.fresh = true;
            }
            if size(files().0) > 0 {
                cut();
            }
        }
        _ => {}
    }
    let (path, ready, _) = files();
    let (len, failed) = unsafe { rec.as_ref() }.map_or((0, false), |r| (r.len as u32, r.failed));
    out[0] = Status::Ok as u8;
    // the op again, as Read's offset
    out[1] = !rec.is_null() as u8 | (failed as u8) << 1 | number << 4;
    let words = [size(ready), size(path) + len, utc()];
    put(rec);
    for (to, v) in out[2..14].chunks_exact_mut(4).zip(words) {
        to.copy_from_slice(&v.to_le_bytes());
    }
    14
}
