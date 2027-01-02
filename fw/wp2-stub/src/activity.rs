//! Ember's own Activity screen on the Watch Pro 2 (header version 25, `activity`), after the Watch 3 Pro's: the proc of
//! view 0x79 in place of the stock presenter (docs/recon.md "Activity screen"). Three rings, calories, exercise and
//! stand, with today's steps below; or, by "Activity" in the stock Settings (activity_menu.rs), three arcs and the stand
//! hours in segments, with their numbers, after the Watch 3 Pro's old card 0x108 (whose segments are the steps).
//! The pages with the graphs next to it stay the stock's.

use core::ffi::c_void;
use core::mem::transmute;
use wp2_core::accent::RINGS;
use wp2_core::cards::{FOCUS, PRELOAD};
use wp2_core::layout::{ACTIVITY_ARCS, ACTIVITY_SETTINGS};
use wp2_core::rings::{
    grouped, segment_end, segments, segments_percent, share, stadium, turn, SEGMENTS_LEN, SEGMENT_GAP,
};

use crate::accent::{ring, rings_in_accent};
use crate::card::Ctx;
use crate::font::{Font, ICONS28, TEXT24, TEXT28, TEXT32};
use crate::shade::*;
use crate::stock::*;

const OBJ_GET_CHILD_CNT: u32 = 0x1012_C4AD;
const LV_STYLE_BORDER_WIDTH: u32 = 0x32;
pub const INDICATOR: u32 = 0x2_0000;
const KNOB: u32 = 0x3_0000;
const HIDDEN: u32 = 1;
const CLICKABLE: u32 = 1 << 1;

const BLACK: u32 = 0;
const GREY: u32 = 0x9CD3;
/// the part still to do, the Watch 3 Pro's
const TRACK: u32 = 0x18C3;

// the rings: a stadium each, 36 wide, 40 apart, a straight side of 160
const BAND: i32 = 36;
const LINE: i32 = 160;
/// of the middle of the band
const R: [i32; 3] = [132, 92, 52];
const MID_Y: i32 = 234;
const RING_ICONS: [&[u8]; 3] = ["\u{E300}\0".as_bytes(), "\u{E301}\0".as_bytes(), "\u{E302}\0".as_bytes()];
const STEPS_ICON: &[u8] = "\u{E303}\0".as_bytes();

/// the arcs: middle, where they begin, the middle of the number, and the unit; calories, exercise, steps
const ARC_SIZE: i32 = 230;
const ARC_WIDTH: u32 = 50;
const ARC_LEN: u32 = 135;
const ARC_R: i32 = (ARC_SIZE - ARC_WIDTH as i32) / 2; // of the middle of the band
type Arc = ((i32, i32), u32, (i32, i32), &'static [u8]);
static ARCS: [Arc; 3] = [
    ((152, 152), 165, (163, 143), b"Kcal\0"),
    ((152, 314), 60, (163, 267), b"Mins\0"),
    ((312, 314), 345, (295, 267), b"Steps\0"),
];
/// Stand, top right: a segment for each hour of the goal, that light up whole, with a bright rim.
const SEGMENT_FROM: u32 = 226;
const SEGMENT_WIDTH: u32 = 42;
const RIM_WIDTH: u32 = 13;
const LIT_OPA: u32 = 140;

// the rings' children: PARTS a ring (track, right and left arc, top and bottom line, the round end of an arc), the icons, the title, the steps
const PARTS: i32 = 6;
const STEPS: i32 = 3 * PARTS + 4;
// the arcs': ARC_PARTS each (the track's round end, the arc, the round ends of what is done, the number, the unit), then
// the stand's: segments, rim, number, unit, and the gaps, one less than segments
const ARC_PARTS: i32 = 6;
const SEGMENTS_AT: i32 = ARC_PARTS * ARCS.len() as i32;

fn hide(o: Obj, on: bool) {
    stock!(if on { LV_OBJ_ADD_FLAG } else { LV_OBJ_CLEAR_FLAG }, fn(Obj, u32))(o, HIDDEN);
}

pub fn at(o: Obj, x: i32, y: i32) {
    align(o, CENTER, x - 233, y - 233)
}

/// The round end of an arc `width` wide. LVGL's own (arc_rounded) stands up to 2 px too far in.
fn end(parent: Obj, width: i32, color: u32) -> Obj {
    boxed(parent, width, width, width as u32 / 2, color)
}

/// ... put at `degrees` of the circle of radius `r` around (x, y).
fn end_at(o: Obj, (x, y): (i32, i32), r: i32, degrees: i32) {
    let (dx, dy) = turn(r, degrees);
    at(o, x + dx, y + dy);
}

/// An arc of `size` that begins at `start` degrees, `len` long.
pub fn arc(parent: Obj, size: i32, width: u32, start: u32, len: u32, color: u32) -> Obj {
    let o = stock!(LV_ARC_CREATE, fn(Obj) -> Obj)(parent);
    stock!(LV_OBJ_CLEAR_FLAG, fn(Obj, u32))(o, CLICKABLE);
    stock!(LV_OBJ_SET_SIZE, fn(Obj, i32, i32))(o, size, size);
    stock!(LV_ARC_SET_ROTATION, fn(Obj, u32))(o, start);
    stock!(LV_ARC_SET_BG_ANGLES, fn(Obj, u32, u32))(o, 0, len);
    for part in [0, INDICATOR] {
        style(o, LV_STYLE_ARC_WIDTH, width, part);
        style(o, LV_STYLE_ARC_ROUNDED, 0, part);
    }
    style(o, LV_STYLE_ARC_COLOR, color, 0);
    style(o, LV_STYLE_BG_OPA, 0, KNOB);
    o
}

pub fn text(parent: Obj, font: &'static Font, words: &[u8], (x, y): (i32, i32), color: u32) -> Obj {
    let o = label(parent, font, words);
    style(o, LV_STYLE_TEXT_COLOR, color, 0);
    at(o, x, y);
    o
}

fn rings(scr: Obj) -> Obj {
    let p = palette();
    let rings = boxed(scr, 466, 466, 0, BLACK);
    for i in 0..3 {
        let (r, color) = (R[i], ring(i).into());
        let track = boxed(rings, LINE + 2 * r + BAND, 2 * r + BAND, r as u32 + BAND as u32 / 2, BLACK);
        style(track, LV_STYLE_BG_OPA, 0, 0);
        style(track, LV_STYLE_BORDER_COLOR, TRACK, 0);
        style(track, LV_STYLE_BORDER_WIDTH, BAND as u32, 0);
        at(track, 233, MID_Y);
        for (x, start) in [(LINE / 2, 270), (-LINE / 2, 90)] {
            let o = arc(rings, 2 * r + BAND, BAND as u32, start, 1, color);
            style(o, LV_STYLE_ARC_OPA, 0, INDICATOR);
            at(o, 233 + x, MID_Y);
        }
        for _ in 0..3 {
            end(rings, BAND, color);
        }
    }
    for (r, icon) in R.into_iter().zip(RING_ICONS) {
        text(rings, &ICONS28, icon, (233, MID_Y - r), BLACK);
    }
    text(rings, &TEXT28, b"Activity\0", (233, 40), p.primary.into());
    // Material 3 Expressive tonal stadium pill chip for today's steps
    let chip = boxed(rings, 196, 46, 23, p.secondary_container.into());
    at(chip, 233, 424);
    let steps = label(chip, &TEXT28, b"0\0");
    style(steps, LV_STYLE_TEXT_COLOR, p.on_secondary_container.into(), 0);
    style(steps, LV_STYLE_PAD_LEFT, 36, 0);
    align(steps, CENTER, 0, 0);
    let icon = label(steps, &ICONS28, STEPS_ICON);
    style(icon, LV_STYLE_TEXT_COLOR, p.primary.into(), 0);
    align(icon, LEFT_MID, -36, 0);
    rings
}

fn arcs(scr: Obj) -> Obj {
    let arcs = boxed(scr, 466, 466, 0, BLACK);
    for (&((x, y), start, number, unit), color) in ARCS.iter().zip([ring(0).into(), ring(1).into(), ON_SURFACE]) {
        let tail = end(arcs, ARC_WIDTH as i32, TRACK);
        end_at(tail, (x, y), ARC_R, (start + ARC_LEN) as i32);
        let o = arc(arcs, ARC_SIZE, ARC_WIDTH, start, ARC_LEN, TRACK);
        style(o, LV_STYLE_ARC_COLOR, color, INDICATOR);
        at(o, x, y);
        for _ in 0..2 {
            end_at(end(arcs, ARC_WIDTH as i32, color), (x, y), ARC_R, start as i32);
        }
        text(arcs, &TEXT32, b"0\0", number, color);
        text(arcs, &TEXT24, unit, (number.0, number.1 + 44), GREY);
    }
    let piece = |width, start, len, color| {
        let o = arc(arcs, ARC_SIZE, width, start, len, color);
        at(o, 312, 152);
        o
    };
    let color = ring(2).into();
    for (width, opa) in [(SEGMENT_WIDTH, LIT_OPA), (RIM_WIDTH, 255)] {
        let o = piece(width, SEGMENT_FROM, SEGMENTS_LEN, TRACK);
        style(o, LV_STYLE_ARC_COLOR, color, INDICATOR);
        style(o, LV_STYLE_ARC_OPA, opa, INDICATOR);
    }
    text(arcs, &TEXT32, b"0\0", (295, 143), color);
    text(arcs, &TEXT24, b"Times\0", (295, 187), GREY);
    let count = segments(today()[2].1);
    for i in 1..count {
        // without a value its indicator has the constructor's angles
        let gap = piece(SEGMENT_WIDTH + 2, SEGMENT_FROM + segment_end(i, count) - SEGMENT_GAP, SEGMENT_GAP, BLACK);
        style(gap, LV_STYLE_ARC_OPA, 0, INDICATOR);
    }
    arcs
}

/// Calories, exercise minutes, stand and steps: today's and the goals. The stock reads a property into 504 bytes.
#[inline(never)]
fn today() -> [(u32, u32); 4] {
    let mut out = [0u32; 126];
    let get = stock!(UX2SYS_GET, fn(u32, *mut u32) -> i32);
    get(PROP_GOALS, out.as_mut_ptr());
    let goals = [out[2], out[3], out[6] & 0xFF, out[0]];
    out.fill(0);
    get(PROP_TOTALS, out.as_mut_ptr());
    let now = [out[0x1A4 / 4], out[0x198 / 4], out[0x1B0 / 4] & 0xFF, out[0]];
    core::array::from_fn(|i| (now[i], goals[i]))
}

/// The screen laid out, null without one, and whether it is the arcs.
fn state() -> (Obj, bool) {
    let word = stub_ram().activity;
    ((word & !ACTIVITY_SETTINGS) as Obj, word & ACTIVITY_ARCS != 0)
}

fn refresh() {
    let (look, arcs) = state();
    if look.is_null() {
        return;
    }
    let today = today();
    if arcs {
        let set = |i, percent| stock!(LV_ARC_SET_VALUE, fn(Obj, i32))(child(look, i), percent);
        for (i, (now, goal)) in [today[0], today[1], today[3]].into_iter().enumerate() {
            let (mid, start, ..) = ARCS[i];
            let i = ARC_PARTS * i as i32;
            let percent = share(now, goal, 100);
            set(i + 1, percent);
            end_at(child(look, i + 3), mid, ARC_R, start as i32 + ARC_LEN as i32 * percent / 100);
            set_text(child(look, i + 4), &grouped(now));
        }
        // as many segments as were laid out: a goal changed since then waits for the next time
        let count = stock!(OBJ_GET_CHILD_CNT, fn(Obj) -> u32)(look) - (SEGMENTS_AT as u32 + 3);
        let (now, goal) = today[2];
        let lit = segments_percent(share(now, goal, count) as u32, count);
        set(SEGMENTS_AT, lit);
        set(SEGMENTS_AT + 1, lit);
        set_text(child(look, SEGMENTS_AT + 2), &grouped(now));
        return;
    }
    for (i, (now, goal)) in today.into_iter().take(3).enumerate() {
        let part = |k| child(look, i as i32 * PARTS + k);
        let [top, right, bottom, left, last] = stadium(share(now, goal, 1000), LINE, R[i]);
        for (o, degrees) in [(part(1), right), (part(2), left)] {
            hide(o, degrees == 0);
            stock!(LV_ARC_SET_BG_ANGLES, fn(Obj, u32, u32))(o, 0, degrees as u32);
        }
        // the first and the last stretch are one line, the bottom's grows to the left
        line(part(3), 233 - last, 233 + top, MID_Y - R[i]);
        hide(part(4), bottom == 0);
        line(part(4), 233 + LINE / 2 - bottom, 233 + LINE / 2, MID_Y + R[i]);
        // where it ends on an arc
        hide(part(5), right == 0 || bottom > 0 && left == 0);
        let (x, degrees) = if left > 0 { (-LINE / 2, 90 + left) } else { (LINE / 2, 270 + right) };
        end_at(part(5), (233 + x, MID_Y), R[i], degrees);
    }
    set_text(child(child(look, STEPS), 0), &grouped(today[3].0));
}

fn enter_anim(look: Obj, is_arcs: bool) {
    if is_arcs {
        let today = today();
        for (i, (now, goal)) in [today[0], today[1], today[3]].into_iter().enumerate() {
            let pct = share(now, goal, 100);
            let o = child(look, ARC_PARTS * i as i32 + 1);
            animate_ex(o, set_arc_val, 0, pct, i as i32 * 70, 520, false);
        }
    } else {
        pop_in(child(look, STEPS - 1), -16, 0);
        pop_in(child(look, STEPS), 24, 90);
    }
}

extern "C" fn set_arc_val(o: Obj, v: i32) {
    stock!(LV_ARC_SET_VALUE, fn(Obj, i32))(o, v);
}

fn line(o: Obj, from: i32, to: i32, y: i32) {
    stock!(LV_OBJ_SET_SIZE, fn(Obj, i32, i32))(o, to - from + BAND, BAND);
    align(o, TOP_LEFT, from - BAND / 2, y - BAND / 2);
}

/// View 0x79's messages, all on ui_service.
pub extern "C" fn wp2_activity(view_id: u32, msg: u32, data: *mut c_void) -> i32 {
    let root = state().0;
    match msg {
        PRELOAD => return stock!(VIEW_LAYOUT, fn(u32) -> i32)(view_id),
        LAYOUT if root.is_null() && !data.is_null() => {
            let scr = stock!(LV_DISP_GET_SCR_ACT, fn(Obj) -> Obj)(unsafe { *(data as *const Obj) });
            let look = if state().1 { arcs(scr) } else { rings(scr) };
            stub_ram().activity |= look as u32;
            refresh();
        }
        FOCUS | PAINT => {
            refresh();
            if msg == FOCUS {
                if !root.is_null() {
                    enter_anim(root, state().1);
                }
                ask_frame(view_id);
            }
        }
        DELETE if !root.is_null() => {
            stock!(LV_OBJ_DEL, fn(Obj))(root);
            stub_ram().activity &= ACTIVITY_SETTINGS;
        }
        _ => {}
    }
    0
}

/// The stock creates of the grey activity widgets, by id, with the ring of each (RING_WGTS in src/wp2apps/firmware.py).
static GREY_WIDGETS: [(u16, usize, usize); 6] = [
    (7, 0x1009_DD61, 0),
    (8, 0x1009_E0D5, 0),
    (13, 0x100A_6F41, 2),
    (14, 0x100A_72C9, 2),
    (19, 0x100A_0279, 1),
    (20, 0x100A_05E9, 1),
];

/// A grey activity widget: the stock's, with the icon in its ring's color. The picture itself is also in the widgets filled
/// with the accent, where it stays white, as it does here with the rings in the accent.
pub extern "C" fn wp2_ring_widget(ctx: *mut Ctx) -> i32 {
    let (id, obj) = unsafe { ((*ctx).id, (*ctx).obj) };
    let Some(&(_, create, i)) = GREY_WIDGETS.iter().find(|w| w.0 == id) else { return -1 };
    let result = stock!(create, fn(*mut Ctx) -> i32)(ctx);
    let body = child(obj, 0);
    // (what the stock's return is no sign of success; one that failed made no objects)
    if !rings_in_accent() && !body.is_null() {
        let icon = child(body, i32::from(id == 13)); // its chart's background is first
        if !icon.is_null() {
            style(icon, LV_STYLE_IMG_RECOLOR, RINGS[i].into(), 0);
            style(icon, LV_STYLE_IMG_RECOLOR_OPA, 255, 0);
        }
    }
    result
}
