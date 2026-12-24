// Built-in emoji (docs/emoji.md): the stock text font sans32 takes its emoji from the font that FUN_10182950 opens at
// boot. Its `bl fs_open` (0x101829A8) comes here. A firmware can carry its own emoji in flash (`emoji_rom`, header
// version 14, written by wp2apps): the open then hands the reader a file of its own, a mount whose file system table
// reads the font out of the ROM. Zephyr's fs_read/fs_seek/fs_tell/fs_close call `file.mp->fs->read` etc., so the
// stock reader needs no other hook. The position lives in `file.filep`. Without a ROM it is the stock file. The stock
// path still names the font everywhere else (its 24 KiB glyph cache size is looked up by that name).
use core::mem::transmute;
use wp2_core::emoji::{Rom, ROM_HEAD};
use wp2_core::fs;
use wp2_core::layout::{data_path, slot_path, EMOJI_SLOT};
use wp2_core::stock::FS_OPEN;

pub extern "C" fn wp2_emoji_open(file: *mut u8, path: *const u8, flags: u32) -> i32 {
    // an emoji pack installed on stubs 15..32 (up to 2.8 MB), and one that waited for this boot: no longer read
    fs::unlink(&slot_path(EMOJI_SLOT, false));
    fs::unlink(&data_path(EMOJI_SLOT, true));
    if rom().is_some() {
        // what fs_open sets: filep, mp, flags, and the "open" byte at 9 that fs_close clears
        unsafe {
            (file as *mut u32).write(0);
            (file.add(4) as *mut &Mount).write(&MOUNT);
            file.add(8).write(flags as u8);
            file.add(9).write(0);
        }
        return 0;
    }
    let open: extern "C" fn(*mut u8, *const u8, u32) -> i32 = unsafe { transmute(FS_OPEN as usize) };
    open(file, path, flags)
}

fn rom() -> Option<Rom<'static>> {
    let at = unsafe { core::ptr::read_volatile(crate::header_rom()) } as usize;
    if at == 0 {
        return None;
    }
    let first = unsafe { &*(at as *const [u8; ROM_HEAD]) };
    let len = Rom::len(first)?;
    Rom::parse(unsafe { core::slice::from_raw_parts(at as *const u8, len) })
}

// struct fs_mount_t: the stock fs_* read only `fs` at +0x1C
#[repr(C)]
struct Mount {
    _before: [u32; 7],
    fs: &'static Ops,
}

// struct fs_file_system_t up to close; a null entry answers -ENOTSUP in the stock fs_*
#[repr(C)]
struct Ops {
    open: usize,
    read: extern "C" fn(*mut u32, *mut u8, usize) -> isize,
    write: usize,
    lseek: extern "C" fn(*mut u32, i32, i32) -> i32,
    tell: extern "C" fn(*mut u32) -> i32,
    truncate: usize,
    sync: usize,
    close: extern "C" fn(*mut u32) -> i32,
}

static OPS: Ops = Ops { open: 0, read: rom_read, write: 0, lseek: rom_lseek, tell: rom_tell, truncate: 0, sync: 0,
                        close: rom_close };
static MOUNT: Mount = Mount { _before: [0; 7], fs: &OPS };

const EINVAL: i32 = -22;

extern "C" fn rom_read(file: *mut u32, out: *mut u8, len: usize) -> isize {
    let Some(rom) = rom() else { return EINVAL as isize };
    let pos = unsafe { file.read() };
    let n = rom.read(pos, unsafe { core::slice::from_raw_parts_mut(out, len) });
    unsafe { file.write(pos + n as u32) };
    n as isize
}

extern "C" fn rom_lseek(file: *mut u32, off: i32, whence: i32) -> i32 {
    let Some(rom) = rom() else { return EINVAL };
    let base = match whence {
        0 => 0,
        1 => (unsafe { file.read() }) as i64,
        2 => rom.size() as i64,
        _ => return EINVAL,
    };
    match base + off as i64 {
        p if (0..=rom.size() as i64).contains(&p) => {
            unsafe { file.write(p as u32) };
            0
        }
        _ => EINVAL,
    }
}

extern "C" fn rom_tell(file: *mut u32) -> i32 {
    unsafe { file.read() as i32 }
}

extern "C" fn rom_close(_: *mut u32) -> i32 {
    0
}
