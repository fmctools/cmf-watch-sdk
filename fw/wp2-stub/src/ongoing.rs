//! Ongoing activities (stub 46, docs/abi-1.4.md "Ongoing activity"): the chip at 6 o'clock on the watch face for what an
//! app left running, as figOS's: its icon in a ring that runs out (wp2_core::ongoing). The loader sets one through
//! `StubRam.ongoing`; the app and the loader are gone while it shows. Stock LVGL objects on the face's own screen, so
//! the chip moves with the pages and a tap on it is LVGL's. Everything here runs on ui_service.

use core::ffi::c_void;
use core::mem::transmute;
use core::ptr::null_mut;
use core::sync::atomic::Ordering;
use wp2_core::accent::STOCK;
use wp2_core::layout::{stub_ram, StubRam, LAUNCH_BACK, NO_FACE};
use wp2_core::ongoing::{draw, List, Ring, SIDE};
use wp2_core::stock::*;

use crate::applist::{image_block, small_icon, ImgDsc, HEAD, SMALL};
use crate::shade::animate;
use crate::stock::{alloc, free, sync_psram, OPEN_VIEW};

type Obj = *mut u8;

const LOADER_VIEW: u32 = 0xF0;
const OBJ_GET_CHILD: u32 = 0x1012_C3DD;
const VIMG_CREATE: u32 = 0x1005_A015;
const VIMG_SET_SRC: u32 = 0x1005_A02D;
const VIMG_SET_ZOOM: u32 = 0x1005_A2D1; // 256 = as it is, about the middle

const CLICKABLE: u32 = 2;
const SCROLLABLE: u32 = 1 << 4;
const SHORT_CLICKED: u32 = 4;
const DELETE: u32 = 33;
const CENTER: u32 = 9;
const PAD_TOP: u32 = 0x10;
const PAD_RIGHT: u32 = 0x13;
const BORDER_WIDTH: u32 = 0x32;

/// figOS's chip: a 36 px icon in a ring 50 px across, its middle 195 px under the panel's. The black disc under it keeps
/// it off the face, a tap up to 40 px away is its own.
const TOUCH: i32 = 80;
const ICON: i32 = 36;
const DOWN: i32 = 195;
const TRACK: u16 = 0x39E7; // the ring's part that is gone
const IDLE_MS: u32 = 1000;
/// `scale` and shade::animate: the chip grows out of its middle and goes back into it
const FULL: i32 = 256;
const GOES_MS: u32 = 300;

macro_rules! stock {
    ($addr:expr, fn($($t:ty),*) -> $r:ty) => {
        unsafe { transmute::<usize, extern "C" fn($($t),*) -> $r>($addr as usize) }
    };
}

/// `StubRam.ongoing_state`, in ResFbHeap from the first activity to the end of the last.
struct State {
    list: List,
    timer: *mut u8,
    /// on the face's screen, null = not there
    root: Obj,
    ring: Obj,
    img: Obj,
    /// the ring's pictures (wp2_core::ongoing::draw), `turn` shows with the arc `at`. The GPU reads a frame's pixels
    /// later, so the next look goes to the other one
    rings: [(*mut u8, *const ImgDsc); 2],
    turn: usize,
    at: (u16, u32),
    /// the last activity is over and its chip shrinks
    leaving: bool,
    /// whose chip was there already: it does not grow again when the face is laid out anew
    seen: u8,
    /// the shown app's icon and its slot; it outlives `root` (another object made on the screen has it made again)
    icon: *mut u8,
    dsc: *const ImgDsc,
    slot: u8,
}

fn state(ram: &StubRam) -> Option<&'static mut State> {
    unsafe { (ram.ongoing_state as *mut State).as_mut() }
}

/// `StubRam.ongoing`: the app in `slot` has `left` of `total` to go (wp2_core::ongoing::Ring), total 0 = nothing.
pub extern "C" fn wp2_ongoing(slot: u8, total: u32, left: u32, kind: u32) -> i32 {
    let ram = stub_ram();
    ram.ongoing_gone.fetch_and(!(1 << slot), Ordering::AcqRel); // the slot's last app
    if state(ram).is_none() {
        if total == 0 {
            return 0;
        }
        let timer = stock!(LV_TIMER_CREATE, fn(extern "C" fn(*mut u8), u32, *mut c_void) -> *mut u8)(tick, IDLE_MS, null_mut());
        if timer.is_null() {
            return wp2_core::layout::E_NOMEM;
        }
        let s = alloc(size_of::<State>() as u32) as *mut State;
        if s.is_null() {
            stock!(LV_TIMER_DEL, fn(*mut u8) -> ())(timer);
            return wp2_core::layout::E_NOMEM;
        }
        unsafe {
            s.write(State {
                list: List::default(),
                timer,
                root: null_mut(),
                ring: null_mut(),
                img: null_mut(),
                rings: [(null_mut(), core::ptr::null()); 2],
                turn: 0,
                at: (0, 0),
                leaving: false,
                seen: NO_FACE,
                icon: null_mut(),
                dsc: core::ptr::null(),
                slot: NO_FACE,
            })
        };
        ram.ongoing_state = s as u32;
    }
    if let Some(s) = state(ram) {
        s.list.set(slot, (total != 0).then_some(Ring { total, left, kind: kind as u8 }), crate::alarm::clock());
        if total == 0 && s.seen == slot {
            s.seen = NO_FACE;
        }
    }
    update();
    0
}

extern "C" fn tick(_timer: *mut u8) {
    update();
}

/// The face is laid out: `data` is the view's, its display first.
pub fn laid_out(data: *mut c_void) {
    let screen = stock!(LV_DISP_GET_SCR_ACT, fn(Obj) -> Obj)(unsafe { *(data as *const Obj) });
    stub_ram().ongoing_screen = screen as u32;
    update();
}

/// The face goes, before it does.
pub fn leave() {
    let ram = stub_ram();
    ram.ongoing_screen = 0;
    if let Some(s) = state(ram) {
        s.hide();
    }
}

/// The chip as it has to be now.
pub fn update() {
    let ram = stub_ram();
    let Some(s) = state(ram) else { return };
    let now = crate::alarm::clock();
    let gone = ram.ongoing_gone.swap(0, Ordering::AcqRel);
    for slot in (0..crate::SLOTS).filter(|slot| gone & (1 << slot) != 0) {
        s.list.set(slot, None, now);
    }
    s.list.step(now);
    if s.list.is_empty() {
        if !s.root.is_null() && !s.leaving {
            s.leaving = true;
            s.every(GOES_MS);
            return animate(s.root, scale, FULL, 0);
        }
        s.hide();
        stock!(LV_TIMER_DEL, fn(*mut u8) -> ())(s.timer);
        ram.ongoing_state = 0;
        free(s as *mut State);
        return;
    }
    let screen = ram.ongoing_screen as Obj;
    // not in the always-on display a face app draws: no timer runs there, the ring would stand still
    let on = !screen.is_null() && ram.aod == 0;
    let Some(e) = s.list.shown(ram.face_app).filter(|_| on) else {
        s.every(IDLE_MS);
        return s.hide();
    };
    if e.slot != s.slot || s.leaving {
        s.hide();
    }
    // a face app makes its screen after the face is laid out, and the stock has no known move_foreground
    if s.root.is_null() || stock!(OBJ_GET_CHILD, fn(Obj, i32) -> Obj)(screen, -1) != s.root {
        s.remove();
        s.show(screen, e.slot);
    } else {
        s.seen = e.slot;
    }
    // no icon or no memory: again in a second, not at the next frame
    s.every(if s.root.is_null() { IDLE_MS } else { e.period() });
    s.turn_to(e.arc(now, stock!(SYS_CLOCK_TICK_GET, fn() -> u64)() as u32));
}

/// The chip at `k`/FULL of its size.
extern "C" fn scale(_root: Obj, k: i32) {
    let Some(s) = state(stub_ram()) else { return };
    for (o, zoom) in [(s.ring, k), (s.img, ICON * k / SMALL as i32)] {
        if !o.is_null() {
            stock!(VIMG_SET_ZOOM, fn(Obj, u32) -> ())(o, zoom.max(1) as u32);
        }
    }
}

impl State {
    /// lv_timer_t begins with its period.
    fn every(&mut self, ms: u32) {
        unsafe { *(self.timer as *mut u32) = ms }
    }

    fn turn_to(&mut self, at: (u16, u32)) {
        if self.ring.is_null() || self.at == at {
            return;
        }
        self.at = at;
        self.turn ^= 1;
        let (block, dsc) = self.rings[self.turn];
        const BYTES: usize = SIDE * SIDE * 3;
        // Ember's accent, elsewhere the stock's orange
        let lit = if stub_ram().accent_read != 0 { crate::accent::system().0 } else { STOCK };
        draw(at, TRACK, lit, unsafe { core::slice::from_raw_parts_mut(block.add(HEAD), BYTES) });
        sync_psram(block, (HEAD + BYTES) as u32);
        stock!(VIMG_SET_SRC, fn(Obj, *const ImgDsc) -> ())(self.ring, dsc);
    }

    fn show(&mut self, screen: Obj, slot: u8) {
        if self.icon.is_null() {
            // a package that went without a word (a failed install) has no icon and no chip
            let Some((icon, dsc)) = small_icon(slot) else { return };
            (self.icon, self.dsc, self.slot) = (icon, dsc, slot);
        }
        for r in &mut self.rings {
            if r.0.is_null() {
                let Some(made) = image_block(SIDE, |_| true) else { return };
                *r = made;
            }
        }
        let root = object(LV_OBJ_CREATE, screen, TOUCH, DOWN);
        if root.is_null() {
            return;
        }
        for (prop, value) in [(LV_STYLE_BG_OPA, 0), (BORDER_WIDTH, 0)] {
            style(root, prop, value, 0);
        }
        (PAD_TOP..=PAD_RIGHT).for_each(|pad| style(root, pad, 0, 0));
        stock!(LV_OBJ_ADD_FLAG, fn(Obj, u32) -> ())(root, CLICKABLE);
        for (f, code) in [(tapped as extern "C" fn(*mut u8), SHORT_CLICKED), (deleted, DELETE)] {
            stock!(LV_OBJ_ADD_EVENT_CB, fn(Obj, extern "C" fn(*mut u8), u32, *mut u8) -> *mut u8)(root, f, code, null_mut());
        }
        self.root = root;

        (self.ring, self.at) = (object(VIMG_CREATE, root, SIDE as i32, 0), (0, u32::MAX)); // drawn by `turn_to`
        let img = object(VIMG_CREATE, root, SMALL as i32, 0);
        if !img.is_null() {
            stock!(VIMG_SET_SRC, fn(Obj, *const ImgDsc) -> ())(img, self.dsc);
        }
        self.img = img;
        if self.seen == slot {
            scale(root, FULL);
        } else {
            scale(root, 0);
            animate(root, scale, 0, FULL);
        }
    }

    fn remove(&mut self) {
        if !self.root.is_null() {
            stock!(LV_OBJ_DEL, fn(Obj) -> ())(self.root); // `deleted` forgets it
        }
    }

    fn hide(&mut self) {
        self.remove();
        let [a, b] = &mut self.rings;
        for block in [&mut self.icon, &mut a.0, &mut b.0] {
            let block = core::mem::replace(block, null_mut());
            if !block.is_null() {
                free(block);
            }
        }
        (self.slot, self.leaving) = (NO_FACE, false);
    }
}

/// `side` px, in the middle of `parent` and `down` from there; touches go through it.
fn object(create: u32, parent: Obj, side: i32, down: i32) -> Obj {
    let o = stock!(create, fn(Obj) -> Obj)(parent);
    if !o.is_null() {
        stock!(LV_OBJ_CLEAR_FLAG, fn(Obj, u32) -> ())(o, CLICKABLE | SCROLLABLE);
        stock!(LV_OBJ_SET_SIZE, fn(Obj, i32, i32) -> ())(o, side, side);
        stock!(LV_OBJ_ALIGN, fn(Obj, u32, i32, i32) -> ())(o, CENTER, 0, down);
    }
    o
}

fn style(o: Obj, prop: u32, value: u32, part: u32) {
    stock!(LV_OBJ_SET_LOCAL_STYLE_PROP, fn(Obj, u32, u32, u32) -> ())(o, prop, value, part)
}

/// Ours or the stock's (the face's screen is cleared): the children go with it.
extern "C" fn deleted(_event: *mut u8) {
    if let Some(s) = state(stub_ram()) {
        (s.root, s.ring, s.img) = (null_mut(), null_mut(), null_mut());
    }
}

/// Opens the app as a tap on its widget card does (card.rs): its end comes back to the face.
extern "C" fn tapped(_event: *mut u8) {
    let ram = stub_ram();
    if let Some(s) = state(ram).filter(|s| s.slot != NO_FACE && !s.leaving) {
        ram.launch = (s.slot + 1) | LAUNCH_BACK;
        stock!(OPEN_VIEW, fn(u32, u32) -> i32)(LOADER_VIEW, 0);
    }
}
