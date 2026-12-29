//! The screen of "Custom" in the stock's Haptic (StubRam.launch LAUNCH_VIBRATION, stub 54; wp2_core::vibration):
//! vibration-lab's knobs in stock parts. A row per field opens a roller over the list, as the stock's Haptic is one; every
//! step of it plays a sample, the back swipe closes it. The samples go through the stock's pattern player and the stub's
//! motor hook, so they feel as a message will. UI thread only.
use core::ffi::c_void;
use core::ptr::{addr_of_mut, null_mut};
use wp2_core::layout::DIR;
use wp2_core::vibration::{options, text, COUNTS, FIELDS, FREQUENCY, PATH, PATTERN, PULSE, SAMPLE, STRENGTH};

use crate::menu::lv::*;
use crate::menu::{Text, SHEET_CANCEL_H, SHEET_GAP, SHEET_GLYPH, SHEET_GLYPH_X, SHEET_H, SHEET_PAD, SHEET_TEXT_X, SHEET_W,
                  SHEET_X, TITLE_Y, TOP};
use crate::plat::stock::*;
use crate::plat::{fs, stub_ram};
use crate::ui::{knob_step, KNOB};

const VALUE_CHANGED: u32 = 28;
const FLAG_SCROLLABLE: u32 = 1 << 4;
const PART_SELECTED: u32 = 0x04_0000;
const LV_STYLE_BORDER_WIDTH: u32 = 0x32;
const LV_STYLE_TEXT_LINE_SPACE: u32 = 0x59;
const BIG_PATH: &[u8] = b"/NAND:A/font48M.font\0";
// the rows: a field each, the sample
const ROWS: usize = FIELDS + 1;
const PLAY: usize = ROWS - 1;
const TITLES: [&[u8]; ROWS] = [b"Strength", b"Frequency", b"Pattern", b"Pulse", b"Play"];
// crown events per step of a roller, as the stock's Haptic (0x100BB858) and volume popup count them
const CROWN_STEP: i32 = 6;
const ROLLER_TOP: i32 = 122;
const ROLLER_H: i32 = 280;

struct Page {
    scr: Obj,
    cont: Obj,
    bar: Obj,
    // the second line of each row
    values: [Obj; ROWS],
    // the roller's screen over the rows, NULL when closed
    over: Obj,
    roller: Obj,
    field: usize,
    // crown events since the last step, by direction
    crown: i32,
    // a choice not in the file yet
    dirty: bool,
    // font32M, font24M, font48M (open while the roller is)
    fonts: [Option<[u32; 8]>; 3],
}

static mut PAGE: Page = Page {
    scr: null_mut(),
    cont: null_mut(),
    bar: null_mut(),
    values: [null_mut(); ROWS],
    over: null_mut(),
    roller: null_mut(),
    field: 0,
    crown: 0,
    dirty: false,
    fonts: [None; 3],
};

fn page() -> &'static mut Page {
    unsafe { &mut *addr_of_mut!(PAGE) }
}

/// Opens font `i`: its lv_font_t (the static's own copy, LVGL keeps the pointer), the default one if that fails.
fn font(i: usize, path: &[u8]) -> u32 {
    let slot = &mut page().fonts[i];
    let f = slot.insert([0; 8]);
    if stock!(LVGL_BITMAP_FONT_OPEN, fn(*mut u32, *const u8) -> i32)(f.as_mut_ptr(), path.as_ptr()) == 0 {
        return f.as_ptr() as u32;
    }
    *slot = None;
    LV_FONT_DEFAULT
}

fn close_font(i: usize) {
    if let Some(f) = &mut page().fonts[i] {
        stock!(LVGL_BITMAP_FONT_CLOSE, fn(*mut u32))(f.as_mut_ptr());
    }
    page().fonts[i] = None;
}

fn font_at(i: usize) -> u32 {
    page().fonts[i].as_ref().map_or(LV_FONT_DEFAULT, |f| f.as_ptr() as u32)
}

fn height(font: u32) -> i32 {
    unsafe { *(font as *const i32).add(2) }.clamp(1, SHEET_H)
}

fn on_event(o: Obj, cb: Cb, code: u32, data: usize) {
    stock!(LV_OBJ_ADD_EVENT_CB, fn(Obj, Cb, u32, usize) -> *mut c_void)(o, cb, code, data);
}

fn unclickable(o: Obj) {
    stock!(LV_OBJ_CLEAR_FLAG, fn(Obj, u32))(o, FLAG_CLICKABLE);
}

fn accent() -> u32 {
    crate::accent::effective().rgb.into()
}

pub fn build(scr: Obj) {
    let (big, small) = (font(0, FONT_PATH), font(1, SMALL_PATH));
    let (lh, sh) = (height(big), height(small));
    let p = page();
    p.scr = scr;
    let c = panel(scr, 0, 0, 466, 466, BLACK);
    style(c, LV_STYLE_PAD_BOTTOM, SHEET_PAD as u32, 0);
    style(c, LV_STYLE_TEXT_FONT, big, 0);
    style(c, LV_STYLE_TEXT_COLOR, WHITE, 0);
    let title = label(c, 0, TITLE_Y, 466, lh, &self::line(b"Custom"));
    style(title, LV_STYLE_TEXT_ALIGN, ALIGN_CENTER, 0);
    style(title, LV_STYLE_TEXT_COLOR, accent(), 0);
    for (i, name) in TITLES.iter().enumerate() {
        let h = if i == PLAY { SHEET_CANCEL_H } else { SHEET_H };
        let row = panel(c, SHEET_X, TOP + (SHEET_H + SHEET_GAP) * i as i32, SHEET_W, h, ROW_BG);
        style(row, LV_STYLE_RADIUS, (h / 2) as u32, 0);
        style(row, LV_STYLE_BG_COLOR, ROW_PRESSED, STATE_PRESSED);
        on_event(row, tapped, CLICKED, i);
        if i == PLAY {
            let l = label(row, 0, (h - lh) / 2, SHEET_W, lh, &self::line(name));
            style(l, LV_STYLE_TEXT_ALIGN, ALIGN_CENTER, 0);
            style(l, LV_STYLE_TEXT_COLOR, accent(), 0);
            unclickable(l);
            continue;
        }
        glyph(row, i, SHEET_GLYPH_X, (h - SHEET_GLYPH) / 2);
        let (w, top) = (SHEET_W - SHEET_TEXT_X - 40, (h - lh - sh - 4) / 2);
        unclickable(label(row, SHEET_TEXT_X, top, w, lh, &self::line(name)));
        let v = label(row, SHEET_TEXT_X, top + lh + 4, w, sh, &self::line(b""));
        style(v, LV_STYLE_TEXT_FONT, small, 0);
        style(v, LV_STYLE_TEXT_COLOR, GREY, 0);
        unclickable(v);
        p.values[i] = v;
    }
    p.cont = c;
    p.bar = scroll_bar(scr, c);
    refresh();
}

fn line(s: &[u8]) -> Text {
    let mut t = [0; 50];
    t[..s.len()].copy_from_slice(s);
    t
}

/// The rows' second lines.
fn refresh() {
    let (p, v) = (page(), &stub_ram().vibration);
    for f in 0..FIELDS {
        let mut t = [0; 50];
        text(f, v.choice[f], &mut t);
        set_text(p.values[f], &t);
    }
}

extern "C" fn tapped(e: *mut c_void) {
    if !page().over.is_null() {
        return;
    }
    match row_of(e) {
        PLAY => play(),
        i => open(i),
    }
}

/// `field`'s roller over the rows.
fn open(field: usize) {
    let p = page();
    let big = font(2, BIG_PATH);
    let c = panel(p.scr, 0, 0, 466, 466, BLACK);
    stock!(LV_OBJ_CLEAR_FLAG, fn(Obj, u32))(c, FLAG_SCROLLABLE);
    style(c, LV_STYLE_TEXT_FONT, font_at(0), 0);
    style(c, LV_STYLE_TEXT_COLOR, WHITE, 0);
    let title = label(c, 0, TITLE_Y, 466, height(font_at(0)), &line(TITLES[field]));
    style(title, LV_STYLE_TEXT_ALIGN, ALIGN_CENTER, 0);
    // the list's knob and bar give way (as menu.rs `confirm`)
    stock!(LV_OBJ_CLEAR_FLAG, fn(Obj, u32))(p.cont, FLAG_KNOB);
    stock!(LV_OBJ_ADD_FLAG, fn(Obj, u32))(p.bar, FLAG_HIDDEN);
    let r = stock!(LV_ROLLER_CREATE, fn(Obj) -> Obj)(c);
    // the roller copies them
    stock!(LV_ROLLER_SET_OPTIONS, fn(Obj, *const u8, u32))(r, options(field).as_ptr(), 0);
    for (prop, value, part) in [
        (LV_STYLE_BG_OPA, 0, 0),
        (LV_STYLE_BORDER_WIDTH, 0, 0),
        (LV_STYLE_TEXT_FONT, font_at(0), 0),
        (LV_STYLE_TEXT_COLOR, GREY, 0),
        // the selected row's bigger font needs the room
        (LV_STYLE_TEXT_LINE_SPACE, 36, 0),
        (LV_STYLE_TEXT_ALIGN, ALIGN_CENTER, 0),
        (LV_STYLE_BG_OPA, 0, PART_SELECTED),
        (LV_STYLE_TEXT_COLOR, accent(), PART_SELECTED),
        (LV_STYLE_TEXT_FONT, big, PART_SELECTED),
    ] {
        style(r, prop, value, part);
    }
    place(r, 63, ROLLER_TOP, 340, ROLLER_H);
    stock!(LV_ROLLER_SET_SELECTED, fn(Obj, u16, u32))(r, stub_ram().vibration.choice[field].into(), 0);
    on_event(r, turned, VALUE_CHANGED, 0);
    // this filter also gives it the crown (docs/recon-lvgl.md "Crown target")
    on_event(r, crowned, KNOB, 0);
    (p.over, p.roller, p.field, p.crown) = (c, r, field, 0);
}

extern "C" fn turned(_: *mut c_void) {
    choose(stock!(LV_ROLLER_GET_SELECTED, fn(Obj) -> u16)(page().roller).into());
}

/// The roller does not step by itself; the event after the last one of a turn is 0.
extern "C" fn crowned(e: *mut c_void) {
    let p = page();
    let step = knob_step(e).signum();
    p.crown = if step == 0 || step != p.crown.signum() { step } else { p.crown + step };
    if p.crown.abs() >= CROWN_STEP {
        p.crown = 0;
        choose(i32::from(stub_ram().vibration.choice[p.field]) + step);
        let at = stub_ram().vibration.choice[p.field];
        stock!(LV_ROLLER_SET_SELECTED, fn(Obj, u16, u32))(p.roller, at.into(), 1);
    }
}

fn choose(at: i32) {
    let p = page();
    let at = at.clamp(0, i32::from(COUNTS[p.field]) - 1) as u8;
    let choice = &mut stub_ram().vibration.choice[p.field];
    if *choice != at {
        *choice = at;
        p.dirty = true;
        play();
    }
}

/// The back key: the roller closes, back to the rows. False without one, the key is the stock's then.
pub fn back() -> bool {
    let p = page();
    if p.over.is_null() {
        return false;
    }
    close();
    save();
    refresh();
    stock!(LV_DISP_ADD_KNOB_OBJ, fn(Obj))(p.cont);
    true
}

fn close() {
    let p = page();
    if !p.over.is_null() {
        stock!(LV_OBJ_DEL, fn(Obj))(p.over);
        (p.over, p.roller) = (null_mut(), null_mut());
        close_font(2);
    }
}

/// What a back swipe drags: the rows, NULL while the roller is over them.
pub fn frame() -> Obj {
    let p = page();
    if p.over.is_null() { p.cont } else { null_mut() }
}

/// The pattern once at the custom strength and frequency, whatever the Haptic level.
fn play() {
    stop();
    let p = stub_ram().vibration.pattern();
    unsafe { ((MOTOR_PATTERNS + 12 * MOTOR_OURS) as *mut [u16; 6]).write_volatile(p) };
    motor(SAMPLE, MOTOR_OURS);
}

fn stop() {
    motor(0, MOTOR_STOP);
}

fn motor(strength: u32, pattern: u32) {
    stock!(MOTOR_PLAY, fn(u32, u32, u32) -> i32)(0, strength, pattern);
}

/// The setting to NAND, when a choice changed: not at every step of a roller.
fn save() {
    if !core::mem::take(&mut page().dirty) {
        return;
    }
    fs::mkdir(DIR); // a new watch has none before its first app
    let mut f: fs::File = [0; 0x2C];
    if fs::open(&mut f, PATH, fs::WRITE | fs::CREATE) >= 0 {
        fs::write(&mut f, &stub_ram().vibration.encode());
        fs::close(&mut f);
    }
}

/// UI thread, view msg 4: as `menu::lv::delete`, nothing of the loader's block may stay in LVGL.
pub fn delete() {
    let p = page();
    if p.cont.is_null() {
        return;
    }
    stop();
    save();
    close();
    stock!(LV_OBJ_CLEAR_FLAG, fn(Obj, u32))(p.cont, FLAG_KNOB);
    stock!(LV_OBJ_DEL, fn(Obj))(p.cont);
    stock!(LV_OBJ_DEL, fn(Obj))(p.bar);
    (p.cont, p.bar, p.values) = (null_mut(), null_mut(), [null_mut(); ROWS]);
    close_font(0);
    close_font(1);
}

// 44 px at (x, y) of row `i`
fn glyph(p: Obj, i: usize, x: i32, y: i32) {
    match i {
        // rising bars
        STRENGTH => {
            for k in 0..4 {
                let h = 12 + 10 * k;
                bar(p, x + 1 + 11 * k, y + 43 - h, 8, h, if k == 3 { GREY } else { WHITE }, 3);
            }
        }
        // a wave
        FREQUENCY => {
            for (k, h) in [14, 28, 42, 28, 14, 28].into_iter().enumerate() {
                bar(p, x + 8 * k as i32, y + (44 - h) / 2, 4, h, WHITE, 2);
            }
        }
        // short, short, long
        PATTERN => {
            disc(p, x, y + 17, 10, WHITE);
            disc(p, x + 14, y + 17, 10, WHITE);
            bar(p, x + 28, y + 17, 16, 10, GREY, 5);
        }
        // a clock
        PULSE => {
            disc(p, x + 2, y + 2, 40, WHITE);
            disc(p, x + 7, y + 7, 30, ROW_BG);
            bar(p, x + 20, y + 12, 4, 12, WHITE, 2);
            bar(p, x + 20, y + 21, 11, 4, RED, 2);
        }
        _ => {}
    }
}
