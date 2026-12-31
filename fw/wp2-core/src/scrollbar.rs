//! Ember's scroll bar, after figOS's `fig_scroll_indicator` (Wear's ScrollIndicator): a 100 px track at 3 o'clock, 12 px
//! wide and 4 px from the edge, with a thumb of 30 to 70 % of it that shrinks when the list is pulled past its end.
//! Places are in 1/64 px along the arc of the track's centre line, from 3 o'clock, down is positive. The bar is one
//! picture with smooth edges: LVGL's arcs have whole degrees, 4 px here, and their ends wobble as the thumb moves.

const ONE: i32 = 64;
/// the track's centre line
const RADIUS: i32 = 223 * ONE;
const HALF: i32 = 50 * ONE;
/// between the round ends of the thumb and the track, 6 px of it free
const GAP: i32 = 18 * ONE;
/// the picture's corner from the middle of the screen, and its size
pub const LEFT: i32 = 210;
pub const TOP: i32 = -57;
pub const W: i32 = 20;
pub const H: i32 = 114;
/// RGB565 (little endian) and the opacity
pub const BYTES: usize = (W * H * 3) as usize;

/// The track above the thumb, the thumb, the track below it.
pub type Pieces = [Option<(i32, i32)>; 3];

/// The track above the thumb, the thumb, the track below it, each from its first round end's centre to the last's. None:
/// nothing to scroll, or that piece of the track is under the thumb.
pub fn pieces(scroll: i32, page: i32, total: i32) -> Pieces {
    let range = total - page;
    if page <= 0 || range <= 0 {
        return [None; 3];
    }
    let at = scroll.clamp(0, range);
    let over = (scroll - at).abs();
    let most = (page * 3 / 20).max(1); // pulled this far it is 10 % shorter
    let len = (2 * HALF * page / total).clamp(2 * HALF * 3 / 10, 2 * HALF * 7 / 10);
    let len = len - len * over.min(most) / most / 10;
    let from = (2 * HALF - len) * at / range - HALF;
    let to = from + len;
    [
        (from - GAP > -HALF).then_some((-HALF, from - GAP)),
        Some((from, to)),
        (to + GAP < HALF).then_some((to + GAP, HALF)),
    ]
}

/// The place `at`, from the middle of the screen, in 1/64 px.
fn point(at: i32) -> (i32, i32) {
    // cos and sin of the small angle at / RADIUS
    (RADIUS - at * at / (2 * RADIUS), at - at * at / RADIUS * at / (6 * RADIUS))
}

/// Draws the pieces into `px` (BYTES of it), the track and the thumb in their RGB565 colours, at `opa` of 255.
pub fn draw(pieces: &Pieces, track: u16, thumb: u16, opa: i32, px: &mut [u8]) {
    let opa = opa.clamp(0, 255);
    if opa == 0 {
        px.fill(0);
        return;
    }
    let ends = pieces.map(|p| p.map(|(a, b)| (point(a), point(b))));
    let r2 = RADIUS * RADIUS;
    let track_le = track.to_le_bytes();
    let thumb_le = thumb.to_le_bytes();
    const REACH: i32 = 6 * 256 + 128;
    let mut off = 0usize;
    for row in 0..H {
        let y = (TOP + row) * ONE + ONE / 2;
        let y2_r2 = y * y - r2;
        for col in 0..W {
            let x = (LEFT + col) * ONE + ONE / 2;
            // from the centre line, in 1/256 px: sqrt(r^2 + t) - r = q - q^2 / 2r, q = t / 2r
            let q = (x * x + y2_r2) * 4 / (2 * RADIUS);
            let line = (q - q * q / (8 * RADIUS)).abs();
            // every piece and its round ends lie on RADIUS, so by the triangle inequality dist(P, end) >= line
            if line >= REACH {
                px[off] = 0;
                px[off + 1] = 0;
                px[off + 2] = 0;
                off += 3;
                continue;
            }
            let (mut best, mut is_thumb) = (0, false);
            for (i, piece) in ends.iter().enumerate() {
                let &Some((a, b)) = piece else { continue };
                // past an end (the sign of the cross product) it is the distance to the end
                let far = if a.0 * y < a.1 * x {
                    distance(x - a.0, y - a.1)
                } else if b.0 * y > b.1 * x {
                    distance(x - b.0, y - b.1)
                } else {
                    line
                };
                let cover = (REACH - far).clamp(0, 256);
                if cover > best {
                    (best, is_thumb) = (cover, i == 1);
                }
            }
            if best == 0 {
                px[off] = 0;
                px[off + 1] = 0;
                px[off + 2] = 0;
            } else {
                let c = if is_thumb { thumb_le } else { track_le };
                px[off] = c[0];
                px[off + 1] = c[1];
                px[off + 2] = ((best * opa) >> 8) as u8;
            }
            off += 3;
        }
    }
}

/// In 1/256 px, from 1/64 px; past 8 px it does not matter.
fn distance(x: i32, y: i32) -> i32 {
    if x.abs().max(y.abs()) > 8 * ONE {
        return i32::MAX / 2;
    }
    (((x * x + y * y) * 16) as u32).isqrt() as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_thumb_goes_from_end_to_end() {
        assert_eq!(pieces(0, 466, 466), [None; 3], "nothing to scroll");
        let px = |v: i32| v * ONE;
        assert_eq!(pieces(0, 466, 932), [None, Some((px(-50), 0)), Some((px(18), px(50)))]);
        assert_eq!(pieces(466, 466, 932), [Some((px(-50), px(-18))), Some((0, px(50))), None]);
        // 30 % at least, 70 % at most
        let len = |p: Pieces| p[1].map(|(a, b)| b - a);
        assert_eq!(len(pieces(0, 466, 46600)), Some(px(30)));
        assert_eq!(len(pieces(0, 466, 470)), Some(px(70)));
        // pulled past an end: shorter, at that end
        assert_eq!(pieces(-500, 466, 932)[1], Some((px(-50), px(-5))));
        assert_eq!(pieces(966, 466, 932)[1], Some((px(5), px(50))));
    }

    /// The shape itself, in floats: the distance to the thumb, wherever the scroll puts it.
    #[test]
    fn the_thumb_is_one_smooth_shape() {
        let mut px = [0; BYTES];
        for scroll in 0..400 {
            let p = pieces(scroll, 466, 1400);
            draw(&[None, p[1], None], 1, 2, 255, &mut px);
            let angle = |at: i32| f64::from(at) / f64::from(RADIUS);
            let (a, b) = p[1].map(|(a, b)| (angle(a), angle(b))).unwrap();
            let mut area = 0.0;
            for (i, px) in px.chunks_exact(3).enumerate() {
                let (x, y) = (f64::from(LEFT + i as i32 % W) + 0.5, f64::from(TOP + i as i32 / W) + 0.5);
                let at = y.atan2(x).clamp(a, b);
                let far = (x - 223.0 * at.cos()).hypot(y - 223.0 * at.sin());
                let want = (6.5 - far).clamp(0.0, 1.0) * 255.0;
                assert!((f64::from(px[2]) - want).abs() < 8.0, "{scroll} {i}: {} for {want}", px[2]);
                area += f64::from(px[2]) / 255.0;
            }
            // the same size at every place: 12 wide, round ends
            let want = 12.0 * 223.0 * (b - a) + core::f64::consts::PI * 36.0;
            assert!((area - want).abs() < 2.0, "{scroll}: {area} for {want}");
            let edge = |i: usize| px[i * 3 + 2] == 0;
            assert!((0..(W * H) as usize).all(|i| (i as i32 / W % (H - 1) != 0 && i as i32 % W != 0) || edge(i)), "cut off");
        }
    }

    #[test]
    fn colours_and_opacity() {
        let mut px = [0; BYTES];
        draw(&pieces(0, 466, 932), 0x1234, 0x5678, 128, &mut px);
        let at = |y: i32| &px[(((y - TOP) * W + 223 - LEFT) * 3) as usize..][..3];
        assert_eq!((at(-20), at(9), at(30)), (&[0x78, 0x56, 128][..], &[0, 0, 0][..], &[0x34, 0x12, 128][..]));
    }
}
