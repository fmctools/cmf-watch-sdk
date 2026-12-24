//! Ember's scroll bar (header version 20, `scroll_bar`): figOS's look and place (wp2_core::scrollbar) for the stock's
//! jx_scroll_bar, so the stock lists, the App Loader and the apps all get it. The stock widget stays: it follows its
//! list, turns the crown on and sets the timer that hides it (docs/recon-lvgl.md "jx_scroll_bar"). `wp2apps firmware`
//! points its class's event callback, its two scroll callbacks and that timer's here.

use core::mem::transmute;
use wp2_core::scrollbar::{self, AREA, RADIUS, WIDTH};
use wp2_core::stock::*;

use crate::shade::animate;

type Obj = *mut u8;

const EVENT: usize = 0x100D_9235; // the class's event callback: lv_arc's
const SCROLL_V: usize = 0x101B_62B3; // the bar as the callback of its list's SCROLL_BEGIN, SCROLL_END and SCROLL
const SCROLL_H: usize = 0x101B_63A3;
const HIDE: usize = 0x101B_6291; // the timer's: adds HIDDEN
const EVENT_DRAW_CTX: usize = 0x1012_5DA9;
const GET_SCROLL_DIR: usize = 0x101C_64DD;
const GET_SCROLL_X: usize = 0x1012_AF4D;
const ARC_DSC_INIT: usize = 0x101C_7711;
const DRAW_ARC: usize = 0x101C_772D; // (ctx, dsc, centre, outer radius, start, end)
const RECT_DSC_INIT: usize = 0x1012_EBB1;
const DRAW_RECT: usize = 0x101C_8485; // (ctx, dsc, area)

const SCROLL_BEGIN: u32 = 9;
const DRAW_MAIN: u32 = 0x15;
const HIDDEN: u32 = 1;
const VERTICAL: u32 = 0xC;

// the widget, in words: its list, the list's height, that of all it holds (both from SCROLL_BEGIN on); the stock leaves
// word 0x64 alone, `opa` is there
const LIST: usize = 0x58 / 4;
const PAGE: usize = 0x5C / 4;
const TOTAL: usize = 0x60 / 4;
const OPA: usize = 0x64 / 4;

// figOS's neutral scheme: track, timeText
const TRACK: u32 = 0x303030;
const THUMB: u32 = 0xC6C6C6;

/// In the order src/wp2apps/firmware.py reads them.
#[repr(C)]
pub struct Hooks {
    event: extern "C" fn(*const u8, *mut u8),
    scroll_v: extern "C" fn(*mut u8),
    scroll_h: extern "C" fn(*mut u8),
    hide: extern "C" fn(*const u32),
}
pub static HOOKS: Hooks = Hooks { event, scroll_v, scroll_h, hide };

macro_rules! stock {
    ($addr:expr, fn($($t:ty),*) $(-> $r:ty)?) => {
        unsafe { transmute::<usize, extern "C" fn($($t),*) $(-> $r)?>($addr as usize) }
    };
}

fn get(bar: Obj, word: usize) -> i32 {
    unsafe { *(bar as *const i32).add(word) }
}

/// The middle of the bar: the screen's, the stock centres it.
fn middle(bar: Obj) -> [i32; 2] {
    let c = |i: usize| get(bar, 0x14 / 4 + i);
    [(c(0) + c(2) + 1) / 2, (c(1) + c(3) + 1) / 2]
}

extern "C" fn event(class: *const u8, e: *mut u8) {
    if stock!(LV_EVENT_GET_CODE, fn(*mut u8) -> u32)(e) != DRAW_MAIN {
        return stock!(EVENT, fn(*const u8, *mut u8))(class, e);
    }
    let bar = stock!(LV_EVENT_GET_TARGET, fn(*mut u8) -> Obj)(e);
    let list = get(bar, LIST) as Obj;
    if !list.is_null() {
        draw(stock!(EVENT_DRAW_CTX, fn(*mut u8) -> *mut u8)(e), bar, list);
    }
}

fn draw(ctx: *mut u8, bar: Obj, list: Obj) {
    let vertical = stock!(GET_SCROLL_DIR, fn(Obj) -> u32)(list) & VERTICAL != 0;
    let scroll = stock!(if vertical { LV_OBJ_GET_SCROLL_Y as usize } else { GET_SCROLL_X }, fn(Obj) -> i32)(list);
    let mid = middle(bar);
    // lv_draw_arc_dsc_t: color, +4 width, +0x11 bit 2 round ends; lv_draw_rect_dsc_t: radius, +6 its color
    let (mut arc, mut dot) = ([0u32; 0x18 / 4], [0u32; 0x4C / 4]);
    stock!(ARC_DSC_INIT, fn(*mut u32))(arc.as_mut_ptr());
    stock!(RECT_DSC_INIT, fn(*mut u32))(dot.as_mut_ptr());
    arc[1] = WIDTH as u32;
    arc[4] |= 4 << 8;
    dot[0] = WIDTH as u32 / 2;
    for (i, piece) in scrollbar::pieces(scroll, get(bar, PAGE), get(bar, TOTAL)).into_iter().enumerate() {
        let Some(piece) = piece else { continue };
        // ponytail: fades to black, not to what is under it (the pieces' parts overlap, so no opacity); every list of
        // the stock's and ours is on black
        let color = u32::from(scrollbar::on_black(if i == 1 { THUMB } else { TRACK }, get(bar, OPA)));
        arc[0] = color;
        dot[1] = dot[1] & 0xFFFF | color << 16;
        // LVGL's arcs have whole degrees, 4 px here: the round ends are dots in their right place
        if let Some((from, to)) = scrollbar::degrees(piece) {
            stock!(DRAW_ARC, fn(*mut u8, *const u32, *const [i32; 2], u32, u32, u32))(
                ctx,
                arc.as_ptr(),
                &mid,
                (RADIUS + WIDTH / 2) as u32,
                from.into(),
                to.into(),
            );
        }
        for end in [piece.0, piece.1] {
            let (x, y) = scrollbar::point(end);
            let (x, y) = (mid[0] + x - WIDTH / 2, mid[1] + y - WIDTH / 2);
            stock!(DRAW_RECT, fn(*mut u8, *const u32, *const [i32; 4]))(
                ctx,
                dot.as_ptr(),
                &[x, y, x + WIDTH - 1, y + WIDTH - 1],
            );
        }
    }
}

extern "C" fn scroll_v(e: *mut u8) {
    scrolled(e, SCROLL_V)
}

extern "C" fn scroll_h(e: *mut u8) {
    scrolled(e, SCROLL_H)
}

fn scrolled(e: *mut u8, then: usize) {
    stock!(then, fn(*mut u8))(e);
    if stock!(LV_EVENT_GET_CODE, fn(*mut u8) -> u32)(e) == SCROLL_BEGIN {
        let bar = stock!(LV_EVENT_GET_USER_DATA, fn(*mut u8) -> Obj)(e);
        animate(bar, set_opa, get(bar, OPA).max(1), 255); // 0 would hide it
    }
}

/// lv_timer_t: +0xC the bar. The stock hides it at once, every second it does not scroll.
extern "C" fn hide(timer: *const u32) {
    let bar = unsafe { *timer.add(3) } as Obj;
    if bar.is_null() || get(bar, OPA) == 0 {
        return stock!(HIDE, fn(*const u32))(timer);
    }
    animate(bar, set_opa, get(bar, OPA), 0);
}

extern "C" fn set_opa(bar: Obj, v: i32) {
    unsafe { *(bar as *mut i32).add(OPA) = v };
    let [x, y] = middle(bar);
    let area = [x + AREA[0], y + AREA[1], x + AREA[2], y + AREA[3]];
    stock!(LV_OBJ_INVALIDATE_AREA, fn(Obj, *const [i32; 4]))(bar, &area);
    if v == 0 {
        stock!(LV_OBJ_ADD_FLAG, fn(Obj, u32))(bar, HIDDEN);
    }
}
