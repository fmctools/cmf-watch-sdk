//! Ember's Material 3 Expressive (Wear OS 6) quick settings (header version 19, `shade`): the proc of view 1 in place
//! of the stock control centre's presenter. Uses real anti-aliased MaterialShapes (`wp2_core::shapes`: 8-lobed
//! scalloped Cookie8 active toggles, 4-leaf Clover4 hero tile), a full-width expressive Brightness pill slider,
//! edge-hugging labeled action pills, and a vivid dynamic tonal palette derived from the active system accent.
//! Also exports `shape_box` / `shape_set` for Music, Charging, and menus (shared by WP2 and WP3).

use core::ffi::c_void;
use core::mem::{size_of, transmute};
use wp2_core::accent::{m3_palette, M3Palette};
use wp2_core::cards::{FOCUS, PRELOAD};
use wp2_core::layout::{SHADE_CLASSIC, SHADE_EXPRESSIVE, SHADE_PATH, SHADE_STOCK};
use wp2_core::shapes::{self, Shape};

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
const DRAW_MAIN: u32 = 0x15;
const EV_DELETE: u32 = 33;
const CLICKABLE: u32 = 1 << 1;
const SCROLLABLE: u32 = 1 << 4;
pub const TOP_LEFT: u32 = 1;
pub const TOP_MID: u32 = 2;
pub const CENTER: u32 = 9;
pub const LEFT_MID: u32 = 7;
pub const RIGHT_MID: u32 = 8;
const LABEL_DOT: u32 = 1;
/// lv_obj_t.user_data offset (0x10 on both WP2 and WP3; wp2_core::model::Model::lv_obj_user_data)
const OBJ_USER_DATA: usize = 0x10;

const fn rgb(c: u32) -> u32 {
    (c >> 19 & 0x1F) << 11 | (c >> 10 & 0x3F) << 5 | c >> 3 & 0x1F
}
// Material 3 neutral fallback tokens (dynamic accent-tinted surfaces come from `palette()`)
const SURFACE_LOW: u32 = rgb(0x212021);
pub const SURFACE: u32 = rgb(0x323033);
const SURFACE_HIGH: u32 = rgb(0x4B484D);
pub const ON_SURFACE: u32 = rgb(0xECE6EB);
pub const ON_SURFACE_VARIANT: u32 = rgb(0xD1CDD1);
const OUTLINE: u32 = rgb(0x888489);
const DISABLED: u32 = rgb(0x6A676B);

// Material 3 Expressive shape scale (corner radii in px)
#[allow(dead_code)]
pub const SHAPE_FULL: u32 = 44;
#[allow(dead_code)]
pub const SHAPE_LARGE: u32 = 22;
pub const SHAPE_MEDIUM: u32 = 16;
pub const SHAPE_SMALL: u32 = 12;
#[allow(dead_code)]
pub const SHAPE_XS: u32 = 10;

/// Active Material 3 Expressive dark tonal palette derived from the user's or face's accent.
pub fn palette() -> M3Palette {
    m3_palette(crate::accent::system())
}

// the root's children, in the order `layout` makes them
const TIME: i32 = 0;
const BATTERY: i32 = 1;
const BRIGHT_TILE: i32 = 2;
const DND_TILE: i32 = 3;
const FLASH_TILE: i32 = 4;
const AOD_TILE: i32 = 5;
const FIND_TILE: i32 = 6;
const SETTINGS_TILE: i32 = 7;
const LINE: i32 = 8;
const HANDLE: i32 = 9;

const BRIGHT_W: i32 = 358;
const BRIGHT_H: i32 = 68;
const HERO_S: i32 = 112;
const PILL_W: i32 = 176;
const PILL_H: i32 = 66;
// Classic Ember 2x3 grid constants
const TILES: i32 = 2;
const TILE_W: i32 = 116;
const TILE_H: i32 = 88;
const SHADE_TAG_MASK: u32 = 3;
const SHADE_STOCK_ACTIVE: u32 = 2;

/// Tap callback user data indices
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

// ---------------------------------------------------------------------------------------------------------------
// Real anti-aliased Material 3 Expressive geometric shape widget (`shape_box` / `shape_set`).
// Allocates a 64-byte-aligned RES block `[64 B GPU header][w*h*3 RGB565+A8 pixels][ShapeMeta]` and draws it in
// `DRAW_MAIN` so LVGL children (icons/labels) render centered right on top. Freed automatically on `EV_DELETE`.

const GPU_HEAD: usize = 64;

#[repr(C)]
struct ShapeMeta {
    dsc: [u32; 3],
    block: *mut u8,
    total: u32,
    w: u16,
    h: u16,
    color: u16,
    shape: u8,
}

fn shape_tag(s: Shape) -> u8 {
    match s {
        Shape::Circle => 0,
        Shape::Squircle => 1,
        Shape::Clover4 => 2,
        Shape::Cookie8 => 3,
        Shape::SoftBurst => 4,
        Shape::Pill => 5,
    }
}

/// Creates a `w x h` transparent container whose background is a crisp anti-aliased M3 Expressive `Shape` in `color`.
/// Falls back to a standard rounded pill if the RES heap is full.
pub fn shape_box(parent: Obj, w: i32, h: i32, shape: Shape, color: u16) -> Obj {
    let o = boxed(parent, w, h, w.min(h) as u32 / 2, color.into());
    let pixels = (w as usize) * (h as usize) * 3;
    let meta_off = (GPU_HEAD + pixels).next_multiple_of(8);
    let total = (meta_off + size_of::<ShapeMeta>()).next_multiple_of(64);
    let block = alloc(total as u32);
    if block.is_null() {
        return o;
    }
    style(o, LV_STYLE_BG_OPA, 0, 0);
    let meta = unsafe {
        let px = block.add(GPU_HEAD);
        let head = core::slice::from_raw_parts_mut(block as *mut u32, GPU_HEAD / 4);
        head.fill(0);
        let img_size = (GPU_HEAD + pixels).next_multiple_of(64) as u32;
        (head[2], head[4], head[5], head[6], head[8]) = (img_size, w as u32, h as u32, 3, px as u32);
        shapes::fill(core::slice::from_raw_parts_mut(px, pixels), w as usize, h as usize, shape, color);
        let meta = block.add(meta_off) as *mut ShapeMeta;
        meta.write(ShapeMeta {
            dsc: [5 | (w as u32) << 10 | (h as u32) << 21, pixels as u32, px as u32],
            block,
            total: total as u32,
            w: w as u16,
            h: h as u16,
            color,
            shape: shape_tag(shape),
        });
        sync_psram(block, total as u32);
        *(o.add(OBJ_USER_DATA) as *mut *mut ShapeMeta) = meta;
        meta
    };
    let add_cb = stock!(LV_OBJ_ADD_EVENT_CB, fn(Obj, extern "C" fn(*mut u8), u32, usize) -> *mut u8);
    add_cb(o, shape_draw, DRAW_MAIN, meta as usize);
    add_cb(o, shape_free, EV_DELETE, meta as usize);
    o
}

/// Updates a `shape_box`'s silhouette and/or RGB565 color; skips redrawing when unchanged.
pub fn shape_set(o: Obj, shape: Shape, color: u16) {
    let meta = unsafe { *(o.add(OBJ_USER_DATA) as *const *mut ShapeMeta) };
    if meta.is_null() {
        style(o, LV_STYLE_BG_COLOR, color.into(), 0);
        return;
    }
    let m = unsafe { &mut *meta };
    let tag = shape_tag(shape);
    let same_shape = m.shape == tag;
    if same_shape && m.color == color {
        return;
    }
    m.shape = tag;
    m.color = color;
    let pixels = usize::from(m.w) * usize::from(m.h) * 3;
    let coords = unsafe {
        let px = core::slice::from_raw_parts_mut(m.block.add(GPU_HEAD), pixels);
        if same_shape {
            let [lo, hi] = color.to_le_bytes();
            for c in px.chunks_exact_mut(3) {
                c[0] = lo;
                c[1] = hi;
            }
        } else {
            shapes::fill(px, usize::from(m.w), usize::from(m.h), shape, color);
        }
        sync_psram(m.block, m.total);
        *(o.add(OBJ_COORDS) as *const [i32; 4])
    };
    stock!(LV_OBJ_INVALIDATE_AREA, fn(Obj, *const [i32; 4]))(o, &coords);
}

extern "C" fn shape_draw(e: *mut u8) {
    let meta = stock!(LV_EVENT_GET_USER_DATA, fn(*mut u8) -> usize)(e) as *const ShapeMeta;
    let obj = stock!(LV_EVENT_GET_TARGET, fn(*mut u8) -> Obj)(e);
    if meta.is_null() || obj.is_null() {
        return;
    }
    let ctx = stock!(EVENT_DRAW_CTX, fn(*mut u8) -> *mut u8)(e);
    let coords = unsafe { *(obj.add(OBJ_COORDS) as *const [i32; 4]) };
    let mut dsc = [0u32; 0x40 / 4];
    stock!(IMG_DSC_INIT, fn(*mut u32))(dsc.as_mut_ptr());
    stock!(DRAW_IMG, fn(*mut u8, *const u32, *const [i32; 4], *const u32))(
        ctx,
        dsc.as_ptr(),
        &coords,
        unsafe { (*meta).dsc.as_ptr() },
    );
}

extern "C" fn shape_free(e: *mut u8) {
    let meta = stock!(LV_EVENT_GET_USER_DATA, fn(*mut u8) -> usize)(e) as *mut ShapeMeta;
    if !meta.is_null() {
        let block = unsafe { (*meta).block };
        free(block);
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Animations and standard M3 Expressive helpers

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
// Material 3 Expressive motion: snappy 85 ms tactile press, 280 ms emphasized-decelerate settle, 360 ms spatial spring
static PRESS: Transition = over(85);
static SETTLE: Transition = over(SETTLE_MS as u32);
const SETTLE_MS: i32 = 280;
pub const SPRING_MS: i32 = 380;

/// lv_anim_path_cb_t: Material 3 Emphasized Decelerate curve (effects: opacity, widths, colors).
extern "C" fn ease_out(a: *const i32) -> i32 {
    let word = |i: usize| unsafe { *a.add(i) };
    wp2_core::accent::ease_out(word(ANIM_FROM), word(ANIM_TO), word(ANIM_GONE), word(ANIM_TIME))
}

/// lv_anim_path_cb_t: Material 3 Expressive spatial spring with playful ~12% overshoot.
extern "C" fn spring_out(a: *const i32) -> i32 {
    let word = |i: usize| unsafe { *a.add(i) };
    wp2_core::accent::spring_out(word(ANIM_FROM), word(ANIM_TO), word(ANIM_GONE), word(ANIM_TIME))
}

/// Runs `set` from `from` to `to` over `time_ms` after `delay_ms`, using either M3E spatial spring or emphasized ease.
pub fn animate_ex(o: Obj, set: extern "C" fn(Obj, i32), from: i32, to: i32, delay_ms: i32, time_ms: i32, spring: bool) {
    stock!(ANIM_DEL, fn(Obj, extern "C" fn(Obj, i32)) -> bool)(o, set);
    if from == to {
        return;
    }
    let mut a = [0i32; 17];
    stock!(ANIM_INIT, fn(*mut i32))(a.as_mut_ptr());
    a[ANIM_OBJ] = o as i32;
    a[ANIM_SET] = set as usize as i32;
    a[ANIM_PATH] = (if spring { spring_out } else { ease_out }) as *const () as usize as i32;
    (a[ANIM_FROM], a[ANIM_FROM + 1], a[ANIM_TO], a[ANIM_TIME]) = (from, from, to, time_ms);
    if delay_ms > 0 {
        // LVGL 8.3 lv_anim_set_delay stores negative act_time; apply start value right away so delayed items wait off-spot
        set(o, from);
        a[ANIM_GONE] = -delay_ms;
    }
    stock!(ANIM_START, fn(*const i32) -> *mut i32)(a.as_ptr());
}

/// Runs `set` from one value to the other; an earlier run of it on `o` stops. Deleting `o` stops it too.
pub fn animate(o: Obj, set: extern "C" fn(Obj, i32), from: i32, to: i32) {
    animate_ex(o, set, from, to, 0, SETTLE_MS, false);
}

pub extern "C" fn set_width(o: Obj, v: i32) {
    style(o, LV_STYLE_WIDTH, v as u32, 0)
}

pub extern "C" fn set_text_opa(o: Obj, v: i32) {
    style(o, LV_STYLE_TEXT_OPA, v as u32, 0)
}

pub extern "C" fn set_translate_x(o: Obj, v: i32) {
    style(o, LV_STYLE_TRANSLATE_X, v as u32, 0)
}

pub extern "C" fn set_translate_y(o: Obj, v: i32) {
    style(o, LV_STYLE_TRANSLATE_Y, v as u32, 0)
}

/// Choreographed Material 3 Expressive spring entrance: slides vertically from `dy` to 0 with overshoot.
pub fn pop_in(o: Obj, dy: i32, delay_ms: i32) {
    animate_ex(o, set_translate_y, dy, 0, delay_ms, SPRING_MS, true);
}

/// Choreographed horizontal M3E spring entrance from `dx` to 0.
pub fn slide_in_x(o: Obj, dx: i32, delay_ms: i32) {
    animate_ex(o, set_translate_x, dx, 0, delay_ms, SPRING_MS, true);
}

/// Playful tactile vertical spring kick when a shape tile or button toggles.
pub fn kick_y(o: Obj, dy: i32) {
    animate_ex(o, set_translate_y, dy, 0, 0, 300, true);
}

/// Playful tactile horizontal spring kick (e.g. Prev/Next transport tap).
pub fn kick_x(o: Obj, dx: i32) {
    animate_ex(o, set_translate_x, dx, 0, 0, 280, true);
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

/// Active Quick Settings style (layout::SHADE_*): 0 Expressive, 1 Classic, 2 Stock.
#[allow(dead_code)]
pub fn style_mode() -> u8 {
    stub_ram().shade_style.min(SHADE_STOCK)
}

/// Saves the Quick Settings style to StubRam and /NAND:/wp2apps/shade.cfg.
#[allow(dead_code)]
pub fn set_style_mode(mode: u8) {
    let m = if mode > SHADE_STOCK { SHADE_EXPRESSIVE } else { mode };
    stub_ram().shade_style = m;
    write_file(SHADE_PATH, &[m]);
}

/// Active Quick Settings style currently laid out in `ram.shade`, or `None` if view 1 is unloaded.
fn laid_out_mode(raw: u32) -> Option<u8> {
    if raw == 0 {
        None
    } else if raw == SHADE_STOCK_ACTIVE {
        Some(SHADE_STOCK)
    } else if (raw & 1) != 0 {
        Some(SHADE_CLASSIC)
    } else {
        Some(SHADE_EXPRESSIVE)
    }
}

/// View 1's presenter, all on ui_service.
/// `ram.shade` encodes the laid-out mode in its low 2 bits (LVGL pointers are 4-byte aligned):
/// `0` = unloaded, `ptr | 0` = Expressive, `ptr | 1` = Classic Ember, `2` = Stock CMF (`CTRL_PRESENTER`).
pub extern "C" fn wp2_shade(view_id: u32, data: *mut c_void, msg: u32, param: *mut c_void) -> i32 {
    let ram = stub_ram();
    let ctrl = stock!(CTRL_PRESENTER, fn(u32, *mut c_void, u32, *mut c_void) -> i32);
    if msg == PRELOAD {
        if ram.accent_read == 0 {
            crate::accent::load();
        }
        if style_mode() == SHADE_STOCK {
            ram.shade = SHADE_STOCK_ACTIVE;
            let rc = ctrl(view_id, data, msg, param);
            if rc < 0 {
                ram.shade = 0;
            }
            return rc;
        }
        ram.shade = 0;
        return stock!(VIEW_LAYOUT, fn(u32) -> i32)(view_id);
    }

    // View 1 stays alive across Settings push/pop: if the user changed Quick Settings style, switch live on FOCUS/PAINT!
    if (msg == FOCUS || msg == PAINT) && !data.is_null() {
        let want = style_mode();
        if let Some(active) = laid_out_mode(ram.shade) && active != want {
            if active == SHADE_STOCK {
                ctrl(view_id, data, DELETE, core::ptr::null_mut());
            } else {
                stock!(LV_OBJ_DEL, fn(Obj))((ram.shade & !SHADE_TAG_MASK) as Obj);
            }
            ram.shade = 0;
            if want == SHADE_STOCK {
                ram.shade = SHADE_STOCK_ACTIVE;
                if ctrl(view_id, data, PRELOAD, core::ptr::null_mut()) < 0 {
                    ram.shade = 0;
                }
                return 0;
            }
            let scr = stock!(LV_DISP_GET_SCR_ACT, fn(Obj) -> Obj)(unsafe { *(data as *const Obj) });
            let classic = want == SHADE_CLASSIC;
            let root = if classic { layout_classic(scr) } else { layout(scr) };
            ram.shade = (root as u32) | u32::from(classic);
        }
    }

    if ram.shade == SHADE_STOCK_ACTIVE {
        let rc = ctrl(view_id, data, msg, param);
        if msg == DELETE {
            ram.shade = 0;
        }
        return rc;
    }
    match msg {
        LAYOUT if ram.shade == 0 && !data.is_null() => {
            let scr = stock!(LV_DISP_GET_SCR_ACT, fn(Obj) -> Obj)(unsafe { *(data as *const Obj) });
            if ram.accent_read == 0 {
                crate::accent::load(); // the launcher lays this view out at boot
            }
            let classic = style_mode() == SHADE_CLASSIC;
            let root = if classic { layout_classic(scr) } else { layout(scr) };
            ram.shade = (root as u32) | u32::from(classic);
            refresh(root, classic);
        }
        FOCUS | PAINT if ram.shade != 0 => {
            let classic = (ram.shade & 1) != 0;
            let root = (ram.shade & !SHADE_TAG_MASK) as Obj;
            refresh(root, classic);
            if msg == FOCUS {
                if !classic {
                    enter_anim(root);
                }
                ask_frame(view_id);
            }
        }
        DELETE if ram.shade != 0 => {
            let root = (ram.shade & !SHADE_TAG_MASK) as Obj;
            stock!(LV_OBJ_DEL, fn(Obj))(root);
            ram.shade = 0;
        }
        _ => {}
    }
    0
}

/// Classic Ember quick settings: the original 2x3 rounded-tile grid with fill brightness and smooth corner transitions.
fn layout_classic(scr: Obj) -> Obj {
    let root = boxed(scr, 466, 466, 0, 0);
    let time = label(root, &TEXT32, b"00:00\0");
    style(time, LV_STYLE_TEXT_COLOR, ON_SURFACE, 0);
    align(time, TOP_MID, 0, 14);
    let pill = boxed(root, 138, 48, 24, SURFACE_LOW);
    align(pill, TOP_MID, 0, 62);
    align(label(pill, &ICONS36, "\u{E107}\0".as_bytes()), LEFT_MID, 14, 0);
    align(label(pill, &TEXT28, b"100%\0"), LEFT_MID, 52, 0);
    on_click(pill, tapped, BATTERY_TAP);

    for i in 0..6i32 {
        let tile = boxed(root, TILE_W, TILE_H, TILE_H as u32 / 2, SURFACE);
        align(tile, TOP_MID, (i % 3 - 1) * (TILE_W + 12), 128 + (i / 3) * (TILE_H + 12));
        if i == BRIGHTNESS as i32 {
            style(tile, LV_STYLE_CLIP_CORNER, 1, 0);
            align(boxed(tile, 0, TILE_H, 0, SURFACE_HIGH), LEFT_MID, 0, 0);
        }
        align(label(tile, &ICONS44, &[0xEE, 0x80, 0x80 + i as u8, 0]), CENTER, 0, 0);
        on_click(tile, tapped, i as usize);
    }
    for i in BATTERY..LINE {
        let o = child(root, i);
        moving(o);
        style(o, LV_STYLE_TEXT_COLOR, ON_SURFACE, 0);
        style(o, LV_STYLE_RADIUS, if i == BATTERY { 24 } else { 36 }, CHECKED);
        style(o, LV_STYLE_RADIUS, 18, PRESSED);
        style(o, LV_STYLE_RADIUS, 18, PRESSED | CHECKED);
        style(o, LV_STYLE_BG_COLOR, SURFACE_HIGH, PRESSED);
    }

    let line = label(root, &TEXT24, b"\0");
    stock!(LV_LABEL_SET_LONG_MODE, fn(Obj, u32))(line, LABEL_DOT);
    stock!(LV_OBJ_SET_SIZE, fn(Obj, i32, i32))(line, 300, 30);
    style(line, LV_STYLE_TEXT_ALIGN, 2, 0);
    style(line, LV_STYLE_TEXT_COLOR, ON_SURFACE_VARIANT, 0);
    align(line, TOP_MID, 0, 344);
    align(boxed(root, 40, 6, 3, OUTLINE), TOP_MID, 0, 438);
    root
}

fn layout(scr: Obj) -> Obj {
    let p = palette();
    let root = boxed(scr, 466, 466, 0, 0);

    // 0: Time at top in primary accent
    let time = label(root, &TEXT28, b"00:00\0");
    style(time, LV_STYLE_TEXT_COLOR, p.primary.into(), 0);
    align(time, TOP_MID, 0, 14);

    // 1: Battery status chip in tertiaryContainer -> primary squircle when Eco ON
    let pill = boxed(root, 156, 44, 22, p.tertiary_container.into());
    align(pill, TOP_MID, 0, 52);
    moving(pill);
    style(pill, LV_STYLE_RADIUS, SHAPE_SMALL, CHECKED);
    style(pill, LV_STYLE_RADIUS, SHAPE_SMALL, PRESSED);
    style(pill, LV_STYLE_RADIUS, SHAPE_SMALL, PRESSED | CHECKED);
    let icon = label(pill, &ICONS36, "\u{E107}\0".as_bytes());
    align(icon, LEFT_MID, 16, 0);
    let percent = label(pill, &TEXT28, b"100%\0");
    align(percent, LEFT_MID, 54, 0);
    on_click(pill, tapped, BATTERY_TAP);

    // 2: Row 1 — Full-width Wear OS 6 Expressive Brightness Pill Slider (358 x 68)
    let bright = boxed(root, BRIGHT_W, BRIGHT_H, BRIGHT_H as u32 / 2, p.surface.into());
    align(bright, TOP_MID, 0, 110);
    style(bright, LV_STYLE_CLIP_CORNER, 1, 0);
    moving(bright);
    style(bright, LV_STYLE_RADIUS, 18, CHECKED);
    style(bright, LV_STYLE_RADIUS, SHAPE_MEDIUM, PRESSED);
    style(bright, LV_STYLE_RADIUS, SHAPE_MEDIUM, PRESSED | CHECKED);
    align(boxed(bright, 0, BRIGHT_H, 20, p.primary_container.into()), LEFT_MID, 0, 0);
    align(label(bright, &ICONS44, "\u{E000}\0".as_bytes()), LEFT_MID, 18, 0);
    align(label(bright, &TEXT28, b"Brightness\0"), LEFT_MID, 72, 0);
    let lvl = label(bright, &TEXT24, b"3/5\0");
    align(lvl, RIGHT_MID, -22, 0);
    on_click(bright, tapped, BRIGHTNESS);

    // 3..=5: Row 2 — 3 Hero Material 3 Expressive Shape Tiles (112 x 112)
    // DND (Circle -> Cookie8), Flashlight (Clover4 centerpiece), AOD (Circle -> Cookie8)
    for (x, shape, color, glyph, action) in [
        (53, Shape::Circle, p.surface, "\u{E002}\0", DND),
        (177, Shape::Clover4, p.secondary_container, "\u{E001}\0", FLASHLIGHT),
        (301, Shape::Circle, p.surface, "\u{E004}\0", AOD),
    ] {
        let tile = shape_box(root, HERO_S, HERO_S, shape, color);
        align(tile, TOP_LEFT, x, 192);
        align(label(tile, &ICONS44, glyph.as_bytes()), CENTER, 0, 0);
        style(tile, LV_STYLE_TEXT_OPA, 180, PRESSED);
        on_click(tile, tapped, action);
    }

    // 6..=7: Row 3 — 2 Wide Labeled Edge-Hugging Action Pills (176 x 66)
    for (x, bg, fg, glyph, text, action) in [
        (51, p.surface, ON_SURFACE, "\u{E003}\0", b"Find\0".as_slice(), FIND),
        (239, p.tertiary_container, u32::from(p.on_tertiary_container), "\u{E005}\0", b"Settings\0".as_slice(), SETTINGS),
    ] {
        let btn = boxed(root, PILL_W, PILL_H, PILL_H as u32 / 2, bg.into());
        align(btn, TOP_LEFT, x, 318);
        moving(btn);
        style(btn, LV_STYLE_RADIUS, 18, PRESSED);
        style(btn, LV_STYLE_TEXT_COLOR, fg, 0);
        align(label(btn, &ICONS44, glyph.as_bytes()), LEFT_MID, 12, 0);
        align(label(btn, &TEXT24, text), LEFT_MID, 56, 0);
        on_click(btn, tapped, action);
    }

    // 8: Connection / feedback line
    let line = label(root, &TEXT24, b"\0");
    stock!(LV_LABEL_SET_LONG_MODE, fn(Obj, u32))(line, LABEL_DOT);
    stock!(LV_OBJ_SET_SIZE, fn(Obj, i32, i32))(line, 330, 30);
    style(line, LV_STYLE_TEXT_ALIGN, 2, 0);
    style(line, LV_STYLE_TEXT_COLOR, ON_SURFACE_VARIANT, 0);
    align(line, TOP_MID, 0, 396);

    // 9: M3 expressive drag handle pill
    align(boxed(root, 48, 6, 3, p.outline.into()), TOP_MID, 0, 438);
    root
}

/// Staggered Wear OS 6 spring cascade when pulling down Quick Settings.
fn enter_anim(root: Obj) {
    pop_in(child(root, TIME), -14, 0);
    pop_in(child(root, BATTERY), -18, 25);
    pop_in(child(root, BRIGHT_TILE), -22, 50);
    pop_in(child(root, DND_TILE), -26, 80);
    pop_in(child(root, FLASH_TILE), -28, 105);
    pop_in(child(root, AOD_TILE), -26, 130);
    pop_in(child(root, FIND_TILE), 22, 150);
    pop_in(child(root, SETTINGS_TILE), 22, 175);
}

pub fn digits(v: u8) -> [u8; 2] {
    [b'0' + v / 10 % 10, b'0' + v % 10]
}

/// Everything shown, from the stock's own state.
fn refresh(root: Obj, classic: bool) {
    if classic {
        states_classic(root);
    } else {
        states(root);
    }
    let mut t = [0u8; 16];
    stock!(LOCAL_TIME, fn(*mut u8))(t.as_mut_ptr());
    let twelve = prop(PROP_12H) == 1;
    let hour = if twelve { (t[2] + 11) % 12 + 1 } else { t[2] };
    let (h, m) = (digits(hour), digits(t[1]));
    set_text(child(root, TIME), &[h[0], h[1], b':', m[0], m[1], 0][(twelve && hour < 10) as usize..]);
    set_text(child(root, LINE), if prop(PROP_CONNECTED) & 0xFF != 0 { b"Phone connected\0" } else { b"Phone not connected\0" });
}

fn update_battery(root: Obj) {
    let battery = prop(PROP_BATTERY);
    let (percent, charging) = ((battery as u8).min(100), battery >> 8 & 0xFF != 0);
    let pill = child(root, BATTERY);
    set_state(pill, CHECKED, prop(PROP_ECO) != 0);
    let n = if charging { 8 } else if percent <= 10 { 9 } else { ((percent as u32 * 7 + 50) / 100) as u8 };
    set_text(child(pill, 0), &[0xEE, 0x84, 0x80 + n, 0]);
    let d = digits(percent);
    let text = [b'1', d[0], d[1], b'%', 0];
    set_text(child(pill, 1), &text[if percent == 100 { 0 } else if percent > 9 { 1 } else { 2 }..]);
}

/// Classic Ember tile & battery state refresh.
fn states_classic(root: Obj) {
    let (on, ink) = crate::accent::system();
    for i in BATTERY..LINE {
        let o = child(root, i);
        style(o, LV_STYLE_BG_COLOR, on.into(), CHECKED);
        style(o, LV_STYLE_TEXT_COLOR, ink.into(), CHECKED);
    }
    let tile = |i: usize| child(root, TILES + i as i32);
    set_state(tile(DND), CHECKED, prop(PROP_DND_NOW) != 0);
    set_state(tile(AOD), CHECKED, prop(PROP_AOD) != 0);
    let connected = prop(PROP_CONNECTED) & 0xFF != 0;
    style(tile(FIND), LV_STYLE_TEXT_COLOR, if connected { ON_SURFACE } else { DISABLED }, 0);
    let level = prop(PROP_BRIGHTNESS);
    let (auto, tile) = (level & AUTO != 0, tile(BRIGHTNESS));
    set_state(tile, CHECKED, auto);
    let steps = if auto { 0 } else { (level & 0xFF).min(LEVELS - 1) + 1 };
    let fill = child(tile, 0);
    let width = stock!(LV_OBJ_GET_STYLE_PROP, fn(Obj, u32, u32) -> i32)(fill, 0, LV_STYLE_WIDTH);
    animate(fill, set_width, width, TILE_W * steps as i32 / LEVELS as i32);
    update_battery(root);
}

/// Applies the M3 tonal palette across static tiles only when the active accent changed.
fn sync_palette(root: Obj, p: M3Palette) {
    let get = stock!(LV_OBJ_GET_STYLE_PROP, fn(Obj, u32, u32) -> u32);
    let line = child(root, LINE);
    // LINE has transparent BG_OPA = 0, so its BG_COLOR caches p.primary across all 65,536 colors (both WP2 & WP3)
    if get(line, 0, LV_STYLE_BG_COLOR) == u32::from(p.primary) {
        return;
    }
    style(line, LV_STYLE_BG_COLOR, p.primary.into(), 0);
    style(child(root, TIME), LV_STYLE_TEXT_COLOR, p.primary.into(), 0);
    style(child(root, HANDLE), LV_STYLE_BG_COLOR, p.outline.into(), 0);

    let bat = child(root, BATTERY);
    style(bat, LV_STYLE_BG_COLOR, p.tertiary_container.into(), 0);
    style(bat, LV_STYLE_TEXT_COLOR, p.on_tertiary_container.into(), 0);
    style(bat, LV_STYLE_BG_COLOR, p.surface_high.into(), PRESSED);
    style(bat, LV_STYLE_BG_COLOR, p.primary.into(), CHECKED);
    style(bat, LV_STYLE_TEXT_COLOR, p.on_primary.into(), CHECKED);

    let bright = child(root, BRIGHT_TILE);
    style(bright, LV_STYLE_BG_COLOR, p.surface.into(), 0);
    style(bright, LV_STYLE_BG_COLOR, p.surface_high.into(), PRESSED);
    style(bright, LV_STYLE_BG_COLOR, p.primary.into(), CHECKED);
    style(bright, LV_STYLE_TEXT_COLOR, p.on_primary_container.into(), 0);
    style(bright, LV_STYLE_TEXT_COLOR, p.on_primary.into(), CHECKED);
    style(child(bright, 0), LV_STYLE_BG_COLOR, p.primary_container.into(), 0);

    // Center hero Flashlight: 4-leaf Clover in secondaryContainer
    let flash = child(root, FLASH_TILE);
    shape_set(flash, Shape::Clover4, p.secondary_container);
    style(flash, LV_STYLE_TEXT_COLOR, p.on_secondary_container.into(), 0);

    let find = child(root, FIND_TILE);
    style(find, LV_STYLE_BG_COLOR, p.surface.into(), 0);
    style(find, LV_STYLE_BG_COLOR, p.surface_high.into(), PRESSED);

    let settings = child(root, SETTINGS_TILE);
    style(settings, LV_STYLE_BG_COLOR, p.tertiary_container.into(), 0);
    style(settings, LV_STYLE_BG_COLOR, p.primary_container.into(), PRESSED);
    style(settings, LV_STYLE_TEXT_COLOR, p.on_tertiary_container.into(), 0);
}

/// The tiles and the battery.
fn states(root: Obj) {
    let p = palette();
    sync_palette(root, p);

    // DND and AOD morph between Circle (off, tonal surface) and 8-lobed scalloped Cookie8 (on, vivid primary)!
    for (idx, on) in [(DND_TILE, prop(PROP_DND_NOW) != 0), (AOD_TILE, prop(PROP_AOD) != 0)] {
        let tile = child(root, idx);
        let (shape, bg, fg) = if on {
            (Shape::Cookie8, p.primary, u32::from(p.on_primary))
        } else {
            (Shape::Circle, p.surface, ON_SURFACE)
        };
        shape_set(tile, shape, bg);
        if stock!(LV_OBJ_GET_STYLE_PROP, fn(Obj, u32, u32) -> u32)(tile, 0, LV_STYLE_TEXT_COLOR) != fg {
            style(tile, LV_STYLE_TEXT_COLOR, fg, 0);
        }
    }

    let connected = prop(PROP_CONNECTED) & 0xFF != 0;
    let find = child(root, FIND_TILE);
    let want_find = if connected { u32::from(p.on_secondary_container) } else { DISABLED };
    if stock!(LV_OBJ_GET_STYLE_PROP, fn(Obj, u32, u32) -> u32)(find, 0, LV_STYLE_TEXT_COLOR) != want_find {
        style(find, LV_STYLE_TEXT_COLOR, want_find, 0);
    }

    // Brightness slider pill: manual steps animate the tonal bar; Auto lights the whole pill in primary squircle
    let level = prop(PROP_BRIGHTNESS);
    let (auto, bright) = (level & AUTO != 0, child(root, BRIGHT_TILE));
    set_state(bright, CHECKED, auto);
    let steps = if auto { 0 } else { (level & 0xFF).min(LEVELS - 1) + 1 };
    let fill = child(bright, 0);
    let width = stock!(LV_OBJ_GET_STYLE_PROP, fn(Obj, u32, u32) -> i32)(fill, 0, LV_STYLE_WIDTH);
    animate_ex(fill, set_width, width, BRIGHT_W * steps as i32 / LEVELS as i32, 0, 320, true);
    set_text(child(bright, 2), if auto { b"Auto\0" } else { b"Brightness\0" });
    let badge: &[u8] = if auto { b"ON\0" } else { &[b'0' + steps as u8, b'/', b'5', 0] };
    set_text(child(bright, 3), badge);
    update_battery(root);
}

extern "C" fn tapped(e: *mut u8) {
    let raw = stub_ram().shade;
    if raw == 0 || raw == SHADE_STOCK_ACTIVE {
        return;
    }
    let classic = (raw & 1) != 0;
    let root = (raw & !SHADE_TAG_MASK) as Obj;
    let said: &[u8] = match stock!(LV_EVENT_GET_USER_DATA, fn(*mut u8) -> usize)(e) {
        BRIGHTNESS => {
            let level = prop(PROP_BRIGHTNESS);
            let next = if level & AUTO != 0 { 0 } else if level & 0xFF >= LEVELS - 1 { level & 0xFF | AUTO } else { (level & 0xFF) + 1 };
            set(PROP_BRIGHTNESS, next);
            if !classic {
                kick_y(child(root, BRIGHT_TILE), -5);
            }
            if next & AUTO != 0 { b"Automatic brightness\0" } else { b"Brightness\0" }
        }
        DND => {
            let on = prop(PROP_DND_NOW) == 0;
            set(PROP_DND, on.into());
            if !classic {
                kick_y(child(root, DND_TILE), -10);
            }
            if on { b"Do not disturb is on\0" } else { b"Do not disturb is off\0" }
        }
        AOD => {
            let on = prop(PROP_AOD) == 0;
            set(PROP_AOD, if on { 2 } else { 0 });
            if !classic {
                kick_y(child(root, AOD_TILE), -10);
            }
            if on { b"Always-on is on\0" } else { b"Always-on is off\0" }
        }
        BATTERY_TAP if prop(PROP_ECO) != 0 => {
            set(PROP_ECO, 0);
            if !classic {
                kick_y(child(root, BATTERY), -6);
            }
            b"Power saving is off\0"
        }
        BATTERY_TAP => return open(ASK_VIEW, ASK_ECO),
        FLASHLIGHT => return open(FLASHLIGHT_VIEW, 0),
        FIND => return open(FIND_PHONE_VIEW, 0),
        SETTINGS => return open(SETTINGS_VIEW, 0),
        _ => return,
    };
    if classic {
        states_classic(root);
    } else {
        states(root);
    }
    let line = child(root, LINE);
    set_text(line, said);
    animate(line, set_text_opa, 0, 255);
}
