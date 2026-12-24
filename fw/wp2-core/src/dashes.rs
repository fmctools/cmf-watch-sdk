//! The dashed outline of a slot in the watch face editor (figOS's `dashed_rrect`): a rounded rectangle, a circle when
//! the corners meet. Each side and each corner has its own whole number of dashes, about 18 px apart.

pub const WIDTH: i32 = 3;
const STEP: i32 = 18;
/// The smallest corner: a face's square frame gets it too.
const CORNER: i32 = 12;

/// The corner radius of the face's own frame picture, `w` by `h`: `solid(i)` is its pixel i in from the top left corner
/// both ways, and a round corner is met at 0.293 of its radius.
pub fn radius(w: i32, h: i32, solid: impl Fn(i32) -> bool) -> i32 {
    let most = w.min(h) / 2;
    let met = (0..most).find(|&i| solid(i)).unwrap_or(0);
    (met * 3414 / 1000).clamp(CORNER.min(most), most)
}

/// How many dashes a side or a corner `len` px long has.
pub fn count(len: i32) -> i32 {
    if len <= 0 { 0 } else { ((len + STEP / 2) / STEP).max(1) }
}

/// Dash `i` of `n` on something `len` long (px, degrees): 0.55 of its part, in the middle.
pub fn dash(len: i32, n: i32, i: i32) -> (i32, i32) {
    let at = |of_40: i32| (len * (40 * i + of_40) + 20 * n) / (40 * n);
    (at(9), at(31))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pictures_corner() {
        // the stock's: a ring 134 px wide, a square frame 450 by 228
        let ring = |i: i32| {
            let d = f64::from(67 - i) * 2f64.sqrt();
            (64.0..=67.0).contains(&d)
        };
        assert_eq!(radius(134, 134, ring), 67);
        assert_eq!(radius(450, 228, |i| i < 2), 12);
        assert_eq!(radius(100, 40, |_| false), 12, "an empty picture");
        assert_eq!(radius(10, 6, |_| true), 3);
    }

    #[test]
    fn dashes_stay_apart() {
        for len in 1..470 {
            let n = count(len);
            let mut end = 0;
            for i in 0..n {
                let (a, b) = dash(len, n, i);
                assert!(a >= end && b >= a && b <= len, "{len} {i}");
                assert!(len < STEP || (a - end >= 3 && b - a >= 7 && b - a <= 16), "{len} {i} {a} {b} {end}");
                end = b;
            }
        }
        assert_eq!((count(0), count(-3), count(105)), (0, 0, 6));
    }
}
