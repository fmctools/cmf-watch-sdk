//! Google Sans Flex (scripts/font-bake) in flash, drawn by the stock LVGL's own fmt_txt code (docs/recon-lvgl.md
//! "Built-in lv_font_t") for the quick settings, the player and Activity, and the open of the stock UI's text fonts (header version 19, `font_open`).

use core::ffi::CStr;
use core::mem::transmute;
use core::ptr::null;
use wp2_core::fs;

mod tables {
    include!("font/tables.rs");
}
use tables::*;

use crate::stock::{FMT_BITMAP, FMT_DSC, FS_OPEN};


/// lv_font_t of this build
#[repr(C)]
pub struct Font {
    get_dsc: usize,
    get_bitmap: usize,
    line_height: i32,
    base_line: i32,
    subpx: u8,
    underline: [i8; 2],
    _pad: i8,
    dsc: *const (),
    fallback: *const Font,
    user_data: *const (),
}

/// lv_font_fmt_txt_dsc_t; no cache: it would need RAM
#[repr(C)]
struct Fmt {
    pixels: *const u8,
    glyphs: *const [u32; 2],
    maps: *const Map,
    kern: *const (),
    kern_scale: u16,
    /// cmap count : 9, bits a pixel : 4, kern classes : 1, bitmap format : 2
    bits: u16,
    cache: *const (),
}

/// lv_font_fmt_txt_cmap_t, always FORMAT0_TINY: glyph = first + code - start
#[repr(C)]
struct Map {
    start: u32,
    last: u16,
    first: u16,
    lists: [u32; 2],
    len: u16,
    kind: u16,
}
const TINY: u16 = 2;

unsafe impl Sync for Font {}
unsafe impl Sync for Fmt {}

const fn map(start: u32, count: u16, first: u16) -> Map {
    Map { start, last: count - 1, first, lists: [0; 2], len: 0, kind: TINY }
}
/// scripts/font-bake CODES: ASCII
static TEXT_MAPS: [Map; 1] = [map(0x20, 95, 1)];
static ICON_MAPS: [Map; 1] = [map(0xE000, 8, 1)];
static SMALL_MAPS: [Map; 1] = [map(0xE100, 11, 1)];
static BIG_MAPS: [Map; 1] = [map(0xE200, 4, 1)];
static RING_MAPS: [Map; 1] = [map(0xE300, 4, 1)];
static DIGIT_MAPS: [Map; 1] = [map(0x30, 10, 1)];

const fn fmt(pixels: *const u8, glyphs: *const [u32; 2], maps: &'static [Map]) -> Fmt {
    Fmt { pixels, glyphs, maps: maps.as_ptr(), kern: null(), kern_scale: 0, bits: maps.len() as u16 | 4 << 9, cache: null() }
}
static F24: Fmt = fmt(G24_PX.as_ptr(), G24.as_ptr(), &TEXT_MAPS);
static F28: Fmt = fmt(G28_PX.as_ptr(), G28.as_ptr(), &TEXT_MAPS);
static F32: Fmt = fmt(G32_PX.as_ptr(), G32.as_ptr(), &TEXT_MAPS);
static I44: Fmt = fmt(ICON44_PX.as_ptr(), ICON44.as_ptr(), &ICON_MAPS);
static I36: Fmt = fmt(ICON36_PX.as_ptr(), ICON36.as_ptr(), &SMALL_MAPS);
static I64: Fmt = fmt(ICON64_PX.as_ptr(), ICON64.as_ptr(), &BIG_MAPS);
static I28: Fmt = fmt(ICON28_PX.as_ptr(), ICON28.as_ptr(), &RING_MAPS);
static FCLOCK: Fmt = fmt(CLOCK_PX.as_ptr(), CLOCK.as_ptr(), &DIGIT_MAPS);

const fn font(fmt: &'static Fmt, line_height: i32, base_line: i32) -> Font {
    Font { get_dsc: FMT_DSC, get_bitmap: FMT_BITMAP, line_height, base_line, subpx: 0, underline: [0; 2], _pad: 0,
           dsc: fmt as *const Fmt as *const (), fallback: null(), user_data: null() }
}
pub static TEXT24: Font = font(&F24, 30, 7);
pub static TEXT28: Font = font(&F28, 34, 8);
pub static TEXT32: Font = font(&F32, 38, 9);
pub static ICONS44: Font = font(&I44, 44, 0);
pub static ICONS36: Font = font(&I36, 36, 0);
pub static ICONS64: Font = font(&I64, 64, 0);
pub static ICONS28: Font = font(&I28, 28, 0);
/// digits only (charge.rs)
pub static DIGITS: Font = font(&FCLOCK, 104, 13);

/// Replaces `bl fs_open` in the stock's text font reader (0x10182E32). The firmware's own copies of the stock text fonts,
/// with our letters in them (`fonts` in firmware.toml, src/wp2apps/bitfont.py), are in res_e; when that is not written
/// yet it is the stock's file. The reader keeps the stock path for the rest: the font's cache size and its line height go by it.
pub extern "C" fn wp2_font_open(file: *mut u8, path: *const u8, flags: u32) -> i32 {
    let open: extern "C" fn(*mut u8, *const u8, u32) -> i32 = unsafe { transmute(FS_OPEN as usize) };
    if let Some(own) = fs::own_font(unsafe { CStr::from_ptr(path.cast()) }.to_bytes()) {
        let rc = open(file, own.as_ptr(), flags);
        if rc >= 0 {
            return rc;
        }
    }
    open(file, path, flags)
}
