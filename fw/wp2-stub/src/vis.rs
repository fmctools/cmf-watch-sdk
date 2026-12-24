//! Menu Visibility support (VIS_SLOT 0xFA -> /NAND:/wp2vis/V.pkg, view 0xF1, /NAND:/wp2vis/.stock-hidden).

use core::ffi::c_void;
use wp2_core::fs::{self, File};
use wp2_core::heap::{self, RES};
use wp2_core::layout::{stub_ram, VisRam, E_NOMEM, LOADER_SLOT, VIS_HIDDEN_PATH, VIS_MAGIC, VIS_UI_PATH};

const PRELOAD: u32 = 2;
const DELETE: u32 = 4;
const REFUSE: i32 = -2;
const ROWS: u32 = 25;

type Proc = extern "C" fn(u32, u32, *mut c_void) -> i32;

pub fn vis_ram() -> &'static mut VisRam {
    &mut stub_ram().vis
}

pub fn boot_init() {
    let v = vis_ram();
    unsafe { core::ptr::write_bytes(v as *mut VisRam, 0, 1) };
    v.magic = VIS_MAGIC;
}

pub fn ui_present() -> bool {
    let mut file: File = [0; 0x2C];
    if fs::open(&mut file, VIS_UI_PATH, fs::READ) < 0 {
        return false;
    }
    fs::close(&mut file);
    true
}

pub fn ensure_stock_mask() {
    let v = vis_ram();
    if v.stock_mask_ready != 0 {
        return;
    }
    let mut file: File = [0; 0x2C];
    let mut mask = [0u8; 4];
    if fs::open(&mut file, VIS_HIDDEN_PATH, fs::READ) >= 0 {
        if fs::read_exact(&mut file, &mut mask) {
            v.stock_hidden_mask = u32::from_le_bytes(mask);
        }
        fs::close(&mut file);
    }
    v.stock_mask_ready = 1;
}

pub fn stock_hidden(index: u32) -> bool {
    index < ROWS && vis_ram().stock_hidden_mask & (1u32 << index) != 0
}

fn call_pkg(block: u32, entry: u32, view_id: u32, msg: u32, data: *mut c_void) -> i32 {
    let f: Proc = unsafe { core::mem::transmute(((block + entry) | 1) as usize) };
    f(view_id, msg, data)
}

fn free_pkg(block: &mut u32, active: &mut u8) {
    unsafe { heap::free(RES, *block as *mut u8) };
    *block = 0;
    *active = 0;
}

/// View procedure registered for `VIS_VIEW_ID` (`0xF1`), loading `/NAND:/wp2vis/V.pkg`.
#[inline(never)]
pub extern "C" fn wp2_vis_view_proc(view_id: u32, msg: u32, data: *mut c_void) -> i32 {
    let ram = stub_ram();
    let vram = vis_ram();
    if msg == PRELOAD {
        if vram.ui_state == 1 {
            call_pkg(vram.ui_block, vram.ui_entry, view_id, DELETE, core::ptr::null_mut());
        }
        free_pkg(&mut vram.ui_block, &mut vram.ui_active);
        vram.ui_state =
            match wp2_core::load::load_path(VIS_UI_PATH, LOADER_SLOT, &mut ram.load_file, &mut ram.load_scratch) {
                Ok((block, h)) => {
                    vram.ui_block = block as u32;
                    vram.ui_size = h.image_size;
                    vram.ui_entry = h.entry;
                    1
                }
                Err(e) => {
                    if e == E_NOMEM { 3 } else { 2 }
                }
            };
    }
    if vram.ui_state != 1 {
        return REFUSE;
    }
    vram.ui_active = 1;
    let rc = call_pkg(vram.ui_block, vram.ui_entry, view_id, msg, data);
    if msg == PRELOAD && rc < 0 {
        free_pkg(&mut vram.ui_block, &mut vram.ui_active);
        vram.ui_state = 3;
        return REFUSE;
    }
    if msg == DELETE {
        free_pkg(&mut vram.ui_block, &mut vram.ui_active);
        vram.ui_state = 0;
    }
    rc
}

fn vis_glyph(px: i32, py: i32) -> i32 {
    let ay = (py.abs() - 12 * 16).abs().min(py.abs());
    let (mx, my) = ((px.abs() - 15 * 16).max(0), ay.max(0));
    let (qx, qy) = (px.abs() - 15 * 16, ay);
    crate::applist::isqrt(mx * mx + my * my) + qx.max(qy).min(0) - 3 * 16
}

pub fn draw_icon(out: &mut [u8]) {
    crate::applist::circle_icon(out, vis_glyph);
}
