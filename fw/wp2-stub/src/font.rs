//! Google Sans Flex (scripts/font-bake) in flash, drawn by the stock LVGL's own fmt_txt code (docs/recon-lvgl.md
//! "Built-in lv_font_t"). Two uses: `lv_font_t`s for the stub's own labels, and the whole stock UI (header version 19,
//! `font_open`): every view opens its fonts through one wrapper, 0x100DF9A0. `wp2apps firmware` points the wrapper's
//! `bl lvgl_bitmap_font_open` at `wp2_font_open`, which opens the stock font as before and then answers for the
//! letters we have, at the stock font's own baseline. The rest (other scripts, symbols) still comes from the stock
//! file, whose context stays in `user_data`, so the stock closes it as ever.

use core::mem::transmute;
use core::ptr::null;

mod tables {
    include!("font/tables.rs");
}
use tables::*;

const FMT_DSC: usize = 0x1013_84F1; // lv_font_get_glyph_dsc_fmt_txt(font, out, letter, next) -> bool
const FMT_BITMAP: usize = 0x1013_849D; // lv_font_get_bitmap_fmt_txt(font, letter)
const FONT_OPEN: usize = 0x1018_5C31;
const FONT_DSC: usize = 0x1018_595D; // the bitmap font's own two callbacks, as FONT_OPEN sets them
const FONT_BITMAP: usize = 0x1018_58D1;

type GetDsc = extern "C" fn(*const Font, *mut Glyph, u32, u32) -> bool;
type GetBitmap = extern "C" fn(*const Font, u32) -> *const u8;

/// lv_font_t of this build
#[repr(C)]
pub struct Font {
    get_dsc: usize,
    get_bitmap: usize,
    line_height: i32,
    base_line: i32,
    subpx: u8,
    underline: [i8; 2],
    /// padding in LVGL; ours in an opened stock font: how far its baseline is above our letters' (`wp2_font_open`)
    lift: i8,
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

/// lv_font_glyph_dsc_t
#[repr(C)]
struct Glyph {
    font: *const Font,
    adv: u16,
    w: u16,
    h: u16,
    x: i16,
    y: i16,
    bpp: u8,
}

unsafe impl Sync for Font {}
unsafe impl Sync for Fmt {}

const fn map(start: u32, count: u16, first: u16) -> Map {
    Map { start, last: count - 1, first, lists: [0; 2], len: 0, kind: TINY }
}
/// scripts/font-bake CODES: ASCII, Latin-1
static TEXT_MAPS: [Map; 2] = [map(0x20, 95, 1), map(0xA0, 96, 96)];
static ICON_MAPS: [Map; 1] = [map(0xE000, 6, 1)];
static SMALL_MAPS: [Map; 1] = [map(0xE100, 2, 1)];

const fn fmt(pixels: *const u8, glyphs: *const [u32; 2], maps: &'static [Map]) -> Fmt {
    Fmt { pixels, glyphs, maps: maps.as_ptr(), kern: null(), kern_scale: 0, bits: maps.len() as u16 | 4 << 9, cache: null() }
}
static F24: Fmt = fmt(G24_PX.as_ptr(), G24.as_ptr(), &TEXT_MAPS);
static F28: Fmt = fmt(G28_PX.as_ptr(), G28.as_ptr(), &TEXT_MAPS);
static F32: Fmt = fmt(G32_PX.as_ptr(), G32.as_ptr(), &TEXT_MAPS);
static F36: Fmt = fmt(G36_PX.as_ptr(), G36.as_ptr(), &TEXT_MAPS);
static I44: Fmt = fmt(ICON44_PX.as_ptr(), ICON44.as_ptr(), &ICON_MAPS);
static I36: Fmt = fmt(ICON36_PX.as_ptr(), ICON36.as_ptr(), &SMALL_MAPS);

const fn font(fmt: &'static Fmt, line_height: i32, base_line: i32) -> Font {
    Font { get_dsc: FMT_DSC, get_bitmap: FMT_BITMAP, line_height, base_line, subpx: 0, underline: [0; 2], lift: 0,
           dsc: fmt as *const Fmt as *const (), fallback: null(), user_data: null() }
}
pub static TEXT24: Font = font(&F24, 30, 7);
pub static TEXT28: Font = font(&F28, 34, 8);
pub static TEXT32: Font = font(&F32, 38, 9);
pub static TEXT36: Font = font(&F36, 44, 10);
pub static ICONS44: Font = font(&I44, 44, 0);
pub static ICONS36: Font = font(&I36, 36, 0);

/// Our font for a stock text font by its file, `/NAND:A/font<px><weight>.font`. Numbers' fonts and the notifications'
/// sans32 / sans34 stay the stock's: a message mixes scripts, and two typefaces in one line look wrong.
fn ours(path: *const u8) -> Option<&'static Font> {
    const HEAD: &[u8] = b"/NAND:A/font";
    let at = |i: usize| unsafe { *path.add(i) };
    if path.is_null() || (0..HEAD.len()).any(|i| at(i) != HEAD[i]) {
        return None;
    }
    match (at(HEAD.len()), at(HEAD.len() + 1)) {
        (b'2', b'4') => Some(&TEXT24),
        (b'2', b'8') => Some(&TEXT28),
        (b'3', b'2') => Some(&TEXT32),
        (b'3', b'6') => Some(&TEXT36),
        _ => None,
    }
}

/// Replaces `bl lvgl_bitmap_font_open` at 0x100DF9A6.
pub extern "C" fn wp2_font_open(font: *mut Font, path: *const u8) -> i32 {
    let open: extern "C" fn(*mut Font, *const u8) -> i32 = unsafe { transmute(FONT_OPEN) };
    let rc = open(font, path);
    if let (0, Some(ours)) = (rc, ours(path)) {
        let mut g = Glyph { font: null(), adv: 0, w: 0, h: 0, x: 0, y: 0, bpp: 0 };
        let get: GetDsc = unsafe { transmute(FONT_DSC) };
        if get(font, &mut g, 'H' as u32, 0) {
            let f = unsafe { &mut *font };
            f.lift = g.y as i8;
            f.dsc = ours as *const Font as *const ();
            f.get_dsc = glyph_dsc as *const () as usize;
            f.get_bitmap = glyph_bitmap as *const () as usize;
        }
    }
    rc
}

extern "C" fn glyph_dsc(font: *const Font, out: *mut Glyph, letter: u32, next: u32) -> bool {
    let ours: GetDsc = unsafe { transmute(FMT_DSC) };
    if ours(unsafe { (*font).dsc } as *const Font, out, letter, next) {
        unsafe { (*out).y += i16::from((*font).lift) };
        return true;
    }
    let stock: GetDsc = unsafe { transmute(FONT_DSC) };
    stock(font, out, letter, next)
}

extern "C" fn glyph_bitmap(font: *const Font, letter: u32) -> *const u8 {
    let ours: GetBitmap = unsafe { transmute(FMT_BITMAP) };
    let px = ours(unsafe { (*font).dsc } as *const Font, letter);
    if !px.is_null() {
        return px;
    }
    let stock: GetBitmap = unsafe { transmute(FONT_BITMAP) };
    stock(font, letter)
}
