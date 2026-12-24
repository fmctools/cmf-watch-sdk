//! Ember's outline of a slot in the watch face editor (header version 21, `slot_frame`): figOS's dashes in the user's
//! accent. The stock's is a picture in the face's file, a red line; its simple_img stays, it is what is tapped, and
//! only its drawing is ours. The shape is the picture's (wp2_core::dashes).

use core::mem::transmute;
use wp2_core::dashes::{self, WIDTH};
use wp2_core::stock::*;

use crate::accent;

const SET_SRC: usize = 0x1005_A02D; // simple_img_set_src(img, dsc)
const CLASS: usize = 0x101E_ADC4; // simple_img
const EVENT: usize = 0x1005_9DE9; // its event callback
const EVENT_DRAW_CTX: usize = 0x1012_5DA9;
const ARC_DSC_INIT: usize = 0x101C_7711;
const DRAW_ARC: usize = 0x101C_772D; // (ctx, dsc, centre, outer radius, start, end)
const RECT_DSC_INIT: usize = 0x1012_EBB1;
const DRAW_RECT: usize = 0x101C_8485; // (ctx, dsc, area)

const DRAW_MAIN: u32 = 0x15;
const OPA: u32 = 204; // figOS's 0.8
const TRUE_COLOR_ALPHA: u32 = 5;

/// lv_obj_class_t: simple_img's, with our event callback.
#[repr(C)]
struct Class {
    base: usize,
    ctor: usize,
    dtor: usize,
    user: usize,
    event: extern "C" fn(*const u8, *mut u8),
    size: [u32; 3],
}
static DASHED: Class =
    Class { base: 0x101F_B27C, ctor: 0x101A_CAA5, dtor: 0, user: 0, event, size: [0x2000_07D1, 0x2000_07D1, 0x540] };

macro_rules! stock {
    ($addr:expr, fn($($t:ty),*) $(-> $r:ty)?) => {
        unsafe { transmute::<usize, extern "C" fn($($t),*) $(-> $r)?>($addr as usize) }
    };
}

/// Replaces `bl simple_img_set_src` at 0x100DD9DC, where a face's frame gets its picture.
pub extern "C" fn wp2_slot_frame(img: *mut u8, dsc: *const u8) {
    stock!(SET_SRC, fn(*mut u8, *const u8))(img, dsc);
    unsafe { *(img as *mut *const Class) = &DASHED };
}

extern "C" fn event(_: *const u8, e: *mut u8) {
    if stock!(LV_EVENT_GET_CODE, fn(*mut u8) -> u32)(e) != DRAW_MAIN {
        return stock!(EVENT, fn(*const u8, *mut u8))(CLASS as *const u8, e);
    }
    draw(
        stock!(EVENT_DRAW_CTX, fn(*mut u8) -> *mut u8)(e),
        stock!(LV_EVENT_GET_TARGET, fn(*mut u8) -> *mut u8)(e) as *const u32,
    );
}

fn draw(ctx: *mut u8, img: *const u32) {
    // lv_obj_t +0x14: its area
    let [x1, y1, x2, y2] = unsafe { *(img.add(0x14 / 4) as *const [i32; 4]) };
    let (w, h) = (x2 - x1 + 1, y2 - y1 + 1);
    let r = dashes::radius(w, h, solid(img, w, h));

    let color = u32::from(accent::system().0);
    // lv_draw_arc_dsc_t: color, +4 width, +0x10 opacity; lv_draw_rect_dsc_t: radius, +5 opacity, +6 color
    let (mut arc, mut line) = ([0u32; 0x18 / 4], [0u32; 0x4C / 4]);
    stock!(ARC_DSC_INIT, fn(*mut u32))(arc.as_mut_ptr());
    stock!(RECT_DSC_INIT, fn(*mut u32))(line.as_mut_ptr());
    arc[0] = color;
    arc[1] = WIDTH as u32;
    arc[4] = arc[4] & !0xFF | OPA;
    line[1] = line[1] & 0xFF | OPA << 8 | color << 16;

    let n = dashes::count(w - 2 * r);
    for i in 0..n {
        let (a, b) = dashes::dash(w - 2 * r, n, i);
        for y in [y1, y2 - WIDTH + 1] {
            rect(ctx, &line, [x1 + r + a, y, x1 + r + b - 1, y + WIDTH - 1]);
        }
    }
    let n = dashes::count(h - 2 * r);
    for i in 0..n {
        let (a, b) = dashes::dash(h - 2 * r, n, i);
        for x in [x1, x2 - WIDTH + 1] {
            rect(ctx, &line, [x, y1 + r + a, x + WIDTH - 1, y1 + r + b - 1]);
        }
    }
    let n = dashes::count(r * 11 / 7);
    let corners = [(x2 - r + 1, y2 - r + 1), (x1 + r, y2 - r + 1), (x1 + r, y1 + r), (x2 - r + 1, y1 + r)];
    for (at, (x, y)) in (0u32..).step_by(90).zip(corners) {
        for i in 0..n {
            let (a, b) = dashes::dash(90, n, i);
            stock!(DRAW_ARC, fn(*mut u8, *const u32, *const [i32; 2], u32, u32, u32))(
                ctx,
                arc.as_ptr(),
                &[x, y],
                r as u32,
                at + a as u32,
                at + b as u32,
            );
        }
    }
}

fn rect(ctx: *mut u8, dsc: &[u32; 0x4C / 4], area: [i32; 4]) {
    stock!(DRAW_RECT, fn(*mut u8, *const u32, *const [i32; 4]))(ctx, dsc.as_ptr(), &area);
}

/// The pixels of the picture's diagonal: more than half opaque. A picture that is not `w` by `h` with an alpha byte
/// after its RGB565 has none.
fn solid(img: *const u32, w: i32, h: i32) -> impl Fn(i32) -> bool {
    // simple_img +0x2C: lv_img_dsc_t {cf : 5, 0 : 5, w : 11, h : 11, size, pixels}
    let dsc = unsafe { *img.add(0x2C / 4) } as *const u32;
    let [head, size, pixels] = if dsc.is_null() { [0; 3] } else { unsafe { *(dsc as *const [u32; 3]) } };
    let ok = head & 0x1F == TRUE_COLOR_ALPHA
        && (head >> 10 & 0x7FF, head >> 21) == (w as u32, h as u32)
        && size >= (w * h * 3) as u32
        && pixels != 0;
    move |i| ok && unsafe { *(pixels as *const u8).add((i * (w + 1) * 3 + 2) as usize) } > 127
}
