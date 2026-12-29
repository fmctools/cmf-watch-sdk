//! Ember's charging screen, by @krtkygpta (github.com/krtkygpta/cmf-flint-firmware, MIT), after the Pixel Watch's: the
//! time in two huge rows, the day on the left, the month on the right, the bolt and the percent above and the charge as
//! an arc of the accent at the rim. It fades in; a tap or the crown closes it, the next wake on the charger brings it back.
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
/// LVGL's hidden flag (activity.rs's hide): kept on every stock object from CREATE on — see hide_stock
const HIDDEN: u32 = 1;
// what the box's proc gets
const CREATE: u32 = 0x19;
const GONE: [u32; 2] = [0x1A, 0x1B];
const REFRESH: u32 = 0x1C;
/// lv_obj_t's user_data: the box's own memory, zeroed, as big as the stock's table says for 0x106
const USER_DATA: usize = 0x10;
const BOX_SIZE: usize = 0x130;

const PROP_BATTERY: u32 = 0x0A; // u8 percent, u8 charging
const WHITE: u32 = 0xFFFF;
const GREY: u32 = 0x9CD3;
/// the arc's part still to do, and the danger red at 10 % and below: the stock screen's
const TRACK: u16 = 0x2124;
const RED: u32 = 0xF800;

// the root's children, in the order `layout` makes them
const ARC: i32 = 0;
const BOLT: i32 = 1;
const PERCENT: i32 = 2;
const HOUR: i32 = 3;
const MINUTE: i32 = 4;
const DAY: i32 = 5;
const MONTH: i32 = 6;

#[repr(C)]
struct State {
    timer: *mut u8,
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
            hide_stock(o, root);
            refresh(root);
            state(o).timer =
                stock!(LV_TIMER_CREATE, fn(extern "C" fn(*const Obj), u32, Obj) -> *mut u8)(tick, 1000, root);
        }
        // its caller deletes what is in the box
        _ if GONE.contains(&event) => {
            let timer = core::mem::replace(&mut state(o).timer, core::ptr::null_mut());
            if !timer.is_null() {
                stock!(LV_TIMER_DEL, fn(*mut u8))(timer);
            }
        }
        REFRESH => refresh(child(o, 0)),
        _ => return stock!(STOCK_PROC, fn(u32, u32, *mut c_void, Obj) -> i32)(id, event, arg, o),
    }
    0
}

/// lv_timer_t: period, last run, callback, user_data
extern "C" fn tick(timer: *const Obj) {
    refresh(unsafe { *timer.add(3) })
}

extern "C" fn tapped(_e: *mut u8) {
    stock!(MSGBOX_CLOSE, fn(u32, u32))(BOX, 0);
}

/// The stock's objects in the box stay hidden, always: our root covers the panel while shown, and the
/// view under the box is the face while closed — a tap goes there, never to the stock's charging
/// animation showing through a gap our fade leaves. They stay alive for the stock's own delete.
fn hide_stock(o: Obj, ours: Obj) {
    let n = stock!(LV_OBJ_GET_CHILD_CNT, fn(Obj) -> u32)(o) as i32;
    for i in 0..n {
        let c = child(o, i);
        if !c.is_null() && c != ours {
            stock!(LV_OBJ_ADD_FLAG, fn(Obj, u32))(c, HIDDEN);
        }
    }
}

fn layout(o: Obj) {
    let ring = arc(o, 466, 14, 270, 360, 0);
    for part in [0, INDICATOR] {
        style(ring, LV_STYLE_ARC_ROUNDED, 1, part);
    }
    at(ring, 233, 233);
    text(o, &ICONS36, "\u{E10A}\0".as_bytes(), (196, 92), WHITE);
    text(o, &TEXT28, b"\0", (252, 92), GREY);
    text(o, &DIGITS, b"00\0", (233, 164), WHITE);
    text(o, &DIGITS, b"00\0", (233, 302), WHITE);
    text(o, &TEXT28, b"\0", (104, 233), GREY);
    text(o, &TEXT28, b"\0", (362, 233), GREY);
    for i in BOLT..=MONTH {
        animate(child(o, i), set_text_opa, 0, 255);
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

fn refresh(o: Obj) {
    let percent = (prop(PROP_BATTERY) as u8).min(100);
    stock!(LV_ARC_SET_VALUE, fn(Obj, i32))(child(o, ARC), percent.into());
    let bolt = if percent <= 10 { RED } else { crate::accent::system().0.into() };
    style(child(o, BOLT), LV_STYLE_TEXT_COLOR, bolt, 0);
    let [a, b] = digits(percent);
    let from = if percent == 100 { 0 } else if percent > 9 { 1 } else { 2 };
    set_text(child(o, PERCENT), &[b'1', a, b, b'%', 0][from..]);

    let mut t = [0u8; 16];
    stock!(LOCAL_TIME, fn(*mut u8))(t.as_mut_ptr());
    let [_, minute, hour, day, month, weekday, ..] = t;
    let hour = if prop(PROP_12H) == 1 { (hour + 11) % 12 + 1 } else { hour };
    for (i, v) in [(HOUR, hour), (MINUTE, minute)] {
        let [a, b] = digits(v);
        set_text(child(o, i), &[a, b, 0]);
    }
    let ([a, b], [x, y, z]) = (digits(day), WEEKDAYS[usize::from(weekday % 7)]);
    set_text(child(o, DAY), &[a, b, b' ', x, y, z, 0][usize::from(day < 10)..]);
    let [x, y, z] = MONTHS[usize::from(month.wrapping_sub(1) % 12)];
    set_text(child(o, MONTH), &[x, y, z, 0]);
}

const WEEKDAYS: [[u8; 3]; 7] = [*b"Sun", *b"Mon", *b"Tue", *b"Wed", *b"Thu", *b"Fri", *b"Sat"];
const MONTHS: [[u8; 3]; 12] = [
    *b"Jan", *b"Feb", *b"Mar", *b"Apr", *b"May", *b"Jun", *b"Jul", *b"Aug", *b"Sep", *b"Oct", *b"Nov", *b"Dec",
];
