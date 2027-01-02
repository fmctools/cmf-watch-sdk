//! "Double press" in the stock Settings list (stub 21, header version 13): a 14th row after the stock 13, built as
//! they are, with the picked app (layout::DOUBLE_PATH) as its subtitle, as Haptic shows its level. A tap opens the
//! loader's picker (StubRam.launch = LAUNCH_PICK), which writes the file and pops back here; the list is laid out
//! again then, so the subtitle is fresh. `wp2apps firmware` points setlist_view's descriptor (0x101F1EB8, its layout
//! at +0xC) at `wp2_settings_layout` (docs/recon.md "Settings: Double press").

use core::mem::{offset_of, transmute};
use crate::applist::{freed, image_block, ImgDsc};
use wp2_core::fs;
use wp2_core::hidden::{count_text, MOST};
use wp2_core::layout::{stub_ram, StubRam, DOUBLE_PATH, LAUNCH_HIDDEN, LAUNCH_PICK, STUB_RAM};

const STOCK_LAYOUT: usize = 0x100B_5329;
const VIMG_CREATE: usize = 0x1005_A015;
const VIMG_SET_SRC: usize = 0x1005_A02D;
const OBJ_ADD_FLAG: usize = 0x1012_8D39;
const OBJ_ADD_EVENT_CB: usize = 0x1012_5A95;
const OBJ_GET_CHILD: usize = 0x1012_C3DD;
const OBJ_ALIGN_TO: usize = 0x1012_A87D;
const EVENT_GET_CURRENT_TARGET: usize = 0x101C_4C97;
const EVENT_GET_USER_DATA: usize = 0x101C_4CA7;
// (row, icon, title, subtitle, view data): the stock row's icon, title and subtitle labels (0x101B429E)
const ROW_FILL: usize = 0x101B_429F;
// (label, text record): those labels are a class of the stock's own, LVGL's setter hangs on them
const TEXT_SET: usize = 0x1005_B70D;
const OPEN_VIEW: usize = 0x1018_98BD;
const LOADER_VIEW: u32 = 0xF0;

// view data (`*(view + 0x14)`): the list +4, the 13 rows from +8, their icons from +0x84 (lv_img_dsc, 12 bytes
// each), the rows' background image +0x12C, their titles from +0x144 (8 bytes each); ours shows row 0's icon, the
// watch of "Watch face settings"
const CONT: usize = 4;
const ROWS: usize = 8;
const COUNT: usize = 13;
const ROW_BG: usize = 0x12C;
const ICON: usize = 0x84;
// stock row 1, "App view", 2, "Display", 7, "Haptic", and 8, "Workout detection"
const APP_VIEW: usize = 1;
const DISPLAY: usize = 2;
const HAPTIC: usize = 7;
const WORKOUT: usize = 8;
const CLICKABLE: u32 = 2;
const CLICKED: u32 = 7;
const DELETE: u32 = 33;
const ICON_SIDE: usize = 40;
const OUT_BOTTOM_LEFT: u32 = 0xD;
const GAP: i32 = 8;

#[repr(C)]
struct TextRec {
    text: *const u8,
    zero: u32,
}

unsafe impl Sync for TextRec {}

static TITLE: TextRec = TextRec { text: b"Double press\0".as_ptr(), zero: 0 };
static SUBTITLE: TextRec =
    TextRec { text: (STUB_RAM as usize + offset_of!(StubRam, pick_name)) as *const u8, zero: 0 };

const fn rec(text: &'static [u8]) -> TextRec {
    TextRec { text: text.as_ptr(), zero: 0 }
}

static ACTIVITY_TITLE: TextRec = rec(b"Activity\0");
static ACTIVITY_SUBTITLE: TextRec = rec(b"View, colors\0");
static ICON_TITLE: TextRec = rec(b"Icon type\0");
// by the type's value (layout::ICONS_*); read fresh at every layout
static ICON_SUBTITLES: [TextRec; 3] = [rec(b"FMC\0"), rec(b"Accent\0"), rec(b"Stock\0")];
static SHADE_TITLE: TextRec = rec(b"Quick settings\0");
static SHADE_SUBTITLES: [TextRec; 3] = [rec(b"Expressive\0"), rec(b"Classic\0"), rec(b"Stock\0")];
static TRACK_TITLE: TextRec = rec(b"Continuous tracking\0");
static TRACK_SUBTITLES: [TextRec; 2] = [rec(b"Off\0"), rec(b"On\0")];
static HAPTIC_SUBTITLE: TextRec = rec(b"Custom\0");
static HIDDEN_TITLE: TextRec = rec(b"Hidden apps\0");
// by their number
static COUNT_TEXT: [[u8; 8]; MOST + 1] = {
    let mut t = [[0; 8]; MOST + 1];
    let mut n = 0;
    while n <= MOST {
        t[n] = count_text(n);
        n += 1;
    }
    t
};
static HIDDEN_COUNT: [TextRec; MOST + 1] = {
    let mut r = [const { TextRec { text: core::ptr::null(), zero: 0 } }; MOST + 1];
    let mut n = 0;
    while n <= MOST {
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

pub extern "C" fn wp2_settings_layout(view: *mut u8) -> i32 {
    layout::<false>(view, false)
}

/// `wp2_settings_layout` with "Hidden apps" below "Double press" (stub 43), for a firmware whose list hides stock rows
/// (applist.rs `app_rows`)
pub extern "C" fn wp2_settings_layout_hidden(view: *mut u8) -> i32 {
    layout::<false>(view, true)
}

/// ... and with "Activity" between them (stub 50), for a firmware with our Activity (activity.rs)
pub extern "C" fn wp2_settings_layout_activity(view: *mut u8) -> i32 {
    layout::<true>(view, true)
}

/// `EMBER`: with "Activity" and our own icons (accent.rs `row_icon`), which only its image has.
fn layout<const EMBER: bool>(view: *mut u8, hidden: bool) -> i32 {
    let rc = stock!(STOCK_LAYOUT, fn(*mut u8) -> i32)(view);
    let data = unsafe { *(view.add(0x14) as *const *mut u8) };
    if rc != 0 || data.is_null() {
        return rc;
    }
    if crate::vibration::custom() {
        // the row's icon, title and subtitle
        let row = unsafe { *(data.add(ROWS + 4 * HAPTIC) as *const *mut u8) };
        let subtitle = stock!(OBJ_GET_CHILD, fn(*mut u8, i32) -> *mut u8)(row, 2);
        if !subtitle.is_null() {
            stock!(TEXT_SET, fn(*mut u8, *const TextRec) -> ())(subtitle, &HAPTIC_SUBTITLE);
        }
    }
    read_name();
    let last = unsafe { *(data.add(ROWS + 4 * (COUNT - 1)) as *const *mut u8) };
    let mut row = add_row(data, last, 0, &TITLE, &SUBTITLE, clicked, LAUNCH_PICK);
    if EMBER {
        own_icon(row, 0);
        row = add_row(data, row, WORKOUT, &ACTIVITY_TITLE, &ACTIVITY_SUBTITLE, activity_clicked, 0);
        own_icon(row, 1);
    }
    if crate::has_ppg() {
        row = add_row(data, row, WORKOUT, &TRACK_TITLE, &TRACK_SUBTITLES[crate::ppg::on() as usize], track_clicked, 0);
        if EMBER {
            own_icon(row, 4);
        }
    }
    if hidden {
        let n = wp2_core::hidden::read().count_ones() as usize;
        let row = add_row(data, row, APP_VIEW, &HIDDEN_TITLE, &HIDDEN_COUNT[n.min(MOST)], clicked, LAUNCH_HIDDEN);
        if EMBER {
            own_icon(row, 2);
        }
        if EMBER {
            // "Icon type" (stub 60): below "Hidden apps", its subtitle the current type (icon_menu.rs writes it;
            // the list is laid out again on the way back, so the subtitle is fresh)
            let t = crate::accent::icon_type() as usize;
            let row = add_row(data, row, WORKOUT, &ICON_TITLE, &ICON_SUBTITLES[t.min(2)], icon_clicked, 0);
            own_icon(row, 3);
            // "Quick settings": cycles Expressive -> Classic -> Stock
            let s = crate::shade::style_mode() as usize;
            add_row(data, row, DISPLAY, &SHADE_TITLE, &SHADE_SUBTITLES[s.min(2)], shade_clicked, 0);
        }
    }
    rc
}

/// A row below `prev` with stock row `icon`'s icon; `on_tap` gets a tap, with `user`. NULL when it was not made.
fn add_row(data: *mut u8, prev: *mut u8, icon: usize, title: &'static TextRec, subtitle: &'static TextRec,
           on_tap: extern "C" fn(*mut u8), user: u8) -> *mut u8 {
    let cont = unsafe { *(data.add(CONT) as *const *mut u8) };
    if cont.is_null() || prev.is_null() {
        return core::ptr::null_mut();
    }
    let row = stock!(VIMG_CREATE, fn(*mut u8) -> *mut u8)(cont);
    if row.is_null() {
        return row;
    }
    stock!(OBJ_ADD_FLAG, fn(*mut u8, u32) -> ())(row, CLICKABLE);
    stock!(OBJ_ADD_EVENT_CB, fn(*mut u8, extern "C" fn(*mut u8), u32, *mut u8) -> *mut u8)(row, on_tap, CLICKED,
                                                                                         usize::from(user) as *mut u8);
    stock!(VIMG_SET_SRC, fn(*mut u8, *mut u8) -> ())(row, unsafe { data.add(ROW_BG) });
    stock!(OBJ_ALIGN_TO, fn(*mut u8, *mut u8, u32, i32, i32) -> ())(row, prev, OUT_BOTTOM_LEFT, 0, GAP);
    stock!(ROW_FILL, fn(*mut u8, *const u8, *const TextRec, *const TextRec, *mut u8) -> ())(
        row, unsafe { data.add(ICON + 12 * icon) }, title, subtitle, data);
    row
}

/// Our icon `i` in place of the stock's in `row`; without memory for it that one stays. In the stock type
/// (stub 60) the row keeps the borrowed stock icon `add_row` gave it, so nothing is replaced.
fn own_icon(row: *mut u8, i: usize) {
    if crate::accent::icon_type() == wp2_core::layout::ICONS_STOCK {
        return;
    }
    let img = if row.is_null() { row } else { stock!(OBJ_GET_CHILD, fn(*mut u8, i32) -> *mut u8)(row, 0) };
    if img.is_null() {
        return;
    }
    let Some((block, dsc)) = image_block(ICON_SIDE, |px| { crate::accent::row_icon(px, i); true }) else { return };
    stock!(OBJ_ADD_EVENT_CB, fn(*mut u8, extern "C" fn(*mut u8), u32, *mut u8) -> *mut u8)(img, freed, DELETE, block);
    stock!(VIMG_SET_SRC, fn(*mut u8, *const ImgDsc) -> ())(img, dsc);
}

/// StubRam.pick_name: the picked app's name from DOUBLE_PATH (after its slot byte), "Off" without one.
fn read_name() {
    let name = &mut stub_ram().pick_name;
    name.fill(0);
    let mut f: fs::File = [0; 0x2C];
    let mut n = 0;
    if fs::open(&mut f, DOUBLE_PATH, fs::READ) >= 0 {
        let mut buf = [0u8; 25];
        n = fs::read(&mut f, &mut buf).max(0) as usize;
        fs::close(&mut f);
        if n > 1 {
            let take = (n - 1).min(name.len() - 1);
            name[..take].copy_from_slice(&buf[1..take + 1]);
            name[take] = 0;
        }
    }
    if n <= 1 || name[0] == 0 {
        name[..4].copy_from_slice(b"Off\0");
    }
}

extern "C" fn clicked(e: *mut u8) {
    stub_ram().launch = stock!(EVENT_GET_USER_DATA, fn(*mut u8) -> *mut u8)(e) as usize as u8;
    stock!(OPEN_VIEW, fn(u32, u32) -> i32)(LOADER_VIEW, 0);
}

/// "Activity": its own screen.
extern "C" fn activity_clicked(_: *mut u8) {
    stock!(OPEN_VIEW, fn(u32, u32) -> i32)(crate::activity_menu::VIEW, 0);
}

/// "Continuous tracking" (stub 62): a tap switches it.
extern "C" fn track_clicked(e: *mut u8) {
    crate::ppg::set(!crate::ppg::on());
    // not the target: a tap on the title is the title's
    let row = stock!(EVENT_GET_CURRENT_TARGET, fn(*mut u8) -> *mut u8)(e);
    let subtitle = stock!(OBJ_GET_CHILD, fn(*mut u8, i32) -> *mut u8)(row, 2);
    if !subtitle.is_null() {
        stock!(TEXT_SET, fn(*mut u8, *const TextRec) -> ())(subtitle, &TRACK_SUBTITLES[crate::ppg::on() as usize]);
    }
}

/// "Icon type": its own screen.
extern "C" fn icon_clicked(_: *mut u8) {
    stock!(OPEN_VIEW, fn(u32, u32) -> i32)(crate::icon_menu::VIEW, 0);
}

/// "Quick settings": cycles Expressive -> Classic -> Stock.
extern "C" fn shade_clicked(e: *mut u8) {
    let next = (crate::shade::style_mode() + 1) % 3;
    crate::shade::set_style_mode(next);
    let row = stock!(EVENT_GET_CURRENT_TARGET, fn(*mut u8) -> *mut u8)(e);
    let subtitle = stock!(OBJ_GET_CHILD, fn(*mut u8, i32) -> *mut u8)(row, 2);
    if !subtitle.is_null() {
        stock!(TEXT_SET, fn(*mut u8, *const TextRec) -> ())(subtitle, &SHADE_SUBTITLES[next as usize]);
    }
}
