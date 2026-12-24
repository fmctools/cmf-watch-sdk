//! The stock UI in the user's accent (header version 19, `accent`): the Accent app's setting, or the active face's color
//! (docs/accent-color.md "Ember: the whole system"). The stock draws its accent as one literal, 0xFA23, through the
//! LVGL color setters, and in pictures; its danger red is another color and stays. `wp2apps firmware` points the
//! setters' tail calls, the chart series that have the accent and the picture decoder's last call here. Apps and the
//! loader call `lv_obj_set_local_style_prop` itself, so what they draw is theirs.

use core::mem::transmute;
use wp2_core::accent::{self, Effective, Face, Saved};
use wp2_core::fs;
use wp2_core::layout::stub_ram;
use wp2_core::stock::LV_OBJ_SET_LOCAL_STYLE_PROP;

const STYLE_SET_PROP: usize = 0x1013_B0A5; // lv_style_set_prop_internal(style, prop, value)
const CHART_ADD_SERIES: usize = 0x1013_6129; // lv_chart_add_series(chart, color, axis)
const CACHE_CLEAN: usize = 0x101B_EE01; // (address, size)
/// WfmPara, the face list (wp2_core::wfguard WP2)
const FACES: usize = 0x3801_AE50;
/// the decoded pictures, newest first: words 1 its place in the file, 6 bytes a pixel, 8 the pixels, 15 the next one (0x101878E4)
const PICTURES: usize = 0x3804_37D8;

/// what is on in a stock list, all white: the switch (two copies) and the ticked circle (three), by their place in
/// bt_watch.res from 1
const ON: [u32; 5] = [610, 1564, 336, 593, 612];

/// The four hooks and the face colors, in the order src/wp2apps/firmware.py reads them.
#[repr(C)]
pub struct Hooks {
    obj: extern "C" fn(*mut u8, u32, u32, u32),
    style: extern "C" fn(*mut u8, u32, u32),
    series: extern "C" fn(*mut u8, u32, u32) -> *mut u8,
    picture: extern "C" fn(*mut u8, u32),
    /// in place of the stock's table of the ten face colors
    faces: &'static [u16; 10],
}
static FACES_SOFT: [u16; 10] = accent::FACE_SOFT;
pub static HOOKS: Hooks = Hooks { obj, style, series, picture, faces: &FACES_SOFT };

/// Reads the setting from NAND. On ui_service only: the hooks also run on the thread that loads pictures, whose 1256
/// bytes of stack have no room for a file.
pub fn load() {
    let ram = stub_ram();
    let mut f: fs::File = [0; 0x2C];
    let mut raw = [0u8; accent::SETTING_BYTES + 1];
    let mut n = 0;
    if fs::open(&mut f, accent::SETTING_PATH, fs::READ) >= 0 {
        n = fs::read(&mut f, &mut raw).max(0) as usize;
        fs::close(&mut f);
    }
    let saved = accent::decode_setting(&raw[..n]);
    ram.accent_choice = saved.choice;
    ram.accent_custom = saved.custom.unwrap_or(0);
    ram.accent_read = 1;
}

/// The accent the system draws in now, and the ink on it.
pub fn system() -> (u16, u16) {
    let ram = stub_ram();
    let face = Face::parse(unsafe { core::slice::from_raw_parts(FACES as *const u8, accent::PARA_SIZE) });
    let saved = Saved { choice: ram.accent_choice, custom: Some(ram.accent_custom) };
    accent::soft(Effective::new(saved, 0, face.as_ref()).rgb)
}

fn ours(color: u32) -> u32 {
    if color == u32::from(accent::STOCK) { system().0.into() } else { color }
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

/// The decoder is done with a picture of `size` bytes and writes the cache back; its lock is held.
extern "C" fn picture(pixels: *mut u8, size: u32) {
    let mut node = unsafe { *(PICTURES as *const *const u32) };
    while !node.is_null() {
        let word = |i: usize| unsafe { *node.add(i) };
        if word(8) == pixels as u32 {
            let px = unsafe { core::slice::from_raw_parts_mut(pixels, size as usize) };
            if ON.contains(&word(1)) && word(6) == 3 {
                accent::tint(px, system().0);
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
