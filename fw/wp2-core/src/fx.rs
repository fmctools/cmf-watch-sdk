//! Screen transitions on the composer (docs/recon.md "Transitions on the composer"), JX402 1.0.0.73 only: the state in
//! StubRam and the math. fw/wp2-stub/src/fx.rs draws them, from the view manager's post and not from the UI thread,
//! which is busy making the new screen meanwhile.
//!
//! Two sides: `a` lies underneath, moves a quarter of the width and is darker the more `b` covers it; `b` is on top at
//! `x`, cut to its circle (`cut_row`). A side is a live view or a copy of the panel. The button's way between the face and the app
//! list has no sides: the old screen shrinks into the dark and the new one comes out of it (`zoom`). Both look as on the
//! stock Watch 3 Pro; they move on springs with the numbers of Wear OS (its MotionScheme), as figOS does.

pub const W: i32 = 466;
/// Every slide and zoom is over by then, ms.
pub const MAX_MS: u32 = 400;
/// The face to the app list by the button, and back, ms; the old screen's part of it.
pub const ZOOM_MS: u32 = 340;
const TURN_MS: i32 = 96;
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

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Fx {
    /// for the loader: the stub's table (fw/wp2-stub/src/fx.rs Api), 0 = none
    pub api: u32,
    pub timer: u32,
    pub a: Side,
    pub b: Side,
    /// when the slide's first frame was posted (ms | 1; 0 = not yet), when the phase began. Drag: `at` is the last move,
    /// `to` where the finger is
    pub at: u32,
    pub since: u32,
    pub x: i16,
    pub from: i16,
    pub to: i16,
    /// px/s: the finger's in Drag, the one the slide starts with
    pub speed: i16,
    /// Wait, Out: the view whose first picture ends it
    pub wait: u16,
    pub phase: u8,
    /// the view `wait` has a picture (the post sets it)
    pub painted: u8,
    /// a's copy goes to `kept` when the open ends: the view it shows
    pub keep_as: u16,
    /// this one is a zoom: in Slide `x` is how long it runs, ms
    pub zoom: bool,
    /// the stock's box over the screen came in by a zoom, so it goes by one
    pub boxed: bool,
    /// copies of the screens under the top one
    pub kept: [Side; KEEP],
    /// blocks to free once the composer is done with them
    pub junk: [u32; 5],
    /// b's picture with an alpha that leaves out all but its circle: a block as a copy's
    pub cut: u32,
    /// 1 = `cut` has the picture, 2 = there was none
    pub cut_done: u32,
    /// free (the frames posted last, up to stub 56); all behind it stays at its place
    pub _spare: [u32; 5],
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

/// A unit mass on a spring: stiffness (1/s²) and 2 · damping ratio · √stiffness (1/s).
struct Spring {
    k: i32,
    c: i32,
}

/// Wear's standard default spatial spring (500, 1.0): no overshoot, which would open a gap beside the screen.
const SLIDE: Spring = Spring { k: 500, c: 45 };
/// figOS's back (1500, 1.0): the way that is left once the finger is gone.
const LET_GO: Spring = Spring { k: 1500, c: 77 };
/// Wear's expressive fast spatial one (800, 0.7): a little past its place and back.
const ZOOM: Spring = Spring { k: 800, c: 40 };

impl Spring {
    /// How far it still is from its place `t` ms after it was `x` away (up to 1000) at `v` a second (up to 10000).
    /// Steps of 1 ms in 1/256: no floats and next to no stack, for displayworkq. At most MAX_MS turns of a few cycles.
    fn after(&self, x: i32, v: i32, t: u32) -> i32 {
        let (mut x, mut v) = (x * 256, v * 256);
        for _ in 0..t.min(MAX_MS) {
            v -= (self.k * x + self.c * v) / 1000;
            x += v / 1000;
        }
        (x + 128) >> 8
    }
}

/// Where the top side is `t` ms into a slide that starts at `speed` px/s, and that this is its end. The display engine
/// takes even places only.
pub fn slide(from: i32, to: i32, speed: i32, t: u32) -> (i32, bool) {
    let spring = if from == 0 || from == W { SLIDE } else { LET_GO };
    let x = (to + spring.after(from - to, speed, t)).clamp(0, W);
    // of a screen going out the round panel shows nothing of the last few
    let near = if to == 0 { 2 } else { 8 };
    if t >= MAX_MS || (x - to).abs() <= near { (to, true) } else { (x & !1, false) }
}

/// The next frame's x in a drag, for a finger at `to`: two thirds of the way there. Its reports and the panel's frames
/// both come every 18 ms but not together, so now and then a frame has none and the next one two.
pub fn ease(x: i32, to: i32) -> i32 {
    let left = to - x;
    if left.abs() <= 4 { to } else { (x + left * 2 / 3) & !1 }
}

/// The stock's sheets and pages once the finger is gone (its animation's path): how far of `span` px one is `t` ms
/// later, in 1024ths. `speed`: the finger's, px/s along the same axis.
pub fn path(span: i32, speed: i32, t: u32) -> i32 {
    let way = span.abs().min(1000);
    let left = -LET_GO.after(-way, (speed * span.signum()).clamp(0, 9999), t);
    if t >= MAX_MS || left <= 1 { 1024 } else { (way - left) * 1024 / way }
}

/// The finger's speed after `dx` px in `dt` ms. A loader's first move comes with its take of the view, in no time.
pub fn finger(was: i32, dx: i32, dt: u32) -> i32 {
    if dt < 5 { was } else { crate::view_swipe::speed(was, dx, dt) }
}

/// A finger that has not moved for this long rests, ms.
pub const REST_MS: u32 = 60;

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

/// A zoom's frame at `t` ms: the new screen's turn, its scale (4096 = 1) and the 32nds of black over it. `back`:
/// to the face, all the other way round.
pub fn zoom(t: i32, back: bool) -> (bool, u32, u32) {
    let new = t >= TURN_MS;
    // how far from its place a screen is, 0..=1000; the new one comes at the speed the old one went, past its place
    // (below 0) and back
    let off = if new { ZOOM.after(1000, -1_000_000 / TURN_MS, (t - TURN_MS) as u32) } else { t * 1000 / TURN_MS };
    let by = if new != back { off } else { -off };
    (new, (4096 + by * 1024 / 1000) as u32, (off.max(0) * 32 / 1000) as u32)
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

/// A row of `b` with alpha: the RGB565 pixels as they are, each with its alpha behind it (3 bytes), and 2 to spare.
pub const CUT_PX: usize = 468;
pub type CutRow = [u32; CUT_PX * 3 / 4];

/// Row `y` of the top side with an alpha that leaves out what is left of its circle. Right of it nothing is to be left
/// out: it only ever moves to the right, off the panel.
pub fn cut_row(to: &mut CutRow, from: &[u32; W as usize / 2], y: i32) {
    let first = |a: u32| a & 0xFFFF | 0xFF << 16 | (a >> 16) << 24;
    let second = |a: u32| a >> 24 | 0xFF << 8;
    for (to, two) in to.chunks_exact_mut(3).zip(from.chunks_exact(2)) {
        let (a, b) = (two[0], two[1]);
        (to[0], to[1], to[2]) = (first(a), second(a) | b << 16, 0xFF | (b >> 16) << 8 | 0xFF << 24);
    }
    let a = from[W as usize / 2 - 1];
    (to[CUT_PX * 3 / 4 - 3], to[CUT_PX * 3 / 4 - 2]) = (first(a), second(a));
    for c in 0..W / 2 {
        let a = alpha(c, y);
        if a == 255 {
            break;
        }
        let at = c as usize * 3 + 2;
        to[at / 4] = to[at / 4] & !(0xFF << (at % 4 * 8)) | a << (at % 4 * 8);
    }
}

/// How much of the pixel is inside the panel's circle, of 255. Near the edge r² - d² is 2r(r - d); all in half pixels.
fn alpha(c: i32, y: i32) -> u32 {
    let (dx, dy) = (2 * c + 1 - W, 2 * y + 1 - W);
    (((W * W - dx * dx - dy * dy) * 255 + 128 * 4 * W) / (4 * W)).clamp(0, 255) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slides() {
        let end = |from, to, v| (0..=MAX_MS).find(|&t| slide(from, to, v, t).1).unwrap();
        assert_eq!((slide(W, 0, 0, 0), slide(0, W, 0, 0)), ((W, false), (0, false)));
        assert_eq!((slide(W, 0, 0, 9000), slide(0, W, 0, u32::MAX)), ((0, true), (W, true)));
        // even places, always on
        let mut last = W;
        for t in 0..=MAX_MS {
            let (x, _) = slide(W, 0, 0, t);
            assert!(x % 2 == 0 && x <= last);
            last = x;
        }
        // about what the fixed curve took (300), less with the finger's speed
        assert!((300..360).contains(&end(W, 0, 0)) && (240..300).contains(&end(0, W, 0)));
        assert!(end(200, W, 0) < 170 && end(200, W, 3000) < 140 && end(100, 0, 0) < 170);
        // goes on as the finger went, and never off the panel's left
        assert!((210..=214).contains(&slide(200, W, 2000, 5).0));
        assert!(slide(100, 0, 800, 10).0 > slide(100, 0, 0, 10).0 && end(100, 0, 800) < MAX_MS);
        assert!((0..=MAX_MS).all(|t| (0..=W).contains(&slide(150, 0, -9999, t).0)));
    }

    /// The steps against the spring itself, as figOS solves it.
    #[test]
    fn springs_match_the_closed_form() {
        for (s, x0, v0) in [(SLIDE, 466.0, 0.0), (LET_GO, -266.0, 3000.0), (ZOOM, 1000.0, 0.0), (ZOOM, 1000.0, -10416.0)] {
            let (w, r) = (f64::from(s.k).sqrt(), f64::from(s.c) / 2.0);
            for t in 0..=MAX_MS {
                let at = f64::from(t) / 1000.0;
                let want = if w - r < 1.0 {
                    (x0 + (v0 + w * x0) * at) * (-w * at).exp()
                } else {
                    let wd = (w * w - r * r).sqrt();
                    (-r * at).exp() * (x0 * (wd * at).cos() + (v0 + r * x0) / wd * (wd * at).sin())
                };
                let got = f64::from(s.after(x0 as i32, v0 as i32, t));
                assert!((got - want).abs() <= x0.abs() / 100.0 + 1.0, "{t} ms: {got} {want}");
            }
        }
    }

    #[test]
    fn paths() {
        let end = |span, v| (0..=MAX_MS).find(|&t| path(span, v, t) == 1024).unwrap();
        for (span, v) in [(466, 0), (-466, -2000), (300, 9999), (-40, 500), (3, 0)] {
            assert!((0..MAX_MS).all(|t| path(span, v, t) <= path(span, v, t + 1)), "never back");
            assert!(end(span, v) < MAX_MS);
        }
        // goes on from the finger's speed (some 8 px in 5 ms on top of the spring's own), the other way it starts from rest
        assert!((7..=10).contains(&((path(400, 2000, 5) - path(400, 0, 5)) * 400 / 1024)));
        assert_eq!((path(-400, 2000, 10), path(0, 0, 0)), (path(-400, 0, 10), 1024));
    }

    #[test]
    fn eases() {
        // a report that misses its frame: 6 and 28 px in place of 0 and 40
        let (mut x, mut steps) = (0, vec![]);
        for to in [20, 40, 60, 80, 80, 120, 140, 160, 160, 160, 160] {
            let next = ease(x, to);
            steps.push(next - x);
            x = next;
        }
        assert_eq!(x, 160);
        assert!(steps[1..7].iter().all(|s| (6..=28).contains(s)), "{steps:?}");
    }

    #[test]
    fn follows_the_finger() {
        assert_eq!(finger(700, 16, 0), 700, "the take is no move");
        assert!((0..8).fold(0, |v, _| finger(v, 36, 18)) > 1900);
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
    }

    #[test]
    fn zooms() {
        for back in [false, true] {
            assert_eq!(zoom(0, back), (false, 4096, 0));
            let (new, scale, dark) = zoom(ZOOM_MS as i32, back);
            assert!(new && dark == 0 && scale.abs_diff(4096) <= 9, "at rest within 1 px: {scale}");
            // black at the turn, so the change is not seen
            assert!(zoom(TURN_MS - 1, back).2 >= 31 && zoom(TURN_MS, back).2 == 32);
        }
        assert!(zoom(TURN_MS - 2, false).1 < 3200 && zoom(TURN_MS, false).1 > 5000);
        assert!(zoom(TURN_MS - 2, true).1 > 5000 && zoom(TURN_MS, true).1 < 3200);
        // past its place by a few px, then back
        let low = (TURN_MS..ZOOM_MS as i32).map(|t| zoom(t, false).1).min().unwrap();
        let high = (TURN_MS..ZOOM_MS as i32).map(|t| zoom(t, true).1).max().unwrap();
        assert!((3996..4060).contains(&low) && (4132..4196).contains(&high), "{low} {high}");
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
    fn cuts() {
        let from: [u32; W as usize / 2] = core::array::from_fn(|i| 0x9E37_79B9u32.wrapping_mul(i as u32 + 1));
        for y in 0..W {
            let mut to = [0; CUT_PX * 3 / 4];
            cut_row(&mut to, &from, y);
            let bytes: Vec<u8> = to.iter().flat_map(|w| w.to_le_bytes()).collect();
            let (lo, _) = crate::underlay::span(y, W);
            let mut last = 0;
            for c in 0..W {
                let [a, b, alpha] = bytes[c as usize * 3..][..3] else { unreachable!() };
                assert_eq!(u32::from(u16::from_le_bytes([a, b])), from[c as usize / 2] >> (c % 2 * 16) & 0xFFFF, "{c},{y}");
                if c < W / 2 {
                    // the panel's own circle is where it is half there, and it only ever grows
                    assert!((alpha >= 128) == (c >= lo) && alpha >= last, "{c},{y}: {alpha}");
                    last = alpha;
                } else {
                    assert_eq!(alpha, 255);
                }
            }
        }
        // a soft edge of a pixel where it is upright
        let edge: Vec<u32> = (0..3).map(|c| alpha(c, W / 2)).collect();
        assert!(edge[0] > 128 && edge[1] == 255, "{edge:?}");
    }
}
