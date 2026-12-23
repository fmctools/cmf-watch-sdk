//! Mic test app (docs/abi-1.4.md, "Mic"); a canvas app, no LVGL. Opens the mic and shows what arrives: a level bar
//! (the loudest sample of the last 200 ms, on a doubling scale), the loudest sample so far, bytes a second and the total. A tap closes and
//! opens the mic, BUTTON returns.
#![no_std]
#![no_main]

use cmf_wp2_app::{Api, BUTTON, TOUCH_DOWN};

cmf_wp2_app::entry!(main);

// [mic_open() result, last mic_read() result, total bytes, loudest sample, bytes a second, reads with data];
// non-zero initialiser: in .data, fresh at every launch
#[unsafe(no_mangle)]
static mut PROBE: [i32; 6] = [-1; 6];
// mic_read copies only into the app's own block, so not on the stack
static mut PCM: [u8; 2048] = [1; 2048];

fn put(i: usize, v: i32) {
    unsafe { (&raw mut PROBE[i]).write_volatile(v) }
}

fn get(i: usize) -> i32 {
    unsafe { (&raw const PROBE[i]).read_volatile() }
}

const WHITE: u16 = 0xFFFF;
const GREY: u16 = 0x39E7;
const GREEN: u16 = 0x07E0;
const RED: u16 = 0xF8E3;
const CX: i16 = 233;

fn line(api: &Api, y: i16, label: &str, v: i32, color: u16) {
    let mut buf = [b' '; 20];
    let mut len = 0;
    for &b in label.as_bytes() {
        buf[len] = b;
        len += 1;
    }
    let mut d = [0u8; 11];
    let (mut i, mut u) = (d.len(), v.unsigned_abs());
    loop {
        i -= 1;
        d[i] = b'0' + (u % 10) as u8;
        u /= 10;
        if u == 0 {
            break;
        }
    }
    if v < 0 {
        i -= 1;
        d[i] = b'-';
    }
    for &b in &d[i..] {
        if len < buf.len() {
            buf[len] = b;
            len += 1;
        }
    }
    api.text(CX - 8 * len as i16, y, core::str::from_utf8(&buf[..len]).unwrap_or("?"), color);
}

fn draw(api: &Api, on: bool, level: i32) {
    api.rect(0, 40, 466, 400, 0);
    api.text(CX - 8 * 3, 90, if on { "MIC" } else { "OFF" }, if on { GREEN } else { GREY });
    // the bar: one fifteenth of its width for each doubling of the loudest sample (6 dB), full at a full-scale
    // sample, so quiet speech shows too; the mark is where upstream measured speech on a Watch Pro 2 (3500)
    api.rect(83, 150, 300, 30, GREY);
    let steps = 32 - (level.clamp(0, 32767) as u32).leading_zeros(); // 0..=15
    api.rect(83, 150, (steps as u16 * 20).max(1), 30, if level > 30000 { RED } else { GREEN });
    api.rect(83 + 12 * 20, 142, 2, 46, WHITE);
    line(api, 210, "NOW ", level, WHITE);
    line(api, 245, "PEAK ", get(3), WHITE);
    line(api, 280, "B/S ", get(4), WHITE);
    line(api, 315, "TOTAL ", get(2), WHITE);
    if get(0) != 0 {
        line(api, 350, "OPEN ERROR ", get(0), RED);
    }
    if get(1) < 0 {
        line(api, 380, "READ ERROR ", get(1), RED);
    }
    api.show();
}

fn main(api: &'static Api) -> i32 {
    let mut on = true;
    for i in 1..6 {
        put(i, 0);
    }
    put(0, api.mic_open());
    let (mut mark, mut bytes_then, mut shown) = (api.now(), 0, api.now());
    let mut level = 0;
    draw(api, on, 0);
    loop {
        match api.event(50) {
            Some(e) if e.kind == TOUCH_DOWN => {
                on = !on;
                put(0, if on { api.mic_open() } else { api.mic_close() });
                level = 0;
            }
            Some(e) if e.kind == BUTTON => {
                api.mic_close();
                return 0;
            }
            _ => {}
        }
        if on {
            let pcm = unsafe { &mut *(&raw mut PCM) };
            let n = api.mic_read(pcm);
            put(1, n);
            if n > 0 {
                let loud = pcm[..n as usize].chunks_exact(2).map(|s| i32::from(i16::from_le_bytes([s[0], s[1]])).abs()).max().unwrap_or(0);
                level = level.max(loud);
                put(2, get(2).wrapping_add(n));
                put(3, get(3).max(loud));
                put(5, get(5) + 1);
            }
        }
        let now = api.now();
        if now.wrapping_sub(mark) >= 1000 {
            put(4, (get(2) - bytes_then) * 1000 / now.wrapping_sub(mark) as i32);
            (mark, bytes_then) = (now, get(2));
        }
        if now.wrapping_sub(shown) >= 200 {
            draw(api, on, level);
            (shown, level) = (now, 0);
        }
    }
}
