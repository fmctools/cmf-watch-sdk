//! Ongoing activities (docs/abi-1.4.md "Ongoing activity"): what an app left running, shown as a chip with a ring at 6
//! o'clock on the watch face after the app is gone, as figOS's `fig_ongoing`. Pure, host-tested: the app's record,
//! the list the stub keeps, the ring's angle and the small icon; fw/wp2-stub/src/ongoing.rs draws it.

use crate::alarm::{due, DELAY_MAX};

/// `lv_submit` op, alone in a batch: `[0x27, 9, 0, 0, total u32, left u32, kind u8]`, LE. total 0 = it is over.
pub const OP: u8 = 0x27;
const LEN: u8 = 9;
/// At once; one more pushes the oldest out.
pub const MAX: usize = 4;
/// A ring that does not run by itself goes this long after the app last set it: the app died, or forgot it.
pub const STALE_MS: u32 = 12 * 3_600_000;

/// `Ring::kind`: a ring that stands until the app's next call; one that runs out by itself, in ms; an arc that turns.
pub const STILL: u8 = 0;
pub const RUNS_OUT: u8 = 1;
pub const TURNS: u8 = 2;

const TURN: u32 = 1 << 16;
/// Half a degree: the ring's end goes 0.2 px at a time.
const STEPS: u32 = 720;

/// `left` of `total` of the ring is lit.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Ring {
    pub total: u32,
    pub left: u32,
    pub kind: u8,
}

/// None = not an ONGOING record. Some(None) = the app's activity is over.
pub fn request(buf: &[u8]) -> Option<Result<Option<Ring>, i32>> {
    let &[OP, LEN, 0, 0, ref p @ ..] = buf else { return None };
    let p: &[u8; LEN as usize] = p.try_into().ok()?;
    let u = |i: usize| u32::from_le_bytes([p[i], p[i + 1], p[i + 2], p[i + 3]]);
    let r = Ring { total: u(0), left: u(4), kind: p[8] };
    Some(match r {
        _ if r.kind > TURNS => Err(-22),
        Ring { total: 0, .. } | Ring { left: 0, kind: RUNS_OUT, .. } => Ok(None),
        _ if r.left > r.total || (r.kind == RUNS_OUT && r.total > DELAY_MAX) => Err(-1),
        _ => Ok(Some(r)),
    })
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Entry {
    ring: Ring,
    /// ms of the stock's 8 Hz clock (it counts through deep sleep): when the entry goes
    until: u32,
    pub slot: u8,
}

impl Entry {
    /// The lit part, clockwise from 12 o'clock in 1/65536 of a turn: where it begins and how long it is. `ms` = any
    /// clock that is finer than `now`'s 8 Hz.
    pub fn arc(&self, now: u32, ms: u32) -> (u16, u32) {
        let r = &self.ring;
        if r.kind == TURNS {
            // figOS's: 240 degrees a second, 46 to 114 long and back in 3 s
            let p = (ms % 3000) as i32 - 1500;
            let len = 80 + p * (1500 - p.abs()) * 34 / 562_500;
            return ((ms % 1500 * TURN / 1500) as u16, len as u32 * TURN / 360);
        }
        let left = if r.kind == RUNS_OUT { self.until.wrapping_sub(now).min(r.total) } else { r.left };
        let steps = (u64::from(left) * u64::from(STEPS)).div_ceil(u64::from(r.total)) as u32;
        (0, steps * TURN / STEPS)
    }

    /// How often to look whether it moved, ms: a frame for the arc that turns.
    pub fn period(&self) -> u32 {
        match self.ring.kind {
            TURNS => 33,
            RUNS_OUT => (self.ring.total / STEPS).clamp(125, 1000),
            _ => 1000,
        }
    }
}

/// The newest first.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct List([Option<Entry>; MAX]);

impl List {
    pub fn set(&mut self, slot: u8, ring: Option<Ring>, now: u32) {
        let at = self.0.iter().position(|e| e.is_some_and(|e| e.slot == slot));
        let Some(ring) = ring else {
            if let Some(i) = at {
                self.0[i..].rotate_left(1);
                self.0[MAX - 1] = None;
            }
            return;
        };
        // one that is there keeps its place: an app that updates its ring does not hide a newer one
        let i = at.unwrap_or_else(|| {
            self.0.rotate_right(1);
            0
        });
        let until = now.wrapping_add(if ring.kind == RUNS_OUT { ring.left } else { STALE_MS }) | 1;
        self.0[i] = Some(Entry { ring, until, slot });
    }

    /// Drops what is over.
    pub fn step(&mut self, now: u32) {
        let mut i = 0;
        while let Some(e) = self.0.get(i).copied().flatten() {
            if due(e.until, now) { self.set(e.slot, None, now) } else { i += 1 }
        }
    }

    /// The one the face shows: the newest that is not the face itself.
    pub fn shown(&self, face_app: u8) -> Option<Entry> {
        self.0.iter().flatten().copied().find(|e| e.slot != face_app)
    }

    pub fn is_empty(&self) -> bool {
        self.0[0].is_none()
    }
}

/// The package icon at half its size: 2x2 pixels (RGB565 LE, alpha) make one, their colours weighed by their alpha.
/// `row` = two rows of `2 * out.len() / 3` pixels each.
pub fn halve(rows: &[u8], out: &mut [u8]) {
    let w = out.len() / 3 * 2;
    for (x, px) in out.chunks_exact_mut(3).enumerate() {
        let (mut a, mut c) = (0, [0u32; 3]);
        for k in [2 * x, 2 * x + 1, w + 2 * x, w + 2 * x + 1] {
            let p = &rows[3 * k..3 * k + 3];
            let (v, pa) = (u32::from(p[0]) | u32::from(p[1]) << 8, u32::from(p[2]));
            a += pa;
            for (c, ch) in c.iter_mut().zip([v >> 11, v >> 5 & 63, v & 31]) {
                *c += ch * pa;
            }
        }
        let [r, g, b] = c.map(|c| (c + a / 2).checked_div(a).unwrap_or(0));
        let v = r << 11 | g << 5 | b;
        px.copy_from_slice(&[v as u8, (v >> 8) as u8, (a / 4) as u8]);
    }
}

/// The chip's disc and ring as one picture with smooth edges (LVGL's arcs have none here): `SIDE` px, RGB565 LE and the
/// opacity.
pub const SIDE: usize = 56;
const ONE: i32 = 64; // places are in 1/64 px, distances in 1/256
const DISC: i32 = 27 * 256;
const RADIUS: i32 = 23; // the ring's centre line, figOS's; it is 4 px wide
const HALF: i32 = 2 * 256;

/// `arc` = `Entry::arc`; black under the ring, `track` where it is not `lit`.
pub fn draw(arc: (u16, u32), track: u16, lit: u16, px: &mut [u8]) {
    let (from, len) = arc;
    let (a, b) = (point(from), point(from.wrapping_add(len as u16)));
    let cross = |u: (i32, i32), x: i32, y: i32| u.0 * y - u.1 * x;
    for (i, px) in px.chunks_exact_mut(3).enumerate() {
        let at = |i: usize| i as i32 * ONE + ONE / 2 - SIDE as i32 * ONE / 2;
        let (x, y) = (at(i % SIDE), at(i / SIDE));
        let far = distance(x, y);
        let line = (far - RADIUS * 256).abs();
        let (after, before) = (cross(a, x, y) >= 0, cross(b, x, y) <= 0);
        let within = len >= TURN || if len > TURN / 2 { after || before } else { after && before };
        // past an end it is the distance to the end: they are round
        let line_lit = if within { line } else { distance(x - a.0, y - a.1).min(distance(x - b.0, y - b.1)) };
        let cover = |half: i32, far: i32| (half + 128 - far).clamp(0, 256);
        let on = if len == 0 { 0 } else { cover(HALF, line_lit) };
        let c = mix(mix(0, track, cover(HALF, line)), lit, on).to_le_bytes();
        px.copy_from_slice(&[c[0], c[1], (cover(DISC, far) * 255 / 256) as u8]);
    }
}

fn distance(x: i32, y: i32) -> i32 {
    (((x * x + y * y) * 16) as u32).isqrt() as i32
}

/// The place on the ring's centre line.
fn point(turn: u16) -> (i32, i32) {
    (RADIUS * ONE * sin(turn) / 4096, -RADIUS * ONE * sin(turn.wrapping_add(1 << 14)) / 4096)
}

/// 4096 = 1; Bhaskara's, 0.04 px off at the ring's end at most.
fn sin(turn: u16) -> i32 {
    let t = i64::from(turn & 0x7FFF);
    let p = t * (0x8000 - t);
    let v = (16 * 4096 * p / (5 * (1 << 30) - 4 * p)) as i32;
    if turn & 0x8000 == 0 { v } else { -v }
}

/// `k` of 256 of `b` over `a`, RGB565.
fn mix(a: u16, b: u16, k: i32) -> u16 {
    let ch = |at: u32, mask: i32| {
        let (a, b) = (i32::from(a) >> at & mask, i32::from(b) >> at & mask);
        ((a * (256 - k) + b * k + 128) / 256) << at
    };
    (ch(11, 31) | ch(5, 63) | ch(0, 31)) as u16
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: u8 = 0xFF;

    fn rec(total: u32, left: u32, kind: u8) -> Vec<u8> {
        [&[OP, LEN, 0, 0][..], &total.to_le_bytes(), &left.to_le_bytes(), &[kind]].concat()
    }

    fn ring(total: u32, left: u32, kind: u8) -> Option<Ring> {
        Some(Ring { total, left, kind })
    }

    #[test]
    fn records() {
        assert_eq!(request(&rec(60_000, 30_000, 1)), Some(Ok(ring(60_000, 30_000, RUNS_OUT))));
        assert_eq!(request(&rec(1000, 0, 0)), Some(Ok(ring(1000, 0, STILL))), "a download that has not begun");
        assert_eq!(request(&rec(0, 0, 0)), Some(Ok(None)));
        assert_eq!(request(&rec(60_000, 0, 1)), Some(Ok(None)), "nothing left to count");
        assert_eq!(request(&rec(10, 11, 0)), Some(Err(-1)));
        assert_eq!(request(&rec(DELAY_MAX + 1, 1, 1)), Some(Err(-1)));
        assert_eq!(request(&rec(10, 1, 3)), Some(Err(-22)));
        assert_eq!(request(&rec(10, 1, 1)[..12]), None);
        assert_eq!(request(&[0x23, 4, 0, 0, 1, 0, 0, 0]), None);
        // what the SDK sends
        use cmf_wp2_app::{ongoing_record, Ongoing};
        let sent = |what| request(&ongoing_record(what)).unwrap().unwrap();
        assert_eq!(sent(Some(Ongoing::Countdown { total_ms: 60_000, left_ms: 1 })), ring(60_000, 1, RUNS_OUT));
        assert_eq!(sent(Some(Ongoing::Progress(300))), ring(1000, 300, STILL));
        assert_eq!(sent(Some(Ongoing::Running)), ring(1, 1, TURNS));
        assert_eq!(sent(None), None);
        use crate::lvcmd::{validate, Error, Table};
        assert_eq!(validate(&rec(10, 1, 1), &Table::new(), 0), Err(Error::Malformed), "what an older loader answers");
    }

    #[test]
    fn a_countdown_runs_out_over_the_clocks_wrap() {
        let (mut l, t0) = (List::default(), u32::MAX - 20_000);
        l.set(3, ring(60_000, 60_000, RUNS_OUT), t0);
        let at = |l: &List, ms: u32| l.shown(NONE).map(|e| e.arc(t0.wrapping_add(ms), 0));
        let half = |n: u32| Some((0, n * TURN / 720));
        assert_eq!((at(&l, 0), at(&l, 30_000), at(&l, 59_990)), (half(720), half(360), half(1)));
        l.step(t0.wrapping_add(59_000));
        assert!(!l.is_empty());
        l.step(t0.wrapping_add(60_001));
        assert!(l.is_empty() && l.shown(NONE).is_none());
    }

    #[test]
    fn a_still_ring_stays_until_it_is_stale() {
        let mut l = List::default();
        l.set(3, ring(1000, 250, STILL), 5);
        l.step(STALE_MS - 1);
        assert_eq!(l.shown(NONE).map(|e| e.arc(STALE_MS, 0)), Some((0, TURN / 4)));
        l.set(3, ring(1000, 250, STILL), STALE_MS - 1); // the app is alive
        l.step(STALE_MS + 100);
        assert!(!l.is_empty());
        l.step(2 * STALE_MS);
        assert!(l.is_empty());
    }

    #[test]
    fn an_unknown_length_turns() {
        let mut l = List::default();
        l.set(3, ring(1, 1, TURNS), 0);
        let e = l.shown(NONE).unwrap();
        let mut last = e.arc(0, u32::MAX / 3000 * 3000 - 33).0;
        for ms in (0..6000).step_by(33) {
            let (from, len) = e.arc(0, ms);
            let step = from.wrapping_sub(last);
            assert!((46 * TURN / 360..=114 * TURN / 360).contains(&len), "{ms}: {len}");
            assert!((1440..=1443).contains(&step), "{ms}: {step}");
            last = from;
        }
        l.set(4, ring(60_000, 60_000, RUNS_OUT), 1);
        assert_eq!(l.shown(NONE).map(|e| (e.arc(15_001, 0), e.period())), Some(((0, TURN / 4 * 3), 125)));
    }

    #[test]
    fn the_newest_shows_and_the_face_app_does_not() {
        let mut l = List::default();
        let slot = |l: &List, face| l.shown(face).map(|e| e.slot);
        for s in 1..=5 {
            l.set(s, ring(1000, 1, STILL), 0);
        }
        assert_eq!((slot(&l, NONE), slot(&l, 5)), (Some(5), Some(4)));
        l.set(2, ring(1000, 2, STILL), 0);
        assert_eq!(slot(&l, NONE), Some(5), "an update takes no other's place");
        l.set(1, None, 0); // the fifth pushed it out
        for s in [5, 4, 3, 2] {
            assert_eq!(slot(&l, NONE), Some(s));
            l.set(s, None, 0);
        }
        assert!(l.is_empty());
        l.set(2, ring(1000, 1, STILL), 0);
        assert_eq!(slot(&l, 2), None, "the only one is the face");
    }

    /// Against the shape itself in floats, at every length and with the ends anywhere.
    #[test]
    fn the_ring_is_one_smooth_shape() {
        use core::f64::consts::TAU;
        let mut px = [0; SIDE * SIDE * 3];
        for n in 0..=90u32 {
            let (from, len) = ((n * 7919) as u16, n * TURN / 90);
            draw((from, len), 0, 0xFFFF, &mut px);
            let (a, sweep) = (f64::from(from) / 65536.0 * TAU, f64::from(len) / 65536.0 * TAU);
            for (i, px) in px.chunks_exact(3).enumerate() {
                let (x, y) = ((i % SIDE) as f64 - 27.5, (i / SIDE) as f64 - 27.5);
                let end = |t: f64| (x - 23.0 * t.sin()).hypot(y + 23.0 * t.cos());
                let within = n == 90 || (x.atan2(-y) - a).rem_euclid(TAU) <= sweep;
                let far = if within { (x.hypot(y) - 23.0).abs() } else { end(a).min(end(a + sweep)) };
                let want = if n == 0 { 0.0 } else { (2.5 - far).clamp(0.0, 1.0) };
                let got = f64::from(u16::from_le_bytes([px[0], px[1]]) >> 5 & 63) / 63.0;
                assert!((got - want).abs() < 0.08, "{n} ({x}, {y}): {got} for {want}");
                let disc = (27.5 - x.hypot(y)).clamp(0.0, 1.0);
                assert!((f64::from(px[2]) / 255.0 - disc).abs() < 0.02, "{n} ({x}, {y})");
            }
        }
        draw((0, TURN / 4), 0x39E7, 0xFA23, &mut px);
        let at = |x: usize, y: usize| u16::from_le_bytes([px[3 * (y * SIDE + x)], px[3 * (y * SIDE + x) + 1]]);
        assert_eq!((at(44, 11), at(11, 11), at(28, 28)), (0xFA23, 0x39E7, 0), "a quarter from 12 o'clock");
    }

    #[test]
    fn halves_an_icon() {
        let px = |c: u16, a: u8| [c as u8, (c >> 8) as u8, a];
        // white next to nothing stays white and is half as strong; a flat colour stays itself
        let row = [px(0xFFFF, 255), px(0, 0), px(0x1234, 255), px(0x1234, 255)].concat();
        let mut out = [0u8; 6];
        halve(&[row.clone(), row].concat(), &mut out);
        assert_eq!(out, *[px(0xFFFF, 127), px(0x1234, 255)].concat());
        halve(&[0; 24], &mut out);
        assert_eq!(out, [0; 6]);
    }
}
