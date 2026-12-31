//! Screens slide in and out (header version 22; docs/recon.md "Transitions on the composer"). `wp2apps firmware` points
//! the view stack's `bl`s of the jump at `wp2_push` (0x101893EC) and `wp2_pop` (pop 0x1018981E, reset 0x101895DC), and
//! the post hook (`wp2_post`, before dots.rs's) asks `compose` for the layers. LVGL and the views know nothing of it: a view is made at its
//! place and the stock's jump stays as it is; only what the composer gets is moved. So a slide goes on at the panel's
//! rate (each post asks for the next vsync's) while the UI thread makes the new screen.
//!
//! - push: the panel is copied, the stock jumps, the copy holds the panel until the new view has drawn itself, then
//!   that slides in over the copy. The copy is kept for the way back.
//! - back drag (swipe.rs, the loader): the top view follows the finger over the kept copy, at once: nothing is made.
//!   Without a copy (or with one of the face that is a minute old) the view below is made live as before
//!   (wp2_core::underlay).
//! - pop: with a copy of the screen below the top view slides out first, then the stock pops; else the top view is
//!   copied, the stock pops and the copy slides out over the new view.
//! - the button's app list over the face: the same steps, but the old screen shrinks into the dark and the new one comes
//!   out of it. The display engine scales; the composer cannot ask it to, so `wp2_de` does for the layers that carry a
//!   scale in their colour.
//! - a screen that slides is cut to its circle once, into a copy with an alpha (`cut`): it stands still on its way.
//! - a box of the stock's (its view 62: a message, a call, a question) over any screen: the same zoom. The screen below
//!   lives on, so only the box is copied, when it goes.
//!
//! The stock's allocator never fails: without a block for a request it stops the watch until the watchdog's reset. So
//! each request comes through `wp2_heap` first, and the copies go when there is no room beside them.
//!
//! `compose` runs on lvglworkq and displayworkq, both of which preempt the UI thread; all else is on the UI thread.
//! `phase` is written last there.

use core::ffi::c_void;
use core::mem::transmute;
use core::sync::atomic::{compiler_fence, Ordering};
use wp2_core::fx::{Api, band, black, cut_row, dark, ease, finger, slide, under_x, zoom, CutRow, Fx, Phase, Side, CUT_PX, LO, MAX_MS, REST_MS, W, ZOOM_MS};
use wp2_core::heap::{self, FB, HEAP};
use wp2_core::layout::{stub_ram, StubRam};
use wp2_core::load::sync_psram;
use wp2_core::stock::{LV_TIMER_CREATE, LV_TIMER_DEL, OS_SLEEP, SYS_CLOCK_TICK_GET};
use wp2_core::underlay;

use crate::dots::{self, buf_init, repaint};
use crate::stock::{Layer, BUF_INIT, BUF_PIXELS, NONE, POST, VIEWS};

// the view stack's jump (old entry, new entry) -> res, and the id it went to
const JUMP: usize = 0x1018_91F9;
const JUMP_TO: u32 = 0x3804_83A2;
const FOCUSED: usize = 0x1018_C045;
const INDEV_ACT: u32 = 0x3802_AED4; // LVGL's indev_act: set while LVGL processes an input device

const CLOCK_VIEW: u16 = 0x10;
const LIST_VIEW: u16 = 0x12;
const NOTIFY_VIEW: u16 = 0x3E;
const LOADER_VIEW: u16 = 0xF0;
const BOX_PRESENTER: usize = 0x100D_8A61;
/// The two boxes that are open (u16 ids, 0 = none).
const BOX_IDS: u32 = 0x3800_FAF6;
/// Boxes that come and go at once: the AOD and a workout's, the OTA's two, a call's.
const STILL_BOXES: [u16; 5] = [0x113, 0x136, 0x114, 0x115, 0xF6];
const LAYOUT: u32 = 3;
const DELETE: u32 = 4;

const HEAP_ALLOC: usize = 0x1014_7125;
const CURRENT_THREAD: u32 = 0x3804_45B8;

const TICK_MS: u32 = 16;
/// The loader's view is shown once its app's first screen is in it (StubRam open_ready), at the latest after this.
const LOADER_MS: u32 = 700;
/// An older copy of the face is not shown: its time is wrong.
const FACE_S: u16 = 60;
/// The composer lets go of a frame within this.
const ROOM_MS: u32 = 160;
/// A phase that waits for a view gives up after this.
const WAIT_MS: u32 = 1500;

/// A copy: a graphic buffer, then its pixels.
const HEAD: u32 = 0x40;
const FORMAT: u32 = 8;
const REFS: u32 = 0x1C;
const BYTES: u32 = (W * W * 2) as u32;
/// The stock's name for RGB565 with an alpha byte behind each pixel, which the display engine blends.
const RGB565_A8: u32 = 0x400;
const CUT_BYTES: u32 = (W as usize * size_of::<CutRow>()) as u32;
/// What the heap keeps free beside a copy.
const SPARE: u32 = 0x8_0000;
/// ... what the face leaves beside one when it is back
const SPARE_FACE: u32 = 0x4_0000;
/// ... and beside one that is kept while an app may run.
const SPARE_KEPT: u32 = 0x30_0000;

const DE_COMPOSE: usize = 0x2FFB_35BD;
/// Layer blending: over what is below, by the colour's alpha
const BLEND: u8 = 2;
/// The colour of a layer with pixels, which nothing else reads: scale it (4096 = 1)
const SCALED: u32 = 0x5A5A_0000;
/// ... it is a live `a` under b at this x: black right of its circle (a copy is already)
const LIVE: u32 = 0x5A5C_0000;
const MARK: u32 = 0xFFFF_0000;
/// The PSRAM past the CPU's cache, from its cached address; the stock's flush of the write buffer in front of it: one
/// register, no lock, so an interrupt may.
const UNCACHED: u32 = 0x0400_0000;
const CACHE_OP: usize = 0x100F_0085;
const FLUSH_WRITES: u32 = 3;

macro_rules! stock {
    ($addr:expr, fn($($t:ty),*) -> $r:ty) => {
        unsafe { transmute::<usize, extern "C" fn($($t),*) -> $r>($addr as usize) }
    };
}

fn rd<T: Copy>(a: u32) -> T {
    unsafe { (a as *const T).read_volatile() }
}

fn now() -> u32 {
    stock!(SYS_CLOCK_TICK_GET, fn() -> u64)() as u32
}

fn phase(fx: &Fx) -> Phase {
    Phase::from(unsafe { (&raw const fx.phase).read_volatile() })
}

/// The fields first, then the phase: a post may come in between.
fn enter(fx: &mut Fx, p: Phase) {
    compiler_fence(Ordering::Release);
    unsafe { (&raw mut fx.phase).write_volatile(p as u8) };
}

pub fn idle() -> bool {
    phase(&stub_ram().fx) == Phase::Idle
}

pub static API: Api = Api { drag, release, phase: phase_now, room };

/// The loader finds the table once a screen was opened (its own is one).
fn publish(fx: &mut Fx) {
    fx.api = &raw const API as u32;
}

extern "C" fn phase_now() -> u32 {
    phase(&stub_ram().fx) as u32
}

// ---- the composer's side

fn live(s: Side) -> u32 {
    if s.view == 0 { 0 } else { underlay::buffer(underlay::node(s.view), None, W) }
}

fn buffer(s: Side) -> u32 {
    if s.block != 0 { s.block } else { live(s) }
}

/// A popup or a message came over the slide: the first view from the top that shows is not one of ours.
#[inline(never)]
fn covered(fx: &Fx) -> bool {
    if matches!(phase(fx), Phase::Wait | Phase::Out) && fx.wait != 0 && !underlay::alive(fx.wait) {
        return false; // between the old view's delete and the new one's place in the list
    }
    let mut v: u32 = rd(VIEWS);
    while v != 0 {
        let area: [i16; 4] = rd(v + 8);
        // not hidden or paused, and on the panel
        if rd::<u8>(v + 0x10) & 5 == 0 && i32::from(area[0]).abs() < W && i32::from(area[1]).abs() < W {
            let id: u16 = rd(rd::<u32>(v + 4) + 0x10);
            return ![fx.a.view, fx.b.view, fx.wait].contains(&id);
        }
        v = rd(v);
    }
    false
}

/// The frame while a transition runs: our layers in place of the stock's `count` at `layers` (the end of the stock's
/// array of 3). None: nothing runs, the frame is the stock's.
#[inline(never)]
pub fn compose(layers: *mut Layer, count: u32, last: bool) -> Option<(*mut Layer, u32)> {
    let ram = stub_ram();
    if phase(&ram.fx) == Phase::Idle || !(1..=3).contains(&count) {
        return None;
    }
    if covered(&ram.fx) {
        enter(&mut ram.fx, Phase::Done);
        return None;
    }
    let mut stock = [NONE; 3];
    let stock = &mut stock[..count as usize];
    stock.copy_from_slice(unsafe { core::slice::from_raw_parts(layers, count as usize) });
    step(ram, stock, last);
    let fx = &ram.fx;
    let x = i32::from(fx.x);
    if fx.zoom && phase(fx) == Phase::Slide {
        let back = fx.to != 0;
        let (new, scale, dark) = zoom(x, back);
        let side = if new == back { fx.a } else { fx.b };
        let top = unsafe { layers.add(count as usize).sub(3) };
        unsafe {
            shade(top, 32);
            layer(top.add(1), buffer(side), 0, SCALED | scale, stock);
            shade(top.add(2), dark);
        }
        done_with(stock);
        return Some((top, 3));
    }
    // from the end of the array down: b, a
    let mut top = unsafe { layers.add(count as usize) };
    let mut n = 0;
    let (a, b) = match phase(fx) {
        Phase::Wait => (buffer(if fx.a.block != 0 { fx.a } else { fx.b }), 0),
        Phase::Out => (buffer(fx.a), 0),
        _ => (buffer(fx.a), if x > 0 && fx.cut_done == 1 { fx.cut } else { buffer(fx.b) }),
    };
    let still = b == 0;
    if b != 0 && x < W {
        top = unsafe { top.sub(1) };
        unsafe { layer(top, b, x, 0, stock) };
        n += 1;
    }
    if !still && x > 0 && a != 0 {
        top = unsafe { top.sub(1) };
        unsafe { shade(top, dark(x)) };
        n += 1;
    }
    if still || x > 0 {
        top = unsafe { top.sub(1) };
        unsafe {
            if a == 0 {
                shade(top, 32)
            } else if still {
                layer(top, a, 0, 0, stock)
            } else {
                layer(top, a, under_x(x), if ram.fx.a.block == 0 { LIVE | x as u32 } else { 0 }, stock)
            }
        }
        n += 1;
    }
    if n == 1 && unsafe { (*top).blending } != 0 {
        // the composer sends one layer alone straight to the panel, which knows no alpha: it would never take another
        top = unsafe { top.sub(1) };
        unsafe { shade(top, 32) };
        n = 2;
    }
    done_with(stock);
    Some((top, n))
}

/// The stock's frames we do not show are done with, as the view manager drops its own.
fn done_with(stock: &[Layer]) {
    for l in stock {
        if l.cleanup != 0 {
            stock!(l.cleanup, fn(u32) -> ())(l.data);
        }
    }
}

/// Replaces `bl display_composer_post` at 0x1018D0BE.
pub extern "C" fn wp2_post(layers: *mut Layer, count: u32, flags: u32) -> i32 {
    // a screen sliding in or out has the frame to itself: FIRST_ and LAST_POST_IN_FRAME, the whole panel
    if let Some((layers, count)) = compose(layers, count, flags & 2 != 0) {
        let res = stock!(POST, fn(*const Layer, u32, u32) -> i32)(layers, count, flags | 3);
        posted();
        return res;
    }
    dots::wp2_post(layers, count, flags)
}

/// After the post: the next vsync's frame, while the slide goes on by itself or the finger is ahead.
pub fn posted() {
    let fx = &stub_ram().fx;
    if match phase(fx) {
        Phase::Slide => true,
        Phase::Drag => fx.x != fx.to,
        Phase::Wait => fx.cut_done != 0, // it starts now
        _ => false,
    } {
        frame(fx);
    }
}

const BLACK: Layer = Layer { color: 0xFF00_0000, frame: [0, 0, W as i16 - 1, W as i16 - 1], crop: [0, 0, W as i16 - 1, W as i16 - 1], ..NONE };

/// `n` 32nds of black over all that is below. As `layer`, written in place: displayworkq has 1152 bytes of stack.
#[inline(never)]
unsafe fn shade(at: *mut Layer, n: u32) {
    unsafe {
        at.write(BLACK);
        ((*at).color, (*at).blending) = (black(n), if n < 32 { BLEND } else { 0 });
    }
}

/// ovl_t of the display engine's driver, and what it has of the pixels.
#[repr(C)]
pub struct Overlay {
    pixels: *mut Pixels,
    color: u32,
    frame: [i16; 4], // x, y, w, h
    blending: u32,
    _14: u32,
}

#[repr(C)]
struct Pixels {
    size: u32,
    format: u32,
    pitch: u32,
    w: u32,
    h: u16,
    _pad: u16,
    _14: u32,
    at: u32,
}

/// Replaces the driver's compose (its API's word 0x101F6DC0), which the composer calls for each of a frame's bands: a
/// layer of ours that carries a scale gets the pixels that belong into the band. The driver scales what has another
/// size than its frame, one layer at a time.
/// The composer gives a band to the driver when the panel has all of the one before (its callback, in the display's
/// interrupt; only a frame's first one may come with the post): next to no time for anything here.
/// (dev, inst, target, layers, count on the stack): on to the driver with nothing of ours left on displayworkq's stack.
#[unsafe(naked)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wp2_de(dev: u32, inst: u32, target: u32, layers: *mut Overlay, count: u32) -> i32 {
    core::arch::naked_asm!(
        "push {{r0-r4, lr}}",
        "mov r0, r3",
        "ldr r1, [sp, #24]",
        "bl {ours}",
        "pop {{r0-r4, lr}}",
        "movw r12, #{lo}",
        "movt r12, #{hi}",
        "bx r12",
        ours = sym ours,
        lo = const DE_COMPOSE & 0xFFFF,
        hi = const DE_COMPOSE >> 16,
    )
}

extern "C" fn ours(layers: *mut Overlay, count: u32) {
    for i in 0..count as usize {
        let o = unsafe { &mut *layers.add(i) };
        if o.pixels.is_null() {
            continue;
        }
        let v = o.color & !MARK;
        match o.color & MARK {
            SCALED => scaled(o, v),
            LIVE => right(o, v as i32),
            _ => {}
        }
    }
}

#[inline(never)]
fn scaled(o: &mut Overlay, scale: u32) {
    let px = unsafe { &mut *o.pixels };
    match band(scale, o.frame.map(i32::from)) {
        Some((s, d)) => {
            // the composer's own start of the band, unscaled
            let start = i32::from(o.frame[1]) * px.pitch as i32 + i32::from(o.frame[0]) * 2;
            px.at = px.at.wrapping_add((s[1] * px.pitch as i32 + s[0] * 2 - start) as u32);
            (px.w, px.h) = (s[2] as u32, s[3] as u16);
            o.frame = d.map(|v| v as i16);
            o.color = 0;
        }
        None => (o.pixels, o.color) = (core::ptr::null_mut(), BLACK.color),
    }
}

/// The pixel at the panel's column 0 in the band's row `r`: the GPU draws the live ones too, so past the cache.
fn row(o: &Overlay, r: i32, past: u32) -> *mut u16 {
    let px = unsafe { &*o.pixels };
    (px.at + past + r as u32 * px.pitch).wrapping_sub(o.frame[0] as u32 * 2) as *mut u16
}

fn written() {
    unsafe { core::arch::asm!("dsb sy", options(nostack)) };
    stock!(CACHE_OP, fn(u32, u32, u32) -> ())(FLUSH_WRITES, 0x3C00_0000, 0);
}

/// Of a live `a` under b at `x` the panel would show what is right of its circle: black.
#[inline(never)]
fn right(o: &mut Overlay, x: i32) {
    o.color = 0;
    let [fx, y, w, h] = o.frame.map(i32::from);
    for r in 0..h {
        let from = (W - LO[(y + r) as usize] as i32 + under_x(x)).max(fx);
        let to = (fx + w).min(x);
        if from < to {
            unsafe { core::ptr::write_bytes(row(o, r, UNCACHED).add(from as usize), 0, (to - from) as usize) };
        }
    }
    written();
}

/// `buf` with its left edge at x, by its own alpha if it has one; the stock's cleanup of that buffer's frame goes with
/// it.
#[inline(never)]
unsafe fn layer(at: *mut Layer, buf: u32, x: i32, color: u32, stock: &mut [Layer]) {
    unsafe { at.write(NONE) };
    let l = unsafe { &mut *at };
    (l.buf, l.color) = (buf, color);
    if rd::<u32>(buf + FORMAT) == RGB565_A8 {
        (l.color, l.blending) = (BLACK.color, BLEND); // all of its alpha
    }
    let (x, end) = (x as i16, W as i16 - 1);
    l.crop = [(-x).max(0), 0, end - x.max(0), end];
    l.frame = [x.max(0), 0, end + x.min(0), end];
    if let Some(s) = stock.iter_mut().find(|s| s.buf == buf) {
        (l.cleanup, l.data) = (s.cleanup, s.data);
        s.cleanup = 0;
    }
}

/// The time's part of the state, at each frame.
#[inline(never)]
fn step(ram: &mut StubRam, stock: &[Layer], last: bool) {
    let fx = &mut ram.fx;
    let t = now();
    if matches!(phase(fx), Phase::Wait | Phase::Out) && fx.wait != 0 && fx.painted == 0 {
        let b = live(Side { view: fx.wait, ..Side::default() });
        // a layer with a cleanup carries a frame the view has drawn, `last` = all of it
        fx.painted = u8::from(b != 0 && last && stock.iter().any(|l| l.buf == b && l.cleanup != 0));
    }
    if fx.painted != 0 {
        match phase(fx) {
            Phase::Wait if fx.wait != LOADER_VIEW || ram.open_ready != 0 || t.wrapping_sub(fx.since) > LOADER_MS => {
                if fx.cut != 0 && fx.cut_done == 0 {
                    // takes about a frame: the slide starts with the next one
                    fx.cut_done = if fill(fx.cut, fx.b.view) { 1 } else { 2 };
                    return;
                }
                (fx.at, fx.x) = (0, fx.from);
                if fx.zoom {
                    // a shrinks, b comes in a little past its place: the panel shows their corners
                    for px in [fx.a, fx.b].map(|s| if s.block == 0 { live(s) } else { 0 }) {
                        if px != 0 {
                            round(rd(px + 0xC));
                        }
                    }
                }
                enter(fx, Phase::Slide);
            }
            Phase::Out => enter(fx, Phase::Done),
            _ => {}
        }
    }
    if phase(fx) == Phase::Drag {
        fx.x = ease(fx.x.into(), fx.to.into()) as i16;
    }
    if phase(fx) == Phase::Slide {
        if fx.at == 0 {
            fx.at = t | 1;
        }
        let gone = t.wrapping_sub(fx.at);
        let gone = if gone > 0x4000_0000 { 0 } else { gone.min(0xFFFF) }; // at is t | 1
        let gone = if ram.open_ms != 0 { gone * MAX_MS / u32::from(ram.open_ms) } else { gone };
        let (x, end) = if fx.zoom && gone < ZOOM_MS {
            (gone as i32, false)
        } else if fx.zoom {
            (fx.to.into(), true)
        } else {
            slide(fx.from.into(), fx.to.into(), fx.speed.into(), gone)
        };
        fx.x = x as i16;
        if end {
            // a view that is out stays so until its pop, and until what the pop shows has drawn itself
            fx.since = t;
            enter(fx, if fx.to != 0 && fx.b.block == 0 { Phase::Out } else { Phase::Done });
        }
    }
}

// ---- the UI thread's side

/// Asks for a frame of the whole panel, on a view that lives.
fn frame(fx: &Fx) {
    for id in [fx.b.view, fx.a.view, fx.wait] {
        let v = underlay::node(id);
        if id != 0 && !v.is_null() {
            return repaint(v as u32, [0, 0, W as i16 - 1, W as i16 - 1]);
        }
    }
    repaint(rd(VIEWS + 0x44), [0, 0, W as i16 - 1, W as i16 - 1]);
}

/// An entry of the view stack: `{cache, group, presenter, u16 id, u16 main}`.
fn entry(e: *const u32) -> (u16, bool) {
    if e.is_null() {
        return (0, false);
    }
    unsafe { (*(e.add(3) as *const u16), *e == 0 && *e.add(1) == 0) }
}

/// Views that move: not the calls and charging (100..=105), the notifications, the loader's app pages.
fn ordinary(id: u16) -> bool {
    id != 0 && !(100..=105).contains(&id) && !matches!(id, CLOCK_VIEW | NOTIFY_VIEW) && id < 0xF8
}

fn focused() -> u16 {
    stock!(FOCUSED, fn() -> u32)() as u16
}

fn free_bytes() -> u32 {
    rd(HEAP + 8)
}

/// The view's picture, if it fills the panel and is at its place.
fn picture(view: u16) -> u32 {
    let v = underlay::node(view);
    let b = underlay::buffer(v, None, W);
    if b == 0 || rd::<u32>(v as u32 + 8) != 0 { 0 } else { b }
}

/// A block for `bytes` of pixels, NULL when the heap is short.
fn block(bytes: u32) -> *mut u8 {
    if free_bytes() < HEAD + bytes + SPARE { core::ptr::null_mut() } else { heap::alloc(FB, HEAD + bytes, 0x40) }
}

/// A copy of the view's picture, black outside its circle: 0 when it has none or the heap is short.
fn grab(view: u16) -> u32 {
    let b = picture(view);
    let block = if b == 0 { core::ptr::null_mut() } else { block(BYTES) };
    if block.is_null() {
        return 0;
    }
    let (src, dst) = (rd::<u32>(b + 0xC) as *mut u16, unsafe { block.add(HEAD as usize) as *mut u16 });
    // drawn by the GPU too: no stale lines of ours
    sync_psram(src as *mut u8, BYTES);
    for y in 0..W as usize {
        let (row, lo) = (y * W as usize, LO[y] as usize);
        let n = W as usize - 2 * lo;
        unsafe {
            core::ptr::write_bytes(dst.add(row), 0, lo);
            core::ptr::copy_nonoverlapping(src.add(row + lo), dst.add(row + lo), n);
            core::ptr::write_bytes(dst.add(row + lo + n), 0, lo);
        }
    }
    sync_psram(dst as *mut u8, BYTES);
    buf_init(block, W, W, dst as *mut u8);
    block as u32
}

/// A block for a picture cut to its circle, 0 when the heap is short: the screen then slides uncut.
fn blank() -> u32 {
    let block = block(CUT_BYTES);
    if !block.is_null() {
        let pixels = unsafe { block.add(HEAD as usize) };
        stock!(BUF_INIT, fn(*mut u8, u32, u32, u32, u32, u32, *mut u8) -> i32)(
            block, W as u32, W as u32, RGB565_A8, dots::USAGE, CUT_PX as u32, pixels,
        );
    }
    block as u32
}

/// The view's picture into `cut`, for the whole way: the panel is given nothing that is still written, and the edge is
/// the display engine's to blend. False: it has none.
#[inline(never)]
fn fill(cut: u32, view: u16) -> bool {
    let b = picture(view);
    if b == 0 {
        return false;
    }
    let (from, to) = (rd::<u32>(b + BUF_PIXELS), cut + HEAD);
    sync_psram(from as *mut u8, BYTES); // the GPU drew it: no stale lines of ours
    for y in 0..W as usize {
        unsafe { cut_row(&mut *(to as *mut CutRow).add(y), &*(from as *const [u32; W as usize / 2]).add(y), y as i32) };
    }
    sync_psram(to as *mut u8, CUT_BYTES);
    true
}

/// The top side is the view `id`, which has its picture.
fn cut(fx: &mut Fx, id: u16) {
    fx.cut = blank();
    fx.cut_done = u32::from(fx.cut != 0 && fill(fx.cut, id));
}

/// The same as a copy that outlives the view; a square one when that is all there is room for.
fn cut_copy(view: u16) -> u32 {
    let block = blank();
    if block != 0 && fill(block, view) {
        return block;
    }
    if block != 0 {
        unsafe { heap::free(FB, block as *mut u8) };
    }
    grab(view)
}

fn uncut(fx: &mut Fx) {
    fx.cut_done = 0;
    let mut s = Side { block: core::mem::take(&mut fx.cut), ..Side::default() };
    discard(fx, &mut s);
}

/// The composer may still show it: freed by the timer once only our reference is left.
fn discard(fx: &mut Fx, s: &mut Side) {
    let block = core::mem::take(s).block;
    if block != 0 && !heap::locked(|| fx.junk.iter_mut().find(|j| **j == 0).map(|j| *j = block).is_some()) && unseen(block) {
        unsafe { heap::free(FB, block as *mut u8) };
    } // ponytail: 5 at once would need three slides within the composer's queue; the sixth would leak
}

/// The composer has nothing of the copy any more.
fn unseen(block: u32) -> bool {
    rd::<u32>(block + REFS) == 1
}

/// Takes one that can go out of `blocks`: under the heap's lock, for `room` runs on any thread.
fn take<'a>(mut blocks: impl Iterator<Item = &'a mut u32>) -> u32 {
    heap::locked(|| blocks.find(|b| **b != 0 && unseen(**b)).map_or(0, core::mem::take))
}

fn sweep(fx: &mut Fx) {
    loop {
        let block = take(fx.junk.iter_mut());
        if block == 0 {
            return;
        }
        unsafe { heap::free(FB, block as *mut u8) };
    }
}

/// Replaces the stock's three `bl`s of its allocator (0x10147124: heap, type, size, align, two on the stack).
#[unsafe(naked)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wp2_heap() {
    core::arch::naked_asm!(
        "push {{r0-r4, lr}}",
        "mov r0, r2",
        "mov r1, r3",
        "bl {room}",
        "pop {{r0-r4, lr}}",
        "movw r12, #{lo}",
        "movt r12, #{hi}",
        "bx r12",
        room = sym room,
        lo = const HEAP_ALLOC & 0xFFFF,
        hi = const HEAP_ALLOC >> 16,
    )
}

/// Copies go until the heap has a block for `size`: the kept ones, then those of the transition that runs.
extern "C" fn room(size: u32, align: u32) {
    if used(&stub_ram().fx) {
        make_room(size, align);
    }
}

fn used(fx: &Fx) -> bool {
    fx.a.block | fx.b.block | fx.cut | fx.junk.iter().chain(fx.kept.iter().map(|k| &k.block)).fold(0, |n, b| n | b) != 0
}

#[inline(never)]
fn make_room(size: u32, align: u32) {
    let isr: u32;
    unsafe { core::arch::asm!("mrs {}, ipsr", out(reg) isr, options(nomem, nostack)) };
    if isr & 0x1FF != 0 || heap::room(size, align) {
        return;
    }
    let fx = &mut stub_ram().fx;
    let spare = |fx: &mut Fx| {
        let shown = [fx.a.block, fx.b.block];
        loop {
            let block = take(fx.junk.iter_mut().chain(fx.kept.iter_mut().map(|k| &mut k.block)).filter(|b| !shown.contains(b)));
            if block == 0 {
                return false;
            }
            unsafe { heap::free(FB, block as *mut u8) };
            if heap::room(size, align) {
                return true;
            }
        }
    };
    if spare(fx) || rd::<u32>(CURRENT_THREAD) != fx.ui {
        return;
    }
    // the cut first: without it the slide only loses its round edge
    uncut(fx);
    for _ in 0..ROOM_MS / 4 {
        if fx.junk == [0; 5] {
            break;
        }
        stock!(OS_SLEEP, fn(u32) -> i32)(4);
        if spare(fx) {
            return;
        }
    }
    if fx.a.block | fx.b.block == 0 {
        return;
    }
    // the live side alone stays on the panel, and the tick clears up
    let (mut a, mut b) = (fx.a, fx.b);
    fx.x = if a.block != 0 { 0 } else { W as i16 };
    (fx.a.block, fx.b.block, fx.keep_as) = (0, 0, 0);
    if phase(fx) != Phase::Idle {
        enter(fx, Phase::Done);
        frame(fx);
    }
    for s in [&mut a, &mut b] {
        if !fx.kept.iter().any(|k| k.block == s.block) {
            discard(fx, s);
        }
    }
    for _ in 0..ROOM_MS / 4 {
        if spare(fx) || !used(fx) {
            return;
        }
        stock!(OS_SLEEP, fn(u32) -> i32)(4);
    }
}

/// Copies of screens that are no longer below the top one go, and all of them when the heap runs short.
fn prune(fx: &mut Fx) {
    for i in 0..fx.kept.len() {
        if !underlay::below_top(fx.kept[i].view) {
            let mut k = heap::locked(|| core::mem::take(&mut fx.kept[i]));
            discard(fx, &mut k);
        }
    }
}

fn keep(fx: &mut Fx, mut s: Side) {
    prune(fx);
    if free_bytes() < SPARE_KEPT || !underlay::below_top(s.view) {
        return discard(fx, &mut s);
    }
    // the same view's older one, a free place, else the oldest
    let mut old = heap::locked(|| {
        let i = fx.kept.iter().position(|k| k.view == s.view).or(fx.kept.iter().position(|k| k.block == 0)).unwrap_or(0);
        fx.kept[i..].rotate_left(1);
        core::mem::replace(&mut fx.kept[wp2_core::fx::KEEP - 1], s)
    });
    discard(fx, &mut old);
}

/// The kept copy of the screen `view`, as `a`: `room` leaves it.
fn copy_of(fx: &mut Fx, view: u16) -> Option<Side> {
    let now = secs();
    let old = |k: &Side| view == CLOCK_VIEW && now.wrapping_sub(k.made) > FACE_S;
    heap::locked(|| {
        fx.a = fx.kept.iter().find(|k| k.block != 0 && k.view == view && !old(k)).copied()?;
        Some(fx.a)
    })
}

/// Seconds, for ages of less than 18 hours.
fn secs() -> u16 {
    (stock!(SYS_CLOCK_TICK_GET, fn() -> u64)() / 1000) as u16
}

fn timer(fx: &mut Fx) {
    if fx.timer == 0 {
        fx.timer = stock!(LV_TIMER_CREATE, fn(extern "C" fn(*mut u8), u32, *mut c_void) -> *mut u8)(
            tick,
            TICK_MS,
            core::ptr::null_mut(),
        ) as u32;
    }
}

/// Everything of a transition but `zoom` and `speed`, which the caller sets before (`finish` clears them).
fn begin(ram: &mut StubRam, p: Phase, a: Side, b: Side, from: i32, to: i32) {
    let fx = &mut ram.fx;
    (fx.a, fx.b, fx.x, fx.from, fx.to) = (a, b, from as i16, from as i16, to as i16);
    fx.since = now();
    // what the finger let go of moves already, the rest starts with its first frame
    fx.at = if p == Phase::Drag || fx.speed != 0 { fx.since | 1 } else { 0 };
    timer(fx);
    enter(fx, p);
    frame(fx);
}

/// Black outside the panel's circle.
fn round(px: u32) {
    sync_psram(px as *mut u8, BYTES); // the GPU drew it: no stale lines of ours
    for y in 0..W as usize {
        let lo = LO[y] as usize;
        let row = unsafe { (px as *mut u16).add(y * W as usize) };
        unsafe {
            core::ptr::write_bytes(row, 0, lo);
            core::ptr::write_bytes(row.add(W as usize - lo), 0, lo);
        }
    }
    sync_psram(px as *mut u8, BYTES);
}

/// Whatever runs ends now, with the stock's own frame next.
fn finish(ram: &mut StubRam) {
    if phase(&ram.fx) == Phase::Idle {
        return;
    }
    let fx = &mut ram.fx;
    enter(fx, Phase::Idle);
    uncut(fx);
    underlay::settle(&mut ram.swipe_under);
    let (mut a, mut b) = (fx.a, fx.b);
    if fx.keep_as != 0 {
        a.view = fx.keep_as;
        keep(fx, a);
    } else if a.block != 0 && !fx.kept.iter().any(|k| k.block == a.block) {
        discard(fx, &mut a);
    }
    discard(fx, &mut b);
    frame(fx);
    (fx.a, fx.b, fx.wait, fx.painted, fx.keep_as) = (Side::default(), Side::default(), 0, 0, 0);
    (fx.zoom, fx.speed) = (false, 0);
    prune(fx);
}

extern "C" fn tick(_timer: *mut u8) {
    let ram = stub_ram();
    let waited = now().wrapping_sub(ram.fx.since);
    match phase(&ram.fx) {
        Phase::Idle => {
            sweep(&mut ram.fx);
            if ram.fx.junk == [0; 5] {
                stock!(LV_TIMER_DEL, fn(*mut u8) -> ())(ram.fx.timer as *mut u8);
                ram.fx.timer = 0;
            }
        }
        Phase::Done => finish(ram),
        Phase::Wait | Phase::Out if waited > WAIT_MS => finish(ram),
        // no other post may come: the view has drawn itself (the loader's is ready), or a frame was dropped
        Phase::Wait if ram.fx.painted != 0 => frame(&ram.fx),
        Phase::Slide => frame(&ram.fx),
        _ => {}
    }
    underlay::settled(&mut ram.swipe_under);
}

// ---- the view stack

fn jump(old: *const u32, new: *const u32) -> i32 {
    stock!(JUMP, fn(*const u32, *const u32) -> i32)(old, new)
}

/// Replaces `bl 0x101891F8` in the stack's push/replace (0x10189398): r0 the old top entry (or NULL), r1 the new
/// entry, r7 the push flag (1 push, 0 replace the top).
#[unsafe(naked)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wp2_push() {
    core::arch::naked_asm!("mov r2, r7", "b.w {c}", c = sym push_c)
}

extern "C" fn push_c(old: *const u32, new: *const u32, push: u32) -> i32 {
    let ram = stub_ram();
    publish(&mut ram.fx); // only a firmware with this hook has the post's too
    ram.fx.ui = rd(CURRENT_THREAD);
    finish(ram);
    let ((from, plain), (to, _)) = (entry(old), entry(new));
    // the owner's doing: a tap, or the button's app list and app; not a call, an alarm or a message
    let asked = rd::<u32>(INDEV_ACT) != 0 || matches!(to, LIST_VIEW | LOADER_VIEW);
    let on_top = focused();
    if from == CLOCK_VIEW {
        ram.fx.face_free = free_bytes();
    }
    let block = if push == 1 && asked && ordinary(to) && from != to { grab(on_top) } else { 0 };
    ram.open_ready = 0;
    // `room` may take it while the stock makes the view
    ram.fx.a = Side { block, made: secs(), ..Side::default() };
    let res = jump(old, new);
    let mut a = core::mem::take(&mut ram.fx.a);
    if a.block == 0 {
        return res;
    }
    if res != 0 {
        discard(&mut ram.fx, &mut a);
        timer(&mut ram.fx);
        return res;
    }
    ram.fx.wait = to;
    ram.fx.keep_as = if on_top == from && (plain && ordinary(from) || from == CLOCK_VIEW) { from } else { 0 };
    ram.fx.zoom = to == LIST_VIEW;
    if !ram.fx.zoom {
        ram.fx.cut = blank(); // filled once the view has drawn itself
    }
    ram.opens = ram.opens.wrapping_add(1);
    begin(ram, Phase::Wait, a, Side { view: to, ..Side::default() }, W, 0);
    0
}

/// Replaces `bl 0x101891F8` in the stack's pop (0x1018981E) and reset (0x101895DC): r0 the old top entry, r1 the new.
pub extern "C" fn wp2_pop(old: *const u32, new: *const u32) -> i32 {
    let ram = stub_ram();
    let ((id, plain), (to, _)) = (entry(old), entry(new));
    // of an app with pages (Activity) the one that shows; the face's own stay as they are
    let from = if plain || !ordinary(id) { id } else { focused() };
    if !matches!(phase(&ram.fx), Phase::Slide | Phase::Out) || ram.fx.b.view != from || ram.fx.to == 0 {
        finish(ram);
        // a view that is off its place was moved out already (a loader from before this)
        if !ordinary(id) || !ordinary(from) || to == 0 || from == to || focused() != from || rd::<u32>(underlay::node(from) as u32 + 8) != 0 {
            return jump(old, new);
        }
        // the face takes all it had: the copies of what was over it go, and one more has to fit beside it
        if to == CLOCK_VIEW {
            let short = ram.fx.face_free != 0 && ram.fx.face_free < HEAD + BYTES + SPARE_FACE;
            for i in 0..ram.fx.kept.len() {
                if short || ram.fx.kept[i].view != to {
                    let mut k = heap::locked(|| core::mem::take(&mut ram.fx.kept[i]));
                    discard(&mut ram.fx, &mut k);
                }
            }
            sweep(&mut ram.fx);
            if short {
                return jump(old, new);
            }
        }
        let b = Side { view: from, ..Side::default() };
        ram.fx.zoom = from == LIST_VIEW;
        if let Some(a) = copy_of(&mut ram.fx, to) {
            if !ram.fx.zoom {
                cut(&mut ram.fx, from);
            }
            begin(ram, Phase::Slide, a, b, 0, W);
        } else {
            // `room` may take it
            ram.fx.b = Side { block: if ram.fx.zoom { grab(from) } else { cut_copy(from) }, ..Side::default() };
            let res = jump(old, new);
            let b = core::mem::take(&mut ram.fx.b);
            if b.block != 0 {
                let id = rd::<u16>(JUMP_TO);
                ram.fx.wait = id;
                begin(ram, Phase::Wait, Side { view: id, ..Side::default() }, b, 0, W);
            }
            return res;
        }
    }
    // the slide goes on by itself, this thread only waits for its end: the view must live until then
    for _ in 0..(MAX_MS.max(ram.open_ms.into()) + 150) / 8 {
        if phase(&ram.fx) != Phase::Slide {
            break;
        }
        stock!(OS_SLEEP, fn(u32) -> i32)(8);
    }
    if phase(&ram.fx) == Phase::Slide {
        // the panel is off: no frames
        finish(ram);
    }
    if phase(&ram.fx) == Phase::Out {
        uncut(&mut ram.fx); // its place is the new view's
    }
    let res = jump(old, new);
    if phase(&ram.fx) == Phase::Out {
        ram.fx.since = now();
        ram.fx.wait = rd::<u16>(JUMP_TO);
    }
    res
}

// ---- the stock's boxes

/// Replaces the presenter of the view the stock shows its boxes in (62): (view, its data, message, the message's data).
/// The stock makes the view for the first box and deletes it with the last; a box after a box is drawn into it.
pub extern "C" fn wp2_box(id: u32, data: *mut c_void, msg: u32, arg: *mut c_void) -> i32 {
    let ram = stub_ram();
    match msg {
        LAYOUT => box_in(ram),
        DELETE => box_out(ram),
        _ => {}
    }
    stock!(BOX_PRESENTER, fn(u32, *mut c_void, u32, *mut c_void) -> i32)(id, data, msg, arg)
}

/// The view under the box, if its picture fills the panel.
fn under_box() -> Option<Side> {
    let mut v: u32 = rd(VIEWS);
    while v != 0 {
        let id: u16 = rd(rd::<u32>(v + 4) + 0x10);
        // not hidden, at its place
        if id != NOTIFY_VIEW && rd::<u8>(v + 0x10) & 1 == 0 && rd::<u32>(v + 8) == 0 {
            let s = Side { view: id, ..Side::default() };
            return (live(s) != 0).then_some(s);
        }
        v = rd(v);
    }
    None
}

fn box_in(ram: &mut StubRam) {
    finish(ram);
    ram.fx.boxed = false;
    let ids: [u16; 2] = rd(BOX_IDS);
    if ids.iter().any(|id| STILL_BOXES.contains(id)) {
        return;
    }
    if let Some(a) = under_box() {
        (ram.fx.boxed, ram.fx.zoom, ram.fx.wait) = (true, true, NOTIFY_VIEW);
        begin(ram, Phase::Wait, a, Side { view: NOTIFY_VIEW, ..Side::default() }, W, 0);
    }
}

fn box_out(ram: &mut StubRam) {
    finish(ram);
    if !core::mem::take(&mut ram.fx.boxed) {
        return;
    }
    let Some(a) = under_box() else { return };
    let block = grab(NOTIFY_VIEW);
    if block != 0 {
        round(rd(live(a) + 0xC)); // it comes out small: the panel shows its corners
        (ram.fx.zoom, ram.fx.wait) = (true, NOTIFY_VIEW);
        begin(ram, Phase::Slide, a, Side { block, ..Side::default() }, 0, W);
    }
}

// ---- the finger

extern "C" fn drag(view: u32, x: i32) -> bool {
    let ram = stub_ram();
    let view = view as u16;
    if phase(&ram.fx) != Phase::Drag {
        finish(ram);
        if underlay::stack_top() != view || !underlay::alive(view) {
            return false;
        }
        let below = underlay::stack_below();
        let a = match copy_of(&mut ram.fx, below) {
            Some(k) => k,
            None => {
                underlay::open(&mut ram.swipe_under, view);
                Side { view: ram.swipe_under.view, ..Side::default() }
            }
        };
        ram.fx.zoom = false;
        cut(&mut ram.fx, view);
        begin(ram, Phase::Drag, a, Side { view, ..Side::default() }, 0, 0);
    }
    let fx = &mut ram.fx;
    let x = (x.clamp(0, W) & !1) as i16;
    if x != fx.to {
        let t = now();
        fx.speed = finger(fx.speed.into(), i32::from(x - fx.to), t.wrapping_sub(fx.at)) as i16;
        (fx.to, fx.at) = (x, t);
    }
    frame(fx);
    true
}

extern "C" fn release(out: bool) {
    let ram = stub_ram();
    if !matches!(phase(&ram.fx), Phase::Drag | Phase::Out) {
        return;
    }
    let x = i32::from(ram.fx.x);
    let (a, b) = (ram.fx.a, ram.fx.b);
    // it goes on as the finger went; out never starts back
    let rests = phase(&ram.fx) == Phase::Out || now().wrapping_sub(ram.fx.at) > REST_MS;
    ram.fx.speed = if rests { 0 } else { ram.fx.speed.max(if out { 0 } else { i16::MIN }) };
    begin(ram, Phase::Slide, a, b, x, if out { W } else { 0 });
}
