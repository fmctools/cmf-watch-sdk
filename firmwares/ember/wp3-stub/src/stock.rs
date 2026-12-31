//! fw/wp2-stub/src/stock.rs for the Watch 3 Pro (jx402_08 1.0.1.77): the same names, its addresses and layouts
//! (docs/recon.md "Watch 3 Pro: Ember").

use wp2_core::layout::StubRam;
use wp2_core::model::WP3 as M;
use core::ffi::CStr;
use wp2_core::{accent, heap, lvcmd, port};

/// wp2_core::accent's number of this model
pub const MODEL: u8 = 1;

pub fn stub_ram() -> &'static mut StubRam {
    port::stub_ram(&M)
}

pub fn alloc(size: u32) -> *mut u8 {
    port::alloc(&M, heap::RES, size, 0x40)
}

pub fn free<T>(p: *mut T) {
    unsafe { port::free(&M, heap::RES, p as *mut u8) }
}

pub fn sync_psram(block: *mut u8, len: u32) {
    port::sync_psram(&M, block, len)
}

/// The start of a file, 0 bytes without it.
pub fn read_file(path: &[u8], out: &mut [u8]) -> usize {
    let mut f: port::File = [0; 0x2C];
    if port::open(&M, &mut f, path, port::READ) < 0 {
        return 0;
    }
    let n = port::read(&M, &mut f, out).max(0) as usize;
    port::close(&M, &mut f);
    n
}

/// Creates the file or writes over its start.
pub fn write_file(path: &[u8], data: &[u8]) {
    let mut f: port::File = [0; 0x2C];
    if port::open(&M, &mut f, path, port::WRITE | port::CREATE) >= 0 {
        port::write(&M, &mut f, data);
        port::close(&M, &mut f);
    }
}

// quick settings
pub const OPEN_VIEW: u32 = M.view_open;
pub const VIEW_LAYOUT: u32 = M.view_layout;
pub const UX2SYS_GET: u32 = M.ux2sys_get;
pub const UX2SYS_SET_LEN: u32 = M.ux2sys_set_len;
pub const ASK_ECO: u32 = 10; // 0x101CFFB0
pub const LOCAL_TIME: u32 = 0x100B_3DE1; // seconds, minutes, hours: u8 each
pub const PROP_CONNECTED: u32 = M.prop_phone_link;
pub const PROP_12H: u32 = 0x82; // 1 = a 12-hour clock (docs/hour-format.md)
pub const PROP_DND: u32 = 0x09;
pub const PROP_ECO: u32 = 0x68;
pub const PROP_AOD: u32 = 0x74; // 0 off, 1 its hours, 2 while worn

/// The view manager leaves a view that got the focus paused until its first update (message 0xB), which the view asks
/// for (the stock's presenter 0x100CFDB8 does it after its focus callback).
pub fn ask_frame(view: u32) {
    const VIEW_UPDATE: usize = 0x101F_8A0B;
    unsafe { core::mem::transmute::<usize, extern "C" fn(u32) -> i32>(VIEW_UPDATE)(view) };
}

// the player
pub const PROP_PHONE_LINK: u32 = M.prop_phone_link;
pub const PROP_MEDIA_AVAILABLE: u32 = M.prop_media_available;
pub const PROP_MEDIA_PLAYING: u32 = M.prop_media_playing;
pub const PROP_MEDIA_CMD: u32 = M.prop_media_cmd;
pub const PROP_MEDIA_INFO: u32 = M.prop_media_info;
pub const PROP_VOLUME: u32 = M.prop_volume;
pub const PROP_VIBRATE: u32 = M.prop_vibrate;
pub const FONT_OPEN_STOCK: u32 = M.font_open_stock;
pub const LVGL_BITMAP_FONT_CLOSE: u32 = M.lvgl_bitmap_font_close;
pub const FONT_TITLE: &CStr = c"/NAND:B/font32M.font";
pub const FONT_ARTIST: &CStr = c"/NAND:A/font28M.font";
pub const FONT_WIDE: &CStr = c"/NAND:C/sans36.font";

/// The media command of a Quick Gestures key as the stock music view answers it (0x10060B81): what the user set for
/// it, 1 play or pause, 2 previous, 3 next, 4 and 5 volume up and down. 0 = taken, but nothing to send; None = not such
/// a key, or off.
pub fn quick_gesture(key: u32) -> Option<u8> {
    const PROP_GESTURE: u32 = 0xBB; // asked with the gesture in the first byte: +0 u8 on, +0x1A u16 action
    let mut set = [0u32; 126];
    set[0] = match key {
        0x2000_0036 => 2,
        0x1000_0036 => 3,
        0x4000_0001 => 0, // the user's button: three of {u8 kind, u16 action} from +9, 8 bytes each; kind 2 is music
        _ => return None,
    };
    let gesture = set[0] != 0;
    let get: extern "C" fn(u32, *mut u32) -> i32 = unsafe { core::mem::transmute(UX2SYS_GET as usize) };
    get(PROP_GESTURE, set.as_mut_ptr());
    let slot = if gesture {
        Some(set[6]).filter(|_| set[0] as u8 != 0)
    } else {
        [set[2], set[4], set[6]].into_iter().find(|w| (w >> 8) as u8 == 2)
    };
    Some(match slot? >> 16 {
        1 => lvcmd::MEDIA_PLAY,
        action @ 2..=5 => action as u8 + 1,
        _ => 0,
    })
}

// LVGL
pub const LV_DISP_GET_SCR_ACT: u32 = M.lv_disp_get_scr_act;
pub const LV_OBJ_CREATE: u32 = M.lv_obj_create;
pub const LV_OBJ_DEL: u32 = M.lv_obj_del;
pub const LV_OBJ_ADD_FLAG: u32 = M.lv_obj_add_flag;
pub const LV_OBJ_CLEAR_FLAG: u32 = M.lv_obj_clear_flag;
pub const LV_OBJ_ADD_STATE: u32 = M.lv_obj_add_state;
pub const LV_OBJ_CLEAR_STATE: u32 = M.lv_obj_clear_state;
pub const LV_OBJ_SET_SIZE: u32 = M.lv_obj_set_size;
pub const LV_OBJ_ALIGN: u32 = M.lv_obj_align;
pub const LV_OBJ_INVALIDATE_AREA: u32 = M.lv_obj_invalidate_area;
pub const LV_OBJ_ADD_EVENT_CB: u32 = M.lv_obj_add_event_cb;
pub const LV_OBJ_GET_CHILD: u32 = M.lv_obj_get_child;
pub const LV_OBJ_GET_SCROLL_Y: u32 = M.lv_obj_get_scroll_y;
pub const LV_OBJ_SET_LOCAL_STYLE_PROP: u32 = M.lv_obj_set_local_style_prop;
pub const LV_EVENT_GET_CODE: u32 = M.lv_event_get_code;
pub const LV_EVENT_GET_PARAM: u32 = M.lv_event_get_param;
pub const LV_EVENT_GET_TARGET: u32 = M.lv_event_get_target;
pub const LV_EVENT_GET_USER_DATA: u32 = M.lv_event_get_user_data;
pub const LV_LABEL_CREATE: u32 = M.lv_label_create;
pub const LV_LABEL_SET_TEXT: u32 = M.lv_label_set_text;
pub const LV_LABEL_SET_LONG_MODE: u32 = M.lv_label_set_long_mode;
pub const LV_TIMER_CREATE: u32 = M.lv_timer_create;
pub const LV_TIMER_DEL: u32 = M.lv_timer_del;
pub const SYS_CLOCK_TICK_GET: u32 = M.sys_clock_tick_get;
// the style ids are the Watch Pro 2's: the setters at 0x101E6480 on
pub use wp2_core::stock::{
    LV_STYLE_ANIM_SPEED, LV_STYLE_BG_COLOR, LV_STYLE_BG_OPA, LV_STYLE_RADIUS, LV_STYLE_TEXT_ALIGN, LV_STYLE_TEXT_COLOR, LV_STYLE_TEXT_FONT,
    LV_STYLE_TEXT_OPA, LV_STYLE_WIDTH,
};
pub const LV_OBJ_GET_STYLE_PROP: usize = 0x101E_5F09; // (object, part, property)
pub const ANIM_INIT: usize = 0x1014_7201;
pub const ANIM_START: usize = 0x1014_7299;
pub const ANIM_DEL: usize = 0x1014_722D; // (object, setter)
pub const EVENT_DRAW_CTX: usize = 0x1013_6CB9;
pub const GET_SCROLL_DIR: usize = 0x101E_55AF;
pub const GET_SCROLL_X: usize = 0x1013_A0C9;
pub const IMG_DSC_INIT: usize = 0x101E_6E91;
pub const DRAW_IMG: usize = 0x1013_C1C1; // (ctx, dsc, area, lv_img_dsc_t)
pub const FMT_DSC: usize = 0x1014_6509; // lv_font_get_glyph_dsc_fmt_txt(font, out, letter, next) -> bool
pub const FMT_BITMAP: usize = 0x1014_64B5; // lv_font_get_bitmap_fmt_txt(font, letter)
/// lv_obj_t's lv_area_t
pub const OBJ_COORDS: usize = M.lv_obj_coords as usize;

// the text fonts
pub const FS_OPEN: u32 = M.fs_open;

// the watch face editor's slot frame: simple_img, its class and what draws the dashes
pub const IMG_SET_SRC: usize = M.simple_img_set_src as usize;
pub const IMG_CLASS: usize = 0x1021_55E0;
pub const IMG_BASE: usize = 0x1023_0078;
pub const IMG_CTOR: usize = 0x101C_667F;
pub const IMG_EVENT: usize = 0x1004_172D;
pub const IMG_SIZE: u32 = 0x580;
pub const IMG_SRC: usize = 0x30;
pub const ARC_DSC_INIT: usize = 0x101E_6A0B;
pub const DRAW_ARC: usize = 0x101E_6A27;
pub const RECT_DSC_INIT: usize = 0x1013_D315;
pub const DRAW_RECT: usize = 0x101E_782B;

// jx_scroll_bar
pub const BAR_EVENT: usize = 0x100D_1721; // the class's event callback: lv_arc's
pub const BAR_SCROLL_V: usize = 0x101D_1EBB; // the bar as the callback of its list's SCROLL_BEGIN, SCROLL_END and SCROLL
pub const BAR_SCROLL_H: usize = 0x101D_1FD9;
pub const BAR_HIDE: usize = 0x101D_1E17; // the timer's: adds HIDDEN
pub const BAR_LIST: usize = 0x5C;

// the deleted stock apps
pub const PROP_READ: usize = 0x100D_A35D; // (property, buffer, size)
pub const WGT_FIND: usize = 0x1009_498D; // (widget id) -> its registry entry
pub const VIEW_FIND: usize = 0x101A_12E5; // (view id) -> its record: name, proc, presenter, u16 id
pub const VIEW_POP: u32 = M.view_pop;

// the composer
/// ui_layer_t of this build; areas are x1, y1, x2, y2, both ends in. The composer holds a reference to `buf` until the
/// frame is out.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Layer {
    /// graphic_buffer_t, 0 = black
    pub buf: u32,
    pub crop: [i16; 4],
    pub frame: [i16; 4],
    /// 0 none; 2 = with `alpha`
    pub blending: u8,
    pub alpha: u8,
    pub _pad: [u8; 2],
    pub cleanup: u32,
    pub data: u32,
}
const _: () = assert!(core::mem::size_of::<Layer>() == 0x20);
pub const NONE: Layer =
    Layer { buf: 0, crop: [0; 4], frame: [0; 4], blending: 0, alpha: 0xFF, _pad: [0; 2], cleanup: 0, data: 0 };

pub const POST: usize = 0x1010_689D; // display_composer_post(layers, count, flags)
pub const BUF_INIT: usize = 0x1010_5E31; // graphic_buffer_init(buf, w, h, format, usage, stride px, pixels)
// graphic_buffer_t: 0x24 B
pub const BUF_SIZE: usize = 0x40;
pub const BUF_PIXELS: u32 = 0;
pub const BUF_STRIDE: u32 = 0xC;
pub const BUF_BPP: u32 = 0xE;
pub const REFS: usize = 0x1C;
pub const LOCK: usize = 0x101D_BA7F; // os_mutex_lock(mutex, ms)
pub const UNLOCK: usize = 0x101B_141D;
pub const JOIN: usize = 0x101D_C3A7; // ui_region_merge(to, a, b)
/// view_cache: +0 its descriptor (0: none is up), which has u8 pages at +2 and their view ids (u16) at +4
pub const CACHE: u32 = 0x3805_CE4C;
/// the view manager: +0 list head (drawn on top), +0x10 the dirty area, +0x44 the focused view; VIEWS_POST bit 0 = post,
/// VIEWS_LOCK its mutex
pub const VIEWS: u32 = 0x3805_CFB4;
pub const VIEWS_POST: u32 = 0x62;
pub const VIEWS_LOCK: u32 = 0x6C;
/// a view: +4 its record (VIEW_ID the u16 id there), +8 its area, VIEW_FLAGS
pub const VIEW_FLAGS: u32 = 0x14;
pub const VIEW_ID: u32 = 0xC;

// the accent
pub const SHOW_FACE_COLOR: usize = 0x101C_F0ED; // the face editor's (view, dots, index)
pub const STYLE_SET_PROP: usize = 0x1014_8E05; // lv_style_set_prop_internal(style, prop, value)
pub const CHART_ADD_SERIES: usize = 0x1014_4749; // lv_chart_add_series(chart, color, axis)
pub const CACHE_CLEAN: usize = 0x101D_C6DD; // (address, size)
/// WfmPara, the face list
pub const FACES: usize = wp2_core::wfguard::WP3.para as usize;
/// the decoded pictures, newest first: words 1 its place in the file, 6 bytes a pixel, 8 the pixels, 15 the next one
/// (0x1019B9D0)
pub const PICTURES: usize = 0x3805_CC94;
/// the switch that is on (two copies), by its place in bt_watch.res from 1: white, its knob black. The ticked circle
/// (933) has the stock accent.
pub const ON: [u32; 2] = [626, 995];
/// the icons of the activity rings (views 0x78, 0x79; card 0x112: icons, dots), the same way: calories, exercise, stand
pub const RING_ICONS: [u32; 9] = [818, 819, 820, 836, 837, 838, 839, 840, 841];
/// the icons of the app list (30, mostly one byte a pixel: indexed pictures, resource type 0x2B) and of the
/// Grid (30 more, the same apps at 160 px), by their place in bt_watch.res from 1 (docs/recon.md "Watch 3 Pro:
/// Settings" for the row order; the glyphs match row for row, list against Grid, PIC851 = PIC881 and so on)
pub const APPS: usize = 30;
pub const GRID: usize = 30;
pub const GLYPH: u16 = 0xF79E;
pub const ICONS: [u32; 60] = {
    let mut icons = [0u32; 60];
    let mut i = 0;
    while i < 60 {
        icons[i] = 851 + i as u32;
        i += 1;
    }
    icons
};
/// the baked icon (fw/icons, 0..15) of each app-list row, -1 where ours has none (the stock's stays):
/// Exercise, AI Coach, Exercise Records, Heart Rate, Blood Oxygen, Active Score, Activity, Sleep, Stress,
/// Cycles, News, ChatGPT, Recorder, World clock, Reminder, Phone Call, Music, Camera Remote, Weather,
/// Breathing, Voice Assistant, Stopwatch, Timers, Alarms, Calculator, Calendar, Flashlight, Find My Phone,
/// Settings, User guide
pub const APP_ICON: [i16; APPS] = [
    0, -1, 1, 2, 3, 4, 5, 6, 7, -1, -1, -1, -1, -1, -1, 8, 9, -1, -1, -1, -1, 10, 11, 12, -1, -1, -1, 13, 14, -1,
];
pub const FACE_COLORS: usize = 7;
pub const SOFT_FACES: [u16; FACE_COLORS] = accent::FACE_SOFT_WP3;
