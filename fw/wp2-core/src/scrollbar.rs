//! Ember's scroll bar, after figOS's `fig_scroll_indicator` (Wear's ScrollIndicator): a 100 px track at 3 o'clock, 12 px
//! wide and 4 px from the edge, with a thumb of 30 to 70 % of it that shrinks when the list is pulled past its end.
//! Places are in 1/16 px along the arc of the track's centre line, from 3 o'clock, down is positive.

/// the track's centre line
pub const RADIUS: i32 = 223;
pub const WIDTH: i32 = 12;
const HALF: i32 = 50 * 16;
/// between the round ends of the thumb and the track, 6 px of it free
const GAP: i32 = 18 * 16;
/// where the bar can be, from the middle of the screen: x1, y1, x2, y2
pub const AREA: [i32; 4] = [210, -57, 230, 57];

/// The track above the thumb, the thumb, the track below it, each from its first round end's centre to the last's. None:
/// nothing to scroll, or that piece of the track is under the thumb.
pub fn pieces(scroll: i32, page: i32, total: i32) -> [Option<(i32, i32)>; 3] {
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

/// The place `at`, from the middle of the screen, in whole px.
pub fn point(at: i32) -> (i32, i32) {
    let r = RADIUS * 16;
    // cos and sin of the small angle at / r, to 1/16 px
    let (x, y) = (r - at * at / (2 * r), at - at * at / r * at / (6 * r));
    ((x + 8) >> 4, (y + 8) >> 4)
}

/// The whole degrees (LVGL's: clockwise from 3 o'clock) inside a piece, None when it has none.
pub fn degrees((from, to): (i32, i32)) -> Option<(u16, u16)> {
    const DEG: i32 = 1052; // 1/16 px in 1/65536 degree
    let (a, b) = ((from * DEG + 0xFFFF) >> 16, (to * DEG) >> 16);
    (a < b).then_some((a.rem_euclid(360) as u16, b.rem_euclid(360) as u16))
}

/// `rgb` (0xRRGGBB) at `opa` of 255 over black, as RGB565.
pub fn on_black(rgb: u32, opa: i32) -> u16 {
    let c = |shift: u32| (rgb >> shift & 0xFF) * opa.clamp(0, 255) as u32 / 255;
    ((c(16) >> 3) << 11 | (c(8) >> 2) << 5 | c(0) >> 3) as u16
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_thumb_goes_from_end_to_end() {
        assert_eq!(pieces(0, 466, 466), [None; 3], "nothing to scroll");
        let [above, thumb, below] = pieces(0, 466, 932);
        assert_eq!((above, thumb, below), (None, Some((-800, 0)), Some((288, 800))));
        assert_eq!(pieces(466, 466, 932), [Some((-800, -288)), Some((0, 800)), None]);
        // 30 % at least, 70 % at most
        let len = |p: [Option<(i32, i32)>; 3]| p[1].map(|(a, b)| b - a);
        assert_eq!(len(pieces(0, 466, 46600)), Some(480));
        assert_eq!(len(pieces(0, 466, 470)), Some(1120));
        // pulled past an end: shorter, at that end
        assert_eq!(pieces(-500, 466, 932)[1], Some((-800, -80)));
        assert_eq!(pieces(966, 466, 932)[1], Some((80, 800)));
    }

    #[test]
    fn it_stays_on_the_arc() {
        for at in -HALF..=HALF {
            let (x, y) = point(at);
            let a = f64::from(at) / 16.0 / f64::from(RADIUS);
            let r = f64::from(RADIUS);
            assert!((f64::from(x) - r * a.cos()).abs() < 0.6 && (f64::from(y) - r * a.sin()).abs() < 0.6, "{at}");
            assert!(x - WIDTH / 2 >= AREA[0] && x + WIDTH / 2 <= AREA[2] && y - WIDTH / 2 >= AREA[1]);
            assert!(y + WIDTH / 2 <= AREA[3]);
        }
        // 50 px of the arc are 12.8 degrees
        assert_eq!(degrees((-HALF, HALF)), Some((348, 12)));
        assert_eq!(degrees((10, 20)), None);
        assert_eq!((on_black(0xC6C6C6, 255), on_black(0xFFFFFF, 0)), (0xC638, 0));
    }
}
