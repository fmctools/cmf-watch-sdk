//! "Hidden apps" and "Icon type" in the stock Settings list of the Watch 3 Pro (setlist_view 0x44): a 16th
//! and a 17th row below the stock 15, built as they are, with the hidden count and the current icon type as
//! their subtitles. A tap on the first opens the loader's hidden list (StubRam.launch = LAUNCH_HIDDEN, view
//! 0x147, stub 61), which pops back here; the subtitle is fresh then. A tap on the second cycles the icon
//! type (stub 62), writes it to ICONS_PATH and updates its subtitle in place: the new icons arrive with the
//! next decodes, as on the Watch Pro 2.
//! `wp2apps firmware` points the layout word of setlist_view's descriptor (0x1021E25C, its layout at +0xC)
//! at `wp3_settings_layout` (docs/recon.md "Watch 3 Pro: settings").
//!
//! The stock layout (0x100A67E5; view data `*(view + 0x14)`, the list at +4, the 15 rows from +8, their icons
//! (lv_img_dsc, 12 B each) from +0x94, their titles from +0x16C (8 B each) with row 10's at +0x10C + (data[+0x30]
//! * 8) + 0x1E4, the rows' background image at +0x154) builds 15 rows; its click callback looks the row up in
//! the row array and does nothing past row 14, so an extra row never reaches it. Ours are rows 15 and 16, both
//! with row 1's icon ("App view"), as on the Watch Pro 2.

use core::mem::transmute;
use wp2_core::hidden::{count_text, MOST_WP3};
use wp2_core::layout::{ICON_TYPE_TAP, ICONS_STOCK, LAUNCH_HIDDEN};
use wp2_core::model::WP3 as M;

const STOCK_LAYOUT: usize = M.settings_layout.unwrap() as usize & !1;
const SIMPLE_IMG_CREATE: usize = M.simple_img_create as usize;
const SIMPLE_IMG_SET_SRC: usize = M.simple_img_set_src as usize;
const OBJ_ADD_FLAG: usize = M.lv_obj_add_flag as usize;
const OBJ_ADD_EVENT_CB: usize = M.lv_obj_add_event_cb as usize;
const OBJ_ALIGN_TO: usize = M.lv_obj_align_to as usize;
const EVENT_GET_USER_DATA: usize = M.lv_event_get_user_data as usize;
// (row, icon, title, subtitle, view data): the stock row's icon, title and subtitle labels
const ROW_FILL: usize = 0x101C_F2E7;
const OPEN_VIEW: usize = M.view_open as usize;
const LOADER_VIEW: u32 = M.menu_view;

// view data (`*(view + 0x14)`): the list +4, the 15 rows from +8, their icons from +0x94 (lv_img_dsc, 12 bytes
// each), the rows' background image +0x154, their titles from +0x16C (8 bytes each); ours shows row 1's icon,
// "App view"
const CONT: usize = 4;
const ROWS: usize = 8;
const COUNT: usize = 15;
const ROW_BG: usize = 0x154;
const ICON: usize = 0x94;
// stock row 1, "App view"
const APP_VIEW: usize = 1;
const CLICKABLE: u32 = 2;
const CLICKED: u32 = 7;
const OUT_BOTTOM_LEFT: u32 = 0xD;
const GAP: i32 = 8;

#[repr(C)]
struct TextRec {
    text: *const u8,
    zero: u32,
}

unsafe impl Sync for TextRec {}

const fn rec(text: &'static [u8]) -> TextRec {
    TextRec { text: text.as_ptr(), zero: 0 }
}

static HIDDEN_TITLE: TextRec = rec(b"Hidden apps\0");
static ICON_TITLE: TextRec = rec(b"Icon type\0");
static ICON_TYPE: [TextRec; 3] = [rec(b"FMC\0"), rec(b"Accent\0"), rec(b"Stock\0")];
// by their number
static COUNT_TEXT: [[u8; 8]; MOST_WP3 + 1] = {
    let mut t = [[0; 8]; MOST_WP3 + 1];
    let mut n = 0;
    while n <= MOST_WP3 {
        t[n] = count_text(n);
        n += 1;
    }
    t
};
static HIDDEN_COUNT: [TextRec; MOST_WP3 + 1] = {
    let mut r = [const { TextRec { text: core::ptr::null(), zero: 0 } }; MOST_WP3 + 1];
    let mut n = 0;
    while n <= MOST_WP3 {
        r[n].text = COUNT_TEXT[n].as_ptr();
        n += 1;
    }
    r
};

macro_rules! stock {
    ($addr:expr, fn($($t:ty),*) -> $r:ty) => {
        unsafe { transmute::<usize, extern "C" fn($($t),*) -> $r>($addr) }
    };
}

pub extern "C" fn wp3_settings_layout(view: *mut u8) -> i32 {
    let rc = stock!(STOCK_LAYOUT, fn(*mut u8) -> i32)(view);
    let data = unsafe { *(view.add(0x14) as *const *mut u8) };
    if rc != 0 || data.is_null() {
        return rc;
    }
    let last = unsafe { *(data.add(ROWS + 4 * (COUNT - 1)) as *const *mut u8) };
    let n = wp2_core::hidden::read().count_ones() as usize;
    let hidden = add_row(data, last, APP_VIEW, &HIDDEN_TITLE, &HIDDEN_COUNT[n.min(MOST_WP3)], LAUNCH_HIDDEN);
    let t = crate::stock::stub_ram().icon_type.min(ICONS_STOCK) as usize;
    add_row(data, if hidden.is_null() { last } else { hidden }, APP_VIEW, &ICON_TITLE, &ICON_TYPE[t], ICON_TYPE_TAP);
    rc
}

/// A row below `prev` with stock row `icon`'s icon; a tap opens the loader with `launch`. NULL when it was not made.
fn add_row(data: *mut u8, prev: *mut u8, icon: usize, title: &'static TextRec, subtitle: &'static TextRec, launch: u8)
    -> *mut u8 {
    let cont = unsafe { *(data.add(CONT) as *const *mut u8) };
    if cont.is_null() || prev.is_null() {
        return core::ptr::null_mut();
    }
    let row = stock!(SIMPLE_IMG_CREATE, fn(*mut u8) -> *mut u8)(cont);
    if row.is_null() {
        return row;
    }
    stock!(OBJ_ADD_FLAG, fn(*mut u8, u32) -> ())(row, CLICKABLE);
    stock!(OBJ_ADD_EVENT_CB, fn(*mut u8, extern "C" fn(*mut u8), u32, *mut u8) -> *mut u8)(row, clicked, CLICKED,
                                                                                         usize::from(launch) as *mut u8);
    stock!(SIMPLE_IMG_SET_SRC, fn(*mut u8, *mut u8) -> ())(row, unsafe { data.add(ROW_BG) });
    stock!(OBJ_ALIGN_TO, fn(*mut u8, *mut u8, u32, i32, i32) -> ())(row, prev, OUT_BOTTOM_LEFT, 0, GAP);
    stock!(ROW_FILL, fn(*mut u8, *const u8, *const TextRec, *const TextRec, *mut u8) -> ())(
        row, unsafe { data.add(ICON + 12 * icon) }, title, subtitle, data);
    row
}

extern "C" fn clicked(e: *mut u8) {
    crate::stock::stub_ram().launch = stock!(EVENT_GET_USER_DATA, fn(*mut u8) -> *mut u8)(e) as usize as u8;
    stock!(OPEN_VIEW, fn(u32, u32) -> i32)(LOADER_VIEW, 0);
}
