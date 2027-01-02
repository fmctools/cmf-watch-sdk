//! What Ember's screens (shade.rs, scrollbar.rs, dots.rs, accent.rs, font.rs) take from the stock Watch Pro 2 beyond
//! wp2_core::stock: addresses, layouts, property ids. The Watch 3 Pro's Ember builds the same files with its own copy
//! of this one (firmwares/ember/wp3-stub/src/stock.rs).

pub use wp2_core::layout::stub_ram;
pub use wp2_core::load::sync_psram;
pub use wp2_core::stock::*;

use core::ffi::CStr;
use wp2_core::{accent, fs, heap, lvcmd};

/// wp2_core::accent's number of this model
pub const MODEL: u8 = 0;

pub fn alloc(size: u32) -> *mut u8 {
    heap::alloc(heap::RES, size, 0x40)
}

pub fn free<T>(p: *mut T) {
    unsafe { heap::free(heap::RES, p as *mut u8) }
}

/// The start of a file, 0 bytes without it.
pub fn read_file(path: &[u8], out: &mut [u8]) -> usize {
    let mut f: fs::File = [0; 0x2C];
    if fs::open(&mut f, path, fs::READ) < 0 {
        return 0;
    }
    let n = fs::read(&mut f, out).max(0) as usize;
    fs::close(&mut f);
    n
}

/// Creates the file or writes over its start (making `/NAND:/wp2apps` first on a fresh watch).
pub fn write_file(path: &[u8], data: &[u8]) {
    let mut f: fs::File = [0; 0x2C];
    if fs::open(&mut f, path, fs::WRITE | fs::CREATE) < 0 {
        fs::mkdir(wp2_core::layout::DIR);
        if fs::open(&mut f, path, fs::WRITE | fs::CREATE) < 0 {
            return;
        }
    }
    fs::write(&mut f, data);
    fs::close(&mut f);
}

// quick settings & boot animation
pub const CTRL_PRESENTER: usize = 0x1006_E45D; // stock ctrl_center_view (1) presenter
pub const STOCK_WELCOME_PROC: usize = 0x1006_0BBD; // stock welcome_view (0x2A) proc
pub const OPEN_VIEW: usize = 0x1018_98BD;
pub const ASK_ECO: u32 = 10; // 0x1006E790
pub const LOCAL_TIME: u32 = RTC_GET_TIME;
pub const PROP_CONNECTED: u32 = 0x0C;
pub const PROP_12H: u32 = 0x7C; // 1 = a 12-hour clock (docs/hour-format.md)
pub const PROP_DND: u32 = 0x1C;
pub const PROP_ECO: u32 = 0x61;
pub const PROP_AOD: u32 = 0x6D; // 0 off, 1 its hours, 2 while worn

/// The view manager draws a view that got the focus by itself.
pub fn ask_frame(_view: u32) {}

// the player
pub const FONT_TITLE: &CStr = c"/NAND:A/font32M.font";
pub const FONT_ARTIST: &CStr = c"/NAND:A/font28M.font";
pub const FONT_WIDE: &CStr = c"/NAND:C/sans32.font";

/// The media command of a Quick Gestures key as the stock music view answers it (0x10074039): what the user set for
/// it, bit 2 = next, else bit 3 = previous. 0 = taken, but nothing to send; None = not such a key, or off.
pub fn quick_gesture(key: u32) -> Option<u8> {
    let prop = match key {
        0x2000_0036 => 0x8F,
        0x1000_0036 => 0x90,
        _ => return None,
    };
    let mut set = 0u32;
    let read: extern "C" fn(u32, *mut u32, u32) -> i32 = unsafe { core::mem::transmute(PROP_READ) };
    read(prop, &mut set, 4);
    match set {
        0 => None,
        _ if set & 4 != 0 => Some(lvcmd::MEDIA_NEXT),
        _ if set & 8 != 0 => Some(lvcmd::MEDIA_PREV),
        _ => Some(0),
    }
}
const PROP_READ: usize = 0x100E_096D; // (property, buffer, size)

// LVGL
pub const LV_OBJ_GET_STYLE_PROP: usize = 0x101C_6E07; // (object, part, property)
pub const ANIM_INIT: usize = 0x1013_91E5;
pub const ANIM_START: usize = 0x1013_927D;
pub const ANIM_DEL: usize = 0x1013_9211; // (object, setter)
pub const EVENT_DRAW_CTX: usize = 0x1012_5DA9;
pub const GET_SCROLL_DIR: usize = 0x101C_64DD;
pub const GET_SCROLL_X: usize = 0x1012_AF4D;
pub const IMG_DSC_INIT: usize = 0x101C_7B97;
pub const DRAW_IMG: usize = 0x1012_DA91; // (ctx, dsc, area, lv_img_dsc_t)
pub const FMT_DSC: usize = 0x1013_84F1; // lv_font_get_glyph_dsc_fmt_txt(font, out, letter, next) -> bool
pub const FMT_BITMAP: usize = 0x1013_849D; // lv_font_get_bitmap_fmt_txt(font, letter)
/// lv_obj_t's lv_area_t
pub const OBJ_COORDS: usize = 0x14;

// the watch face editor's slot frame: simple_img, its class and what draws the dashes
pub const IMG_SET_SRC: usize = 0x1005_A02D; // simple_img_set_src(img, dsc)
pub const IMG_CLASS: usize = 0x101E_ADC4;
pub const IMG_BASE: usize = 0x101F_B27C;
pub const IMG_CTOR: usize = 0x101A_CAA5;
pub const IMG_EVENT: usize = 0x1005_9DE9; // its event callback
pub const IMG_SIZE: u32 = 0x540; // the class's last word
pub const IMG_SRC: usize = 0x2C; // its lv_img_dsc_t *
pub const ARC_DSC_INIT: usize = 0x101C_7711;
pub const DRAW_ARC: usize = 0x101C_772D; // (ctx, dsc, centre, outer radius, start, end)
pub const RECT_DSC_INIT: usize = 0x1012_EBB1;
pub const DRAW_RECT: usize = 0x101C_8485; // (ctx, dsc, area)

// jx_scroll_bar
pub const BAR_EVENT: usize = 0x100D_9235; // the class's event callback: lv_arc's
pub const BAR_SCROLL_V: usize = 0x101B_62B3; // the bar as the callback of its list's SCROLL_BEGIN, SCROLL_END and SCROLL
pub const BAR_SCROLL_H: usize = 0x101B_63A3;
pub const BAR_HIDE: usize = 0x101B_6291; // the timer's: adds HIDDEN
pub const BAR_LIST: usize = 0x58;

// the composer
/// ui_layer_t of this build; areas are x1, y1, x2, y2, both ends in.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Layer {
    /// graphic_buffer_t, 0 = `color`
    pub buf: u32,
    pub color: u32,
    pub crop: [i16; 4],
    pub frame: [i16; 4],
    pub blending: u8,
    pub _pad: [u8; 2],
    /// 0: the composer holds a reference to `buf` until the frame is out
    pub resident: u8,
    pub cleanup: u32,
    pub data: u32,
}
const _: () = assert!(core::mem::size_of::<Layer>() == 0x24);
pub const NONE: Layer =
    Layer { buf: 0, color: 0, crop: [0; 4], frame: [0; 4], blending: 0, _pad: [0; 2], resident: 0, cleanup: 0, data: 0 };

pub const POST: usize = 0x1010_184D; // display_composer_post(layers, count, flags)
pub const BUF_INIT: usize = 0x101D_78FD; // graphic_buffer_init(buf, w, h, format, usage, stride px, pixels)
// graphic_buffer_t
pub const BUF_SIZE: usize = 0x20;
pub const BUF_STRIDE: u32 = 4;
pub const BUF_BPP: u32 = 6;
pub const BUF_PIXELS: u32 = 0xC;
pub const REFS: usize = 0x1C;
pub const LOCK: usize = 0x101B_E219; // os_mutex_lock(mutex, ms)
pub const UNLOCK: usize = 0x1019_9DF5;
pub const JOIN: usize = 0x101B_EC29; // ui_region_merge(to, a, b)
/// view_cache: +0 its descriptor (0: none is up), which has u8 pages at +2 and their view ids (u16) at +4
pub const CACHE: u32 = 0x3804_398C;
/// the view manager: +0 list head (drawn on top), +0x10 the dirty area, +0x44 the focused view; VIEWS_POST bit 0 = post,
/// VIEWS_LOCK its mutex
pub const VIEWS: u32 = 0x3804_39B4;
pub const VIEWS_POST: u32 = 0x5E;
pub const VIEWS_LOCK: u32 = 0x64;
/// a view: +4 its record (VIEW_ID the u16 id there), +8 its area, VIEW_FLAGS
pub const VIEW_FLAGS: u32 = 0x10;
pub const VIEW_ID: u32 = 0x10;

// the accent
pub const STYLE_SET_PROP: usize = 0x1013_B0A5; // lv_style_set_prop_internal(style, prop, value)
pub const CHART_ADD_SERIES: usize = 0x1013_6129; // lv_chart_add_series(chart, color, axis)
pub const CACHE_CLEAN: usize = 0x101B_EE01; // (address, size)
pub const SHOW_FACE_COLOR: usize = 0x101B_3BC5; // the face editor's (view, dots, index)
/// WfmPara, the face list (wp2_core::wfguard WP2)
pub const FACES: usize = 0x3801_AE50;
/// the decoded pictures, newest first: words 1 its place in the file, 6 bytes a pixel, 8 the pixels, 15 the next one
/// (0x101878E4)
pub const PICTURES: usize = 0x3804_37D8;
/// what is on in a stock list, all white: the switch (two copies) and the ticked circle (three), by their place in
/// bt_watch.res from 1
pub const ON: [u32; 5] = [610, 1564, 336, 593, 612];
/// the icons beside the activity rings (views 0x78, 0x79), the same way: calories, exercise, stand
pub const RING_ICONS: [u32; 3] = [537, 538, 539];
/// the icons of the app list and the Grid, then of Settings, the same way, in the order of fw/icons
pub const APPS: usize = 15;
pub const GLYPH: u16 = 0xF79E; // the white of the stock's icons
pub const ICONS: [u32; 28] = [
    544, 545, 546, 547, 568, 548, 549, 550, 551, 552, 557, 558, 559, 563, 564,
    577, 578, 579, 580, 581, 582, 583, 584, 590, 585, 586, 587, 588,
];
pub const FACE_COLORS: usize = 10;
pub const SOFT_FACES: [u16; FACE_COLORS] = accent::FACE_SOFT;
