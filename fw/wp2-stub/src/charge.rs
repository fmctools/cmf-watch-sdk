//! Ember's charging screen, by @krtkygpta (github.com/krtkygpta/cmf-flint-firmware, MIT), with Material 3 Expressive
//! tonal pills and dirty-tracking refresh optimization: the time in two huge rows framed by tonal day/month chips, a
//! tonal bolt+percent pill above and the charge as an arc of the accent at the rim. Only changed fields redraw,
//! avoiding 59/60 unnecessary full-screen LVGL redraws per minute while charging. A tap or the crown closes it.
//! Here it is the proc of the charger's box alone (0x106, header version 26 `charge`, docs/recon.md "Charging screen")
//! in place of the stock's, so a call or an alarm over it stays the stock's. On ui_service.

use core::ffi::c_void;
use core::mem::{size_of, transmute};

use crate::activity::{arc, at, text, INDICATOR, LV_STYLE_ARC_ROUNDED};
use crate::font::{DIGITS, ICONS36, TEXT28};
use crate::shade::*;
use crate::stock::*;

const BOX: u32 = 0x106;
const STOCK_PROC: usize = 0x1006_8CA5;
const MSGBOX_CLOSE: usize = 0x101B_9EF7;
// what the box's proc gets
const CREATE: u32 = 0x19;
const GONE: [u32; 2] = [0x1A, 0x1B];
const REFRESH: u32 = 0x1C;
/// lv_obj_t's user_data: the box's own memory, zeroed, as big as the stock's table says for 0x106
const USER_DATA: usize = 0x10;
const BOX_SIZE: usize = 0x130;

const PROP_BATTERY: u32 = 0x0A; // u8 percent, u8 charging
const WHITE: u32 = 0xFFFF;
/// the arc's part still to do, and the danger red at 10 % and below: the stock screen's
const TRACK: u16 = 0x2124;
const RED: u32 = 0xF800;

// the root's children, in the order `layout` makes them
const ARC: i32 = 0;
const BAT_PILL: i32 = 1; // child 0 = bolt, child 1 = percent
const HOUR: i32 = 2;
const MINUTE: i32 = 3;
const DAY_CHIP: i32 = 4; // child 0 = day text
const MONTH_CHIP: i32 = 5; // child 0 = month text

#[repr(C)]
struct State {
    timer: *mut u8,
    root: Obj,
    /// cached values (0xFF = uninitialized) so tick() skips LVGL invalidations when nothing changed
    percent: u8,
    hour: u8,
    minute: u8,
    day: u8,
    month: u8,
    weekday: u8,
    accent: u16,
}
const _: () = assert!(size_of::<State>() <= BOX_SIZE);

fn state(o: Obj) -> &'static mut State {
    unsafe { &mut **(o.add(USER_DATA) as *const *mut State) }
}

pub extern "C" fn wp2_charge(id: u32, event: u32, arg: *mut c_void, o: Obj) -> i32 {
    if o.is_null() {
        return 0;
    }
    match event {
        CREATE => {
            // the box itself stays for the next one, so nothing is set on it
            let root = boxed(o, 466, 466, 0, 0);
            layout(root);
            let s = state(o);
            s.root = root;
            (s.percent, s.hour, s.minute, s.day, s.month, s.weekday, s.accent) = (0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0);
            refresh(s);
            s.timer = stock!(LV_TIMER_CREATE, fn(extern "C" fn(*const *mut State), u32, *mut State) -> *mut u8)(
                tick, 1000, s as *mut State,
            );
        }
        // its caller deletes what is in the box
        _ if GONE.contains(&event) => {
            let s = state(o);
            s.root = core::ptr::null_mut();
            let timer = core::mem::replace(&mut s.timer, core::ptr::null_mut());
            if !timer.is_null() {
                stock!(LV_TIMER_DEL, fn(*mut u8))(timer);
            }
        }
        REFRESH => refresh(state(o)),
        _ => return stock!(STOCK_PROC, fn(u32, u32, *mut c_void, Obj) -> i32)(id, event, arg, o),
    }
    0
}

/// lv_timer_t: period, last run, callback, user_data
extern "C" fn tick(timer: *const *mut State) {
    if let Some(s) = unsafe { (*timer.add(3)).as_mut() } {
        refresh(s);
    }
}

extern "C" fn tapped(_e: *mut u8) {
    stock!(MSGBOX_CLOSE, fn(u32, u32))(BOX, 0);
}

fn layout(o: Obj) {
    let p = palette();
    let ring = arc(o, 466, 14, 270, 360, 0);
    for part in [0, INDICATOR] {
        style(ring, LV_STYLE_ARC_ROUNDED, 1, part);
    }
    at(ring, 233, 233);

    // M3 tonal battery status pill at top
    let bat = boxed(o, 132, 42, 21, p.surface_low.into());
    at(bat, 233, 92);
    let bolt = label(bat, &ICONS36, "\u{E10A}\0".as_bytes());
    style(bolt, LV_STYLE_TEXT_COLOR, WHITE, 0);
    align(bolt, LEFT_MID, 14, 0);
    let pct = label(bat, &TEXT28, b"\0");
    style(pct, LV_STYLE_TEXT_COLOR, ON_SURFACE, 0);
    align(pct, LEFT_MID, 52, 0);

    // Hero stacked clock digits (kept in x 170..300, y 110..360)
    let hour = text(o, &DIGITS, b"00\0", (233, 164), WHITE);
    let minute = text(o, &DIGITS, b"00\0", (233, 302), WHITE);

    // M3 tonal side chips framing the time (day on left, month on right)
    let day_chip = boxed(o, 108, 44, 22, p.surface_low.into());
    at(day_chip, 96, 233);
    let day = label(day_chip, &TEXT28, b"\0");
    style(day, LV_STYLE_TEXT_COLOR, ON_SURFACE_VARIANT, 0);
    align(day, CENTER, 0, 0);

    let month_chip = boxed(o, 84, 44, 22, p.surface_low.into());
    at(month_chip, 370, 233);
    let month = label(month_chip, &TEXT28, b"\0");
    style(month, LV_STYLE_TEXT_COLOR, ON_SURFACE_VARIANT, 0);
    align(month, CENTER, 0, 0);

    for lab in [bolt, pct, hour, minute, day, month] {
        animate(lab, set_text_opa, 0, 255);
    }
    animate(ring, light, 0, 255);
    on_click(o, tapped, 0);
}

/// The ring out of the black below it: by its colors, a translucent arc goes to hardware the emulator does not have.
extern "C" fn light(ring: Obj, v: i32) {
    let dim = |c: u16| {
        let part = |shift: u32, mask: u32| (u32::from(c) >> shift & mask) * v as u32 / 255 << shift;
        part(11, 31) | part(5, 63) | part(0, 31)
    };
    style(ring, LV_STYLE_ARC_COLOR, dim(TRACK), 0);
    style(ring, LV_STYLE_ARC_COLOR, dim(crate::accent::system().0), INDICATOR);
}

fn refresh(s: &mut State) {
    let o = s.root;
    if o.is_null() {
        return;
    }
    let percent = (prop(PROP_BATTERY) as u8).min(100);
    let accent = crate::accent::system().0;
    if percent != s.percent || accent != s.accent {
        s.percent = percent;
        s.accent = accent;
        stock!(LV_ARC_SET_VALUE, fn(Obj, i32))(child(o, ARC), percent.into());
        let bat = child(o, BAT_PILL);
        let bolt = if percent <= 10 { RED } else { accent.into() };
        style(child(bat, 0), LV_STYLE_TEXT_COLOR, bolt, 0);
        let [a, b] = digits(percent);
        let from = if percent == 100 { 0 } else if percent > 9 { 1 } else { 2 };
        set_text(child(bat, 1), &[b'1', a, b, b'%', 0][from..]);
    }

    let mut t = [0u8; 16];
    stock!(LOCAL_TIME, fn(*mut u8))(t.as_mut_ptr());
    let [_, minute, hour, day, month, weekday, ..] = t;
    let hour = if prop(PROP_12H) == 1 { (hour + 11) % 12 + 1 } else { hour };
    if hour != s.hour {
        s.hour = hour;
        let [a, b] = digits(hour);
        set_text(child(o, HOUR), &[a, b, 0]);
    }
    if minute != s.minute {
        s.minute = minute;
        let [a, b] = digits(minute);
        set_text(child(o, MINUTE), &[a, b, 0]);
    }
    if day != s.day || weekday != s.weekday {
        s.day = day;
        s.weekday = weekday;
        let ([a, b], [x, y, z]) = (digits(day), WEEKDAYS[usize::from(weekday % 7)]);
        set_text(child(child(o, DAY_CHIP), 0), &[a, b, b' ', x, y, z, 0][usize::from(day < 10)..]);
    }
    if month != s.month {
        s.month = month;
        let [x, y, z] = MONTHS[usize::from(month.wrapping_sub(1) % 12)];
        set_text(child(child(o, MONTH_CHIP), 0), &[x, y, z, 0]);
    }
}

const WEEKDAYS: [[u8; 3]; 7] = [*b"Sun", *b"Mon", *b"Tue", *b"Wed", *b"Thu", *b"Fri", *b"Sat"];
const MONTHS: [[u8; 3]; 12] = [
    *b"Jan", *b"Feb", *b"Mar", *b"Apr", *b"May", *b"Jun", *b"Jul", *b"Aug", *b"Sep", *b"Oct", *b"Nov", *b"Dec",
];
