//! The icons of the app list and the Grid (stub 60): "Icon type" in the stock Settings opens this. One row, a tap
//! cycles it: Accent (fw/icons/mine, Hugeicons tinted by the accent: dull dark disc, vivid light stroke), FMC (fw/icons/apps,
//! figOS's Material glyphs) or Stock (the stock's own pictures, repainted in the accent like any other). The
//! choice is one byte in ICONS_PATH, read at boot with the accent (accent.rs `load`); the Settings rows' glyphs
//! follow only Stock, which restores them. It is laid out like the stock Settings, out of the quick settings'
//! helpers (shade.rs), as activity_menu.rs does.
//! ponytail: one row fits the screen; a second needs the list to scroll

use core::ffi::c_void;
use core::mem::transmute;
use wp2_core::cards::{FOCUS, PRELOAD};
use wp2_core::fs;
use wp2_core::layout::{icon_type_name, DIR, ICONS_ACCENT, ICONS_PATH, ICONS_STOCK};

use crate::accent::icon_type;
use crate::font::{TEXT28, TEXT32};
use crate::shade::*;
use crate::stock::*;

/// breath_view, whose app is gone (firmware.toml drop_views): its record leads to `wp2_gone_view`, and nothing
/// but the breathing exercise opened it (breath_result_view 0x8F is Activity's screen)
pub const VIEW: u32 = 0x8C;

/// the stock rows'
const ROW_BG: u32 = 0x2966;
const SUBTITLE: u32 = 0xAD55;
// the root's children, and the row's
const ROW: i32 = 1;
const VALUE: i32 = 1;

fn layout(scr: Obj) -> Obj {
    let root = boxed(scr, 466, 466, 0, 0);
    let title = label(root, &TEXT32, b"Icon type\0");
    style(title, LV_STYLE_TEXT_COLOR, 0xFFFF, 0);
    align(title, TOP_MID, 0, 48);
    let row = boxed(root, 434, 120, 40, ROW_BG);
    align(row, TOP_MID, 0, 110);
    style(row, LV_STYLE_BG_COLOR, SURFACE_HIGH, PRESSED);
    for (font, text, y, color) in [(&TEXT32, b"Icons\0" as &[u8], -21, 0xFFFF), (&TEXT28, b"\0", 21, SUBTITLE)] {
        let o = label(row, font, text);
        style(o, LV_STYLE_TEXT_COLOR, color, 0);
        align(o, LEFT_MID, 36, y);
    }
    on_click(row, tapped, 0);
    root
}

fn refresh(root: Obj) {
    set_text(child(child(root, ROW), VALUE), icon_type_name(icon_type()));
}

extern "C" fn tapped(_: *mut u8) {
    let ram = stub_ram();
    let next = match icon_type() {
        ICONS_ACCENT => 1,
        1 => ICONS_STOCK,
        _ => ICONS_ACCENT,
    };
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
