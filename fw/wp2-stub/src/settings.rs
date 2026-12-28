//! "Double press" in the stock Settings list (stub 21, header version 13): a 14th row after the stock 13, built as
//! they are, with the picked app (layout::DOUBLE_PATH) as its subtitle, as Haptic shows its level. A tap opens the
//! loader's picker (StubRam.launch = LAUNCH_PICK), which writes the file and pops back here; the list is laid out
//! again then, so the subtitle is fresh. `wp2apps firmware` points setlist_view's descriptor (0x101F1EB8, its layout
//! at +0xC) at `wp2_settings_layout` (docs/recon.md "Settings: Double press").

use core::mem::{offset_of, transmute};
use wp2_core::fs;
use wp2_core::hidden::{count_text, MOST};
use wp2_core::stock::LV_OBJ_GET_CHILD;
use wp2_core::layout::{stub_ram, StubRam, ACTIVITY_PATH, DIR, DOUBLE_PATH, LAUNCH_HIDDEN, LAUNCH_PICK, STUB_RAM};

const STOCK_LAYOUT: usize = 0x100B_5329;
const VIMG_CREATE: usize = 0x1005_A015;
const VIMG_SET_SRC: usize = 0x1005_A02D;
const OBJ_ADD_FLAG: usize = 0x1012_8D39;
const OBJ_ADD_EVENT_CB: usize = 0x1012_5A95;
const OBJ_ALIGN_TO: usize = 0x1012_A87D;
const EVENT_GET_USER_DATA: usize = 0x101C_4CA7;
// (row, icon, title, subtitle, view data): the stock row's icon, title and subtitle labels (0x101B429E)
const ROW_FILL: usize = 0x101B_429F;
const OPEN_VIEW: usize = 0x1018_98BD;
const GET_CHILD: usize = LV_OBJ_GET_CHILD as usize;
// (label, record): what ROW_FILL gives its labels their text with
const SET_TEXT: usize = 0x1005_B70D;
const LOADER_VIEW: u32 = 0xF0;

// view data (`*(view + 0x14)`): the list +4, the 13 rows from +8, their icons from +0x84 (lv_img_dsc, 12 bytes
// each), the rows' background image +0x12C, their titles from +0x144 (8 bytes each); ours shows row 0's icon, the
// watch of "Watch face settings"
const CONT: usize = 4;
const ROWS: usize = 8;
const COUNT: usize = 13;
const ROW_BG: usize = 0x12C;
const ICON: usize = 0x84;
// stock row 1, "App view", and 8, "Workout detection"
const APP_VIEW: usize = 1;
const WORKOUT: usize = 8;
// ROW_FILL makes the icon, the title and this
const SUBTITLE_LABEL: i32 = 2;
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

static TITLE: TextRec = TextRec { text: b"Double press\0".as_ptr(), zero: 0 };
static SUBTITLE: TextRec =
    TextRec { text: (STUB_RAM as usize + offset_of!(StubRam, pick_name)) as *const u8, zero: 0 };

const fn rec(text: &'static [u8]) -> TextRec {
    TextRec { text: text.as_ptr(), zero: 0 }
}

static ACTIVITY_TITLE: TextRec = rec(b"Activity\0");
static ACTIVITY_LOOK: [TextRec; 2] = [rec(b"Rings\0"), rec(b"Arcs\0")];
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
    layout(view, false, false)
}

/// `wp2_settings_layout` with "Hidden apps" below "Double press" (stub 43), for a firmware whose list hides stock rows
/// (applist.rs `app_rows`)
pub extern "C" fn wp2_settings_layout_hidden(view: *mut u8) -> i32 {
    layout(view, true, false)
}

/// ... and with "Activity" between them (stub 50), for a firmware with our Activity (activity.rs)
pub extern "C" fn wp2_settings_layout_activity(view: *mut u8) -> i32 {
    layout(view, true, true)
}

fn layout(view: *mut u8, hidden: bool, activity: bool) -> i32 {
    let rc = stock!(STOCK_LAYOUT, fn(*mut u8) -> i32)(view);
    let data = unsafe { *(view.add(0x14) as *const *mut u8) };
    if rc != 0 || data.is_null() {
        return rc;
    }
    read_name();
    let last = unsafe { *(data.add(ROWS + 4 * (COUNT - 1)) as *const *mut u8) };
    let mut row = add_row(data, last, 0, &TITLE, &SUBTITLE, clicked, LAUNCH_PICK);
    if activity {
        row = add_row(data, row, WORKOUT, &ACTIVITY_TITLE, &ACTIVITY_LOOK[usize::from(arcs())], activity_clicked, 0);
    }
    if hidden {
        let n = wp2_core::hidden::read().count_ones() as usize;
        add_row(data, row, APP_VIEW, &HIDDEN_TITLE, &HIDDEN_COUNT[n.min(MOST)], clicked, LAUNCH_HIDDEN);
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

/// StubRam.pick_name: the picked app's name from DOUBLE_PATH (after its slot byte), "Off" without one.
fn read_name() {
    let name = &mut stub_ram().pick_name;
    *name = [0; 25];
    let mut f: fs::File = [0; 0x2C];
    let mut n = 0;
    if fs::open(&mut f, DOUBLE_PATH, fs::READ) >= 0 {
        let mut buf = [0u8; 25];
        n = fs::read(&mut f, &mut buf).max(0) as usize;
        fs::close(&mut f);
        if n > 1 {
            name[..n - 1].copy_from_slice(&buf[1..n]);
            name[24] = 0;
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

/// Whether Ember's Activity shows the arcs (ACTIVITY_PATH is there), not the rings.
pub fn arcs() -> bool {
    let mut f: fs::File = [0; 0x2C];
    let there = fs::open(&mut f, ACTIVITY_PATH, fs::READ) >= 0;
    if there {
        fs::close(&mut f);
    }
    there
}

/// The other look, at once.
// ponytail: the one setting of "Activity"; with a second one the row opens a screen (the loader's, as "Double press")
extern "C" fn activity_clicked(e: *mut u8) {
    if arcs() {
        fs::unlink(ACTIVITY_PATH);
    } else {
        fs::mkdir(DIR); // a new watch has none before its first app; there already = an error that says nothing
        let mut f: fs::File = [0; 0x2C];
        if fs::open(&mut f, ACTIVITY_PATH, fs::WRITE | fs::CREATE) >= 0 {
            fs::close(&mut f);
        }
    }
    let row = unsafe { *(e as *const *mut u8) }; // lv_event_t begins with its target
    let label = stock!(GET_CHILD, fn(*mut u8, i32) -> *mut u8)(row, SUBTITLE_LABEL);
    if !label.is_null() {
        stock!(SET_TEXT, fn(*mut u8, *const TextRec) -> ())(label, &ACTIVITY_LOOK[usize::from(arcs())]);
    }
}
