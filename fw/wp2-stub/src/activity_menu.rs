//! The settings of Ember's Activity (stub 50): "Activity" in the stock Settings opens this. Two rows with two values each,
//! a tap switches one: the look of the screen (activity.rs) and the colors of the rings, here, on the cards and in their
//! icons (accent.rs `ring`). It is laid out like the stock Settings, out of the quick settings' helpers (shade.rs).
//! ponytail: both rows fit the screen; a third needs the list to scroll

use core::ffi::c_void;
use core::mem::transmute;
use wp2_core::cards::{FOCUS, PRELOAD};
use wp2_core::fs;
use wp2_core::layout::{ACTIVITY_ACCENT, ACTIVITY_ARCS, ACTIVITY_PATH, ACTIVITY_SETTINGS, DIR};

use crate::accent::ring;
use crate::font::{TEXT28, TEXT32};
use crate::shade::*;
use crate::stock::*;

/// breath_result_view, whose app is gone (firmware.toml drop_views): its record leads to `wp2_gone_view`, and nothing
/// but the breathing exercise opened it
pub const VIEW: u32 = 0x8F;

/// the stock rows'
const ROW_BG: u32 = 0x2966;
const SUBTITLE: u32 = 0xAD55;
type Row = (u32, &'static [u8], [&'static [u8]; 2]);
static ROWS: [Row; 2] = [
    (ACTIVITY_ARCS, b"View\0", [b"Rings\0", b"Arcs\0"]),
    (ACTIVITY_ACCENT, b"Colors\0", [b"Apple Watch\0", b"Accent\0"]),
];
// the root's children, and a row's; the colors' row has a dot a ring after them
const FIRST_ROW: i32 = 1;
const VALUE: i32 = 1;
const DOTS: i32 = 2;

fn layout(scr: Obj) -> Obj {
    let root = boxed(scr, 466, 466, 0, 0);
    let title = label(root, &TEXT32, b"Activity\0");
    style(title, LV_STYLE_TEXT_COLOR, 0xFFFF, 0);
    align(title, TOP_MID, 0, 48);
    for (i, &(bit, name, _)) in ROWS.iter().enumerate() {
        let row = boxed(root, 434, 120, 40, ROW_BG);
        align(row, TOP_MID, 0, 110 + 128 * i as i32);
        style(row, LV_STYLE_BG_COLOR, SURFACE_HIGH, PRESSED);
        for (font, text, y, color) in [(&TEXT32, name, -21, 0xFFFF), (&TEXT28, b"\0", 21, SUBTITLE)] {
            let o = label(row, font, text);
            style(o, LV_STYLE_TEXT_COLOR, color, 0);
            align(o, LEFT_MID, 36, y);
        }
        if bit == ACTIVITY_ACCENT {
            for i in 0..3 {
                align(boxed(row, 28, 28, 14, 0), LEFT_MID, 290 + 38 * i, 0);
            }
        }
        on_click(row, tapped, bit as usize);
    }
    root
}

fn refresh(root: Obj) {
    let on = stub_ram().activity;
    for (i, (bit, _, values)) in ROWS.iter().enumerate() {
        let row = child(root, FIRST_ROW + i as i32);
        set_text(child(row, VALUE), values[usize::from(on & bit != 0)]);
        if *bit == ACTIVITY_ACCENT {
            for i in 0..3 {
                style(child(row, DOTS + i as i32), LV_STYLE_BG_COLOR, ring(i).into(), 0);
            }
        }
    }
}

extern "C" fn tapped(e: *mut u8) {
    let ram = stub_ram();
    ram.activity ^= stock!(LV_EVENT_GET_USER_DATA, fn(*mut u8) -> usize)(e) as u32 & ACTIVITY_SETTINGS;
    fs::mkdir(DIR); // a new watch has none before its first app
    let mut f: fs::File = [0; 0x2C];
    if fs::open(&mut f, ACTIVITY_PATH, fs::WRITE | fs::CREATE) >= 0 {
        fs::write(&mut f, &[(ram.activity & ACTIVITY_SETTINGS) as u8]);
        fs::close(&mut f);
    }
    if ram.activity_menu != 0 {
        refresh(ram.activity_menu as Obj);
    }
}

/// `gone_view` (header version 7) of a firmware with our Activity: this screen in one deleted view's place.
pub extern "C" fn wp2_gone_view(view_id: u32, msg: u32, data: *mut c_void) -> i32 {
    if view_id != VIEW {
        return crate::view::wp2_gone_view(view_id, msg, data);
    }
    let ram = stub_ram();
    match msg {
        PRELOAD => return stock!(VIEW_LAYOUT, fn(u32) -> i32)(view_id),
        LAYOUT if ram.activity_menu == 0 && !data.is_null() => {
            let root = layout(stock!(LV_DISP_GET_SCR_ACT, fn(Obj) -> Obj)(unsafe { *(data as *const Obj) }));
            ram.activity_menu = root as u32;
            refresh(root);
        }
        FOCUS => {
            ask_frame(view_id);
        }
        DELETE if ram.activity_menu != 0 => {
            stock!(LV_OBJ_DEL, fn(Obj))(ram.activity_menu as Obj);
            ram.activity_menu = 0;
        }
        _ => {}
    }
    0
}
