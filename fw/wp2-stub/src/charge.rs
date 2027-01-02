//! Ember's Material 3 Expressive (Wear OS 6) charging screen, by @krtkygpta (github.com/krtkygpta/cmf-flint-firmware,
//! MIT): two-tone stacked clock digits (primary accent hour over crisp onSurface minute), a 12-lobed `SoftBurst` bolt
//! medallion paired with a tonal battery pill, secondary & tertiary tonal date chips, and a thick rounded rim charge
//! arc. Dirty-tracked so only changed fields redraw while charging. A tap or the crown closes it.

use core::ffi::c_void;
use core::mem::{size_of, transmute};
use wp2_core::shapes::Shape;

use crate::activity::{arc, at, text, INDICATOR};
use crate::font::{DIGITS, ICONS36, TEXT28, TEXT32};
use crate::shade::*;
use crate::stock::*;

const BOX: u32 = 0x106;
const STOCK_PROC: usize = 0x1006_8CA5;
const MSGBOX_CLOSE: usize = 0x101B_9EF7;
const CREATE: u32 = 0x19;
const GONE: [u32; 2] = [0x1A, 0x1B];
const REFRESH: u32 = 0x1C;
const USER_DATA: usize = 0x10;
const BOX_SIZE: usize = 0x130;

const PROP_BATTERY: u32 = 0x0A; // u8 percent, u8 charging
const RED: u32 = 0xF800;

// the root's children, in the order `layout` makes them
const ARC: i32 = 0;
const BAT_PILL: i32 = 1;   // child 0 = SoftBurst bolt medallion (child 0 = bolt), child 1 = percent
const HOUR: i32 = 2;
const MINUTE: i32 = 3;
const DAY_CHIP: i32 = 4;   // child 0 = day text (secondaryContainer)
const MONTH_CHIP: i32 = 5; // child 0 = month text (tertiaryContainer)

#[repr(C)]
struct State {
    timer: *mut u8,
    root: Obj,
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
    // 0: Thick rounded rim progress arc
    let ring = arc(o, 466, 16, 270, 360, 0);
    for part in [0, INDICATOR] {
        style(ring, LV_STYLE_ARC_ROUNDED, 1, part);
    }
    at(ring, 233, 233);

    // 1: M3 Expressive tonal battery pill with 12-lobed SoftBurst bolt medallion
    let bat = boxed(o, 164, 54, 27, p.surface_low.into());
    at(bat, 233, 86);
    let burst = shape_box(bat, 48, 48, Shape::SoftBurst, p.primary_container);
    align(burst, LEFT_MID, 4, 0);
    let bolt = label(burst, &ICONS36, "\u{E10A}\0".as_bytes());
    style(bolt, LV_STYLE_TEXT_COLOR, p.on_primary_container.into(), 0);
    align(bolt, CENTER, 0, 0);
    let pct = label(bat, &TEXT32, b"\0");
    style(pct, LV_STYLE_TEXT_COLOR, p.primary.into(), 0);
    align(pct, LEFT_MID, 60, 0);

    // 2..=3: Expressive two-tone stacked clock digits (primary accent hour, bright onSurface minute)
    let hour = text(o, &DIGITS, b"00\0", (233, 174), p.primary.into());
    let minute = text(o, &DIGITS, b"00\0", (233, 304), ON_SURFACE);

    // 4: Day chip in secondaryContainer
    let day_chip = boxed(o, 114, 48, 24, p.secondary_container.into());
    at(day_chip, 92, 238);
    let day = label(day_chip, &TEXT28, b"\0");
    style(day, LV_STYLE_TEXT_COLOR, p.on_secondary_container.into(), 0);
    align(day, CENTER, 0, 0);

    // 5: Month chip in tertiaryContainer (distinct M3E companion hue!)
    let month_chip = boxed(o, 92, 48, 24, p.tertiary_container.into());
    at(month_chip, 374, 238);
    let month = label(month_chip, &TEXT28, b"\0");
    style(month, LV_STYLE_TEXT_COLOR, p.on_tertiary_container.into(), 0);
    align(month, CENTER, 0, 0);

    for lab in [bolt, pct, hour, minute, day, month] {
        animate(lab, set_text_opa, 0, 255);
    }
    animate_ex(ring, light, 0, 255, 0, 420, false);
    pop_in(bat, -24, 30);
    pop_in(hour, 20, 70);
    pop_in(minute, 24, 120);
    slide_in_x(day_chip, -34, 150);
    slide_in_x(month_chip, 34, 150);
    on_click(o, tapped, 0);
}

extern "C" fn set_arc(ring: Obj, v: i32) {
    stock!(LV_ARC_SET_VALUE, fn(Obj, i32))(ring, v);
}

extern "C" fn light(ring: Obj, v: i32) {
    let primary = crate::accent::system().0;
    let track = wp2_core::accent::surface_pair(primary).0;
    let dim = |c: u16| {
        let part = |shift: u32, mask: u32| (u32::from(c) >> shift & mask) * v as u32 / 255 << shift;
        part(11, 31) | part(5, 63) | part(0, 31)
    };
    style(ring, LV_STYLE_ARC_COLOR, dim(track), 0);
    style(ring, LV_STYLE_ARC_COLOR, dim(primary), INDICATOR);
}

fn refresh(s: &mut State) {
    let o = s.root;
    if o.is_null() {
        return;
    }
    let percent = (prop(PROP_BATTERY) as u8).min(100);
    let p = palette();
    let accent = p.primary;
    if percent != s.percent || accent != s.accent {
        let first = s.percent == 0xFF;
        s.percent = percent;
        s.accent = accent;
        if first {
            animate_ex(child(o, ARC), set_arc, 0, percent.into(), 40, 680, false);
        } else {
            stock!(LV_ARC_SET_VALUE, fn(Obj, i32))(child(o, ARC), percent.into());
        }
        let bat = child(o, BAT_PILL);
        let burst = child(bat, 0);
        let (badge_bg, bolt_fg) = if percent <= 10 {
            (0x6062u16, RED)
        } else {
            (p.primary_container, u32::from(p.on_primary_container))
        };
        shape_set(burst, Shape::SoftBurst, badge_bg);
        style(child(burst, 0), LV_STYLE_TEXT_COLOR, bolt_fg, 0);
        style(child(bat, 1), LV_STYLE_TEXT_COLOR, if percent <= 10 { RED } else { p.primary.into() }, 0);
        style(child(o, HOUR), LV_STYLE_TEXT_COLOR, p.primary.into(), 0);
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
