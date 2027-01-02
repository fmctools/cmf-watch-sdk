//! Ember's two-stage power-on boot animation (replaces stock `welcome_view`, 0x2A, via `drop_views` + `gone_view`):
//!
//! - Stage A (first ~1.1 s on WP2): invokes stock `welcome_view` (`STOCK_WELCOME_PROC`) so the watch shows the stock
//!   CMF boot logo first.
//! - Stage B (remaining ~2.4 s before launcher enter): layers Ember's custom Material 3 Expressive animation over it —
//!   a sweeping rounded rim arc, a 152x152 MaterialShape `"E"` medallion morphing `Circle -> Clover4 -> Cookie8 ->
//!   SoftBurst` with spring kicks, `"Ember"`, and 3 bouncing tonal wave dots.
//! On `DELETE`, tears down our overlay and delegates `DELETE` back to `STOCK_WELCOME_PROC` so zero resources leak.

use core::ffi::c_void;
use core::mem::{size_of, transmute};
use wp2_core::accent::M3Palette;
use wp2_core::cards::{FOCUS, PRELOAD};
use wp2_core::shapes::Shape;

use crate::font::TEXT32;
use crate::shade::*;
use crate::stock::*;

/// Stock `welcome_view` id (0x2A = 42 on both Watch Pro 2 and Watch 3 Pro).
pub const VIEW: u32 = 0x2A;

const INDICATOR: u32 = 0x2_0000;
const KNOB: u32 = 0x3_0000;
const CLICKABLE: u32 = 1 << 1;
/// How long to display the stock CMF logo before handing off to Ember's M3E animation (ms).
const STOCK_HOLD_MS: u32 = 1100;

// Root children in layout order
const ARC: i32 = 0;
const MEDALLION: i32 = 1; // child 0 = inner pill core (child 0 = "E" glyph)
const DOT0: i32 = 3;

#[repr(C)]
struct State {
    scr: Obj,
    root: Obj,
    timer: *mut u8,
    p: M3Palette,
    step: u16,
    custom_step: u16,
    stage: u8,
    stock_active: bool,
}

fn call_stock(view_id: u32, msg: u32, data: *mut c_void) -> i32 {
    if STOCK_WELCOME_PROC != 0 {
        stock!(STOCK_WELCOME_PROC, fn(u32, u32, *mut c_void) -> i32)(view_id, msg, data)
    } else {
        0
    }
}

pub extern "C" fn wp2_boot_anim(view_id: u32, msg: u32, data: *mut c_void) -> i32 {
    let ram = stub_ram();
    match msg {
        PRELOAD => return stock!(VIEW_LAYOUT, fn(u32) -> i32)(view_id),
        LAYOUT if ram.icon_menu == 0 && !data.is_null() => {
            let scr = stock!(LV_DISP_GET_SCR_ACT, fn(Obj) -> Obj)(unsafe { *(data as *const Obj) });
            crate::accent::load();
            let p = palette();
            let stock_active = STOCK_WELCOME_PROC != 0 && call_stock(view_id, msg, data) == 0;
            let block = alloc(size_of::<State>() as u32) as *mut State;
            if block.is_null() {
                return 0;
            }
            // If stock logo is running, wait STOCK_HOLD_MS before building our M3E overlay; otherwise start immediately
            let root = if stock_active { core::ptr::null_mut() } else { layout(scr, p) };
            let timer = stock!(LV_TIMER_CREATE, fn(extern "C" fn(*const *mut State), u32, *mut State) -> *mut u8)(
                tick, 50, block,
            );
            unsafe {
                block.write(State { scr, root, timer, p, step: 0, custom_step: 0, stage: 0, stock_active });
            }
            ram.icon_menu = block as u32;
            ask_frame(view_id);
        }
        FOCUS if ram.icon_menu != 0 => {
            ask_frame(view_id);
        }
        DELETE if ram.icon_menu != 0 => {
            let s = unsafe { &mut *(ram.icon_menu as *mut State) };
            ram.icon_menu = 0;
            let stock_active = s.stock_active;
            let timer = core::mem::replace(&mut s.timer, core::ptr::null_mut());
            if !timer.is_null() {
                stock!(LV_TIMER_DEL, fn(*mut u8))(timer);
            }
            if !s.root.is_null() {
                stock!(LV_OBJ_DEL, fn(Obj))(s.root);
            }
            free(s as *mut State);
            if stock_active {
                call_stock(view_id, DELETE, data);
            }
        }
        _ => {}
    }
    0
}

fn layout(scr: Obj, p: M3Palette) -> Obj {
    let root = boxed(scr, 466, 466, 0, 0);

    // 0: Sweeping rim progress arc around the 466 px circular glass bezel
    let ring = stock!(LV_ARC_CREATE, fn(Obj) -> Obj)(root);
    stock!(LV_OBJ_CLEAR_FLAG, fn(Obj, u32))(ring, CLICKABLE);
    stock!(LV_OBJ_SET_SIZE, fn(Obj, i32, i32))(ring, 466, 466);
    stock!(LV_ARC_SET_ROTATION, fn(Obj, u32))(ring, 270);
    stock!(LV_ARC_SET_BG_ANGLES, fn(Obj, u32, u32))(ring, 0, 360);
    for part in [0, INDICATOR] {
        style(ring, LV_STYLE_ARC_WIDTH, 12, part);
        style(ring, LV_STYLE_ARC_ROUNDED, 1, part);
    }
    style(ring, LV_STYLE_ARC_COLOR, p.surface_low.into(), 0);
    style(ring, LV_STYLE_ARC_COLOR, p.primary.into(), INDICATOR);
    style(ring, LV_STYLE_BG_OPA, 0, KNOB);
    stock!(LV_ARC_SET_VALUE, fn(Obj, i32))(ring, 6);
    align(ring, CENTER, 0, 0);

    // 1: Center 152x152 morphing MaterialShape medallion (Circle -> Clover4 -> Cookie8 -> SoftBurst)
    let med = shape_box(root, 152, 152, Shape::Circle, p.primary_container);
    align(med, CENTER, 0, -34);
    let core = boxed(med, 62, 62, 22, p.on_primary_container.into());
    align(core, CENTER, 0, 0);
    let mark = label(core, &TEXT32, b"E\0");
    style(mark, LV_STYLE_TEXT_COLOR, p.primary_container.into(), 0);
    align(mark, CENTER, 0, 0);

    // 2: "Ember" title
    let title = label(root, &TEXT32, b"Ember\0");
    style(title, LV_STYLE_TEXT_COLOR, p.primary.into(), 0);
    align(title, TOP_MID, 0, 304);

    // 3..=5: Three bouncing M3 tonal wave dots
    for (i, color) in [p.primary, p.secondary_container, p.tertiary].into_iter().enumerate() {
        let dot = boxed(root, 14, 14, 7, color.into());
        align(dot, TOP_MID, (i as i32 - 1) * 28, 376);
    }

    // Choreographed M3 Expressive entrance
    pop_in(med, 34, 20);
    pop_in(title, 26, 150);
    animate_ex(title, set_text_opa, 0, 255, 130, 240, false);
    root
}

/// 50 ms frame tick: holds the stock logo for STOCK_HOLD_MS, then launches and animates our M3E overlay.
extern "C" fn tick(timer: *const *mut State) {
    let Some(s) = (unsafe { (*timer.add(3)).as_mut() }) else { return };
    s.step = s.step.saturating_add(1);
    if s.root.is_null() {
        if u32::from(s.step) * 50 < STOCK_HOLD_MS || s.scr.is_null() {
            return;
        }
        s.root = layout(s.scr, s.p);
        s.custom_step = 0;
        s.stage = 0;
        return;
    }
    s.custom_step = s.custom_step.saturating_add(1);
    let ms = u32::from(s.custom_step) * 50;

    // Smooth rim arc sweep 6 -> 100 over 1600 ms (skip redundant value writes once full) + clockwise rotation
    let ring = child(s.root, ARC);
    if ms <= 1650 {
        let val = wp2_core::accent::ease_out(6, 100, ms.min(1600) as i32, 1600);
        stock!(LV_ARC_SET_VALUE, fn(Obj, i32))(ring, val);
    }
    stock!(LV_ARC_SET_ROTATION, fn(Obj, u32))(ring, (270 + u32::from(s.custom_step) * 4) % 360);

    // Morph hero medallion crisply through all 4 M3 Expressive shapes inside the ~2.4 s custom window
    let want = if ms >= 1500 { 3 } else if ms >= 950 { 2 } else if ms >= 450 { 1 } else { 0 };
    if want != s.stage {
        s.stage = want;
        let med = child(s.root, MEDALLION);
        let core = child(med, 0);
        let mark = child(core, 0);
        let (shape, bg, core_bg, mark_fg, core_r) = match want {
            1 => (Shape::Clover4, s.p.tertiary, s.p.on_tertiary, s.p.tertiary, 31),
            2 => (Shape::Cookie8, s.p.primary, s.p.on_primary, s.p.primary, 20),
            _ => (Shape::SoftBurst, s.p.primary, s.p.on_primary, s.p.primary, 31),
        };
        shape_set(med, shape, bg);
        style(core, LV_STYLE_BG_COLOR, core_bg.into(), 0);
        style(core, LV_STYLE_RADIUS, core_r, 0);
        style(mark, LV_STYLE_TEXT_COLOR, mark_fg.into(), 0);
        kick_y(med, -15);
    }

    // Gentle staggered bounce wave on the 3 bottom tonal dots
    const WAVE: [i32; 12] = [0, -5, -9, -11, -9, -5, 0, 2, 0, 0, 0, 0];
    for i in 0..3 {
        let phase = (usize::from(s.custom_step) + i * 3) % WAVE.len();
        set_translate_y(child(s.root, DOT0 + i as i32), WAVE[phase]);
    }
}
