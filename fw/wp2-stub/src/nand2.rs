// /NAND2:, a FAT volume in res_e past the SDFS res_e still carries (docs/recon.md "res_e as a second FAT volume").
// Only a firmware built with `nand2` (src/wp2apps/firmware.py) names FatFs volume 3 "NAND2"; on any other this finds
// no volume and does nothing. The FAT mount makes a file system only where it finds none (FR_NO_FILESYSTEM): a read
// error leaves the volume alone. The stock's sector cache needs firmware.NAND2_CACHE for a second disk.
use core::mem::transmute;
use wp2_core::fs::{self, File};
use wp2_core::layout::{name_slot, slot_path, stub_ram, DIR, DIR2, LOADER_SLOT, VOLUME_MOUNTED};
use wp2_core::pkg::{parse_header, HEADER_SIZE};
use wp2_core::stock;

// FatFs VolumeStr[3] (stock "USB"): firmware.py points it at "NAND2\0\0\0/NAND2:\0"
const VOLUME_STR: u32 = 0x101F_B1CC;
const PART_GET: u32 = 0x100F_727D; // partition_get(storage, file_id) -> entry + 0x10: {+0xC offset, +0x10 size}
const DISK_GET: u32 = 0x100F_4EAD; // disk_access_get_di(name)
const DISK_REGISTER: u32 = 0x100F_4F09;
const DISK_READ: u32 = 0x101B_B773; // disk_access_read(name, buf, sector, count)
const DISK_NAND: u32 = 0x3800_19E8; // the stock "NAND" disk_info (udisk): ops and sector size to copy
const FS_MOUNT: u32 = 0x1010_77FD;
const FS_FIND_MOUNT: u32 = wp2_core::stock::FS_FIND_MOUNT;
const ALLOC: u32 = 0x1014_6A3D; // zeroed k_heap block (docs/recon.md "View data")
const FREE: u32 = 0x101C_E04B;
const RES_E: u32 = 14;
const NAND: u32 = 2;
/// The FAT starts this far into res_e; the build refuses a res_e SDFS bigger (src/wp2apps/build.py NAND2_RESERVE).
pub const RESERVE: u32 = 16 << 20;
const WATCHDOG_CLEAR: u32 = 0x1010_5211; // the stock's 11 s watchdog, which a stuck ui_service trips
const DISK_SIZE: usize = 0x20;
const MOUNT_SIZE: usize = 0x24;
const FATFS_SIZE: usize = 0x250;

#[derive(Clone, Copy, PartialEq)]
#[repr(u8)]
pub enum State {
    /// the firmware has no NAND2 volume
    None = 0,
    /// the volume would not mount: the apps stay on /NAND:
    Blank = 1,
    Mounted = VOLUME_MOUNTED,
    /// res_e's SDFS reaches into the volume's area: never touched
    Blocked = 3,
    /// mounted, but app slots' files are still in /NAND:/wp2apps (a copy failed): the next boot goes on
    Pending = 4,
}

fn name() -> Option<*const u8> {
    let p = unsafe { (VOLUME_STR as *const *const u8).read() };
    let s = unsafe { core::slice::from_raw_parts(p, 16) };
    (s == b"NAND2\0\0\0/NAND2:\0").then_some(p)
}

fn mounted(mnt: *const u8) -> bool {
    let find: extern "C" fn(*mut u32, *const u8, *mut usize) -> i32 = unsafe { transmute(FS_FIND_MOUNT as usize) };
    let mut mp = 0;
    find(&mut mp, mnt, core::ptr::null_mut()) >= 0
}

// res_e's disk past RESERVE, registered once; Err(Blocked) when the SDFS at res_e's start is not ours to pass
fn disk(name: *const u8) -> Result<(), State> {
    let get: extern "C" fn(*const u8) -> *mut u32 = unsafe { transmute(DISK_GET as usize) };
    let known = get(name);
    if !known.is_null() {
        // a refused res_e left its disk at zero sectors
        return if unsafe { known.add(5).read() } == 0 { Err(State::Blocked) } else { Ok(()) };
    }
    let part: extern "C" fn(u32, u32) -> *const u32 = unsafe { transmute(PART_GET as usize) };
    let e = part(NAND, RES_E);
    if e.is_null() {
        return Err(State::Blocked);
    }
    let (off, size) = unsafe { (((e as u32 + 0xC) as *const u32).read(), ((e as u32 + 0x10) as *const u32).read()) };
    if size <= RESERVE || off % 512 != 0 {
        return Err(State::Blocked);
    }
    let alloc: extern "C" fn(u32) -> *mut u32 = unsafe { transmute(ALLOC as usize) };
    let di = alloc(DISK_SIZE as u32);
    if di.is_null() {
        return Err(State::Blocked);
    }
    unsafe {
        core::ptr::copy_nonoverlapping(DISK_NAND as *const u8, di.cast::<u8>(), DISK_SIZE);
        di.write(0); // dnode
        di.add(1).write(0);
        di.add(2).write(name as u32);
        di.add(4).write(off >> 9);
        di.add(5).write(size >> 9);
    }
    let register: extern "C" fn(*mut u32) -> i32 = unsafe { transmute(DISK_REGISTER as usize) };
    let free: extern "C" fn(*mut u32) = unsafe { transmute(FREE as usize) };
    if register(di) < 0 {
        free(di);
        return Err(State::Blocked);
    }
    // sector 0 is res_e's SDFS header {"sdfs.bin", count, size}: the FAT goes only past all of it
    let read: extern "C" fn(*const u8, *mut u8, u32, u32) -> i32 = unsafe { transmute(DISK_READ as usize) };
    let mut head = [0u8; 512];
    let rc = read(name, head.as_mut_ptr(), 0, 1);
    let end = u32::from_le_bytes([head[16], head[17], head[18], head[19]]);
    unsafe {
        // ponytail: a refused res_e keeps a zero-length disk registered until reboot; the name stays taken either way
        let ok = rc == 0 && &head[..8] == b"sdfs.bin" && end <= RESERVE;
        di.add(4).write(if ok { (off + RESERVE) >> 9 } else { 0 });
        di.add(5).write(if ok { (size - RESERVE) >> 9 } else { 0 });
        if !ok {
            return Err(State::Blocked);
        }
    }
    Ok(())
}

/// At boot, before anything reads an app slot (wfguard.rs): mounts the volume, made if there is none, moves the app
/// slots' files from /NAND: to it and puts the firmware's own App Loader in place of an older one, which would look for
/// the apps on /NAND:. A cut in the move leaves the apps where they are half way (Pending) and the next boot goes on:
/// a file is deleted only after its copy is whole. Once per flash this takes the boot some seconds.
pub fn boot() {
    let mut s = mount_volume();
    if s == State::Mounted {
        let mut names = [[0u8; NAME]; BATCH];
        move_apps(&mut names);
        if app_names(&mut names) > 0 {
            s = State::Pending;
        } else {
            install_loader();
        }
    }
    stub_ram().volume = s as u8;
}

// Ember's and Cinder's res_e carry the App Loader (firmware.toml `res_e`); one from the store with the same version or newer stays
// (WP2_LOADER_VERSION, scripts/build-fw)
const BUNDLED: &[u8] = b"/NAND:E/L.pkg\0";

fn install_loader() {
    let new = loader_version(BUNDLED);
    let (pkg, tmp) = (slot_path(LOADER_SLOT, false), slot_path(LOADER_SLOT, true));
    if new.is_none() || loader_version(&pkg) >= new {
        return;
    }
    fs::mkdir(DIR);
    if copy(BUNDLED, &tmp) {
        fs::unlink(&pkg);
        fs::rename(&tmp, &pkg);
    } else {
        fs::unlink(&tmp);
    }
}

fn loader_version(path: &[u8]) -> Option<u32> {
    let mut file: File = [0; 0x2C];
    let mut head = [0u8; HEADER_SIZE];
    if fs::open(&mut file, path, fs::READ) < 0 {
        return None;
    }
    let ok = fs::read_exact(&mut file, &mut head);
    fs::close(&mut file);
    parse_header(&head).ok().filter(|_| ok).map(|h| h.version)
}

const NAME: usize = 24;
const BATCH: usize = 4;
const DIRENT: usize = 264; // fs_readdir's entry: type, then the name (wp2-loader owner.rs)

// up to BATCH names of app slots' files in /NAND:/wp2apps ("3.pkg", "3_notes"; not L, M, S, W or settings)
fn app_names(names: &mut [[u8; NAME]; BATCH]) -> usize {
    let open: extern "C" fn(*mut u32, *const u8) -> i32 = unsafe { transmute(stock::FS_OPENDIR as usize) };
    let read: extern "C" fn(*mut u32, *mut u32) -> i32 = unsafe { transmute(stock::FS_READDIR as usize) };
    let close: extern "C" fn(*mut u32) -> i32 = unsafe { transmute(stock::FS_CLOSEDIR as usize) };
    let mut dir = [0u32; 4];
    if open(dir.as_mut_ptr(), DIR.as_ptr()) < 0 {
        return 0;
    }
    let mut entry = [0u32; DIRENT / 4];
    let mut n = 0;
    while n < BATCH && read(dir.as_mut_ptr(), entry.as_mut_ptr()) >= 0 {
        let raw = unsafe { core::slice::from_raw_parts(entry.as_ptr().cast::<u8>(), DIRENT) };
        let len = raw[1..257].iter().position(|&c| c == 0).unwrap_or(256);
        if len == 0 {
            break;
        }
        let name = &raw[1..1 + len];
        if len >= 2 && len < NAME && name_slot(name[0]).is_some() && matches!(name[1], b'.' | b'_') {
            names[n] = [0; NAME];
            names[n][..len].copy_from_slice(name);
            n += 1;
        }
    }
    close(dir.as_mut_ptr());
    n
}

fn path(dir: &[u8], name: &[u8; NAME]) -> [u8; 48] {
    let mut p = [0u8; 48];
    let d = dir.len() - 1;
    let len = name.iter().position(|&c| c == 0).unwrap_or(NAME);
    p[..d].copy_from_slice(&dir[..d]);
    p[d] = b'/';
    p[d + 1..d + 1 + len].copy_from_slice(&name[..len]);
    p
}

// each app slot's file is copied to /NAND2:/wp2apps, then deleted from /NAND:; a failed copy stops (Pending)
fn move_apps(names: &mut [[u8; NAME]; BATCH]) {
    let rc = fs::mkdir(DIR2);
    if rc < 0 && rc != -17 {
        return;
    }
    // a pass per BATCH files: 64 passes cover every slot's files many times over
    for _ in 0..64 {
        let n = app_names(names);
        if n == 0 {
            return;
        }
        for name in &names[..n] {
            let (from, to) = (path(DIR, name), path(DIR2, name));
            if !copy(&from, &to) {
                fs::unlink(&to);
                return;
            }
            fs::unlink(&from);
        }
    }
}

const CHUNK: u32 = 4096;

fn copy(from: &[u8], to: &[u8]) -> bool {
    let alloc: extern "C" fn(u32) -> *mut u8 = unsafe { transmute(ALLOC as usize) };
    let free: extern "C" fn(*mut u8) = unsafe { transmute(FREE as usize) };
    let feed: extern "C" fn() = unsafe { transmute(WATCHDOG_CLEAR as usize) };
    let (mut src, mut dst): (File, File) = ([0; 0x2C], [0; 0x2C]);
    if fs::open(&mut src, from, fs::READ) < 0 {
        return false;
    }
    fs::unlink(to);
    let p = alloc(CHUNK);
    if p.is_null() || fs::open(&mut dst, to, fs::WRITE | fs::CREATE) < 0 {
        if !p.is_null() {
            free(p);
        }
        fs::close(&mut src);
        return false;
    }
    let buf = unsafe { core::slice::from_raw_parts_mut(p, CHUNK as usize) };
    let ok = loop {
        feed();
        let n = fs::read(&mut src, buf);
        if n <= 0 {
            break n == 0;
        }
        if fs::write(&mut dst, &buf[..n as usize]) != n {
            break false;
        }
    };
    free(p);
    fs::close(&mut src);
    let ok = ok && fs::sync(&mut dst) >= 0;
    fs::close(&mut dst) >= 0 && ok
}

fn mount_volume() -> State {
    let Some(name) = name() else { return State::None };
    let mnt = unsafe { name.add(8) };
    if mounted(mnt) {
        return State::Mounted;
    }
    if let Err(s) = disk(name) {
        return s;
    }
    let alloc: extern "C" fn(u32) -> *mut u8 = unsafe { transmute(ALLOC as usize) };
    let m = alloc((MOUNT_SIZE + FATFS_SIZE) as u32);
    if m.is_null() {
        return State::Blank;
    }
    unsafe {
        let w = m.cast::<u32>();
        w.add(2).write(0); // FS_FATFS
        w.add(3).write(mnt as u32);
        w.add(4).write(m.add(MOUNT_SIZE) as u32);
        // flags (+0x20) 0: not NO_FORMAT
    }
    let fs_mount: extern "C" fn(*mut u8) -> i32 = unsafe { transmute(FS_MOUNT as usize) };
    if fs_mount(m) == 0 {
        return State::Mounted;
    }
    let free: extern "C" fn(*mut u8) = unsafe { transmute(FREE as usize) };
    free(m);
    State::Blank
}
