//! The settings of Ember's Activity (stub 50): "Activity" in the stock Settings opens this. Two Material 3 Expressive
//! morphing cards with tonal badges and squircle color swatches; a tap switches the screen look (activity.rs) or the
//! ring colors (accent.rs `ring`).
//! ponytail: both rows fit the screen; a third needs the list to scroll

use core::ffi::c_void;
use core::mem::transmute;
use wp2_core::cards::{FOCUS, PRELOAD};
use wp2_core::fs;
use wp2_core::layout::{ACTIVITY_ACCENT, ACTIVITY_ARCS, ACTIVITY_PATH, ACTIVITY_SETTINGS, DIR};

use crate::accent::ring;
use crate::font::{TEXT24, TEXT28, TEXT32};
use crate::shade::*;
use crate::stock::*;

/// breath_result_view, whose app is gone (firmware.toml drop_views): its record leads to `wp2_gone_view`, and nothing
/// but the breathing exercise opened it
pub const VIEW: u32 = 0x8F;

type Row = (u32, &'static [u8], [&'static [u8]; 2]);
static ROWS: [Row; 2] = [
    (ACTIVITY_ARCS, b"View\0", [b"Rings\0", b"Arcs\0"]),
    (ACTIVITY_ACCENT, b"Colors\0", [b"Apple Watch\0", b"Accent\0"]),
];
// the root's children, and a row's
const FIRST_ROW: i32 = 1;
const VALUE_VIEW: i32 = 2; // child(row, 2) is the M3 value pill; its child 0 is the label
const VALUE_COLORS: i32 = 1; // child(row, 1) is the subtitle label
const SWATCHES: i32 = 2; // child(row, 2) is the tonal pill holding 3 squircle swatches

fn layout(scr: Obj) -> Obj {
    let p = palette();
    let root = boxed(scr, 466, 466, 0, 0);
    m3_header(root, b"Activity\0", p);
    for (i, &(bit, name, _)) in ROWS.iter().enumerate() {
        let row = m3_card(root, 110 + 128 * i as i32, p, tapped, bit as usize);
        let title = label(row, &TEXT32, name);
        style(title, LV_STYLE_TEXT_COLOR, ON_SURFACE, 0);
        align(title, LEFT_MID, 32, -20);
        if bit == ACTIVITY_ARCS {
            let hint = label(row, &TEXT24, b"Screen layout\0");
            style(hint, LV_STYLE_TEXT_COLOR, ON_SURFACE_VARIANT, 0);
            align(hint, LEFT_MID, 32, 20);
            // M3 Expressive tonal value pill
            let chip = boxed(row, 112, 46, 23, p.primary_container.into());
            align(chip, RIGHT_MID, -26, 0);
            let val = label(chip, &TEXT28, b"\0");
            style(val, LV_STYLE_TEXT_COLOR, p.on_primary_container.into(), 0);
            align(val, CENTER, 0, 0);
        } else {
            let sub = label(row, &TEXT28, b"\0");
            style(sub, LV_STYLE_TEXT_COLOR, ON_SURFACE_VARIANT, 0);
            align(sub, LEFT_MID, 32, 20);
            // M3 tonal tray holding 3 squircle color swatches (28x28, radius 10)
            let tray = boxed(row, 124, 46, 23, p.tertiary_container.into());
            align(tray, RIGHT_MID, -24, 0);
            for k in 0..3 {
                align(boxed(tray, 28, 28, SHAPE_XS, 0), LEFT_MID, 12 + 36 * k, 0);
            }
        }
    }
    pop_in(child(root, 0), -14, 0);
    pop_in(child(root, FIRST_ROW), 20, 40);
    pop_in(child(root, FIRST_ROW + 1), 24, 100);
    root
}

fn refresh(root: Obj) {
    let on = stub_ram().activity;
    for (i, (bit, _, values)) in ROWS.iter().enumerate() {
        let row = child(root, FIRST_ROW + i as i32);
        let text = values[usize::from(on & bit != 0)];
        if *bit == ACTIVITY_ARCS {
            set_text(child(child(row, VALUE_VIEW), 0), text);
        } else {
            set_text(child(row, VALUE_COLORS), text);
            let tray = child(row, SWATCHES);
            for k in 0..3 {
                style(child(tray, k), LV_STYLE_BG_COLOR, ring(k as usize).into(), 0);
            }
        }
    }
}

extern "C" fn tapped(e: *mut u8) {
    let ram = stub_ram();
    ram.activity ^= stock!(LV_EVENT_GET_USER_DATA, fn(*mut u8) -> usize)(e) as u32 & ACTIVITY_SETTINGS;
    fs::mkdir(DIR); // a new watch has none before its first app
    write_file(ACTIVITY_PATH, &[(ram.activity & ACTIVITY_SETTINGS) as u8]);
    if ram.activity_menu != 0 {
        let root = ram.activity_menu as Obj;
        refresh(root);
        let idx = if stock!(LV_EVENT_GET_USER_DATA, fn(*mut u8) -> usize)(e) as u32 == ACTIVITY_ARCS { 0 } else { 1 };
        kick_y(child(root, FIRST_ROW + idx), -6);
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
