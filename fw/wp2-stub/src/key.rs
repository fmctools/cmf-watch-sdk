//! A double press of the crown starts a picked app (stub 25, header version 12). `wp2apps firmware` points the
//! launcher's key callback (literal 0x1005E170, registered with ui_manager_register_callback(3, …)) at `wp2_key`: it
//! gets every key no view handled (docs/recon.md "Launcher key handler"). The first press does what it always did (face
//! → app list, anywhere else → the clock); a second one within DOUBLE_MS opens the loader's view with
//! StubRam.launch = (slot + 1) | LAUNCH_BACK, as a tap on an app widget does (card.rs). The slot is DOUBLE_PATH's byte, which the
//! loader's sheet writes; without the file both presses stay the stock's. A press an app took (the loader maps it to
//! BUTTON) never gets here. From stub 36 the byte may be an action instead (layout::DOUBLE_ACTIONS), done here.

use core::mem::transmute;
use wp2_core::fs;
use crate::notes;
use wp2_core::layout::{stub_ram, DOUBLE_ACTION, DOUBLE_ACTIONS, DOUBLE_PATH, LAUNCH_BACK};
use wp2_core::stock::{
    KEY_CROWN_PRESS, PROP_MEDIA_AVAILABLE, PROP_MEDIA_CMD, PROP_MEDIA_PLAYING, PROP_PHONE_LINK, SYS_CLOCK_TICK_GET,
    UX2SYS_GET, UX2SYS_SET_LEN,
};

const STOCK_KEY: usize = 0x1005_DB09;
const OPEN_VIEW: usize = 0x1018_98BD;
const LOADER_VIEW: u32 = 0xF0;
const FACE_VIEW: u32 = 16;
const FLASHLIGHT_VIEW: u32 = 0x86;
const FIND_PHONE_VIEW: u32 = 0x43;
const PROP_DND: u32 = 0x1C;
const DND_ALL_DAY: usize = 0x3800_77F8 + 0xEC;
// on, off, count, gap, total ms (notes.rs play)
const ONE: [u16; 6] = [120, 100, 1, 100, 120, 0];
const TWO: [u16; 6] = [120, 100, 2, 100, 340, 0];
pub const DOUBLE_MS: u32 = 400;

pub extern "C" fn wp2_key(view: u32, key: u32) -> u32 {
    if key == KEY_CROWN_PRESS {
        let ram = stub_ram();
        let tick: extern "C" fn() -> u64 = unsafe { transmute(SYS_CLOCK_TICK_GET as usize) };
        let now = tick() as u32 | 1;
        let double = ram.press_at != 0 && now.wrapping_sub(ram.press_at) < DOUBLE_MS;
        ram.press_at = if double { 0 } else { now };
        if let (true, Some(pick)) = (double && view != LOADER_VIEW, picked()) {
            let open: extern "C" fn(u32, u32) -> i32 = unsafe { transmute(OPEN_VIEW) };
            match pick.checked_sub(DOUBLE_ACTION) {
                None => {
                    // LAUNCH_BACK: the app's end and the back swipe pop to where the presses were, not to the loader's menu
                    (ram.launch, ram.shortcut) = ((pick + 1) | LAUNCH_BACK, 1);
                    open(LOADER_VIEW, 0);
                }
                Some(0) => _ = open(FLASHLIGHT_VIEW, 0),
                Some(1) => play_pause(),
                Some(2) => do_not_disturb(),
                Some(_) => _ = open(FIND_PHONE_VIEW, 0),
            }
            // an action without a screen: the app list the first press opened gives way to the face again
            if !matches!(pick.checked_sub(DOUBLE_ACTION), Some(1 | 2)) || view == FACE_VIEW {
                return 0;
            }
        }
    }
    let stock: extern "C" fn(u32, u32) -> u32 = unsafe { transmute(STOCK_KEY) };
    stock(view, key)
}

fn picked() -> Option<u8> {
    let mut f: fs::File = [0; 0x2C];
    if fs::open(&mut f, DOUBLE_PATH, fs::READ) < 0 {
        return None;
    }
    let mut b = [0xFFu8];
    let n = fs::read(&mut f, &mut b);
    fs::close(&mut f);
    let actions = DOUBLE_ACTION..DOUBLE_ACTION + DOUBLE_ACTIONS.len() as u8;
    (n == 1 && (b[0] < crate::SLOTS || actions.contains(&b[0]))).then_some(b[0])
}

fn prop(id: u32) -> u32 {
    let mut out = [0u32; 126]; // the getter takes the stock's 504-byte buffer
    let get: extern "C" fn(u32, *mut u32) -> i32 = unsafe { transmute(UX2SYS_GET as usize) };
    get(id, out.as_mut_ptr());
    out[0]
}

fn set(id: u32, value: u32) {
    let set: extern "C" fn(u32, *const u32, u32) -> i32 = unsafe { transmute(UX2SYS_SET_LEN as usize) };
    set(id, &value, 4);
}

// as the stock music view; no phone or no player: nothing, and no buzz says so
fn play_pause() {
    if prop(PROP_PHONE_LINK) != 0 && prop(PROP_MEDIA_AVAILABLE) != 0 {
        set(PROP_MEDIA_CMD, if prop(PROP_MEDIA_PLAYING) != 0 { 2 } else { 1 });
        notes::play(ONE);
    }
}

// the all-day switch of the stock settings: one pulse when it goes on, two when off
fn do_not_disturb() {
    let on = unsafe { (DND_ALL_DAY as *const u32).read_volatile() } == 0;
    set(PROP_DND, on.into());
    notes::play(if on { ONE } else { TWO });
}
