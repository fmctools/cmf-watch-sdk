//! Ember's Material 3 Expressive quick settings (header version 19, `shade`): the proc of view 1 in place of the stock
//! control centre's presenter. The stock pulls it down over the face, follows the finger and puts it away as it did
//! its own (docs/recon.md "Quick settings"); this lays it out with stock LVGL objects and the baked font (font.rs), so
//! none of the stock view's pictures and fonts are loaded.
//! Expressive Material 3 shape morphing and dynamic tonal surfaces: stadium pills (radius 44) morph into rounded
//! squircles (radius 22) when active and compact soft-squares (radius 16) when pressed, using Material 3's
//! emphasized-decelerate curve. Unchanged tiles and styles are skipped so only what changed is redrawn.
//! Six tiles, the battery chip (a tap: power saving, as the stock's tile), and a feedback line.

use core::ffi::c_void;
use core::mem::transmute;
use wp2_core::accent::{m3_palette, M3Palette};
use wp2_core::cards::{FOCUS, PRELOAD};

use crate::font::{Font, ICONS36, ICONS44, TEXT24, TEXT28, TEXT32};
use crate::stock::*;

pub type Obj = *mut u8;

pub const LAYOUT: u32 = 3;
pub const DELETE: u32 = 4;
pub const PAINT: u32 = 5;

const FLASHLIGHT_VIEW: u32 = 0x86;
const FIND_PHONE_VIEW: u32 = 0x43;
const SETTINGS_VIEW: u32 = 0x44;
/// the stock's "turn on?" view; its argument ASK_ECO asks for power saving
const ASK_VIEW: u32 = 0x98;

const PROP_BATTERY: u32 = 0x0A; // u8 percent, u8 charging
const PROP_BRIGHTNESS: u32 = 0x1A; // 0..=4, bit 8 = automatic
const PROP_DND_NOW: u32 = 0x09;
const AUTO: u32 = 0x100;
const LEVELS: u32 = 5;

pub const CHECKED: u32 = 1;
pub const PRESSED: u32 = 0x20;
const CLICKED: u32 = 7;
const CLICKABLE: u32 = 1 << 1;
const SCROLLABLE: u32 = 1 << 4;
pub const TOP_LEFT: u32 = 1;
pub const TOP_MID: u32 = 2;
pub const CENTER: u32 = 9;
pub const LEFT_MID: u32 = 7;
#[allow(dead_code)]
pub const RIGHT_MID: u32 = 8;
const LABEL_DOT: u32 = 1;

const fn rgb(c: u32) -> u32 {
    (c >> 19 & 0x1F) << 11 | (c >> 10 & 0x3F) << 5 | c >> 3 & 0x1F
}
// Material 3 neutral fallback tokens (dynamic accent-tinted surfaces come from `palette()`)
const SURFACE_LOW: u32 = rgb(0x212021); // its 0x272529 comes out blue in RGB565
pub const SURFACE: u32 = rgb(0x323033);
pub const SURFACE_HIGH: u32 = rgb(0x4B484D);
pub const ON_SURFACE: u32 = rgb(0xECE6EB);
pub const ON_SURFACE_VARIANT: u32 = rgb(0xD1CDD1);
const OUTLINE: u32 = rgb(0x888489);
const DISABLED: u32 = rgb(0x6A676B);

// Material 3 Expressive shape scale (corner radii in px)
/// Full stadium / pill (tile rest state: h / 2 = 44)
pub const SHAPE_FULL: u32 = 44;
/// Expressive squircle (checked / active tile morph)
pub const SHAPE_LARGE: u32 = 22;
/// Medium soft-square (pressed tile morph, M3 badges)
pub const SHAPE_MEDIUM: u32 = 16;
/// Compact squircle (checked battery chip, pressed pill chip)
pub const SHAPE_SMALL: u32 = 12;
/// Extra-small squircle (color swatches)
#[allow(dead_code)]
pub const SHAPE_XS: u32 = 10;

/// Active Material 3 dark tonal palette derived from the user's or face's accent.
pub fn palette() -> M3Palette {
    m3_palette(crate::accent::system())
}

// the root's children, in the order `layout` makes them
const TIME: i32 = 0;
const BATTERY: i32 = 1;
const TILES: i32 = 2;
const LINE: i32 = 8;
const HANDLE: i32 = 9;

const TILE_W: i32 = 116;
const TILE_H: i32 = 88;
/// tiles, in rows of three, by their icon (scripts/font-bake ICONS); the callback's user data is the index, BATTERY_TAP
/// the battery's
const BRIGHTNESS: usize = 0;
const FLASHLIGHT: usize = 1;
const DND: usize = 2;
const FIND: usize = 3;
const AOD: usize = 4;
const SETTINGS: usize = 5;
const BATTERY_TAP: usize = 6;

macro_rules! stock {
    ($addr:expr, fn($($t:ty),*) $(-> $r:ty)?) => {
        unsafe { transmute::<usize, extern "C" fn($($t),*) $(-> $r)?>($addr as usize) }
    };
}
pub(crate) use stock;

pub fn style(o: Obj, prop: u32, value: u32, state: u32) {
    stock!(LV_OBJ_SET_LOCAL_STYLE_PROP, fn(Obj, u32, u32, u32))(o, prop, value, state)
}

pub fn child(o: Obj, i: i32) -> Obj {
    stock!(LV_OBJ_GET_CHILD, fn(Obj, i32) -> Obj)(o, i)
}

pub fn align(o: Obj, to: u32, x: i32, y: i32) {
    stock!(LV_OBJ_ALIGN, fn(Obj, u32, i32, i32))(o, to, x, y)
}

pub fn set_state(o: Obj, state: u32, on: bool) {
    let f = if on { LV_OBJ_ADD_STATE } else { LV_OBJ_CLEAR_STATE };
    stock!(f, fn(Obj, u32))(o, state)
}

pub fn set_text(o: Obj, text: &[u8]) {
    debug_assert!(text.ends_with(&[0]));
    stock!(LV_LABEL_SET_TEXT, fn(Obj, *const u8))(o, text.as_ptr())
}

const LV_STYLE_TRANSITION: u32 = 0x67;
const LV_STYLE_CLIP_CORNER: u32 = 0x17;
// lv_anim_t, in words: object, setter, path, from, to, time, time gone (docs/recon-lvgl.md)
const ANIM_OBJ: usize = 0;
const ANIM_SET: usize = 1;
const ANIM_PATH: usize = 7;
const ANIM_FROM: usize = 8;
const ANIM_TO: usize = 10;
const ANIM_TIME: usize = 11;
const ANIM_GONE: usize = 12;

/// lv_style_transition_dsc_t: how the listed properties go to those of a new state
#[repr(C)]
struct Transition {
    props: *const u16,
    user_data: *const (),
    path: extern "C" fn(*const i32) -> i32,
    time: u32,
    delay: u32,
}
unsafe impl Sync for Transition {}
static MOVING: [u16; 4] = [LV_STYLE_BG_COLOR as u16, LV_STYLE_TEXT_COLOR as u16, LV_STYLE_RADIUS as u16, 0];
const fn over(time: u32) -> Transition {
    Transition { props: MOVING.as_ptr(), user_data: core::ptr::null(), path: ease_out, time, delay: 0 }
}
// Material 3 Expressive motion: snappy 85 ms tactile press, 260 ms emphasized-decelerate settle
static PRESS: Transition = over(85);
static SETTLE: Transition = over(SETTLE_MS as u32);
const SETTLE_MS: i32 = 260;

/// lv_anim_path_cb_t: Material 3 Emphasized Decelerate curve.
extern "C" fn ease_out(a: *const i32) -> i32 {
    let word = |i: usize| unsafe { *a.add(i) };
    wp2_core::accent::ease_out(word(ANIM_FROM), word(ANIM_TO), word(ANIM_GONE), word(ANIM_TIME))
}

/// Runs `set` from one value to the other; an earlier run of it on `o` stops. Deleting `o` stops it too.
pub fn animate(o: Obj, set: extern "C" fn(Obj, i32), from: i32, to: i32) {
    stock!(ANIM_DEL, fn(Obj, extern "C" fn(Obj, i32)) -> bool)(o, set);
    if from == to {
        return;
    }
    let mut a = [0i32; 17];
    stock!(ANIM_INIT, fn(*mut i32))(a.as_mut_ptr());
    a[ANIM_OBJ] = o as i32;
    a[ANIM_SET] = set as usize as i32;
    a[ANIM_PATH] = ease_out as usize as i32;
    (a[ANIM_FROM], a[ANIM_FROM + 1], a[ANIM_TO], a[ANIM_TIME]) = (from, from, to, SETTLE_MS);
    stock!(ANIM_START, fn(*const i32) -> *mut i32)(a.as_ptr());
}

pub extern "C" fn set_width(o: Obj, v: i32) {
    style(o, LV_STYLE_WIDTH, v as u32, 0)
}

pub extern "C" fn set_text_opa(o: Obj, v: i32) {
    style(o, LV_STYLE_TEXT_OPA, v as u32, 0)
}

/// A filled box that takes no touch.
pub fn boxed(parent: Obj, w: i32, h: i32, radius: u32, color: u32) -> Obj {
    let o = stock!(LV_OBJ_CREATE, fn(Obj) -> Obj)(parent);
    stock!(LV_OBJ_CLEAR_FLAG, fn(Obj, u32))(o, SCROLLABLE | CLICKABLE);
    stock!(LV_OBJ_SET_SIZE, fn(Obj, i32, i32))(o, w, h);
    style(o, LV_STYLE_RADIUS, radius, 0);
    style(o, LV_STYLE_BG_COLOR, color, 0);
    style(o, LV_STYLE_BG_OPA, 255, 0);
    o
}

pub fn label(parent: Obj, font: &'static Font, text: &[u8]) -> Obj {
    let o = stock!(LV_LABEL_CREATE, fn(Obj) -> Obj)(parent);
    style(o, LV_STYLE_TEXT_FONT, font as *const Font as u32, 0);
    set_text(o, text);
    o
}

/// `clicked` gets a tap on `o`, with `user_data`.
pub fn on_click(o: Obj, clicked: extern "C" fn(*mut u8), user_data: usize) {
    stock!(LV_OBJ_ADD_FLAG, fn(Obj, u32))(o, CLICKABLE);
    stock!(LV_OBJ_ADD_EVENT_CB, fn(Obj, extern "C" fn(*mut u8), u32, usize) -> *mut u8)(o, clicked, CLICKED, user_data);
}

/// Colors and corners go to those of a new state in small steps.
pub fn moving(o: Obj) {
    style(o, LV_STYLE_TRANSITION, &SETTLE as *const Transition as u32, 0);
    style(o, LV_STYLE_TRANSITION, &PRESS as *const Transition as u32, PRESSED);
}

/// Material 3 Expressive screen header in the active primary accent.
#[allow(dead_code)]
pub fn m3_header(root: Obj, title: &[u8], p: M3Palette) -> Obj {
    let o = label(root, &TEXT32, title);
    style(o, LV_STYLE_TEXT_COLOR, p.primary.into(), 0);
    align(o, TOP_MID, 0, 48);
    o
}

/// Material 3 Expressive interactive card with animated corner morphing (36 px -> 18 px pressed) and tonal elevation.
/// 418 px wide (x 24..442, matching docs/ui-style.md) so the top corners stay cleanly inside the 466 px round bezel.
#[allow(dead_code)]
pub fn m3_card(root: Obj, y: i32, p: M3Palette, clicked: extern "C" fn(*mut u8), user_data: usize) -> Obj {
    let row = boxed(root, 418, 120, 36, p.surface.into());
    align(row, TOP_MID, 0, y);
    moving(row);
    style(row, LV_STYLE_BG_COLOR, p.surface_high.into(), PRESSED);
    style(row, LV_STYLE_RADIUS, 18, PRESSED);
    on_click(row, clicked, user_data);
    row
}

pub fn prop(id: u32) -> u32 {
    let mut out = [0u32; 4]; // the ones read here are 4 bytes at most
    stock!(UX2SYS_GET, fn(u32, *mut u32) -> i32)(id, out.as_mut_ptr());
    out[0]
}

pub fn set(id: u32, value: u32) {
    stock!(UX2SYS_SET_LEN, fn(u32, *const u32, u32) -> i32)(id, &value, 4);
}

fn open(view: u32, arg: u32) {
    stock!(OPEN_VIEW, fn(u32, u32) -> i32)(view, arg);
}

/// View 1's messages, all on ui_service.
pub extern "C" fn wp2_shade(view_id: u32, msg: u32, data: *mut c_void) -> i32 {
    let ram = stub_ram();
    match msg {
        PRELOAD => return stock!(VIEW_LAYOUT, fn(u32) -> i32)(view_id),
        LAYOUT if ram.shade == 0 && !data.is_null() => {
            let scr = stock!(LV_DISP_GET_SCR_ACT, fn(Obj) -> Obj)(unsafe { *(data as *const Obj) });
            crate::accent::load(); // the launcher lays this view out at boot
            let root = layout(scr);
            ram.shade = root as u32;
            refresh(root);
        }
        FOCUS | PAINT if ram.shade != 0 => {
            refresh(ram.shade as Obj);
            if msg == FOCUS {
                ask_frame(view_id);
            }
        }
        DELETE if ram.shade != 0 => {
            stock!(LV_OBJ_DEL, fn(Obj))(ram.shade as Obj);
            ram.shade = 0;
        }
        _ => {}
    }
    0
}

fn layout(scr: Obj) -> Obj {
    let root = boxed(scr, 466, 466, 0, 0);
    let time = label(root, &TEXT32, b"00:00\0");
    style(time, LV_STYLE_TEXT_COLOR, ON_SURFACE, 0);
    align(time, TOP_MID, 0, 14);

    // Battery status chip: full pill (24) -> squircle (14) when power saving -> compact (12) pressed
    let pill = boxed(root, 152, 48, 24, SURFACE_LOW);
    align(pill, TOP_MID, 0, 62);
    let icon = label(pill, &ICONS36, "\u{E107}\0".as_bytes());
    align(icon, LEFT_MID, 16, 0);
    let percent = label(pill, &TEXT28, b"100%\0");
    align(percent, LEFT_MID, 54, 0);
    on_click(pill, tapped, BATTERY_TAP);

    for i in 0..6 {
        let tile = boxed(root, TILE_W, TILE_H, SHAPE_FULL, SURFACE);
        align(tile, TOP_LEFT, 47 + i % 3 * 128, 128 + i / 3 * 100);
        if i as usize == BRIGHTNESS {
            // tonal level indicator clipped by the tile's morphing corners
            style(tile, LV_STYLE_CLIP_CORNER, 1, 0);
            align(boxed(tile, 0, TILE_H, 0, SURFACE_HIGH), LEFT_MID, 0, 0);
        }
        // U+E000 + i in UTF-8
        align(label(tile, &ICONS44, &[0xEE, 0x80, 0x80 + i as u8, 0]), CENTER, 0, 0);
        on_click(tile, tapped, i as usize);
    }
    for i in BATTERY..LINE {
        let o = child(root, i);
        moving(o);
        style(o, LV_STYLE_TEXT_COLOR, ON_SURFACE, 0);
        // Material 3 Expressive shape morphing: stadium pill -> expressive squircle when active -> compact square pressed
        let (checked_r, pressed_r) = if i == BATTERY { (14, SHAPE_SMALL) } else { (SHAPE_LARGE, SHAPE_MEDIUM) };
        style(o, LV_STYLE_RADIUS, checked_r, CHECKED);
        style(o, LV_STYLE_RADIUS, pressed_r, PRESSED);
        style(o, LV_STYLE_RADIUS, pressed_r, PRESSED | CHECKED);
        style(o, LV_STYLE_BG_COLOR, SURFACE_HIGH, PRESSED);
    }

    let line = label(root, &TEXT24, b"\0");
    stock!(LV_LABEL_SET_LONG_MODE, fn(Obj, u32))(line, LABEL_DOT);
    stock!(LV_OBJ_SET_SIZE, fn(Obj, i32, i32))(line, 300, 30);
    style(line, LV_STYLE_TEXT_ALIGN, 2, 0);
    style(line, LV_STYLE_TEXT_COLOR, ON_SURFACE_VARIANT, 0);
    align(line, TOP_MID, 0, 344);
    // M3 expressive drag handle pill
    align(boxed(root, 44, 6, 3, OUTLINE), TOP_MID, 0, 438);
    root
}

pub fn digits(v: u8) -> [u8; 2] {
    [b'0' + v / 10 % 10, b'0' + v % 10]
}

/// Everything shown, from the stock's own state.
fn refresh(root: Obj) {
    states(root);
    let mut t = [0u8; 16];
    stock!(LOCAL_TIME, fn(*mut u8))(t.as_mut_ptr());
    // the watch's 12-hour setting: 6:05, as the loader's status bar
    let twelve = prop(PROP_12H) == 1;
    let hour = if twelve { (t[2] + 11) % 12 + 1 } else { t[2] };
    let (h, m) = (digits(hour), digits(t[1]));
    set_text(child(root, TIME), &[h[0], h[1], b':', m[0], m[1], 0][(twelve && hour < 10) as usize..]);
    set_text(child(root, LINE), if prop(PROP_CONNECTED) & 0xFF != 0 { b"Phone connected\0" } else { b"Phone not connected\0" });
}

/// Applies the M3 tonal palette across the shade only when the active accent changed (avoids redrawing every tile on taps).
fn sync_palette(root: Obj) {
    let p = palette();
    let get = stock!(LV_OBJ_GET_STYLE_PROP, fn(Obj, u32, u32) -> u32);
    let fill = child(child(root, TILES + BRIGHTNESS as i32), 0);
    let line = child(root, LINE);
    // LINE has transparent BG_OPA = 0, so its BG_COLOR caches p.primary across all 65,536 colors (both WP2 & WP3)
    if get(line, 0, LV_STYLE_BG_COLOR) == u32::from(p.primary)
        && get(fill, 0, LV_STYLE_BG_COLOR) == u32::from(p.primary_container)
    {
        return;
    }
    style(line, LV_STYLE_BG_COLOR, p.primary.into(), 0);
    style(fill, LV_STYLE_BG_COLOR, p.primary_container.into(), 0);
    style(child(root, HANDLE), LV_STYLE_BG_COLOR, p.outline.into(), 0);
    style(child(root, BATTERY), LV_STYLE_BG_COLOR, p.surface_low.into(), 0);
    for i in BATTERY..LINE {
        let o = child(root, i);
        if i != BATTERY {
            style(o, LV_STYLE_BG_COLOR, p.surface.into(), 0);
        }
        style(o, LV_STYLE_BG_COLOR, p.surface_high.into(), PRESSED);
        style(o, LV_STYLE_BG_COLOR, p.primary.into(), CHECKED);
        style(o, LV_STYLE_TEXT_COLOR, p.on_primary.into(), CHECKED);
    }
}

/// The tiles and the battery.
fn states(root: Obj) {
    sync_palette(root);
    let tile = |i: usize| child(root, TILES + i as i32);
    set_state(tile(DND), CHECKED, prop(PROP_DND_NOW) != 0);
    set_state(tile(AOD), CHECKED, prop(PROP_AOD) != 0);
    let connected = prop(PROP_CONNECTED) & 0xFF != 0;
    let want_find = if connected { ON_SURFACE } else { DISABLED };
    if stock!(LV_OBJ_GET_STYLE_PROP, fn(Obj, u32, u32) -> u32)(tile(FIND), 0, LV_STYLE_TEXT_COLOR) != want_find {
        style(tile(FIND), LV_STYLE_TEXT_COLOR, want_find, 0);
    }
    // automatic: no level, the whole tile in the accent squircle
    let level = prop(PROP_BRIGHTNESS);
    let (auto, tile) = (level & AUTO != 0, tile(BRIGHTNESS));
    set_state(tile, CHECKED, auto);
    let steps = if auto { 0 } else { (level & 0xFF).min(LEVELS - 1) + 1 };
    let fill = child(tile, 0);
    let width = stock!(LV_OBJ_GET_STYLE_PROP, fn(Obj, u32, u32) -> i32)(fill, 0, LV_STYLE_WIDTH);
    animate(fill, set_width, width, TILE_W * steps as i32 / LEVELS as i32);

    let battery = prop(PROP_BATTERY);
    let (percent, charging) = ((battery as u8).min(100), battery >> 8 & 0xFF != 0);
    let pill = child(root, BATTERY);
    set_state(pill, CHECKED, prop(PROP_ECO) != 0);
    // U+E100 + n of ICONS36 (scripts/font-bake SMALL_ICONS): 1..=6 bars, 7 full, 8 charging, 9 critical
    let n = if charging { 8 } else if percent <= 10 { 9 } else { ((percent as u32 * 7 + 50) / 100) as u8 };
    set_text(child(pill, 0), &[0xEE, 0x84, 0x80 + n, 0]);
    let d = digits(percent);
    let text = [b'1', d[0], d[1], b'%', 0];
    set_text(child(pill, 1), &text[if percent == 100 { 0 } else if percent > 9 { 1 } else { 2 }..]);
}

extern "C" fn tapped(e: *mut u8) {
    let root = stub_ram().shade as Obj;
    if root.is_null() {
        return;
    }
    let said: &[u8] = match stock!(LV_EVENT_GET_USER_DATA, fn(*mut u8) -> usize)(e) {
        BRIGHTNESS => {
            // as the stock's tile: up a level, then automatic, then the lowest
            let level = prop(PROP_BRIGHTNESS);
            let next = if level & AUTO != 0 { 0 } else if level & 0xFF >= LEVELS - 1 { level & 0xFF | AUTO } else { (level & 0xFF) + 1 };
            set(PROP_BRIGHTNESS, next);
            if next & AUTO != 0 { b"Automatic brightness\0" } else { b"Brightness\0" }
        }
        DND => {
            let on = prop(PROP_DND_NOW) == 0;
            set(PROP_DND, on.into());
            if on { b"Do not disturb is on\0" } else { b"Do not disturb is off\0" }
        }
        AOD => {
            // ponytail: on is "while worn"; hours set in the stock settings are not remembered over off and on
            let on = prop(PROP_AOD) == 0;
            set(PROP_AOD, if on { 2 } else { 0 });
            if on { b"Always-on is on\0" } else { b"Always-on is off\0" }
        }
        BATTERY_TAP if prop(PROP_ECO) != 0 => {
            set(PROP_ECO, 0);
            b"Power saving is off\0"
        }
        BATTERY_TAP => return open(ASK_VIEW, ASK_ECO),
        FLASHLIGHT => return open(FLASHLIGHT_VIEW, 0),
        FIND => return open(FIND_PHONE_VIEW, 0),
        SETTINGS => return open(SETTINGS_VIEW, 0),
        _ => return,
    };
    states(root);
    let line = child(root, LINE);
    set_text(line, said);
    animate(line, set_text_opa, 0, 255);
}
