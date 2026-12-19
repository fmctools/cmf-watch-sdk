//! One app-thread lease at a time. Only the UI thread changes the image source.
#[cfg(not(feature = "wp3"))]
use crate::plat::stock::VIEW_POST_MESSAGE;
use crate::plat::{heap, stock::OS_SLEEP};
use crate::{app, lv, ui};
use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering};
use wp2_core::gfx;

const OFF: u8 = 0;
const READY: u8 = 1;
const LEASED: u8 = 2;
const QUEUED: u8 = 3;

const UNSUPPORTED: i32 = -95;
const PAUSED: i32 = -3;
const AGAIN: i32 = -11;
const BUSY: i32 = -16;
const INVALID: i32 = -22;

static STATE: AtomicU8 = AtomicU8::new(OFF);
static BACK: AtomicU32 = AtomicU32::new(0);
static REQUEST: AtomicU32 = AtomicU32::new(0);
static SUSPENDED: AtomicBool = AtomicBool::new(false);
// the shell's view got the focus back: the stock resumed LVGL's refresh, the next tick pauses it again
static REPAUSE: AtomicBool = AtomicBool::new(false);

pub fn refocus() {
    REPAUSE.store(ui::shell() && active(), Ordering::Relaxed);
}

// The stock view dispatcher forwards messages with bit 7 set to the view callback.
#[cfg(not(feature = "wp3"))]
pub const FRAME_READY_MSG: u32 = 0xFA;
#[cfg(not(feature = "wp3"))]
static VIEW_ID: AtomicU32 = AtomicU32::new(0);
#[cfg(not(feature = "wp3"))]
static FRAME_MESSAGE_PENDING: AtomicBool = AtomicBool::new(false);

#[cfg(not(feature = "wp3"))]
pub fn set_view(view_id: u32) {
    VIEW_ID.store(view_id, Ordering::Relaxed);
}

#[cfg(not(feature = "wp3"))]
pub fn view() -> u32 {
    VIEW_ID.load(Ordering::Relaxed)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Open,
    Acquire,
    TryAcquire,
    Present,
    Discard,
}

pub fn command(buf: &[u8]) -> Option<Command> {
    match buf {
        [0x1c, 8, 0, 0, cmd, 1, 0, 0, 0, 0, 0, 0] => match cmd {
            0 => Some(Command::Open),
            1 => Some(Command::Acquire),
            2 => Some(Command::TryAcquire),
            3 => Some(Command::Present),
            4 => Some(Command::Discard),
            _ => None,
        },
        _ => None,
    }
}

pub fn active() -> bool {
    STATE.load(Ordering::Acquire) != OFF
}

pub fn set_suspended(suspended: bool) {
    SUSPENDED.store(suspended, Ordering::Release);
    if active() {
        // The UI timer may stop as soon as the screen goes dark.
        app::display_pause_changed();
    }
}

pub fn suspended() -> bool {
    SUSPENDED.load(Ordering::Acquire)
}

pub fn can_open() -> Result<(), i32> {
    if cfg!(feature = "wp3") {
        Err(UNSUPPORTED)
    } else if suspended() || app::event_paused() {
        Err(PAUSED)
    } else {
        Ok(())
    }
}

/// UI thread: allocation and cleanup are serialized with view deletion.
pub fn open(request: u32) -> i32 {
    if let Err(code) = can_open() {
        return code;
    }
    if !lv::root().is_null() {
        return BUSY;
    }
    if active() {
        return if owns_request(request) { 0 } else { BUSY };
    }
    #[cfg(not(feature = "wp3"))]
    if ui::shell() {
        if !surface::usable() {
            return wp2_core::layout::E_NOMEM;
        }
        surface::lvgl(false);
        REQUEST.store(request, Ordering::Relaxed);
        BACK.store(0, Ordering::Relaxed);
        STATE.store(READY, Ordering::Release);
        return 0;
    }
    let back = heap::alloc(heap::FB, ui::FB_BYTES, 0x40);
    if back.is_null() {
        return wp2_core::layout::E_NOMEM;
    }
    unsafe { back.write_bytes(0, ui::FB_BYTES as usize) };
    ui::PENDING.store(gfx::EMPTY, Ordering::Relaxed);
    ui::PUBLISHED.store(gfx::EMPTY, Ordering::Relaxed);
    REQUEST.store(request, Ordering::Relaxed);
    BACK.store(back as u32, Ordering::Relaxed);
    STATE.store(READY, Ordering::Release);
    0
}

fn owns_request(request: u32) -> bool {
    active() && REQUEST.load(Ordering::Relaxed) == request
}

/// App thread. Only the record that opened the display can change its lease.
pub fn app_call(cmd: Command, request: u32) -> i32 {
    if !owns_request(request) {
        return INVALID;
    }
    match cmd {
        Command::Acquire | Command::TryAcquire => match acquire(cmd == Command::Acquire) {
            // WP2 PSRAM addresses are positive as i32. Leave the input record read-only.
            Ok(address) => address as i32,
            Err(code) => code,
        },
        Command::Present => {
            if app::event_paused() {
                return PAUSED;
            }
            // Publish all CPU writes before the UI thread synchronizes PSRAM.
            if STATE
                .compare_exchange(LEASED, QUEUED, Ordering::Release, Ordering::Relaxed)
                .is_ok()
            {
                #[cfg(not(feature = "wp3"))]
                post_frame_message();
                0
            } else {
                INVALID
            }
        }
        Command::Discard => {
            let _ = STATE.compare_exchange(LEASED, READY, Ordering::Release, Ordering::Relaxed);
            0
        }
        Command::Open => INVALID,
    }
}

#[cfg(not(feature = "wp3"))]
fn post_frame_message() {
    // Keep at most one wakeup queued per view, even if the timer handles the frame first.
    if !FRAME_MESSAGE_PENDING.swap(true, Ordering::Relaxed) {
        let view = VIEW_ID.load(Ordering::Relaxed);
        // Safe from the app thread under a forced stop: the stock send (0x101464B4) raises the caller to priority -1
        // for the whole post and takes a queue slot with K_NO_WAIT, so ui_service cannot run stop_app mid-call.
        let result =
            stock!(VIEW_POST_MESSAGE, fn(u32, u32, u32, u32) -> i32)(view, FRAME_READY_MSG, 0, 0);
        if result != 0 {
            // The UI timer still services the queued frame. A later present can try to post again.
            FRAME_MESSAGE_PENDING.store(false, Ordering::Relaxed);
        }
    }
}

#[cfg(not(feature = "wp3"))]
pub fn on_frame_message() {
    if FRAME_MESSAGE_PENDING.swap(false, Ordering::Relaxed) {
        app::pause_tick();
        tick();
    }
}

fn acquire(wait: bool) -> Result<u32, i32> {
    loop {
        if app::event_paused() {
            return Err(PAUSED);
        }
        match STATE.compare_exchange(READY, LEASED, Ordering::Acquire, Ordering::Relaxed) {
            #[cfg(not(feature = "wp3"))]
            Ok(_) if ui::shell() => match surface::back() {
                Some(px) => {
                    BACK.store(px, Ordering::Relaxed);
                    return Ok(px);
                }
                None => {
                    STATE.store(READY, Ordering::Release);
                    return Err(AGAIN);
                }
            },
            Ok(_) => return Ok(BACK.load(Ordering::Relaxed)),
            Err(QUEUED) if wait => stock!(OS_SLEEP, fn(u32))(5),
            Err(QUEUED) => return Err(AGAIN),
            Err(LEASED) => return Err(BUSY),
            Err(_) => return Err(INVALID),
        }
    }
}

/// UI thread: the old source becomes writable after it has been detached and fenced.
pub fn tick() {
    #[cfg(not(feature = "wp3"))]
    {
        if REPAUSE.swap(false, Ordering::Relaxed) && active() {
            surface::lvgl(false);
        }
        if STATE.load(Ordering::Acquire) != QUEUED || app::event_paused() || suspended() {
            return;
        }
        let back = BACK.load(Ordering::Relaxed) as *mut u8;
        if ui::shell() {
            surface::post(back);
            STATE.store(READY, Ordering::Release);
            return;
        }
        ui::swap_frame(back, |old| {
            BACK.store(old as u32, Ordering::Relaxed);
            STATE.store(READY, Ordering::Release);
        });
    }
}

/// UI thread, after aborting the app. The back buffer is detached or was never
/// shown, including when a queued frame is discarded during teardown.
pub fn stop() {
    STATE.store(OFF, Ordering::Release);
    let back = BACK.swap(0, Ordering::Relaxed);
    #[cfg(not(feature = "wp3"))]
    if ui::shell() {
        surface::lvgl(true); // the menu shows again; the surface's buffers are the view's
        return;
    }
    if back != 0 {
        unsafe { heap::free(heap::FB, back as *mut u8) };
    }
}

/// The figOS shell draws into its view's own surface, the two frames the stock posts to the panel, instead of an
/// image LVGL copies there: 848 KB less PSRAM and one full-frame copy less per frame (docs/recon.md "figOS firmware,
/// stage 4"). LVGL stops refreshing the view meanwhile. UI thread, but `back` (app thread) only reads.
#[cfg(not(feature = "wp3"))]
pub mod surface {
    use crate::plat::stock::{SURFACE_BEGIN_DRAW, SURFACE_BEGIN_FRAME, SURFACE_END_DRAW, SURFACE_END_FRAME,
                             VIEW_PAUSE_DRAW, VIEW_RESUME_DRAW};
    use crate::ui::{SURFACE, VIEW_CTX};
    use core::sync::atomic::Ordering;

    fn at<T: Copy>(off: u32) -> T {
        unsafe { ((SURFACE.load(Ordering::Relaxed) + off) as *const T).read_volatile() }
    }

    pub fn usable() -> bool {
        SURFACE.load(Ordering::Relaxed) != 0 && at::<u8>(0x18) == 2 && at::<u16>(0) == 466 && at::<u16>(2) == 466
    }

    pub fn lvgl(on: bool) {
        let view = VIEW_CTX.load(Ordering::Relaxed);
        if on {
            stock!(VIEW_RESUME_DRAW, fn(u32, bool))(view, true);
        } else {
            stock!(VIEW_PAUSE_DRAW, fn(u32))(view);
        }
    }

    /// App thread: the pixels of the buffer the next post draws into, once the panel no longer scans it (the stock
    /// begin_draw waits the same way); None while the stock holds the surface without two buffers
    pub fn back() -> Option<u32> {
        for _ in 0..200 {
            if !usable() {
                return None;
            }
            if at::<u32>(0x38) < 2 {
                let buf: u32 = at(0x10 + 4 * u32::from(at::<u8>(0x19) & 1));
                return (buf != 0).then(|| unsafe { ((buf + 0x0C) as *const u32).read_volatile() });
            }
            stock!(crate::plat::stock::OS_SLEEP, fn(u32))(1);
        }
        None
    }

    /// UI thread: posts the frame drawn at `px` whole. The dirty box is emptied first, so the stock copies nothing
    /// into the back buffer (the shell copies its own damage, board.c)
    pub fn post(px: *mut u8) {
        let s = SURFACE.load(Ordering::Relaxed);
        crate::plat::load::sync_psram(px, crate::ui::FB_BYTES);
        unsafe { ((s + 8) as *mut [i16; 4]).write_volatile([466, 466, 0, 0]) };
        if stock!(SURFACE_BEGIN_FRAME, fn(u32) -> i32)(s) != 0 {
            return;
        }
        let mut buf = 0u32;
        if stock!(SURFACE_BEGIN_DRAW, fn(u32, u32, *mut u32) -> i32)(s, 3, &mut buf) == 0 {
            // ponytail: a buffer other than the app's (LVGL refreshed in between) is posted anyway; the app repaints
            // on RESUME
            let area: [i16; 4] = [0, 0, 465, 465];
            stock!(SURFACE_END_DRAW, fn(u32, *const [i16; 4]) -> i32)(s, &area);
        }
        stock!(SURFACE_END_FRAME, fn(u32) -> i32)(s);
    }
}
