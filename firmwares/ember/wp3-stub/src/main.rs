#![no_std]
#![no_main]
//! Ember on the Watch 3 Pro: the FMC stub's hooks (firmwares/fmc/wp3-stub) and, from the same sources as on the Watch
//! Pro 2, Ember's quick settings, scroll bar, page dots and accent. stock.rs has what differs.

use core::ffi::c_void;
use core::mem::transmute;
use fmc_wp3_stub::Header;

#[path = "../../../../fw/wp2-stub/src/accent.rs"]
mod accent;
#[path = "../../../../fw/wp2-stub/src/dots.rs"]
mod dots;
#[path = "../../../../fw/wp2-stub/src/font.rs"]
#[allow(dead_code)] // `font_open` is the Watch Pro 2's
mod font;
#[path = "../../../../fw/wp2-stub/src/scrollbar.rs"]
mod scrollbar;
#[path = "../../../../fw/wp2-stub/src/shade.rs"]
mod shade;
mod stock;

/// In the order src/wp2apps/firmware.py reads them (WP3_EMBER).
#[repr(C)]
struct Ember {
    header: Header,
    /// the proc of view 1 in place of the control centre's presenter
    shade: extern "C" fn(u32, u32, *mut c_void) -> i32,
    /// replaces the three `bl`s of display_composer_post
    post: extern "C" fn(*mut stock::Layer, u32, u32) -> i32,
    /// the gesture table's scroll callback
    scroll: extern "C" fn(*mut u8),
    scroll_bar: &'static scrollbar::Hooks,
    accent: &'static accent::Hooks,
}
unsafe impl Sync for Ember {}

#[used]
#[unsafe(link_section = ".header")]
static HEADER: Ember = Ember {
    header: Header { version: 0x10, view_proc: loader_view, ..fmc_wp3_stub::HEADER },
    shade: view_1,
    post: dots::wp2_post,
    scroll,
    scroll_bar: &scrollbar::HOOKS,
    accent: &accent::HOOKS,
};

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
