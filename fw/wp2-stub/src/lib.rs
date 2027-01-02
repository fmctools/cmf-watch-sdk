#![no_std]
//! The WP2 stub's hooks and modules. A firmware (`firmwares/<name>/wp2-stub`) is a thin binary that puts a
//! `StubHeader` in `.header`: `HEADER` as is, or with some hooks replaced by its own.

pub mod accent;
pub mod alarm;
pub mod applist;
pub mod bat;
pub mod ble;
pub mod boot_anim;
pub mod card;
pub mod charge;
pub mod dots;
pub mod emoji;
pub mod font;
pub mod frame;
pub mod heart;
pub mod key;
pub mod msg;
pub mod activity;
pub mod activity_menu;
pub mod icon_menu;
pub mod music;
pub mod music_widget;
pub mod notes;
pub mod nand2;
pub mod ongoing;
pub mod ppg;
pub mod fx;
pub mod scrollbar;
pub mod settings;
pub mod shade;
pub mod stock;
pub mod swipe;
pub mod update;
pub mod vibration;
pub mod view;
pub mod walk;
pub mod wfguard;
pub mod wfimg;
pub mod wfproc;
pub mod wfsrc;

use core::ffi::c_void;
use wp2_core::layout::{stub_ram, StubRam};

/// this model's app slots (24 from stub 29, `Model::app_slots`)
pub const SLOTS: u8 = wp2_core::model::WP2.app_slots as u8;

#[repr(C)]
pub struct StubHeader {
    pub magic: [u8; 4],
    pub version: u32,
    pub boot: unsafe extern "C" fn(),
    pub ble: unsafe extern "C" fn(),
    pub view_proc: extern "C" fn(u32, u32, *mut c_void) -> i32,
    pub view_name: *const u8,
    pub applist_layout: extern "C" fn(*mut u8) -> i32,
    /// wgt_reg entry for the free widget id 0x40 (card.rs); was reserved (0) before
    pub widget: &'static card::WgtReg,
    /// version 2: the watch face guard's five hooks (wfguard.rs)
    pub wf_boot: extern "C" fn(*mut u8) -> i32,
    pub wf_saved: extern "C" fn() -> i32,
    pub power_down: extern "C" fn(),
    pub forced_reboot: extern "C" fn(),
    pub wf_parse: extern "C" fn(*mut u8, *mut u8) -> i32,
    /// version 3: replaces the procedural widget type table (wfproc.rs)
    pub proc_types: &'static [wfproc::Type; 9],
    /// version 3: replaces `bl` of the image list lookup in the parser of tag 0x82 (wfproc.rs)
    pub proc_list: unsafe extern "C" fn(),
    /// version 3: replace the format mapping and the LZ4 call in the face's image loader (wfimg.rs)
    pub image_cf: extern "C" fn(u32) -> u32,
    pub image_unpack: unsafe extern "C" fn(),
    /// version 3: the data source dispatcher's branch for a source past its table (wfsrc.rs)
    pub source: unsafe extern "C" fn(),
    /// version 4: replaces `bl 0x100C286C` in the launcher's late-resume (wfproc.rs)
    pub wake: extern "C" fn() -> u32,
    /// version 5: the Grid View style's layout (applist.rs)
    pub applist_grid_layout: extern "C" fn(*mut u8) -> i32,
    /// version 6: replaces `bl fs_open` in the stock emoji font open (emoji.rs)
    pub emoji_open: extern "C" fn(*mut u8, *const u8, u32) -> i32,
    /// version 7: replaces the card list's property read `bl 0x100E096C` in CardList at 0x1009B7F8 (card.rs); None
    /// keeps the stock read
    pub cards_read: Option<extern "C" fn(u32, *mut u8, u32) -> i32>,
    /// version 7: the proc `wp2apps firmware` gives the views it drops (view.rs); None = drop none
    pub gone_view: Option<extern "C" fn(u32, u32, *mut c_void) -> i32>,
    /// version 8: the gesture callbacks the stock registers instead of its own table 0x101FD85C (swipe.rs), since 27 with
    /// the path of its animation; None keeps
    /// the stock's
    pub gesture: Option<&'static swipe::Gesture>,
    /// version 9: replaces the view stack push's `bl` of the jump (0x101893EC, fx.rs; it needs `post` too); None keeps
    /// the stock's
    pub push: Option<unsafe extern "C" fn()>,
    /// version 10: the face's view (id 16) gets this proc in place of the stock presenter; None keeps the stock face
    pub face_proc: Option<extern "C" fn(u32, u32, *mut c_void) -> i32>,
    /// version 10: the views in `refused` (0 ends the list) get this proc, which refuses PRELOAD
    pub refuse_proc: extern "C" fn(u32, u32, *mut c_void) -> i32,
    pub refused: &'static [u16; 8],
    /// version 11: replaces early-suspend's `bl` of the stock AOD enter (0x100677C0 at 0x1005E13C, only when the AOD
    /// setting is on); None keeps the stock AOD
    pub aod: Option<extern "C" fn()>,
    /// version 12: the launcher's key callback (literal 0x1005E170): a double press of the crown (key.rs); None keeps
    /// the stock's
    pub key: Option<extern "C" fn(u32, u32) -> u32>,
    /// version 12: setlist_view's layout (descriptor 0x101F1EB8 + 0xC): the "Double press" row (settings.rs)
    pub settings_layout: Option<extern "C" fn(*mut u8) -> i32>,
    /// version 13: the clock view's (16) presenter in place of the stock one (view.rs wp2_face_presenter: an app as the
    /// face, or the stock face); None keeps the stock face
    pub face_presenter: Option<extern "C" fn(u32, *mut c_void, u32, *mut c_void) -> i32>,
    /// version 14: the address of the firmware's own emoji (wp2_core::emoji::Rom), 0 for none; wp2apps writes it
    /// when it appends the ROM to app.bin
    pub emoji_rom: u32,
    /// version 15: BLE disconnect alert hooks (ble.rs); None keeps the stock calls
    pub ble_disconn_1: Option<unsafe extern "C" fn()>,
    pub ble_disconn_2: Option<unsafe extern "C" fn()>,
    pub ble_disconn_3: Option<unsafe extern "C" fn()>,
    /// version 16: replaces the view manager's `bl` of the composer's post (0x1018D0BE): the page dots (dots.rs), the transitions first (fx.rs); None
    /// keeps the stock's
    pub post: Option<extern "C" fn(*mut stock::Layer, u32, u32) -> i32>,
    /// version 17: UTF-8 safe notification copy and iOS ANCS fixes (msg.rs); None keeps the stock calls
    pub msg_copy_title: Option<extern "C" fn(*mut u8, *const u8, usize) -> *mut u8>,
    pub msg_copy_body: Option<extern "C" fn(*mut u8, *const u8, usize) -> *mut u8>,
    pub ancs_copy_title: Option<unsafe extern "C" fn()>,
    pub ancs_req_attrs: Option<extern "C" fn(u32, *mut u8, u32, u32) -> u32>,
    pub ancs_ds_notify: Option<extern "C" fn(u32, *const u8, u16) -> u32>,
    /// version 18: the popup's open and its buzz (notes.rs); None keeps the stock calls
    pub popup: Option<extern "C" fn(u32) -> u32>,
    pub buzz: Option<unsafe extern "C" fn()>,
    /// version 19: the presenter of the control centre's view (1), our quick settings (shade.rs); None keeps the stock's
    pub shade: Option<extern "C" fn(u32, *mut c_void, u32, *mut c_void) -> i32>,
    /// version 19: replaces `bl fs_open` in the stock's text font reader (0x10182E32, font.rs); None keeps the stock
    /// fonts
    pub font_open: Option<extern "C" fn(*mut u8, *const u8, u32) -> i32>,
    /// version 19: the stock UI in the user's accent (accent.rs); None keeps the stock orange
    pub accent: Option<&'static accent::Hooks>,
    /// version 20: the round scroll bar's look (scrollbar.rs); None keeps the stock's
    pub scroll_bar: Option<&'static scrollbar::Hooks>,
    /// version 21: the outline of a slot in the watch face editor (frame.rs); None keeps the face's own picture
    pub slot_frame: Option<extern "C" fn(*mut u8, *const u8)>,
    /// version 22: replaces the `bl`s of the jump in the view stack's pop and reset (0x1018981E, 0x101895DC, fx.rs)
    pub pop: Option<extern "C" fn(*const u32, *const u32) -> i32>,
    /// ... and the display engine driver's compose, for the layers of ours it scales (0x101F6DC0, fx.rs)
    pub de: Option<unsafe extern "C" fn(u32, u32, u32, *mut fx::Overlay, u32) -> i32>,
    /// ... and the presenter of the view the stock's boxes are in (62, fx.rs wp2_box)
    pub boxes: Option<extern "C" fn(u32, *mut c_void, u32, *mut c_void) -> i32>,
    /// ... and the `bl`s of the stock's heap allocator (0x10188538, 0x10188564, 0x101885CE, fx.rs wp2_heap)
    pub heap: Option<unsafe extern "C" fn()>,
    /// version 23: the extended BLE BAS table (0x2A19 + 0x2BED)
    /// and the power manager's periodic check, which sends the battery on (0x1014A4FE); None keeps the stock's (bat.rs)
    pub bas_attrs: Option<&'static [bat::BtGattAttr; 7]>,
    pub bat_report: Option<extern "C" fn() -> i32>,
    /// version 24: the proc of the music view (0x90), our player (music.rs); None keeps the stock's
    pub music: Option<extern "C" fn(u32, u32, *mut c_void) -> i32>,
    /// and the wgt_reg entry in place of the stock music widget's (music_widget.rs)
    pub music_widget: Option<&'static music_widget::Widget>,
    /// version 25: the proc of the Activity view (0x79), our rings (activity.rs); None keeps the stock's
    pub activity: Option<extern "C" fn(u32, u32, *mut c_void) -> i32>,
    /// and the create of the grey activity widgets, whose icons take the rings' colors (activity.rs)
    pub ring_widget: Option<extern "C" fn(*mut card::Ctx) -> i32>,
    /// version 26: replaces the `bl` that switches the motor on (0x100FB398, vibration.rs); None keeps the stock's
    pub motor: Option<extern "C" fn(u32, u32, u32, u32, u32) -> i32>,
    /// ... and "Custom" in the stock's Haptic, where the firmware has "Weak": the roller's rows, its row at the start, a
    /// turn, the check button
    pub haptic_rows: Option<&'static [u8; 21]>,
    pub haptic_get: Option<extern "C" fn() -> u32>,
    pub haptic_preview: Option<extern "C" fn(u32)>,
    pub haptic_pick: Option<extern "C" fn(u32)>,
    /// the proc of the charger's box (0x106) in the stock's table of them (charge.rs); None keeps the stock's screen
    pub charge: Option<extern "C" fn(u32, u32, *mut c_void, *mut u8) -> i32>,
    /// a step to another color in the face editor (0x101B3CB8, accent.rs); None keeps the stock's
    pub face_color: Option<extern "C" fn(*mut u8, *mut u8, u32)>,
    /// version 28: replaces the `bl` of the heart rate's driver at every frame of its sensor (0x101050E4, heart.rs); None
    /// keeps the stock's
    pub heart: Option<extern "C" fn(u32, u32)>,
    /// version 29: replaces the `bl`s of the heart rate driver's step (0x10104C2E, 0x10104D96): continuous tracking (ppg.rs);
    /// None keeps the stock's, has no row in Settings and refuses a host's requests
    pub ppg: Option<extern "C" fn(u32, *const u8, u32, *const u8, u32) -> u32>,
    /// version 30: a walk the watch noticed counts from its beginning (walk.rs): every result of the step counter
    /// (0x100E2F8E), the sport picked on the offer (0x1006C93A), the workout's start (0x100771F8), its numbers
    /// (0x100E2FB4) and its end (0x100C9348, 0x100C8BCA); all None keep the stock's
    pub walk_steps: Option<extern "C" fn() -> u32>,
    pub walk_pick: Option<extern "C" fn(u32) -> u32>,
    pub walk_start: Option<extern "C" fn(u32, u32)>,
    pub walk_result: Option<extern "C" fn(*mut u8)>,
    pub walk_save: Option<extern "C" fn(*mut u8)>,
}

/// Where link.ld puts `.header`.
const HEADER_AT: usize = 0x1025_A080;

/// `emoji_rom` of the header in flash: wp2apps sets it after the build, so it is read, never taken from HEADER.
pub fn header_rom() -> *const u32 {
    (HEADER_AT + core::mem::offset_of!(StubHeader, emoji_rom)) as *const u32
}

/// This firmware has continuous tracking (ppg.rs).
pub fn has_ppg() -> bool {
    unsafe { core::ptr::read_volatile((HEADER_AT + core::mem::offset_of!(StubHeader, ppg)) as *const u32) != 0 }
}

unsafe impl Sync for StubHeader {}

/// The stock set of hooks; `wp2apps firmware` reads the header back (src/wp2apps/firmware.py, add_stub).
pub const HEADER: StubHeader = StubHeader {
    magic: *b"WP2S",
    version: 30,
    boot: wp2_boot,
    ble: ble::wp2_ble_default,
    view_proc: view::wp2_view_proc,
    view_name: b"wp2_view\0".as_ptr(),
    applist_layout: applist::wp2_applist_layout,
    widget: &card::WIDGET,
    wf_boot: wfguard::wp2_wf_boot,
    wf_saved: wfguard::wp2_wf_saved,
    power_down: wfguard::wp2_power_down,
    forced_reboot: wfguard::wp2_forced_reboot,
    wf_parse: wfguard::wp2_wf_parse,
    proc_types: &wfproc::TYPES,
    proc_list: wfproc::wp2_proc_list,
    image_cf: wfimg::wp2_image_cf,
    image_unpack: wfimg::wp2_image_unpack,
    source: wfsrc::wp2_source,
    wake: wfproc::wp2_wake,
    applist_grid_layout: applist::wp2_applist_grid,
    emoji_open: emoji::wp2_emoji_open,
    cards_read: None,
    gone_view: None,
    gesture: None,
    push: None,
    face_proc: None,
    refuse_proc: view::wp2_refuse,
    refused: &[0; 8],
    aod: Some(view::wp2_aod),
    key: Some(key::wp2_key),
    settings_layout: Some(settings::wp2_settings_layout),
    face_presenter: Some(view::wp2_face_presenter),
    emoji_rom: 0,
    ble_disconn_1: Some(ble::wp2_ble_disconnect_1),
    ble_disconn_2: Some(ble::wp2_ble_disconnect_2),
    ble_disconn_3: Some(ble::wp2_ble_disconnect_3),
    post: None,
    msg_copy_title: Some(msg::wp2_msg_copy_title),
    msg_copy_body: Some(msg::wp2_msg_copy_body),
    ancs_copy_title: Some(msg::wp2_ancs_copy_title),
    ancs_req_attrs: Some(msg::wp2_ancs_req_attrs),
    ancs_ds_notify: Some(msg::wp2_ancs_ds_notify),
    popup: Some(notes::wp2_popup),
    buzz: Some(notes::wp2_buzz),
    shade: None,
    font_open: None,
    accent: None,
    scroll_bar: None,
    slot_frame: None,
    pop: None,
    de: None,
    boxes: None,
    heap: None,
    bas_attrs: Some(&bat::BAS_ATTRS),
    bat_report: Some(bat::wp2_bat_report),
    music: None,
    music_widget: None,
    activity: None,
    ring_widget: None,
    motor: Some(vibration::wp2_motor),
    haptic_rows: Some(&vibration::FORMAT),
    haptic_get: Some(vibration::wp2_haptic_get),
    haptic_preview: Some(vibration::wp2_haptic_preview),
    haptic_pick: Some(vibration::wp2_haptic_pick),
    charge: None,
    face_color: None,
    heart: Some(heart::wp2_heart),
    ppg: None,
    walk_steps: Some(walk::wp2_walk_steps),
    walk_pick: Some(walk::wp2_walk_pick),
    walk_start: Some(walk::wp2_walk_start),
    walk_result: Some(walk::wp2_walk_result),
    walk_save: Some(walk::wp2_walk_save),
};

// Replaces `bl 0x10146AA4` (ResFbHeap init, 4 of its 8 arguments on the stack) at 0x101884FA.
#[unsafe(naked)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wp2_boot() {
    core::arch::naked_asm!(
        "push {{r0-r4, lr}}",
        "bl {init}",
        "pop {{r0-r4, lr}}",
        "b.w stock_heap_init",
        init = sym wp2_boot_c,
    )
}

extern "C" fn wp2_boot_c() {
    let ram = stub_ram();
    unsafe { core::ptr::write_bytes(ram as *mut StubRam, 0, 1) };
    unsafe { core::ptr::write_bytes(wp2_core::layout::BAS_CCC as *mut u8, 0, wp2_core::layout::BAS_CCC_SIZE as usize) };
    unsafe { (wp2_core::layout::PPG_REC as *mut u32).write_volatile(0) };
    ram.magic = wp2_core::layout::STUB_MAGIC;
    ram.running_slot = 0xFF;
    ram.face_app = wp2_core::layout::NO_FACE;
    ram.api = 1;
    ram.kick = ble::wp2_kick as usize as u32;
    ram.kick_magic = wp2_core::layout::KICK_MAGIC;
    ram.stub_version = wp2_core::layout::STUB_VERSION;
    ram.version_magic = wp2_core::layout::VERSION_MAGIC;
    ram.alarm = alarm::wp2_alarm as usize as u32;
    ram.ongoing = ongoing::wp2_ongoing as usize as u32;
}

/// wp2_core::layout::apps_dir: the app slots' files are on /NAND2: while it is mounted (nand2.rs)
#[unsafe(no_mangle)]
pub fn wp2_apps_nand2() -> bool {
    stub_ram().volume == wp2_core::layout::VOLUME_MOUNTED
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    // a fault goes through the Zephyr fatal handler and reboots the watch instead of hanging a stock thread
    unsafe { core::arch::asm!("udf #0", options(noreturn)) }
}
