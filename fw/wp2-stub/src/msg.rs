// UTF-8 boundary-safe copy helpers for user_insert_new_msg (0x100C463E title, 0x100C468A body)
// and iOS ANCS multi-packet reassembly + request-length optimization.

use core::mem::transmute;
use wp2_core::layout::{PPG_REC, STUB_RAM};
use wp2_core::stock::SYS_CLOCK_TICK_GET;

// Placed right after the 0xE00-byte StubRam ceiling inside the 4 KiB reservation (0x3871_EEC0..0x3871_FEC0):
// StubRam is asserted <= 0xE00 bytes, so it never overlaps StubRam; ppg.rs has the word after it, bat.rs the last 0x38 bytes.
// The longest answer: 5 + app id (3 + n) + title (3 + 60) + subtitle 3 + text (3 + 182) + size (3 + 3) + date (3 + 15)
// = 283 + n bytes, so app ids up to 157 bytes fit.
const ANCS_REASM_ADDR: u32 = STUB_RAM + 0xE00;
const ANCS_REASM_CAP: usize = 424;
const ANCS_REASM_MAGIC: u32 = 0x414E_4353; // "ANCS"
const ANCS_STATE_ADDR: u32 = 0x3804_55F4;
const ANCS_WRITE_CP: u32 = 0x1005_3599;
const ANCS_DS_NOTIFY: u32 = 0x1005_2A65;
const MEMCPY: u32 = 0x101B_F3AB;

#[repr(C)]
struct AncsReasm {
    magic: u32,
    last_tick: u32,
    len: u16,
    _pad: u16,
    buf: [u8; ANCS_REASM_CAP],
}

const _: () = assert!(core::mem::size_of::<AncsReasm>() as u32 <= PPG_REC - ANCS_REASM_ADDR);

fn copy_utf8_safe(dst: *mut u8, src: *const u8, len: usize, max_bytes: usize) -> *mut u8 {
    let mut n = if len > max_bytes { max_bytes } else { len };
    unsafe {
        let mut i = 0;
        while i < n {
            *dst.add(i) = *src.add(i);
            i += 1;
        }
        // Trim any incomplete trailing UTF-8 sequence when truncation occurred
        if len >= max_bytes && n > 0 {
            let mut lead = n - 1;
            // Walk back across continuation bytes (10xxxxxx)
            while lead > 0 && (*dst.add(lead) & 0xC0) == 0x80 {
                lead -= 1;
            }
            let b0 = *dst.add(lead);
            let need = if b0 < 0x80 {
                1
            } else if (b0 & 0xE0) == 0xC0 {
                2
            } else if (b0 & 0xF0) == 0xE0 {
                3
            } else if (b0 & 0xF8) == 0xF0 {
                4
            } else {
                // Stray continuation or invalid lead byte at start
                0
            };
            if need == 0 || lead + need > n {
                n = lead;
            }
        }
        // Zero-terminate and clear remaining bytes up to max_bytes + 1
        while n <= max_bytes {
            *dst.add(n) = 0;
            n += 1;
        }
    }
    dst
}

/// Replaces `bl memcpy` at 0x100C463E for slot->title (60-byte buffer: max 59 UTF-8 bytes + NUL).
pub extern "C" fn wp2_msg_copy_title(dst: *mut u8, src: *const u8, len: usize) -> *mut u8 {
    copy_utf8_safe(dst, src, len, 59)
}

/// Replaces `bl memcpy` at 0x100C468A for slot->body (181-byte buffer: max 180 UTF-8 bytes + NUL).
pub extern "C" fn wp2_msg_copy_body(dst: *mut u8, src: *const u8, len: usize) -> *mut u8 {
    copy_utf8_safe(dst, src, len, 180)
}

/// Replaces `bl memcpy` at 0x100530E8 in the iOS ANCS Title attribute handler (attr_id == 1).
/// ANCS splits titles > 64 bytes into 64-byte chunks and calls 0x100530E8 on every chunk with dst = &pkt[7],
/// causing chunk 2+ to overwrite the first 60 bytes with trailing garbage.
/// Caller's [sp, #0x8] is <= 7 (7-byte header from attr_id 0) on chunk 1 and > 7 (67) on chunk 2+;
/// skip overwriting on chunk 2+. Chunk 1 is the stock's plain copy: the record it goes into is as long as the packet,
/// so clearing all 60 bytes would run past a short one; user_insert_new_msg cuts it to whole UTF-8 later.
#[unsafe(naked)]
pub unsafe extern "C" fn wp2_ancs_copy_title() {
    core::arch::naked_asm!(
        "ldr r3, [sp, #0x8]",
        "cmp r3, #7",
        "bhi 1f",
        "movw r12, #{memcpy_lo}",
        "movt r12, #{memcpy_hi}",
        "bx r12",
        "1:",
        "bx lr",
        memcpy_lo = const MEMCPY & 0xFFFF,
        memcpy_hi = const MEMCPY >> 16,
    )
}

/// Replaces `bl ancs_write_cp` at 0x100536D6 (Get Notification Attributes, cmd=0).
/// Clamps Title max_len (buf[7]) to 60 bytes and unused Subtitle max_len (buf[10]) to 0 bytes,
/// saving BLE packet space for the Message body (buf[13] = 182 bytes).
pub extern "C" fn wp2_ancs_req_attrs(cmd_type: u32, buf: *mut u8, len: u32, conn: u32) -> u32 {
    unsafe {
        if !buf.is_null() && len >= 14 {
            // attr 1 (Title): max 60 bytes (matches watch's 60-byte title buffer)
            *buf.add(7) = 60;
            // attr 2 (Subtitle): 0 bytes (watch ignores subtitle)
            *buf.add(10) = 0;
        }
        let orig: extern "C" fn(u32, *mut u8, u32, u32) -> u32 = transmute(ANCS_WRITE_CP as usize);
        orig(cmd_type, buf, len, conn)
    }
}

/// Returns true if a GetNotificationAttributes response (cmd=0) contains all attributes through attr_id 5 (Date).
unsafe fn ancs_is_complete(buf: *const u8, total: usize) -> bool {
    if total < 5 {
        return false;
    }
    let mut pos = 5usize;
    while pos + 3 <= total {
        let attr_id = unsafe { *buf.add(pos) };
        let lo = unsafe { *buf.add(pos + 1) } as usize;
        let hi = unsafe { *buf.add(pos + 2) } as usize;
        let alen = lo | (hi << 8);
        if pos + 3 + alen > total {
            return false;
        }
        pos += 3 + alen;
        if attr_id == 5 {
            return true;
        }
    }
    false
}

/// Replaces `bl ancs_ds_notify` (0x10052A64) at 0x100533D0.
/// Reassembles multi-packet BLE ATT ANCS GetNotificationAttributes responses (up to 512 bytes)
/// before handing the complete response to stock 0x10052A64 so body text past 182 bytes is not dropped.
pub extern "C" fn wp2_ancs_ds_notify(conn: u32, data: *const u8, len: u16) -> u32 {
    let orig: extern "C" fn(u32, *const u8, u16) -> u32 = unsafe { transmute(ANCS_DS_NOTIFY as usize) };
    if data.is_null() || len == 0 {
        return orig(conn, data, len);
    }
    unsafe {
        let reasm = &mut *(ANCS_REASM_ADDR as *mut AncsReasm);
        if reasm.magic != ANCS_REASM_MAGIC {
            reasm.magic = ANCS_REASM_MAGIC;
            reasm.last_tick = 0;
            reasm.len = 0;
        }

        // If ANCS is currently waiting for a GetAppAttributes reply (*[ANCS_STATE + 0xA] != 0), pass straight through.
        let app_attr_mode = core::ptr::read_volatile((ANCS_STATE_ADDR + 0xA) as *const u16);
        if app_attr_mode != 0 {
            reasm.len = 0;
            return orig(conn, data, len);
        }

        let tick_fn: extern "C" fn() -> u64 = transmute(SYS_CLOCK_TICK_GET as usize);
        let now = tick_fn() as u32;
        if reasm.len > 0 && now.wrapping_sub(reasm.last_tick) > 1500 {
            reasm.len = 0;
        }

        let in_len = len as usize;
        if reasm.len == 0 {
            // Start of a new notification packet
            if in_len < 5 || *data != 0 {
                return orig(conn, data, len);
            }
            if ancs_is_complete(data, in_len) {
                return orig(conn, data, len);
            }
            // Partial Packet #1: buffer and wait for Packet #2+
            let n = if in_len > ANCS_REASM_CAP { ANCS_REASM_CAP } else { in_len };
            let mut i = 0;
            while i < n {
                reasm.buf[i] = *data.add(i);
                i += 1;
            }
            reasm.len = n as u16;
            reasm.last_tick = now;
            return 1;
        }

        // Continuation packet (Packet #2+): append to reassembly buffer
        let cur = reasm.len as usize;
        let room = ANCS_REASM_CAP.saturating_sub(cur);
        let copy_n = if in_len > room { room } else { in_len };
        let mut i = 0;
        while i < copy_n {
            reasm.buf[cur + i] = *data.add(i);
            i += 1;
        }
        let total = cur + copy_n;
        reasm.len = total as u16;
        reasm.last_tick = now;

        if ancs_is_complete(reasm.buf.as_ptr(), total) || total >= ANCS_REASM_CAP {
            reasm.len = 0;
            return orig(conn, reasm.buf.as_ptr(), total as u16);
        }
        1
    }
}
