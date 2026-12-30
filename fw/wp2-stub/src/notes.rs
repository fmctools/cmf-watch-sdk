//! Notifications (stub 36, header version 18; wp2_core::notes has the files' formats): an app that writes `ncfg` keeps
//! every message in its `nlog` and gives each kind of app its own vibration; a kind without one has the pattern of
//! "Custom" in Haptic (vibration.rs) while that is on. Two `bl` sites of the stock popup
//! (docs/recon.md "Message popup"), both on the UI thread: the popup's open 0x100E58D0, after which the messages new in
//! the stock's list of ten go to the archive, and its buzz. Do-not-disturb never reaches the second one. A message that
//! brought no popup (eco mode) is archived at the next screen wake (wfproc.rs wp2_wake).

use core::mem::transmute;
use wp2_core::fs;
use wp2_core::layout::{named_path, slot_path, stub_ram, StubRam};
use wp2_core::notes::{self, Buzz, CFG_MAX, ENTRIES, ENTRY, REC};
use wp2_core::vibration::ON;
use wp2_core::stock::{MOTOR_OURS, MOTOR_PATTERNS, MOTOR_STOP, PROP_MOTOR, UX2SYS_SET_LEN};

const POPUP_OPEN: usize = 0x100E_58D1;
const MESSAGE_BOX: u32 = 0x105;
const LIST: usize = 0x3800_BFD4;
/// StubRam.note_slot: no app has the file
const NONE: u8 = 0xFF;

/// Replaces `bl 0x100E58D0` at 0x100D7496.
pub extern "C" fn wp2_popup(mid: u32) -> u32 {
    let stock: extern "C" fn(u32) -> u32 = unsafe { transmute(POPUP_OPEN) };
    let r = stock(mid);
    if mid == MESSAGE_BOX {
        archive(stub_ram());
    }
    r
}

/// Replaces `bl 0x100E08B8` (ux2sys set, the motor) at 0x100E595A, where r4 is the popup's id.
#[unsafe(naked)]
pub unsafe extern "C" fn wp2_buzz() {
    core::arch::naked_asm!("mov r3, r4", "b.w {c}", c = sym buzz)
}

extern "C" fn buzz(prop: u32, value: *const u32, size: u32, mid: u32) -> i32 {
    if mid == MESSAGE_BOX {
        let ram = stub_ram();
        if let (Some(n), Some(e)) = (config(ram), list().iter().find(|e| e[0] == 1)) {
            match notes::buzz(&ram.load_scratch[..n], e[1]) {
                Buzz::None => return 0,
                Buzz::Pattern(p) => return play(p),
                Buzz::Stock => {}
            }
        }
        if ram.vibration.flags & ON != 0 {
            return play(ram.vibration.pattern());
        }
    }
    let set: extern "C" fn(u32, *const u32, u32) -> i32 = unsafe { transmute(UX2SYS_SET_LEN as usize) };
    set(prop, value, size)
}

/// Plays a pattern table entry (on, off, count, gap, total ms) at the user's vibration level.
pub fn play(p: [u16; 6]) -> i32 {
    let set: extern "C" fn(u32, *const u32, u32) -> i32 = unsafe { transmute(UX2SYS_SET_LEN as usize) };
    set(PROP_MOTOR, &MOTOR_STOP, 4); // stop, as the popup does: the player would go on with the same entry
    unsafe { ((MOTOR_PATTERNS + 12 * MOTOR_OURS) as *mut [u16; 6]).write_volatile(p) };
    set(PROP_MOTOR, &MOTOR_OURS, 4)
}

fn list() -> &'static [[u8; ENTRY]; ENTRIES] {
    unsafe { &*(LIST as *const [[u8; ENTRY]; ENTRIES]) }
}

/// `ncfg` of the app that has one, in `load_scratch` (UI thread only, as the loader's load): its length. The slot is
/// kept; "nobody" too, until a loader view closes (view.rs), as only a running app writes the file.
fn config(ram: &mut StubRam) -> Option<usize> {
    if ram.note_slot == NONE && ram.loader_active == 0 {
        return None;
    }
    let known = ram.note_slot.wrapping_sub(1);
    if let Some(n) = (known < crate::SLOTS).then(|| read(ram, known)).flatten() {
        return Some(n);
    }
    for slot in 0..crate::SLOTS {
        if let Some(n) = read(ram, slot) {
            ram.note_slot = slot + 1;
            return Some(n);
        }
    }
    ram.note_slot = NONE;
    None
}

fn read(ram: &mut StubRam, slot: u8) -> Option<usize> {
    let f = &mut ram.load_file;
    if fs::open(f, &named_path(slot, b"ncfg"), fs::READ) < 0 {
        return None;
    }
    let n = fs::read(f, &mut ram.load_scratch[..CFG_MAX]);
    fs::close(f);
    // an app deleted over BLE leaves its files until the menu opens (the loader's owner.rs)
    if n < 4 || fs::open(f, &slot_path(slot, false), fs::READ) < 0 {
        return None;
    }
    fs::close(f);
    Some(n as usize)
}

/// Messages of the stock's list that are not in the archive yet, oldest first: `note_seen` and the list are both empty
/// after a reboot. One that does not get written stays
/// for the next call.
pub fn archive(ram: &mut StubRam) {
    if !config(ram).is_some_and(|n| notes::archive(&ram.load_scratch[..n])) {
        return;
    }
    let digests = core::array::from_fn(|i| if list()[i][0] == 0 { 0 } else { notes::digest(&list()[i]) });
    if digests.iter().all(|d| *d == 0 || ram.note_seen.contains(d)) {
        return;
    }
    let (f, rec) = (&mut ram.load_file, &mut ram.load_scratch[..REC]);
    if fs::open(f, &named_path(ram.note_slot - 1, b"nlog"), fs::READ | fs::WRITE | fs::CREATE) < 0 {
        return;
    }
    let mut last = notes::newest(|i| {
        let mut b = [0; 4];
        if fs::seek(f, i * REC as u32) < 0 || !fs::read_exact(f, &mut b) { 0 } else { u32::from_le_bytes(b) }
    });
    let mut out = [0; ENTRIES];
    let n = notes::fresh(list(), &digests, &ram.note_seen, &mut out);
    let mut seen = digests.map(|d| if ram.note_seen.contains(&d) { d } else { 0 });
    for &i in &out[..n] {
        let i = usize::from(i);
        rec[..4].copy_from_slice(&(last + 1).to_le_bytes());
        rec[4..].copy_from_slice(&list()[i]);
        // another thread stores the next message: an entry changed under our hands is taken next time
        if notes::digest(rec[4..].as_array().unwrap()) == digests[i]
            && fs::seek(f, notes::offset(last + 1)) >= 0
            && fs::write(f, rec) == REC as i32
        {
            last += 1;
            seen[i] = digests[i];
        }
    }
    if fs::sync(f) >= 0 {
        ram.note_seen = seen;
    }
    fs::close(f);
}
