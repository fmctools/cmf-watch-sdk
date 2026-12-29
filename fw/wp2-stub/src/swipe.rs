//! Cinder's interactive back swipe (header version 8, `gesture`; docs/recon.md "Cinder: interactive back swipe").
//! `wp2apps firmware` points the literal the stock registers its gesture callbacks with (`0x10189144`, the stock
//! table `0x101FD85C`) at `GESTURE`. A right drag that starts at the left edge, in a stock view the back key pops, is
//! ours: the view follows the finger over the screen before it (fx.rs); let go past a third of the width, or flicked,
//! it slides out and gets the stock back key, else it slides back. Every other gesture goes to the stock callbacks,
//! which keep the face, cards and control centre as they are.
//!
//! What they move (the quick settings, the messages, the face's pages) goes on from the finger's speed on the same
//! spring as our own back (`path`).
//!
//! The stock calls `scroll` at every other touch report only (28 a second), so a timer reads the finger itself.

use core::ffi::c_void;
use core::mem::transmute;
use wp2_core::fx::{self as math, Phase, MAX_MS, REST_MS, W};
use wp2_core::layout::{stub_ram, StubRam};
use wp2_core::stock::{LV_TIMER_CREATE, LV_TIMER_DEL, SYS_CLOCK_TICK_GET};
use wp2_core::swipe::goes_out;
use wp2_core::view_swipe::{offset, speed, State, EDGE, TICK_MS, WAIT_TICKS};

use crate::fx;

#[repr(C)]
pub struct Gesture {
    pub begin: extern "C" fn(*mut u8) -> i32,
    pub scroll: extern "C" fn(*mut u8),
    pub end: extern "C" fn(*mut u8),
    /// header version 27: the path of the animation `end` starts, in place of the stock's sine (the literal 0x10189008)
    pub path: unsafe extern "C" fn(),
}

pub static GESTURE: Gesture = Gesture { begin, scroll, end, path };

// the stock gesture.c callbacks (Actions SDK framework/display/ui_service/gesture.c)
const STOCK_BEGIN: usize = 0x1018_900D;
const STOCK_SCROLL: usize = 0x101D_7D01;
const STOCK_END: usize = 0x1018_8E69;
// view manager
const FOCUSED: usize = 0x1018_C045;
const DRAGGABLE: usize = 0x1018_C699; // (dir, *towards_screen) -> view id or 0
const STACK_DEPTH: usize = 0x1018_949D;
const STACK_TOP: usize = 0x1018_94A9;
// msg_manager_send_async_msg("ui_service", &app_msg)
const SEND_ASYNC: usize = 0x1014_64B5;
const UI_SERVICE: usize = 0x1024_D3DB;
const MSG_KEY_INPUT: u8 = 7;
const KEY_BACK: u32 = 0xFFFF_0071; // KEY_GESTURE_RIGHT as the launcher sees it (docs/recon.md "Back navigation")

// input_dev_t of the pointer (docs/recon.md): runtime scroll_dir, view ids, act_point
const DIR: usize = 0x21;
const PRE_VIEW: usize = 0x24;
const CURRENT_VIEW: usize = 0x26;
const LAST_VIEW: usize = 0x28;
const VIEW: usize = 0x2A;
const RELATED_VIEW: usize = 0x2C;
const ACT_X: usize = 0x30;
const ACT_Y: usize = 0x32;
const SCROLL_START_X: usize = 0x3C;
const LAST_SCROLL_OFF: usize = 0x48;
const DROP_RIGHT: i8 = 4;

const CLOCK_VIEW: u16 = 0x10;
const NOTIFY_VIEW: u16 = 0x3E;
const LOADER_VIEW: u16 = 0xF0;

macro_rules! stock {
    ($addr:expr, fn($($t:ty),*) -> $r:ty) => {
        unsafe { transmute::<usize, extern "C" fn($($t),*) -> $r>($addr as usize) }
    };
}

fn rd16(dev: *mut u8, at: usize) -> i16 {
    unsafe { (dev.add(at) as *const i16).read_unaligned() }
}

fn wr16(dev: *mut u8, at: usize, v: u16) {
    unsafe { (dev.add(at) as *mut u16).write_unaligned(v) }
}

/// a view the stock back key pops: on top of a stack of two or more, not the face's pages (the launcher leaves
/// 100..105 alone), the notifications or the loader's own views (the loader handles its back swipe itself)
fn back_view(view: u16) -> bool {
    view != 0
        && !(100..=105).contains(&view)
        && !matches!(view, CLOCK_VIEW | NOTIFY_VIEW | LOADER_VIEW)
        && view < 0xF8 // the loader's app pages
        && stock!(STACK_DEPTH, fn() -> i32)() >= 2
        && stock!(STACK_TOP, fn() -> u32)() as u16 == view
        && stock!(DRAGGABLE, fn(u32, *mut u8) -> i32)(DROP_RIGHT as u32, core::ptr::null_mut()) == 0
}

extern "C" fn begin(dev: *mut u8) -> i32 {
    let ram = stub_ram();
    let dir = unsafe { *(dev.add(DIR) as *const i8) };
    let x = rd16(dev, ACT_X) as i32;
    if dir == DROP_RIGHT && x < EDGE && State::from(ram.swipe_state) == State::Idle && fx::idle() {
        let view = stock!(FOCUSED, fn() -> u32)() as u16;
        if back_view(view) && timer(ram) && (fx::API.drag)(view as u32, 0) {
            ram.swipe_view = view;
            ram.swipe_dev = dev as u32;
            ram.swipe_start = x as i16;
            ram.swipe_x = 0;
            ram.swipe_speed = 0;
            ram.swipe_at = now();
            ram.swipe_state = State::Drag as u8;
            // the runtime as the stock's drop branch leaves it: this view alone, at its place
            for at in [PRE_VIEW, LAST_VIEW, RELATED_VIEW, LAST_SCROLL_OFF] {
                wr16(dev, at, 0);
            }
            wr16(dev, VIEW, view);
            wr16(dev, CURRENT_VIEW, view);
            wr16(dev, SCROLL_START_X, x as u16);
            return 0;
        }
    }
    if State::from(ram.swipe_state) == State::Idle {
        (ram.swipe_x, ram.swipe_speed, ram.swipe_at) = (along(dev), 0, now());
    }
    stock!(STOCK_BEGIN, fn(*mut u8) -> i32)(dev)
}

/// The finger on the axis of the stock's gesture: 1, 2 = down and up.
fn along(dev: *mut u8) -> i16 {
    rd16(dev, if unsafe { *(dev.add(DIR) as *const i8) } <= 2 { ACT_Y } else { ACT_X })
}

/// The stock's animation of a view that was let go.
#[repr(C)]
struct Anim {
    _0: [u32; 4],
    elapsed: u16,
    _12: u16,
    start: [i16; 2],
    stop: [i16; 2],
    duration: u16,
}

/// The stock asks its path (r0: the time, 0..=1024) at 0x1018EB3A, r4 is the animation there. Any thread that posts.
#[unsafe(naked)]
unsafe extern "C" fn path() {
    core::arch::naked_asm!("mov r0, r4", "b.w {c}", c = sym path_c)
}

extern "C" fn path_c(anim: &mut Anim) -> i32 {
    anim.duration = MAX_MS as u16; // the spring says when it is over
    let [x, y] = [0, 1].map(|i| i32::from(anim.stop[i]) - i32::from(anim.start[i]));
    math::path(if x.abs() > y.abs() { x } else { y }, stub_ram().swipe_speed.into(), anim.elapsed.into())
}

fn now() -> u32 {
    stock!(SYS_CLOCK_TICK_GET, fn() -> u64)() as u32
}

fn timer(ram: &mut StubRam) -> bool {
    if ram.swipe_timer == 0 {
        ram.swipe_timer = stock!(LV_TIMER_CREATE, fn(extern "C" fn(*mut u8), u32, *mut c_void) -> *mut u8)(
            tick,
            TICK_MS,
            core::ptr::null_mut(),
        ) as u32;
    }
    ram.swipe_timer != 0
}

fn follow(ram: &mut StubRam, finger: i32) {
    let x = offset(ram.swipe_start as i32, finger);
    let t = now();
    ram.swipe_speed = speed(ram.swipe_speed.into(), x - ram.swipe_x as i32, t.wrapping_sub(ram.swipe_at)) as i16;
    (ram.swipe_x, ram.swipe_at) = (x as i16, t);
    (fx::API.drag)(ram.swipe_view as u32, x);
}

extern "C" fn scroll(dev: *mut u8) {
    if State::from(stub_ram().swipe_state) != State::Drag {
        stock!(STOCK_SCROLL, fn(*mut u8) -> ())(dev);
        if State::from(stub_ram().swipe_state) == State::Idle {
            let (ram, at, t) = (stub_ram(), along(dev), now());
            ram.swipe_speed = math::finger(ram.swipe_speed.into(), i32::from(at - ram.swipe_x), t.wrapping_sub(ram.swipe_at)) as i16;
            (ram.swipe_x, ram.swipe_at) = (at, t);
        }
        crate::dots::prepare();
    }
}

extern "C" fn end(dev: *mut u8) {
    let ram = stub_ram();
    if State::from(ram.swipe_state) != State::Drag {
        if now().wrapping_sub(ram.swipe_at) > REST_MS {
            ram.swipe_speed = 0;
        }
        return stock!(STOCK_END, fn(*mut u8) -> ())(dev);
    }
    let out = goes_out(ram.swipe_x.into(), ram.swipe_speed.into(), W);
    ram.swipe_state = if out { State::Out } else { State::Idle } as u8;
    (fx::API.release)(out);
}

extern "C" fn tick(_timer: *mut u8) {
    let ram = stub_ram();
    let state = State::from(ram.swipe_state);
    let phase = Phase::from(ram.fx.phase);
    match state {
        // a popup, a call or the button took the screen: the finger has nothing to move any more
        State::Drag if phase != Phase::Drag => ram.swipe_state = State::Idle as u8,
        State::Drag => follow(ram, rd16(ram.swipe_dev as *mut u8, ACT_X).into()),
        State::Out if phase == Phase::Out => {
            ram.swipe_state = State::Wait as u8;
            ram.swipe_wait = 0;
            ram.swipe_backs = ram.swipe_backs.wrapping_add(1);
            back_key();
        }
        State::Out if phase != Phase::Slide => ram.swipe_state = State::Idle as u8,
        State::Wait => {
            ram.swipe_wait += 1;
            if stock!(FOCUSED, fn() -> u32)() as u16 != ram.swipe_view {
                ram.swipe_state = State::Idle as u8; // popped
            } else if ram.swipe_wait >= WAIT_TICKS {
                ram.swipe_state = State::Idle as u8; // the view kept the key: bring it back
                (fx::API.release)(false);
            }
        }
        State::Out => {}
        State::Idle => {
            stock!(LV_TIMER_DEL, fn(*mut u8) -> ())(ram.swipe_timer as *mut u8);
            ram.swipe_timer = 0;
        }
    }
}

/// the stock back key, as a right swipe sends it: the view's key handler first, then the launcher's pop
fn back_key() {
    // struct app_msg { u16 sender; u8 type; u8 cmd; u8 reserve; u8 pad[3]; u32 value; callback; sync_sem }
    let mut msg = [0u32; 5];
    msg[0] = (MSG_KEY_INPUT as u32) << 16;
    msg[2] = KEY_BACK;
    stock!(SEND_ASYNC, fn(usize, *mut u32) -> i32)(UI_SERVICE, msg.as_mut_ptr());
}
