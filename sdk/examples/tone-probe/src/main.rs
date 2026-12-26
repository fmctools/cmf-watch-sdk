//! Speaker test app (docs/abi-1.4.md, "Audio"); a canvas app, no LVGL. A tap plays a one-second 440 Hz tone at
//! 16 kHz; the crown sets the volume in steps of 10 %. Shows the results of the calls. BUTTON returns.
#![no_std]
#![no_main]

use cmf_wp2_app::{Api, BUTTON, CROWN, TOUCH_DOWN};

cmf_wp2_app::entry!(main);

// [audio_open() result, last audio_write() result, bytes queued so far, audio_queued(), volume %, tones started];
// non-zero initialiser: in .data, fresh at every launch
#[unsafe(no_mangle)]
static mut PROBE: [i32; 6] = [-1; 6];
// one period of a square-ish 440 Hz wave would be harsh: a sine from a 16-step quarter table, 36 samples a period
// (16000 / 444 Hz). audio_write copies only from the app's own block, so this is a static.
const PERIOD: usize = 36;
static mut PCM: [u8; PERIOD * 2 * 16] = [1; PERIOD * 2 * 16];
// sin(2*pi*i/36) * 12000 for i in 0..=9
const QUARTER: [i16; 10] = [0, 2084, 4104, 6000, 7713, 9193, 10392, 11276, 11818, 12000];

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
const TONE_BYTES: i32 = 32_000; // one second

fn line(api: &Api, y: i16, label: &str, v: i32, color: u16) {
    let mut buf = [b' '; 22];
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

fn draw(api: &Api, left: i32) {
    api.rect(0, 40, 466, 400, 0);
    let playing = left > 0 || get(3) > 0;
    api.text(CX - 8 * 4, 90, if playing { "TONE" } else { "TAP " }, if playing { GREEN } else { GREY });
    line(api, 170, "VOLUME ", get(4), WHITE);
    line(api, 210, "QUEUED ", get(3), WHITE);
    line(api, 245, "SENT ", get(2), WHITE);
    line(api, 280, "TONES ", get(5), WHITE);
    if get(0) != 0 {
        line(api, 330, "OPEN ERROR ", get(0), RED);
    }
    if get(1) < 0 {
        line(api, 360, "WRITE ERROR ", get(1), RED);
    }
    api.show();
}

fn fill() {
    let pcm = unsafe { &mut *(&raw mut PCM) };
    for (i, s) in pcm.chunks_exact_mut(2).enumerate() {
        let p = i % PERIOD;
        let q = match p {
            0..=9 => QUARTER[p],
            10..=18 => QUARTER[18 - p],
            19..=27 => -QUARTER[p - 18],
            _ => -QUARTER[36 - p],
        };
        s.copy_from_slice(&q.to_le_bytes());
    }
}

fn main(api: &'static Api) -> i32 {
    fill();
    for i in 1..6 {
        put(i, 0);
    }
    put(4, 50);
    put(0, api.audio_open(16));
    api.audio_volume(50);
    // bytes of the current tone still to queue, and where in PCM the next write starts
    let (mut left, mut at) = (0i32, 0usize);
    let mut shown = api.now();
    draw(api, left);
    loop {
        match api.event(20) {
            Some(e) if e.kind == TOUCH_DOWN => {
                left = TONE_BYTES;
                put(5, get(5) + 1);
            }
            Some(e) if e.kind == CROWN => {
                put(4, (get(4) + 10 * e.delta.signum() as i32).clamp(0, 100));
                api.audio_volume(get(4) as u8);
            }
            Some(e) if e.kind == BUTTON => {
                api.audio_close();
                return 0;
            }
            _ => {}
        }
        while left > 0 {
            let pcm = unsafe { &*(&raw const PCM) };
            let n = api.audio_write(&pcm[at..(at + left as usize).min(pcm.len())]);
            put(1, n);
            if n <= 0 {
                break;
            }
            at = (at + n as usize) % pcm.len();
            left -= n;
            put(2, get(2).wrapping_add(n));
        }
        let now = api.now();
        if now.wrapping_sub(shown) >= 200 {
            put(3, api.audio_queued());
            draw(api, left);
            shown = now;
        }
    }
}
