#![no_std]
#![no_main]
//! Ember on the Watch 3 Pro: the FMC stub's hooks (firmwares/fmc/wp3-stub) and, from the same sources as on the Watch
//! Pro 2, Ember's quick settings, player, scroll bar, page dots, accent, text fonts and slot frame. stock.rs has what differs.

use core::ffi::c_void;
use core::mem::transmute;
use fmc_wp3_stub::{applist, Header};
use wp2_core::cards;

#[path = "../../../../fw/wp2-stub/src/accent.rs"]
mod accent;
#[path = "../../../../fw/wp2-stub/src/dots.rs"]
mod dots;
#[path = "../../../../fw/wp2-stub/src/font.rs"]
mod font;
#[path = "../../../../fw/wp2-stub/src/frame.rs"]
mod frame;
#[path = "../../../../fw/wp2-stub/src/music.rs"]
mod music;
#[path = "../../../../fw/wp2-stub/src/scrollbar.rs"]
mod scrollbar;
#[path = "../../../../fw/wp2-stub/src/shade.rs"]
mod shade;
mod settings;
mod stock;

/// The stock apps that stay in the list, a bit per entry of its table (docs/firmwares.md "Ember"): 0 Exercise,
/// 1 AI Coach, 2 Exercise Records, 3 Heart Rate, 4 Blood Oxygen, 5 Active Score, 6 Activity, 7 Sleep, 8 Stress,
/// 12 Recorder, 15 Phone Call, 16 Music, 21 Stopwatch, 22 Timers, 23 Alarms, 27 Find My Phone, 28 Settings.
/// An app has no files on this model, so nothing could take the place of 12.
const KEEP: u32 = 0x1FF | 1 << 12 | 3 << 15 | 7 << 21 | 3 << 27;

/// In the order src/wp2apps/firmware.py reads them (WP3_STUB_HEADER_EMBER).
#[repr(C)]
struct Ember {
    header: Header,
    /// the proc of view 1 in place of the control centre's presenter
    shade: extern "C" fn(u32, u32, *mut c_void) -> i32,
    /// replaces the three `bl`s of display_composer_post
    post: extern "C" fn(*mut stock::Layer, u32, u32) -> i32,
    /// the gesture table's scroll callback
    scroll: extern "C" fn(*mut u8),
    /// CardList's read of the cards: without the widgets and views of the deleted stock apps
    cards_read: extern "C" fn(u32, *mut u8, u32) -> i32,
    /// the proc of a deleted stock app's view
    gone_view: extern "C" fn(u32, u32, *mut c_void) -> i32,
    font_open: extern "C" fn(*mut u8, *const u8, u32) -> i32,
    slot_frame: extern "C" fn(*mut u8, *const u8),
    scroll_bar: &'static scrollbar::Hooks,
    accent: &'static accent::Hooks,
    /// the proc of views 0x90 and 0x10A (the music card) in place of the stock music screen's presenter (header version 0x11)
    music: extern "C" fn(u32, u32, *mut c_void) -> i32,
    /// a step to another color in the face editor (header version 0x12)
    face_color: extern "C" fn(*mut u8, *mut u8, u32),
    /// setlist_view's layout with the "Hidden apps" row (header version 0x13)
    settings: extern "C" fn(*mut u8) -> i32,
}
unsafe impl Sync for Ember {}

#[used]
#[unsafe(link_section = ".header")]
static HEADER: Ember = Ember {
    header: Header { version: 0x13, applist_list: list, applist_grid: grid, view_proc: loader_view, ..fmc_wp3_stub::HEADER },
    shade: view_1,
    post: dots::wp2_post,
    scroll,
    cards_read,
    gone_view,
    font_open: font::wp2_font_open,
    slot_frame: frame::wp2_slot_frame,
    scroll_bar: &scrollbar::HOOKS,
    accent: &accent::HOOKS,
    music: music::wp2_music,
    face_color: accent::wp2_face_color,
    settings: settings::wp3_settings_layout,
};

extern "C" fn list(view: *mut u8) {
    applist::app_rows_hide(view, KEEP, wp2_core::hidden::read());
}

extern "C" fn grid(view: *mut u8) {
    applist::app_grid_hide(view, KEEP, wp2_core::hidden::read());
}

/// As wp2_cards_read (fw/wp2-stub/src/card.rs).
extern "C" fn cards_read(prop: u32, buf: *mut u8, len: u32) -> i32 {
    let rc = unsafe { transmute::<usize, extern "C" fn(u32, *mut u8, u32) -> i32>(stock::PROP_READ)(prop, buf, len) };
    if len as usize == cards::WP3.bytes {
        let find = |at: usize, id: u32| unsafe { transmute::<usize, extern "C" fn(u32) -> *const u32>(at)(id) };
        cards::prune(&cards::WP3, unsafe { core::slice::from_raw_parts_mut(buf, len as usize) },
                     |id| !find(stock::WGT_FIND, id.into()).is_null(),
                     |view| {
                         let e = find(stock::VIEW_FIND, view.into());
                         !e.is_null() && unsafe { e.add(1).read() } as usize != gone_view as *const () as usize
                     });
    }
    rc
}

/// As wp2_gone_view (fw/wp2-stub/src/view.rs): a view that is never laid out and goes back on the next LVGL tick.
extern "C" fn gone_view(_view_id: u32, msg: u32, _data: *mut c_void) -> i32 {
    const REPEAT_COUNT: usize = 0x10; // lv_timer_t
    if msg == cards::PRELOAD {
        let create: extern "C" fn(u32, u32, *mut c_void) -> *mut u8 = unsafe { transmute(stock::LV_TIMER_CREATE as usize) };
        let t = create(stock::VIEW_POP, 0, core::ptr::null_mut());
        if !t.is_null() {
            unsafe { (t.add(REPEAT_COUNT) as *mut i32).write(1) };
        }
    }
    0
}

/// A message to view 1 of our own: the dots are to be made ready.
const PREPARE_DOTS: u32 = 0xE0;

/// The stock's (it moves the pages with the finger, on displayworkq), then the dots.
extern "C" fn scroll(dev: *mut u8) {
    const SCROLL: usize = 0x101F_93F7;
    const SEND: usize = 0x1019_59F9; // ui_view_send_async(view, message, data, 0) -> 0 = sent
    unsafe { transmute::<usize, extern "C" fn(*mut u8)>(SCROLL)(dev) };
    dots::ask(|| unsafe { transmute::<usize, extern "C" fn(u32, u32, u32, u32) -> i32>(SEND)(1, PREPARE_DOTS, 0, 0) == 0 });
}

/// View 1 is there as long as the face's pages are, so it takes the dots' message too.
extern "C" fn view_1(view_id: u32, msg: u32, data: *mut c_void) -> i32 {
    match msg {
        PREPARE_DOTS => dots::prepare(),
        shade::DELETE => dots::unask(),
        _ => {}
    }
    shade::wp2_shade(view_id, msg, data)
}

/// The loader's view: the Accent app may have run, so the setting is read again (view.rs does it on the Watch Pro 2).
extern "C" fn loader_view(view_id: u32, msg: u32, data: *mut u8) -> i32 {
    if stock::stub_ram().accent_read != 0 && msg != shade::PAINT {
        accent::load();
    }
    (fmc_wp3_stub::HEADER.view_proc)(view_id, msg, data)
}
