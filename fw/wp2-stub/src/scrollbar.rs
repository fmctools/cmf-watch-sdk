//! Ember's scroll bar (header version 20, `scroll_bar`): figOS's look and place (wp2_core::scrollbar) for the stock's
//! jx_scroll_bar, so the stock lists, the App Loader and the apps all get it. The stock widget stays: it follows its
//! list, turns the crown on and sets the timer that hides it (docs/recon-lvgl.md "jx_scroll_bar"). `wp2apps firmware`
//! points its class's event callback, its two scroll callbacks and that timer's here.

use core::mem::transmute;
use wp2_core::scrollbar::{self, Pieces, BYTES, H, LEFT, TOP, W};

use crate::shade::animate;
use crate::stock::*;

type Obj = *mut u8;

const SCROLL_BEGIN: u32 = 9;
const DRAW_MAIN: u32 = 0x15;
const DELETE: u32 = 33;
const HIDDEN: u32 = 1;
const VERTICAL: u32 = 0xC;

// the widget, in words: its list, the list's height, that of all it holds (both from SCROLL_BEGIN on); the stock leaves
// the next word alone, our `State` is there
const LIST: usize = BAR_LIST / 4;
const PAGE: usize = LIST + 1;
const TOTAL: usize = LIST + 2;
const STATE: usize = LIST + 3;

// Material 3 tonal scroll indicator: subtle accent-tinted surface track + crisp high-contrast onSurface thumb
const THUMB: u16 = 0xEF5D; // #ECE6EB (M3 onSurface: keeps red > 100 on dimmed panel in all accents)
/// lv_img_dsc_t's first word: TRUE_COLOR_ALPHA (RGB565 and an opacity byte)
const HEADER: u32 = 5 | (W as u32) << 10 | (H as u32) << 21;
/// Before the pixels, like the stock's resource cache has it: the emulator's GPU knows the format by it, the watch's
/// does not read it.
const HEAD: usize = 64;

/// A picture of the bar and what it shows. LVGL draws a frame in bands, each with a DRAW_MAIN, and the GPU reads the
/// pixels later: so a frame's picture stays as it is, the next look goes to the other one.
#[repr(C, align(64))]
struct Picture {
    head: [u32; HEAD / 4],
    px: [u8; BYTES],
    of: (Pieces, i32),
    dsc: [u32; 3],
}

/// From the first scroll until the bar goes.
#[repr(C, align(64))]
struct State {
    pictures: [Picture; 2],
    turn: usize,
    opa: i32,
}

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
    let c = |i: usize| get(bar, OBJ_COORDS / 4 + i);
    [(c(0) + c(2) + 1) / 2, (c(1) + c(3) + 1) / 2]
}

fn state(bar: Obj) -> Option<&'static mut State> {
    unsafe { (get(bar, STATE) as *mut State).as_mut() }
}

fn opa(bar: Obj) -> i32 {
    state(bar).map_or(0, |s| s.opa)
}

extern "C" fn event(class: *const u8, e: *mut u8) {
    let code = stock!(LV_EVENT_GET_CODE, fn(*mut u8) -> u32)(e);
    let bar = stock!(LV_EVENT_GET_TARGET, fn(*mut u8) -> Obj)(e);
    if code == DRAW_MAIN {
        if let Some(s) = state(bar) {
            draw(stock!(EVENT_DRAW_CTX, fn(*mut u8) -> *mut u8)(e), bar, s);
        }
        return;
    }
    stock!(BAR_EVENT, fn(*const u8, *mut u8))(class, e);
    if code == DELETE {
        let s = unsafe { (bar as *mut *mut u8).add(STATE).replace(core::ptr::null_mut()) };
        free(s);
    }
}

fn draw(ctx: *mut u8, bar: Obj, s: &mut State) {
    let list = get(bar, LIST) as Obj;
    if list.is_null() || s.opa == 0 {
        return;
    }
    let vertical = stock!(GET_SCROLL_DIR, fn(Obj) -> u32)(list) & VERTICAL != 0;
    let scroll = stock!(if vertical { LV_OBJ_GET_SCROLL_Y as usize } else { GET_SCROLL_X }, fn(Obj) -> i32)(list);
    let of = (scrollbar::pieces(scroll, get(bar, PAGE), get(bar, TOTAL)), s.opa);
    if s.pictures[s.turn].of != of {
        s.turn ^= 1;
        let p = &mut s.pictures[s.turn];
        if p.of != of {
            p.of = of;
            let track = wp2_core::accent::m3_palette(crate::accent::system()).surface;
            scrollbar::draw(&of.0, track, THUMB, of.1, &mut p.px);
            sync_psram(p.head.as_mut_ptr() as *mut u8, (HEAD + BYTES) as u32);
        }
    }
    let mut dsc = [0u32; 0x40 / 4];
    stock!(IMG_DSC_INIT, fn(*mut u32))(dsc.as_mut_ptr());
    stock!(DRAW_IMG, fn(*mut u8, *const u32, *const [i32; 4], *const u32))(
        ctx,
        dsc.as_ptr(),
        &area(bar),
        s.pictures[s.turn].dsc.as_ptr(),
    );
}

/// The picture's place on the screen.
fn area(bar: Obj) -> [i32; 4] {
    let [x, y] = middle(bar);
    [x + LEFT, y + TOP, x + LEFT + W - 1, y + TOP + H - 1]
}

/// The bar's pictures, None without the memory: it does not show then.
fn prepare(bar: Obj) -> Option<&'static mut State> {
    if state(bar).is_none() {
        let s = alloc(size_of::<State>() as u32) as *mut State;
        if s.is_null() {
            return None;
        }
        unsafe {
            (s as *mut u8).write_bytes(0, size_of::<State>());
            for p in &mut (*s).pictures {
                let px = p.px.as_ptr() as u32;
                p.of = ([None; 3], 0);
                let size = (HEAD + BYTES).next_multiple_of(64) as u32;
                (p.head[2], p.head[4], p.head[5], p.head[6], p.head[8]) = (size, W as u32, H as u32, 3, px);
                p.dsc = [HEADER, BYTES as u32, px];
            }
            (bar as *mut *mut State).add(STATE).write(s);
        }
    }
    state(bar)
}

extern "C" fn scroll_v(e: *mut u8) {
    scrolled(e, BAR_SCROLL_V)
}

extern "C" fn scroll_h(e: *mut u8) {
    scrolled(e, BAR_SCROLL_H)
}

fn scrolled(e: *mut u8, then: usize) {
    stock!(then, fn(*mut u8))(e);
    if stock!(LV_EVENT_GET_CODE, fn(*mut u8) -> u32)(e) == SCROLL_BEGIN {
        let bar = stock!(LV_EVENT_GET_USER_DATA, fn(*mut u8) -> Obj)(e);
        if let Some(s) = prepare(bar) {
            animate(bar, set_opa, s.opa.max(1), 255); // 0 would hide it
        }
    }
}

/// lv_timer_t: +0xC the bar. The stock hides it at once, every second it does not scroll.
extern "C" fn hide(timer: *const u32) {
    let bar = unsafe { *timer.add(3) } as Obj;
    if bar.is_null() || opa(bar) == 0 {
        return stock!(BAR_HIDE, fn(*const u32))(timer);
    }
    animate(bar, set_opa, opa(bar), 0);
}

extern "C" fn set_opa(bar: Obj, v: i32) {
    if let Some(s) = state(bar) {
        s.opa = v;
    }
    stock!(LV_OBJ_INVALIDATE_AREA, fn(Obj, *const [i32; 4]))(bar, &area(bar));
    if v == 0 {
        stock!(LV_OBJ_ADD_FLAG, fn(Obj, u32))(bar, HIDDEN);
    }
}
