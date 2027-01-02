// Built-in emoji for Watch 3 Pro (jx402_08 1.0.1.77): the stock text font sans36 opens /NAND:C/emoji28.font at
// boot via `bl fs_open` at 0x10196480. This hook serves:
//   1. /NAND:/wp2apps/emoji28.font if the user placed a custom font file on writable NAND;
//   2. otherwise the built-in ROM appended to app.bin (`HEADER.emoji_rom`, WP2E or WP3E adaptive palette+RLE);
//   3. otherwise the stock /NAND:C/emoji28.font.
//
// WP3's Zephyr fs_mount_t (`mp->fs` at +0x1C) and fs_file_system_t (read +0x04, lseek +0x0C, tell +0x10, close +0x1C)
// match WP2's layout, so no other stock font hooks are needed.
use core::mem::transmute;
use wp2_core::emoji::{Rom, ROM_HEAD};
use wp2_core::model::WP3 as M;

const CUSTOM_NAND_PATH: &[u8] = b"/NAND:/wp2apps/emoji28.font\0";

pub extern "C" fn wp3_emoji_open(file: *mut u8, path: *const u8, flags: u32) -> i32 {
    let open: extern "C" fn(*mut u8, *const u8, u32) -> i32 = unsafe { transmute(M.fs_open as usize) };
    // Allow an optional uncompressed override dropped onto writable NAND.
    if open(file, CUSTOM_NAND_PATH.as_ptr(), flags) >= 0 {
        return 0;
    }
    if rom().is_some() {
        unsafe {
            (file as *mut u32).write(0);
            (file.add(4) as *mut &Mount).write(&MOUNT);
            file.add(8).write(flags as u8);
            file.add(9).write(0);
        }
        return 0;
    }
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

#[repr(C)]
struct Mount {
    _before: [u32; 7],
    fs: &'static Ops,
}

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

static OPS: Ops = Ops {
    open: 0,
    read: rom_read,
    write: 0,
    lseek: rom_lseek,
    tell: rom_tell,
    truncate: 0,
    sync: 0,
    close: rom_close,
};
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

// ---------------------------------------------------------------------------
// Global Twemoji + BMP emoji hooks for ALL native LVGL apps & stock views
// ---------------------------------------------------------------------------

const EMOJI_FONT_PATH: &[u8] = b"/NAND:C/emoji28.font\0";
const SET_EMOJI_FONT: usize = 0x1019_94F1;
const BITMAP_EMOJI_OPEN: usize = 0x1019_6425;
const SET_EMOJI_RESUME: usize = 0x1019_9543;
const LABEL_SET_TEXT_RESUME: usize = 0x1014_C3D5;

/// Attaches the singleton Twemoji ROM (`0x3805CB30`) to any newly opened `lv_font_t` if not already attached.
#[unsafe(no_mangle)]
extern "C" fn wp3_attach_emoji_font(font: *mut u8) {
    if font.is_null() {
        return;
    }
    let dsc = unsafe { *(font.add(0x1C) as *const *const u32) };
    if dsc.is_null() {
        return;
    }
    if unsafe { *dsc.add(2) } != 0 {
        return; // already has an emoji font attached
    }
    let set_emoji: extern "C" fn(*mut u8, *const u8) -> i32 = unsafe { transmute(SET_EMOJI_FONT) };
    let _ = set_emoji(font, EMOJI_FONT_PATH.as_ptr());
}

/// Replaces `bfc r3, #0, #2` at `0x101997B6` (success exit of `lvgl_bitmap_font_open` `0x101996E8`).
/// At entry: `r5` = `lv_font_t *`, `r3` = `*(r5 + 0x10)`, stack holds `{r3, r4, r5, r6, r7, lr}`.
#[unsafe(naked)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wp3_font_open_tail() {
    core::arch::naked_asm!(
        "bfc r3, #0, #2",
        "strb r3, [r5, #0x10]",
        "mov r0, r5",
        "bl {attach}",
        "movs r0, #0",
        "pop {{r3, r4, r5, r6, r7, pc}}",
        attach = sym wp3_attach_emoji_font,
    )
}

/// Replaces `mov r0, r4; bl 0x10196424` (6 bytes at `0x1019953C..0x10199542`) inside `lvgl_bitmap_font_set_emoji_font`.
/// Prevents double-opening (refcount leak) when stock code calls `set_emoji_font` on a font already attached by
/// `wp3_font_open_tail`.
#[unsafe(naked)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wp3_set_emoji_open_guard() {
    core::arch::naked_asm!(
        "ldr r0, [r5, #8]",
        "cbz r0, 1f",
        "movs r0, #0",
        "pop {{r3, r4, r5, pc}}",
        "1:",
        "mov r0, r4",
        "movw r12, #{open_lo}",
        "movt r12, #{open_hi}",
        "blx r12",
        "movw r12, #{ret_lo}",
        "movt r12, #{ret_hi}",
        "bx r12",
        open_lo = const (BITMAP_EMOJI_OPEN & 0xFFFF),
        open_hi = const (BITMAP_EMOJI_OPEN >> 16),
        ret_lo = const (SET_EMOJI_RESUME & 0xFFFF),
        ret_hi = const (SET_EMOJI_RESUME >> 16),
    )
}

/// Trampoline executing displaced `push {r4, r5, r6, r7, lr}; mov r4, r0` before jumping to `0x1014C3D5`.
#[unsafe(naked)]
pub unsafe extern "C" fn stock_lv_label_set_text(_obj: *mut u8, _text: *const u8) {
    core::arch::naked_asm!(
        "push {{r4, r5, r6, r7, lr}}",
        "mov r4, r0",
        "movw r12, #{ret_lo}",
        "movt r12, #{ret_hi}",
        "bx r12",
        ret_lo = const (LABEL_SET_TEXT_RESUME & 0xFFFF),
        ret_hi = const (LABEL_SET_TEXT_RESUME >> 16),
    )
}

#[inline(never)]
fn set_text_utf8(obj: *mut u8, src: &[u8]) {
    let mut buf = [0u8; 512];
    let n = wp2_core::emoji::sanitize_notification(&mut buf[..511], src);
    buf[n] = 0;
    unsafe { stock_lv_label_set_text(obj, buf.as_ptr()) };
}

/// Replaces `push {r4, r5, r6, r7, lr}; mov r4, r0` at `0x1014C3D0` (`lv_label_set_text`).
/// Pure ASCII takes the zero-overhead direct path; UTF-8 strings run through `sanitize_notification` so BMP
/// emojis (`< U+1F300`) and VS16/ZWJ sequences render in full color in every LVGL app and stock screen.
pub extern "C" fn wp3_lv_label_set_text(obj: *mut u8, text: *const u8) {
    if text.is_null() {
        unsafe { stock_lv_label_set_text(obj, text) };
        return;
    }
    let mut len = 0usize;
    let mut non_ascii = false;
    while len < 384 {
        let b = unsafe { text.add(len).read() };
        if b == 0 {
            break;
        }
        if b >= 0xC0 {
            non_ascii = true;
        }
        len += 1;
    }
    if !non_ascii {
        unsafe { stock_lv_label_set_text(obj, text) };
        return;
    }
    let src = unsafe { core::slice::from_raw_parts(text, len) };
    set_text_utf8(obj, src);
}

// ---------------------------------------------------------------------------
// Full-color Twemoji rendering for ALL `lv_label` widgets (Spotify, native
// LVGL apps, stock labels, charging screen ⚡). Standard `lv_draw_label` only
// draws 4-bpp alpha masks; this dispatches strings containing 4-byte UTF-8
// codepoints (0xF0..=0xF4, including remapped BMP emoji) through Watch 3 Pro's
// stock `lvgl_draw_label_with_emoji` + `lvgl_bitmap_font_get_emoji_dsc`, then
// software alpha-blends ARGB6666 emoji glyphs directly onto the RGB565 buffer
// (avoiding the DE ARGB6666 overlay path unsupported in QEMU).
// ---------------------------------------------------------------------------

const LV_DRAW_LABEL_RESUME: usize = 0x1013_C46D;
const LVGL_DRAW_LABEL_WITH_EMOJI: usize = 0x1004_0361;
const BITMAP_GET_GLYPH_DSC: u32 = 0x1019_9415;
const GET_EMOJI_DSC: usize = 0x1019_9575;

#[repr(C)]
#[derive(Clone, Copy)]
struct EmojiEntry {
    codepoint: u32,
    pos: [i32; 2],
    img_dsc: [u32; 3],
}

const _: () = assert!(core::mem::size_of::<EmojiEntry>() == 24);

#[repr(C)]
struct EmojiInfo {
    entries: *mut EmojiEntry,
    font: *const u8,
    count: u16,
    max_count: u16,
}

const _: () = assert!(core::mem::size_of::<EmojiInfo>() == 12);

/// Trampoline executing displaced `push.w {r4, r5, r6, r7, r8, sb, sl, fp, lr}` before jumping to `0x1013C46D`.
#[unsafe(naked)]
pub unsafe extern "C" fn stock_lv_draw_label(
    _draw_ctx: *mut u8,
    _dsc: *const u8,
    _coords: *const u8,
    _txt: *const u8,
    _hint: *mut u8,
) {
    core::arch::naked_asm!(
        "push.w {{r4, r5, r6, r7, r8, sb, sl, fp, lr}}",
        "movw r12, #{ret_lo}",
        "movt r12, #{ret_hi}",
        "bx r12",
        ret_lo = const (LV_DRAW_LABEL_RESUME & 0xFFFF),
        ret_hi = const (LV_DRAW_LABEL_RESUME >> 16),
    )
}

#[inline(never)]
fn draw_label_color_emoji(
    draw_ctx: *mut u8,
    dsc: *const u8,
    coords: *const u8,
    txt: *const u8,
    hint: *mut u8,
    font: *const u8,
) {
    let mut entries = [EmojiEntry { codepoint: 0, pos: [0; 2], img_dsc: [0; 3] }; 12];
    let mut info = EmojiInfo {
        entries: entries.as_mut_ptr(),
        font,
        count: 0,
        max_count: 12,
    };
    let draw_with_emoji: extern "C" fn(
        *mut u8,
        *const u8,
        *const u8,
        *const u8,
        *mut u8,
        *mut u8,
        *mut EmojiInfo,
    ) = unsafe { transmute(LVGL_DRAW_LABEL_WITH_EMOJI) };
    draw_with_emoji(draw_ctx, dsc, coords, txt, hint, core::ptr::null_mut(), &mut info);
    let count = (info.count as usize).min(12);
    if count == 0 {
        return;
    }

    let wait_fn = unsafe { *(draw_ctx.add(0x34) as *const usize) };
    if wait_fn != 0 {
        let wait: extern "C" fn(*mut u8) = unsafe { transmute(wait_fn) };
        wait(draw_ctx);
    }

    let buf = unsafe { *(draw_ctx as *const *mut u16) };
    let buf_area_ptr = unsafe { *(draw_ctx.add(4) as *const *const [i32; 4]) };
    let clip_area_ptr = unsafe { *(draw_ctx.add(8) as *const *const [i32; 4]) };
    if buf.is_null() || buf_area_ptr.is_null() || clip_area_ptr.is_null() {
        return;
    }
    let [bx1, by1, bx2, by2] = unsafe { *buf_area_ptr };
    let [cx1, cy1, cx2, cy2] = unsafe { *clip_area_ptr };
    let stride = bx2 - bx1 + 1;
    if stride <= 0 {
        return;
    }
    let opa = unsafe { dsc.add(0x24).read() } as u32;
    if opa <= 2 {
        return;
    }

    let get_emoji: extern "C" fn(*const u8, u32, *mut u32, *mut i32, u32) -> i32 =
        unsafe { transmute(GET_EMOJI_DSC) };

    for e in &mut entries[..count] {
        let mut rc = get_emoji(font, e.codepoint, e.img_dsc.as_mut_ptr(), e.pos.as_mut_ptr(), 1);
        if rc != 0 {
            rc = get_emoji(font, e.codepoint, e.img_dsc.as_mut_ptr(), core::ptr::null_mut(), 1);
        }
        if rc == 0 && e.img_dsc[2] != 0 {
            let w = ((e.img_dsc[0] >> 10) & 0x7FF) as i32;
            let h = ((e.img_dsc[0] >> 21) & 0x7FF) as i32;
            let src = e.img_dsc[2] as *const u8;
            if w <= 0 || h <= 0 {
                continue;
            }
            let x1 = e.pos[0].max(cx1).max(bx1);
            let y1 = e.pos[1].max(cy1).max(by1);
            let x2 = (e.pos[0] + w - 1).min(cx2).min(bx2);
            let y2 = (e.pos[1] + h - 1).min(cy2).min(by2);
            if x1 > x2 || y1 > y2 {
                continue;
            }
            for y in y1..=y2 {
                let sy = y - e.pos[1];
                let dst_row = ((y - by1) * stride) as isize;
                let src_row = (sy * w) as isize;
                for x in x1..=x2 {
                    let sx = x - e.pos[0];
                    let sp = unsafe { src.offset((src_row + sx as isize) * 3) };
                    let p = unsafe {
                        (sp.read() as u32) | ((sp.add(1).read() as u32) << 8) | ((sp.add(2).read() as u32) << 16)
                    };
                    let a6 = (p >> 18) & 0x3F;
                    if a6 == 0 {
                        continue;
                    }
                    let a = (a6 * opa) / 63;
                    if a == 0 {
                        continue;
                    }
                    let sr = (p >> 13) & 0x1F;
                    let sg = (p >> 6) & 0x3F;
                    let sb = (p >> 1) & 0x1F;
                    let dp = unsafe { buf.offset(dst_row + (x - bx1) as isize) };
                    let out_px = if a >= 253 {
                        ((sr << 11) | (sg << 5) | sb) as u16
                    } else {
                        let dst = unsafe { dp.read() } as u32;
                        let inv = 255 - a;
                        let rr = (sr * a + ((dst >> 11) & 0x1F) * inv + 127) / 255;
                        let rg = (sg * a + ((dst >> 5) & 0x3F) * inv + 127) / 255;
                        let rb = (sb * a + (dst & 0x1F) * inv + 127) / 255;
                        ((rr << 11) | (rg << 5) | rb) as u16
                    };
                    unsafe { dp.write(out_px) };
                }
            }
        }
    }
}

/// Replaces `push.w {r4, r5, r6, r7, r8, sb, sl, fp, lr}` at `0x1013C468` (`lv_draw_label`).
/// Strings without 4-byte UTF-8 emojis take the direct stock path.
pub extern "C" fn wp3_lv_draw_label(
    draw_ctx: *mut u8,
    dsc: *const u8,
    coords: *const u8,
    txt: *const u8,
    hint: *mut u8,
) {
    if !txt.is_null() && !dsc.is_null() {
        let mut has_emoji = false;
        let mut i = 0usize;
        while i < 512 {
            let b = unsafe { txt.add(i).read() };
            if b == 0 {
                break;
            }
            if (0xF0..=0xF4).contains(&b) {
                has_emoji = true;
                break;
            }
            i += 1;
        }
        if has_emoji {
            let font = unsafe { *(dsc as *const *const u8) };
            if !font.is_null() && unsafe { *(font as *const u32) } == BITMAP_GET_GLYPH_DSC {
                let font_dsc = unsafe { *(font.add(0x1C) as *const *const u32) };
                if !font_dsc.is_null() && unsafe { *font_dsc.add(2) } != 0 {
                    draw_label_color_emoji(draw_ctx, dsc, coords, txt, hint, font);
                    return;
                }
            }
        }
    }
    unsafe { stock_lv_draw_label(draw_ctx, dsc, coords, txt, hint) };
}
