//! Alarms and notifications for apps (docs/abi-1.4.md, "Alarms"). The stub keeps the times and lights the screen
//! (fw/wp2-stub/src/alarm.rs); here the app sets one and gets its ALARM event.

use crate::app;
use crate::plat::stock::*;
use crate::plat::stub_ram;
use core::sync::atomic::{AtomicU32, Ordering};
use wp2_core::events::{Event, ALARM};
use wp2_core::lvcmd::{self, NOTE_MAX, NOTE_TITLE};

const E_NOTSUP: i32 = -95;
/// between two notifications of the app: each one is a popup over everything
const NOTIFY_EVERY_MS: u32 = 5000;
static NOTIFIED_AT: AtomicU32 = AtomicU32::new(0);

/// App thread: an ALARM or NOTIFY record.
pub fn request(buf: &[u8]) -> Option<i32> {
    if let Some(ms) = lvcmd::alarm(buf) {
        return Some(if ms > wp2_core::alarm::DELAY_MAX { -1 } else { set(stub_ram().running_slot, ms) });
    }
    if buf.first() != Some(&0x24) {
        return None;
    }
    let mut note = [0; NOTE_MAX];
    let Some(n) = lvcmd::notify(buf, now(), &mut note) else { return Some(-22) };
    let (at, ms) = (NOTIFIED_AT.load(Ordering::Relaxed), app::millis() | 1);
    if at != 0 && ms.wrapping_sub(at) < NOTIFY_EVERY_MS {
        return Some(-11);
    }
    NOTIFIED_AT.store(ms, Ordering::Relaxed);
    show(&note[..n]);
    Some(0)
}

pub fn set(slot: u8, ms: u32) -> i32 {
    let ram = stub_ram();
    if ram.version() < 28 || ram.alarm == 0 {
        return E_NOTSUP;
    }
    let f: extern "C" fn(u8, u32) = unsafe { core::mem::transmute(ram.alarm as usize) };
    f(slot, ms);
    0
}

fn now() -> u32 {
    stock!(MESSAGE_TIME, fn() -> u32)()
}

// any thread: the stock puts the popup up on its UI thread, buzzes (not under do-not-disturb) and lists the message
fn show(note: &[u8]) {
    stock!(MESSAGE_STORE, fn(*const u8, u32))(note.as_ptr(), note.len() as u32);
    stock!(MSGBOX_POPUP, fn(u32, u32) -> i32)(MESSAGE_BOX, 0);
    stock!(MESSAGE_EVENT, fn(u32, u32, u32))(0x16, 0, 0);
}

/// UI tick. The running app's alarm goes to it as an event; another app's is told in a notification, the running app
/// stays; with no app running, the slot to start.
pub fn tick(name: impl Fn(u8) -> Option<([u8; 24], u8)>) -> Option<u8> {
    let ram = stub_ram();
    if ram.version() < 28 {
        return None;
    }
    let due = ram.alarm_due.load(Ordering::Acquire);
    if due == 0 {
        return None;
    }
    let slot = ram.running_slot;
    if app::running() && due & (1 << slot) != 0 {
        // a paused app's queue is cleared: it gets the event when it is back
        if !app::event_paused() && app::QUEUE.push(Event { kind: ALARM, ..Event::default() }) {
            ram.alarm_due.fetch_and(!(1 << slot), Ordering::AcqRel);
        }
        return None;
    }
    let new = due & !ram.alarm_told.load(Ordering::Acquire);
    if new == 0 {
        return None;
    }
    let slot = new.trailing_zeros() as u8;
    ram.alarm_told.fetch_or(1 << slot, Ordering::AcqRel);
    if !app::running() {
        return Some(slot);
    }
    if let Some((name, len)) = name(slot) {
        let mut rec = [0u8; 5 + 24 + 5];
        let n = usize::from(len).min(name.len()).min(NOTE_TITLE);
        rec[..5].copy_from_slice(&[0x24, (1 + n + 5) as u8, 0, 0, n as u8]);
        rec[5..5 + n].copy_from_slice(&name[..n]);
        rec[5 + n..10 + n].copy_from_slice(b"Alarm");
        let mut note = [0; NOTE_MAX];
        if let Some(n) = lvcmd::notify(&rec[..10 + n], now(), &mut note) {
            show(&note[..n]);
        }
    }
    None
}
