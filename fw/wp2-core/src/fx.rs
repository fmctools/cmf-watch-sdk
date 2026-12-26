//! Screen transitions on the composer (docs/recon.md "Transitions on the composer"), JX402 1.0.0.73 only: the state in
//! StubRam and the math. fw/wp2-stub/src/fx.rs draws them, from the view manager's post and not from the UI thread,
//! which is busy making the new screen meanwhile.
//!
//! Two sides: `a` lies underneath, moves a quarter of the width and is darker the more `b` covers it; `b` is on top at
//! `x`, cut to its circle. A side is a live view or a copy of the panel. The button's way between the face and the app
//! list has no sides: the old screen shrinks into the dark and the new one comes out of it (`zoom`). Both as on the
//! stock Watch 3 Pro.

pub const W: i32 = 466;
/// The slide of a whole width, ms.
pub const SLIDE_MS: u32 = 300;
/// ... and at least this for what is left of one.
pub const SLIDE_MIN_MS: u32 = 120;
/// The face to the app list by the button, and back, ms.
pub const ZOOM_MS: u32 = 240;
/// Copies kept for the way back: the screens under the top one.
pub const KEEP: usize = 3;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Phase {
    Idle = 0,
    /// the panel holds the copy until the new view has drawn itself
    Wait = 1,
    /// from `from` to `to` since `at`
    Slide = 2,
    /// x is the finger's
    Drag = 3,
    /// b is out, a alone is on the panel until the pop's view has drawn itself
    Out = 4,
    /// over; the UI thread clears up
    Done = 5,
}

impl Phase {
    pub fn from(b: u8) -> Phase {
        match b {
            1 => Phase::Wait,
            2 => Phase::Slide,
            3 => Phase::Drag,
            4 => Phase::Out,
            5 => Phase::Done,
            _ => Phase::Idle,
        }
    }
}

/// A live view (`view`), or with `block` a copy (the stub's block: its graphic buffer, then the pixels).
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Side {
    pub block: u32,
    pub view: u16,
    /// a copy: when it was taken, s
    pub made: u16,
}

/// A frame on its way to the panel: the pixels of its sides (b = 0: none) and its x.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Posted {
    pub a: u32,
    pub b: u32,
    pub x: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Fx {
    /// for the loader: the stub's table (fw/wp2-stub/src/fx.rs Api), 0 = none
    pub api: u32,
    pub timer: u32,
    pub a: Side,
    pub b: Side,
    /// when the slide's first frame was posted (ms | 1; 0 = not yet), when the phase began
    pub at: u32,
    pub since: u32,
    pub x: i16,
    pub from: i16,
    pub to: i16,
    pub ms: u16,
    /// Wait, Out: the view whose first picture ends it
    pub wait: u16,
    pub phase: u8,
    /// the view `wait` has a picture (the post sets it)
    pub painted: u8,
    /// a's copy goes to `kept` when the open ends: the view it shows
    pub keep_as: u16,
    /// this one is a zoom: in Slide `x` is how far it is, 0..=1000
    pub zoom: bool,
    /// the stock's box over the screen came in by a zoom, so it goes by one
    pub boxed: bool,
    /// copies of the screens under the top one
    pub kept: [Side; KEEP],
    /// blocks to free once the composer is done with them
    pub junk: [u32; 3],
    /// the frames posted last, the newest first
    pub posts: [Posted; 3],
    /// the UI thread
    pub ui: u32,
    /// what the heap had free on the face when it was left: about what it leaves when it is back
    pub face_free: u32,
}

/// What the loader calls (StubRam fx.api).
#[repr(C)]
pub struct Api {
    /// the view `id` (the stack's top) is at x under a finger; false: it cannot move now. UI thread
    pub drag: extern "C" fn(u32, i32) -> bool,
    /// the finger is gone: out (true) or home. UI thread
    pub release: extern "C" fn(bool),
    pub phase: extern "C" fn() -> u32,
    /// (size, align) is wanted from the heap: copies go until it fits. Any thread
    pub room: extern "C" fn(u32, u32),
}

/// The table of a stub that has the transitions, once it has shown a screen.
#[cfg(target_os = "none")]
pub fn api() -> Option<&'static Api> {
    let ram = crate::layout::stub_ram();
    (ram.version() >= 44 && ram.fx.api != 0).then(|| unsafe { &*(ram.fx.api as *const Api) })
}

/// Ease-out: fast off the mark, long to settle. `t` 0..=1000 -> 0..=1000.
pub fn ease(t: u32) -> i32 {
    let r = 1000 - i64::from(t.min(1000));
    (1000 - r * r * r / 1_000_000) as i32
}

/// Where the top side is `t` ms into a slide. The display engine takes even places only.
pub fn at(from: i32, to: i32, t: u32, ms: u32) -> i32 {
    (from + (to - from) * ease(t * 1000 / ms.max(1)) / 1000) & !1
}

/// The time a slide from `from` to `to` takes: less for less way.
pub fn slide_ms(from: i32, to: i32) -> u32 {
    (SLIDE_MS * (to - from).unsigned_abs() / W as u32).max(SLIDE_MIN_MS)
}

/// x of the side underneath: from -W/4 to 0, even.
pub fn under_x(x: i32) -> i32 {
    crate::underlay::under_x(x, W) & !1
}

/// How dark the side underneath is with b at `x`, in 32nds of black: 0 with b out, 19 (the 3 Pro leaves 100 / 255) under it.
pub fn dark(x: i32) -> u32 {
    (19 * (W - x.clamp(0, W)) / W) as u32
}

/// `n` 32nds of black as a colour with alpha, for the display engine.
pub fn black(n: u32) -> u32 {
    (n * 255 / 32) << 24
}

/// Two RGB565 pixels with `n` 32nds of black over them, rounded as the display engine does: no seam at a cut corner.
pub fn darken(px: u32, n: u32) -> u32 {
    let k = 32 - n;
    let half = |a: u32, b: u32| 16 | 16 << a | 16 << b;
    ((((px & 0x07E0_F81F) * k + half(11, 21)) >> 5) & 0x07E0_F81F)
        | (((px >> 5) & 0x07C0_F83F) * k + half(11, 22)) & 0xF81F_07E0
}

/// A zoom's frame at `t` (0..=1000): the new screen's turn, its scale (4096 = 1) and the 32nds of black over it. `back`:
/// to the face, all the other way round.
pub fn zoom(t: i32, back: bool) -> (bool, u32, u32) {
    const TURN: i32 = 400;
    let new = t >= TURN;
    // how far from its place a screen is, 0..=1000
    let off = if new { 1000 - ease(((t - TURN) * 1000 / (1000 - TURN)) as u32) } else { t * 1000 / TURN };
    let by = if new != back { off } else { -off };
    (new, (4096 + by * 1024 / 1000) as u32, (off * 32 / 1000) as u32)
}

/// A scaled layer's part in the frame's rectangle `[x, y, w, h]`: the pixels it shows and where, None = nothing there.
/// The composer cuts a frame into 7 of these.
pub fn band(scale: u32, f: [i32; 4]) -> Option<([i32; 4], [i32; 4])> {
    let (s, c) = (scale as i32, W / 2);
    let half = (c * s) >> 12;
    let (mut src, mut dst) = ([0; 4], [0; 4]);
    for i in 0..2 {
        // even places
        let from = f[i].max((c - half + 1) & !1);
        let to = (f[i] + f[i + 2]).min((c + half) & !1);
        if to - from < 2 {
            return None;
        }
        let at = |v: i32| (c + (v - c) * 4096 / s).clamp(0, W);
        let a = at(from) & !1;
        (dst[i], dst[i + 2]) = (from, to - from);
        (src[i], src[i + 2]) = (a, ((at(to) + 1) & !1).min(W) - a);
    }
    Some((src, dst))
}

/// First column of row `y` the round panel shows (the last is W - 1 - it).
pub static LO: [u8; W as usize] = {
    let mut t = [0u8; W as usize];
    let mut y = 0;
    while y < W {
        let dy = 2 * y + 1 - W;
        let q = W * W - dy * dy;
        let mut lo = 0;
        while (2 * lo + 1 - W) * (2 * lo + 1 - W) > q {
            lo += 1;
        }
        t[y as usize] = lo as u8;
        y += 1;
    }
    t
};

/// Columns of b's row `y` left of its circle that the panel shows with b at `x`: they get a's pixels. Empty: from >= to.
pub fn corner(y: i32, x: i32) -> (i32, i32) {
    let lo = LO[y as usize] as i32;
    ((lo - x).max(0), lo.min(W - lo - x))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slides() {
        assert_eq!((at(W, 0, 0, 300), at(W, 0, 300, 300), at(W, 0, 9000, 300)), (W, 0, 0));
        assert_eq!((at(0, W, 0, 300), at(0, W, 300, 300)), (0, W));
        // even places, always on
        let mut last = W;
        for t in 0..=300 {
            let x = at(W, 0, t, 300);
            assert!(x % 2 == 0 && x <= last);
            last = x;
        }
        assert_eq!((slide_ms(0, W), slide_ms(W, 0), slide_ms(440, W)), (300, 300, SLIDE_MIN_MS));
        assert_eq!(at(0, W, 5, 0), W);
    }

    #[test]
    fn no_gap_between_the_sides() {
        for x in 0..=W {
            assert!(under_x(x) % 2 == 0 && under_x(x) + W >= x && under_x(x) <= 0);
        }
    }

    #[test]
    fn darkens() {
        assert_eq!((dark(W), dark(0), black(0), black(32)), (0, 19, 0, 0xFF00_0000));
        for px in [0xFFFF_FFFFu32, 0xF800_07E0, 0x001F_F81F, 0x1234_ABCD] {
            assert_eq!((darken(px, 0), darken(px, 32)), (px, 0));
            for n in 0..=32 {
                let one = |p: u32| [(p >> 11, 31), ((p >> 5) & 63, 63), (p & 31, 31)].map(|(c, m)| ((c & m) * (32 - n) + 16) >> 5);
                let d = darken(px, n);
                for sh in [0, 16] {
                    let got = (d >> sh) & 0xFFFF;
                    assert_eq!([got >> 11, (got >> 5) & 63, got & 31], one((px >> sh) & 0xFFFF), "{px:x} {n}");
                }
            }
        }
    }

    #[test]
    fn zooms() {
        for back in [false, true] {
            assert_eq!((zoom(0, back), zoom(1000, back)), ((false, 4096, 0), (true, 4096, 0)));
            // black at the turn, so the change is not seen
            assert!(zoom(399, back).2 >= 31 && zoom(400, back).2 == 32);
        }
        assert!(zoom(390, false).1 < 3200 && zoom(410, false).1 > 5000);
        assert!(zoom(390, true).1 > 5000 && zoom(410, true).1 < 3200);
    }

    #[test]
    fn bands() {
        assert_eq!(band(4096, [66, 100, 334, 66]), Some(([66, 100, 334, 66], [66, 100, 334, 66])));
        assert_eq!(band(3072, [100, 0, 266, 40]), None, "above a shrunk screen");
        for scale in (3072..=5120).step_by(64) {
            for f in [[0, 0, W, W], [100, 0, 266, 34], [0, 200, W, 66], [66, 400, 334, 66]] {
                if let Some((s, d)) = band(scale, f) {
                    for i in 0..2 {
                        assert!(s[i] >= 0 && s[i] + s[i + 2] <= W && s[i + 2] > 0 && d[i] >= f[i] && d[i] + d[i + 2] <= f[i] + f[i + 2]);
                        // the scale is kept
                        assert!((s[i + 2] * scale as i32 / 4096 - d[i + 2]).abs() <= 6, "{scale} {f:?} {s:?} {d:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn corners() {
        for y in 0..W {
            let (lo, hi) = crate::underlay::span(y, W);
            assert_eq!((LO[y as usize] as i32, hi), (lo, W - lo));
            for x in (0..=W).step_by(6) {
                let (from, to) = corner(y, x);
                for c in 0..W {
                    // left of b's circle and inside the panel's
                    assert_eq!((from..to).contains(&c), c < lo && (lo..hi).contains(&(c + x)), "{c},{y} at {x}");
                }
            }
        }
    }
}
