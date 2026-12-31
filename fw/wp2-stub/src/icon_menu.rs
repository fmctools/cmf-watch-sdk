//! The icons of the app list and the Grid (stub 60): "Icon type" in the stock Settings opens this. One Material 3
//! Expressive morphing card with a tonal value pill; a tap cycles FMC (default: Material Symbols in M3 squircles),
//! Accent (Hugeicons tinted by the accent in M3 squircles) or Stock (the stock's circular pictures).
//! ponytail: one row fits the screen; a second needs the list to scroll

use core::ffi::c_void;
use core::mem::transmute;
use wp2_core::cards::{FOCUS, PRELOAD};
use wp2_core::fs;
use wp2_core::layout::{icon_type_name, DIR, ICONS_PATH, ICONS_STOCK};

use crate::accent::icon_type;
use crate::font::{TEXT24, TEXT28, TEXT32};
use crate::shade::*;
use crate::stock::*;

/// breath_view, whose app is gone (firmware.toml drop_views): its record leads to `wp2_gone_view`, and nothing
/// but the breathing exercise opened it (breath_result_view 0x8F is Activity's screen)
pub const VIEW: u32 = 0x8C;

// the root's children: 0 header, 1 card, 2 hint pill; card's child 2 is the value pill (child 0 is the text)
const ROW: i32 = 1;
const VALUE_PILL: i32 = 2;
const HINT_PILL: i32 = 2;

fn layout(scr: Obj) -> Obj {
    let p = palette();
    let root = boxed(scr, 466, 466, 0, 0);
    m3_header(root, b"Icon type\0", p);
    let row = m3_card(root, 110, p, tapped, 0);
    let title = label(row, &TEXT32, b"Icons\0");
    style(title, LV_STYLE_TEXT_COLOR, ON_SURFACE, 0);
    align(title, LEFT_MID, 32, -20);
    let sub = label(row, &TEXT24, b"Shape & style\0");
    style(sub, LV_STYLE_TEXT_COLOR, ON_SURFACE_VARIANT, 0);
    align(sub, LEFT_MID, 32, 20);
    let chip = boxed(row, 132, 46, 23, p.primary_container.into());
    align(chip, RIGHT_MID, -26, 0);
    let val = label(chip, &TEXT28, b"\0");
    style(val, LV_STYLE_TEXT_COLOR, p.on_primary_container.into(), 0);
    align(val, CENTER, 0, 0);

    // M3 tonal note pill explaining the active icon shape
    let note = boxed(root, 356, 54, 27, p.surface_low.into());
    align(note, TOP_MID, 0, 254);
    let hint = label(note, &TEXT24, b"\0");
    style(hint, LV_STYLE_TEXT_COLOR, ON_SURFACE_VARIANT, 0);
    align(hint, CENTER, 0, 0);
    root
}

fn refresh(root: Obj) {
    let kind = icon_type();
    set_text(child(child(child(root, ROW), VALUE_PILL), 0), icon_type_name(kind));
    let hint: &[u8] = if kind == ICONS_STOCK { b"Stock circular icons\0" } else { b"Material 3 squircle icons\0" };
    set_text(child(child(root, HINT_PILL), 0), hint);
}

extern "C" fn tapped(_: *mut u8) {
    let ram = stub_ram();
    let next = (icon_type() + 1) % (ICONS_STOCK + 1);
    ram.icon_type = next;
    fs::mkdir(DIR); // a new watch has none before its first app
    write_file(ICONS_PATH, &[next]);
    if ram.icon_menu != 0 {
        refresh(ram.icon_menu as Obj);
    }
}

/// `gone_view` (header version 7) of a firmware with our Icon type: this screen in one deleted view's place.
pub extern "C" fn wp2_icon_gone_view(view_id: u32, msg: u32, data: *mut c_void) -> i32 {
    if view_id != VIEW {
        return crate::activity_menu::wp2_gone_view(view_id, msg, data);
    }
    let ram = stub_ram();
    match msg {
        PRELOAD => return stock!(VIEW_LAYOUT, fn(u32) -> i32)(view_id),
        LAYOUT if ram.icon_menu == 0 && !data.is_null() => {
            let root = layout(stock!(LV_DISP_GET_SCR_ACT, fn(Obj) -> Obj)(unsafe { *(data as *const Obj) }));
            ram.icon_menu = root as u32;
            refresh(root);
        }
        FOCUS => {
            ask_frame(view_id);
        }
        DELETE if ram.icon_menu != 0 => {
            stock!(LV_OBJ_DEL, fn(Obj))(ram.icon_menu as Obj);
            ram.icon_menu = 0;
        }
        _ => {}
    }
    0
}
