#![no_std]
#![no_main]

use core::ffi::c_void;
use wp2_core::layout::{stub_ram, LAUNCH_SHELL};
use wp2_stub::{view, StubHeader};

const PRELOAD: u32 = 2;
const DELETE: u32 = 4;
const FOCUS: u32 = 7;
const DEFOCUS: u32 = 8;
// JX402 1.0.0.73 (docs/recon.md, "figOS firmware, stage 1"): the stock pull-downs' gesture lock, a counter
const GESTURE_LOCK: usize = 0x1018_EE14;
const GESTURE_UNLOCK: usize = 0x1018_EEA4;

#[unsafe(link_section = ".header")]
#[used]
static HEADER: StubHeader = StubHeader {
    face_proc: Some(face),
    // the face's neighbours the view cache would build behind figOS (~3.2 MiB): 1 and 22 are the pull-downs,
    // 208..211 the face's side cards
    refused: &[1, 22, 208, 209, 210, 211, 0, 0],
    ..wp2_stub::HEADER
};

fn lock(on: bool) {
    let f: extern "C" fn() = unsafe { core::mem::transmute((if on { GESTURE_LOCK } else { GESTURE_UNLOCK }) | 1) };
    f();
}

// view 16: the loader's view with the shell launched at once
extern "C" fn face(view_id: u32, msg: u32, data: *mut c_void) -> i32 {
    if msg == PRELOAD {
        stub_ram().launch = LAUNCH_SHELL;
    }
    // the stub has no writable statics: loader_focus (set by wp2_view_proc) keeps the stock counter balanced
    let focused = stub_ram().loader_focus != 0;
    match msg {
        FOCUS if !focused => lock(true),
        DEFOCUS | DELETE if focused => lock(false),
        _ => {}
    }
    view::wp2_view_proc(view_id, msg, data)
}
