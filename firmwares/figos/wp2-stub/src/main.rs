#![no_std]
#![no_main]

use core::ffi::c_void;
use wp2_core::fs::{self, File};
use wp2_core::layout::{slot_path, stub_ram, DIR, LAUNCH_SHELL, LOADER_SLOT, SHELL_SLOT};
use wp2_core::pkg::HEADER_SIZE;
use wp2_stub::{view, StubHeader};

const PRELOAD: u32 = 2;
const DELETE: u32 = 4;
const FOCUS: u32 = 7;
const DEFOCUS: u32 = 8;
// JX402 1.0.0.73 (docs/recon.md, "figOS firmware, stage 1"): the stock pull-downs' gesture lock, a counter
const GESTURE_LOCK: usize = 0x1018_EE14;
const GESTURE_UNLOCK: usize = 0x1018_EEA4;
// the stock's SDFS reader (Actions SDK sdfs.c), for res_e: sd_fopen(path) -> file or NULL, sd_fread(file, buf, len),
// sd_fclose(file) (docs/recon.md, "figOS firmware, one image")
const SD_FOPEN: usize = 0x100F_59A8;
const SD_FREAD: usize = 0x100F_5B90;
const SD_FCLOSE: usize = 0x101B_B9BC;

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

// The firmware image carries the loader and figOS in res_e (/NAND:E, firmware.toml res_e): a package there whose
// header (with its body CRC) differs from the installed one is copied over it, once after each flash. The copy goes
// to the slot's .tmp file first, then replaces the package, as a BLE install does.
fn install(sd_path: &[u8], slot: u8) {
    let open: extern "C" fn(*const u8) -> *mut c_void = unsafe { core::mem::transmute(SD_FOPEN | 1) };
    let read: extern "C" fn(*mut c_void, *mut u8, i32) -> i32 = unsafe { core::mem::transmute(SD_FREAD | 1) };
    let close: extern "C" fn(*mut c_void) = unsafe { core::mem::transmute(SD_FCLOSE | 1) };
    let sd = open(sd_path.as_ptr());
    if sd.is_null() {
        return;
    }
    let mut buf = [0u8; 1024];
    let mut have = [0u8; HEADER_SIZE];
    let mut file: File = [0; 0x2C];
    let same = fs::open(&mut file, &slot_path(slot, false), fs::READ) >= 0 && {
        let ok = fs::read_exact(&mut file, &mut have);
        fs::close(&mut file);
        ok
    };
    let head = read(sd, buf.as_mut_ptr(), HEADER_SIZE as i32) == HEADER_SIZE as i32;
    if head && !(same && have == buf[..HEADER_SIZE]) {
        let tmp = slot_path(slot, true);
        fs::mkdir(DIR);
        fs::unlink(&tmp);
        if fs::open(&mut file, &tmp, fs::WRITE | fs::CREATE) >= 0 {
            let mut ok = fs::write(&mut file, &buf[..HEADER_SIZE]) == HEADER_SIZE as i32;
            while ok {
                let n = read(sd, buf.as_mut_ptr(), buf.len() as i32);
                if n <= 0 {
                    break;
                }
                ok = fs::write(&mut file, &buf[..n as usize]) == n;
            }
            ok &= fs::close(&mut file) >= 0;
            let pkg = slot_path(slot, false);
            if ok {
                fs::unlink(&pkg);
                ok = fs::rename(&tmp, &pkg) >= 0;
            }
            if !ok {
                fs::unlink(&tmp); // ponytail: a full disk keeps the old package (or none: the menu)
            }
        }
    }
    close(sd);
}

// view 16: the loader's view with the shell launched at once
extern "C" fn face(view_id: u32, msg: u32, data: *mut c_void) -> i32 {
    if msg == PRELOAD {
        // before the loader view starts the loader from L.pkg (view::wp2_view_proc below)
        install(b"/NAND:E/L.pkg\0", LOADER_SLOT);
        install(b"/NAND:E/S.pkg\0", SHELL_SLOT);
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
