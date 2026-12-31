//! The stock UI in the user's accent (header version 19, `accent`): the Accent app's setting, or the active face's color
//! (docs/accent-color.md "Ember: the whole system"). The stock draws its accent as one literal, 0xFA23, through the
//! LVGL color setters, and in pictures; its danger red is another color and stays. `wp2apps firmware` points the
//! setters' tail calls, the chart series that have the accent and the picture decoder's last call here. Apps and the
//! loader call `lv_obj_set_local_style_prop` itself, so what they draw is theirs.

use core::mem::transmute;
use wp2_core::accent::{self, Effective, Face, Saved};
use wp2_core::layout::{ACTIVITY_ACCENT, ACTIVITY_PATH, ACTIVITY_SETTINGS, ICONS_ACCENT, ICONS_FMC, ICONS_PATH, ICONS_STOCK};

use crate::stock::*;

#[path = "icons/tables.rs"]
mod icons;

#[path = "icons/tables2.rs"]
mod icons2;

/// The four hooks and the face colors, in the order src/wp2apps/firmware.py reads them.
#[repr(C)]
pub struct Hooks {
    obj: extern "C" fn(*mut u8, u32, u32, u32),
    style: extern "C" fn(*mut u8, u32, u32),
    series: extern "C" fn(*mut u8, u32, u32) -> *mut u8,
    picture: extern "C" fn(*mut u8, u32),
    /// in place of the stock's table of the face colors
    faces: &'static [u16; FACE_COLORS],
}
static FACES_SOFT: [u16; FACE_COLORS] = SOFT_FACES;
pub static HOOKS: Hooks = Hooks { obj, style, series, picture, faces: &FACES_SOFT };

/// Reads the setting from NAND. On ui_service only: the hooks also run on the thread that loads pictures, whose 1256
/// bytes of stack have no room for a file.
pub fn load() {
    let ram = stub_ram();
    let mut raw = [0u8; accent::SETTING_BYTES + 1];
    let n = read_file(accent::SETTING_PATH, &mut raw);
    let saved = accent::decode_setting(&raw[..n]);
    ram.accent_choice = saved.choice;
    ram.accent_custom = saved.custom.unwrap_or(0);
    ram.accent_read = 1;
    let mut activity = [0u8; 1];
    read_file(ACTIVITY_PATH, &mut activity);
    ram.activity = ram.activity & !ACTIVITY_SETTINGS | u32::from(activity[0]) & ACTIVITY_SETTINGS;
    let mut icons = [ICONS_FMC; 1];
    read_file(ICONS_PATH, &mut icons);
    ram.icon_type = if icons[0] > ICONS_STOCK { ICONS_FMC } else { icons[0] };
}

/// A step to another color in the face editor, by a swipe or the crown (`face_color`, header version 26; 0x12 on the Watch 3
/// Pro), in place of the `bl` that draws the dots and gives the face the color. The last choice wins: with a color set in
/// the Accent app the system follows the face from here on. A color of the user's own stays saved.
pub extern "C" fn wp2_face_color(view: *mut u8, dots: *mut u8, index: u32) {
    let stock: extern "C" fn(*mut u8, *mut u8, u32) = unsafe { transmute(SHOW_FACE_COLOR) };
    stock(view, dots, index);
    let ram = stub_ram();
    if ram.accent_choice == accent::FOLLOW_FACE {
        return;
    }
    let saved = Saved { choice: accent::FOLLOW_FACE, custom: (ram.accent_custom != 0).then_some(ram.accent_custom) };
    ram.accent_choice = saved.choice;
    write_file(accent::SETTING_PATH, &accent::encode_setting(saved));
}

/// The color of an activity ring, calories, exercise, stand: the Apple Watch's or, by the setting, the stock's in the accent.
pub fn ring(i: usize) -> u16 {
    match if rings_in_accent() { accent::RINGS_STOCK[i] } else { accent::RINGS[i] } {
        accent::STOCK => system().0,
        color => color,
    }
}

pub fn rings_in_accent() -> bool {
    stub_ram().activity & ACTIVITY_ACCENT != 0
}

/// The accent the system draws in now, and the ink on it.
pub fn system() -> (u16, u16) {
    let ram = stub_ram();
    let face = Face::parse(unsafe { core::slice::from_raw_parts(FACES as *const u8, accent::PARA_SIZE) });
    let saved = Saved { choice: ram.accent_choice, custom: Some(ram.accent_custom) };
    Effective::new(saved, MODEL, face.as_ref()).ember()
}

fn ours(color: u32) -> u32 {
    if color == u32::from(accent::STOCK) {
        return system().0.into();
    }
    // (src/wp2apps/firmware.py put_rings gave the stock's rings these)
    accent::RINGS.iter().position(|&c| u32::from(c) == color).map_or(color, |i| ring(i).into())
}

extern "C" fn obj(o: *mut u8, prop: u32, color: u32, selector: u32) {
    let set: extern "C" fn(*mut u8, u32, u32, u32) = unsafe { transmute(LV_OBJ_SET_LOCAL_STYLE_PROP as usize) };
    set(o, prop, ours(color), selector)
}

extern "C" fn style(s: *mut u8, prop: u32, color: u32) {
    let set: extern "C" fn(*mut u8, u32, u32) = unsafe { transmute(STYLE_SET_PROP) };
    set(s, prop, ours(color))
}

extern "C" fn series(chart: *mut u8, color: u32, axis: u32) -> *mut u8 {
    let add: extern "C" fn(*mut u8, u32, u32) -> *mut u8 = unsafe { transmute(CHART_ADD_SERIES) };
    add(chart, ours(color), axis)
}

/// Icon `i` of fw/icons.
fn baked(i: usize) -> &'static [u8] {
    let at = |i: usize| usize::from(icons::ENDS[i]);
    &icons::DATA[if i == 0 { 0 } else { at(i - 1) }..at(i)]
}

/// Icon `i` of fw/icons/mine.
fn baked_mine(i: usize) -> &'static [u8] {
    let at = |i: usize| usize::from(icons2::ENDS[i]);
    &icons2::DATA[if i == 0 { 0 } else { at(i - 1) }..at(i)]
}

/// The icon type Settings shows and the picture hook draws (layout::ICONS_*).
pub fn icon_type() -> u8 {
    stub_ram().icon_type
}

/// The icon of our row `i` in Settings: they come after the stock's. In the stock type (stub 60) the row keeps
/// the borrowed stock icon it was built with, so `i` is not drawn.
#[allow(dead_code)] // (the Watch 3 Pro has no such rows)
pub fn row_icon(px: &mut [u8], i: usize) {
    if icon_type() != ICONS_STOCK {
        accent::stencil(px, GLYPH, baked(ICONS.len() + i));
    }
}

/// The side of a decoded RGB565+alpha picture of `px` bytes (96, or 160 in the Watch 3 Pro's Grid).
fn side(px: &[u8]) -> usize {
    let n = px.len() / 3;
    let mut s = 0;
    while (s + 1) * (s + 1) <= n {
        s += 1;
    }
    s.max(1)
}

/// The decoder is done with a picture of `size` bytes and writes the cache back; its lock is held.
extern "C" fn picture(pixels: *mut u8, size: u32) {
    let mut node = unsafe { *(PICTURES as *const *const u32) };
    while !node.is_null() {
        let word = |i: usize| unsafe { *node.add(i) };
        if word(8) == pixels as u32 {
            let px = unsafe { core::slice::from_raw_parts_mut(pixels, size as usize) };
            if let Some(i) = RING_ICONS.iter().position(|&n| n == word(1)).filter(|_| !rings_in_accent()) {
                accent::recolor(px, word(6) as usize, accent::RINGS[i % 3]);
            } else if let Some(i) = ICONS.iter().position(|&n| n == word(1)) {
                // Settings > Icon type (stub 60; the Watch 3 Pro's list and Grid icons too, stub 62): the app
                // icons are ours or the stock's; the Settings rows' glyphs too (Stock restores them, Accent and
                // FMC draw them white). An app with no baked icon of ours (Watch 3 Pro only) keeps the stock's,
                // repainted like any picture. The Watch 3 Pro's list icons are mostly indexed (1 byte a pixel);
                // its Grid icons decode at 160 px.
                let app = if i < APPS { Some(i) } else if i < APPS + GRID { Some(i - APPS) } else { None };
                match app {
                    Some(row) if APP_ICON[row] >= 0 => {
                        let b = APP_ICON[row] as usize;
                        match (icon_type(), word(6)) {
                            (ICONS_ACCENT, 1) => accent::paint_accent_indexed(px, baked_mine(b), system().0),
                            (ICONS_ACCENT, 3) => accent::paint_accent_at(px, baked_mine(b), system().0, side(px)),
                            (ICONS_FMC, 1) => accent::paint_indexed(px, baked(b)),
                            (ICONS_FMC, 3) => accent::paint_at(px, baked(b), side(px)),
                            (_, 1) => accent::repaint_indexed(px, system),
                            _ => accent::repaint(px, word(6) as usize, system),
                        }
                    }
                    Some(_) => {
                        if word(6) == 1 {
                            accent::repaint_indexed(px, system);
                        } else {
                            accent::repaint(px, word(6) as usize, system);
                        }
                    }
                    None if word(6) == 3 => {
                        if icon_type() != ICONS_STOCK {
                            accent::stencil(px, GLYPH, baked(i))
                        } else {
                            accent::repaint(px, word(6) as usize, system);
                        }
                    }
                    None => accent::repaint(px, word(6) as usize, system),
                }
            } else if ON.contains(&word(1)) && word(6) == 3 {
                accent::tint(px, system().0);
            } else if word(6) == 1 {
                accent::repaint_indexed(px, system);
            } else {
                accent::repaint(px, word(6) as usize, system);
            }
            break;
        }
        node = word(15) as *const u32;
    }
    let clean: extern "C" fn(*mut u8, u32) = unsafe { transmute(CACHE_CLEAN) };
    clean(pixels, size)
}
