// UTF-8 boundary-safe copy helpers for Watch 3 Pro user_insert_new_msg (0x100B8082 title, 0x100B80CC body)
// and iOS ANCS multi-packet reassembly + request-length optimization.
//
// No writable statics (link.ld requires .data + .bss == 0): reassembly buffer lives at `M.stub_ram + 0xE00..0x1000`
// (StubRam is asserted <= 0xE00 bytes).
use core::mem::transmute;
use wp2_core::emoji::sanitize_notification;
use wp2_core::model::WP3 as M;

const ANCS_REASM_ADDR: u32 = M.stub_ram + 0xE00;
const ANCS_REASM_CAP: usize = 440;
const ANCS_REASM_MAGIC: u32 = 0x414E_4353; // "ANCS"
const ANCS_STATE_ADDR: u32 = 0x3805_E1C8;
const ANCS_WRITE_CP: u32 = 0x1003_AA4D;
const ANCS_DS_NOTIFY: u32 = 0x1003_9399;
const MEMCPY: u32 = 0x101D_DA9F;

#[repr(C)]
struct AncsReasm {
    magic: u32,
    last_tick: u32,
    len: u16,
    _pad: u16,
    buf: [u8; ANCS_REASM_CAP],
}

const _: () = assert!(core::mem::size_of::<AncsReasm>() <= 0x200);

fn copy_sanitized(dst: *mut u8, src: *const u8, len: usize, cap: usize) -> *mut u8 {
    if dst.is_null() || cap == 0 {
        return dst;
    }
    let out = unsafe { core::slice::from_raw_parts_mut(dst, cap) };
    if src.is_null() || len == 0 {
        out.fill(0);
        return dst;
    }
    let input = unsafe { core::slice::from_raw_parts(src, len) };
    sanitize_notification(out, input);
    dst
}

/// Replaces `bl memcpy` at 0x100B8082 for slot->title (60-byte buffer: max 59 UTF-8 bytes + NUL).
pub extern "C" fn wp3_msg_copy_title(dst: *mut u8, src: *const u8, len: usize) -> *mut u8 {
    copy_sanitized(dst, src, len, 60)
}

/// Replaces `bl memcpy` at 0x100B80CC for slot->body (181-byte buffer: max 180 UTF-8 bytes + NUL).
pub extern "C" fn wp3_msg_copy_body(dst: *mut u8, src: *const u8, len: usize) -> *mut u8 {
    copy_sanitized(dst, src, len, 181)
}

/// Replaces `bl memcpy` at 0x1003A32C in the iOS ANCS Title attribute handler (attr_id == 1).
/// On WP3, `r3` already holds the packet cursor (`<= 7` on chunk 1, `> 7` on chunk 2+); skip chunk 2+ overwrites.
#[unsafe(naked)]
pub unsafe extern "C" fn wp3_ancs_copy_title() {
    core::arch::naked_asm!(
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

/// Replaces `bl ancs_write_cp` at 0x1003AB8A (Get Notification Attributes, cmd=0).
/// Clamps Title max_len (buf[7]) to 60 bytes and unused Subtitle max_len (buf[10]) to 0 bytes.
pub extern "C" fn wp3_ancs_req_attrs(cmd_type: u32, buf: *mut u8, len: u32, conn: u32) -> u32 {
    unsafe {
        if !buf.is_null() && len >= 14 {
            *buf.add(7) = 60;
            *buf.add(10) = 0;
        }
        let orig: extern "C" fn(u32, *mut u8, u32, u32) -> u32 = transmute(ANCS_WRITE_CP as usize);
        orig(cmd_type, buf, len, conn)
    }
}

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

/// Replaces `bl ancs_parse_data` (0x10039398) at 0x1003A854.
/// Reassembles multi-packet BLE ATT ANCS GetNotificationAttributes responses (up to ANCS_REASM_CAP bytes).
pub extern "C" fn wp3_ancs_ds_notify(conn: u32, data: *const u8, len: u16) -> u32 {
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

        let app_attr_mode = core::ptr::read_volatile((ANCS_STATE_ADDR + 0xA) as *const u16);
        if app_attr_mode != 0 {
            reasm.len = 0;
            return orig(conn, data, len);
        }

        let tick_fn: extern "C" fn() -> u64 = transmute(M.sys_clock_tick_get as usize);
        let now = tick_fn() as u32;
        if reasm.len > 0 && now.wrapping_sub(reasm.last_tick) > 1500 {
            reasm.len = 0;
        }

        let in_len = len as usize;
        if reasm.len == 0 {
            if in_len < 5 || *data != 0 {
                return orig(conn, data, len);
            }
            if ancs_is_complete(data, in_len) {
                return orig(conn, data, len);
            }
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
