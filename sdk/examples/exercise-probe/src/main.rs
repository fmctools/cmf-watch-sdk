//! Exercise/weather probe for the EXERCISE/WEATHER loader records (docs/abi-1.4.md, "Exercise"/"Weather"):
//! a canvas app. On start it writes one synthetic sport record, then shows counts and whether the read-back
//! matches. A tap re-runs the sequence, BUTTON returns. Records are personal data: the probe shows only
//! counts, types and pass/fail, never coordinates or times.
#![no_std]
#![no_main]

use cmf_wp2_app::{Api, Exercise, BUTTON, TOUCH_DOWN};

cmf_wp2_app::entry!(main);

struct Line<const N: usize> {
    buf: [u8; N],
    len: usize,
}

impl<const N: usize> Line<N> {
    fn new() -> Self {
        Line { buf: [b' '; N], len: 0 }
    }
    fn s(&mut self, s: &str) -> &mut Self {
        for &b in s.as_bytes() {
            if self.len < N {
                self.buf[self.len] = b;
                self.len += 1;
            }
        }
        self
    }
    fn n(&mut self, v: u32, min_digits: u32) -> &mut Self {
        let mut d = 1;
        while d * 10 <= v || d * 10 < 10u32.pow(min_digits) {
            d *= 10;
        }
        while d > 0 {
            self.s(core::str::from_utf8(&[b'0' + (v / d % 10) as u8]).unwrap_or("?"));
            d /= 10;
        }
        self
    }
    fn str(&self) -> &str {
        core::str::from_utf8(&self.buf).unwrap_or("")
    }
}

fn synth() -> Exercise {
    let mut r = [0u8; 104];
    r[0] = 1;
    r[2..4].copy_from_slice(&0x1389u16.to_le_bytes());
    r[4..8].copy_from_slice(&0x6B344E00u32.to_le_bytes());
    r[8..12].copy_from_slice(&600u32.to_le_bytes());
    r[0x30..0x34].copy_from_slice(&4200u32.to_le_bytes());
    r[0x0A..0x0C].copy_from_slice(&72u16.to_le_bytes());
    Exercise(r)
}

fn draw(api: &Api, lines: [&str; 5]) {
    api.rect(60, 120, 346, 230, 0);
    for (i, l) in lines.iter().enumerate() {
        api.text(80, (140 + 40 * i) as i16, l, 0xFFFF);
    }
    api.show();
}

fn run(api: &Api) {
    let rec = synth();
    let before = api.exercise_count();
    let w = api.exercise_write(&rec);
    let after = api.exercise_count();
    let idx = after.unwrap_or(1).wrapping_sub(1).min(255) as u8;
    let read = api.exercise_read(idx);
    let ok = read.as_ref() == Some(&rec);
    let live = api.exercise_live();
    let (mut a, mut b, mut c, mut d, mut e) = (Line::<24>::new(), Line::<24>::new(), Line::<24>::new(), Line::<24>::new(), Line::<24>::new());
    match (before, after) {
        (Some(x), Some(y)) => {
            a.s("COUNT ").n(x, 1).s("->").n(y, 1);
        }
        _ => {
            a.s("COUNT ?->?");
        }
    }
    b.s("WRITE ").n(w.unsigned_abs(), 1);
    if w < 0 {
        b.s(" ERR");
    }
    c.s("READBACK ").s(if ok { "OK" } else { "FAIL" });
    d.s("LIVE ").s(if live.is_some() { "OK" } else { "FAIL" });
    match api.weather() {
        Some(w) => {
            e.s("WX ").n(w.temp_c().unsigned_abs(), 1).s("C CODE ").n(w.code().into(), 1);
        }
        None => {
            e.s("WX NONE");
        }
    }
    draw(api, [a.str(), b.str(), c.str(), d.str(), e.str()]);
}

fn main(api: &'static Api) -> i32 {
    run(api);
    loop {
        match api.event(u32::MAX) {
            Some(e) if e.kind == TOUCH_DOWN => run(api),
            Some(e) if e.kind == BUTTON => return 0,
            _ => {}
        }
    }
}
