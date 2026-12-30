//! The geometry of Ember's activity rings (fw/wp2-stub/src/activity.rs).

/// `now` of `goal` in parts of `whole`, as the stock counts it: anything done shows, without a goal too.
pub fn share(now: u32, goal: u32, whole: u32) -> i32 {
    if now >= goal && goal > 0 {
        return whole as i32;
    }
    let part = if goal > 0 { u64::from(now) * u64::from(whole) / u64::from(goal) } else { 0 };
    (part as i32).max((now > 0) as i32)
}

/// The segments of an arc, one for each hour of the stand goal: 2 degrees of a gap between them, SEGMENTS_LEN in all.
pub const SEGMENTS_LEN: u32 = 178;
pub const SEGMENT_GAP: u32 = 2;

/// How many of them for `goal`: 12, the usual one, without a goal, and no more than are still wide enough to see.
pub fn segments(goal: u32) -> u32 {
    if goal == 0 { 12 } else { goal.min(24) }
}

/// Where the gap after segment `i` (from 1) of `count` ends, in degrees.
pub fn segment_end(i: u32, count: u32) -> u32 {
    (SEGMENTS_LEN + SEGMENT_GAP) * i / count
}

/// The whole percent of the arc that lights `lit` segments of `count`: it ends in the gap after them.
pub fn segments_percent(lit: u32, count: u32) -> i32 {
    (segment_end(lit, count) * 100 / SEGMENTS_LEN).min(100) as i32
}

/// How far a stadium (straight sides of `line`, ends of radius `r`) is filled at `part` of 1000, clockwise from the
/// middle of its top: px of the top, degrees of the right end, px of the bottom, degrees of the left end, px of the top.
pub fn stadium(part: i32, line: i32, r: i32) -> [i32; 5] {
    let end = r * 355 / 113;
    let mut left = 2 * (line + end) * part.clamp(0, 1000) / 1000;
    let [top, right, bottom, left_end, last] = [line / 2, end, line, end, line / 2].map(|len| {
        let here = left.min(len);
        left -= here;
        here
    });
    [top, right * 180 / end, bottom, left_end * 180 / end, last]
}

/// Where `degrees` (LVGL's: from 3 o'clock, clockwise) is on a circle of radius `r`, from its middle: within a pixel.
pub fn turn(r: i32, degrees: i32) -> (i32, i32) {
    let sin = |d: i32| {
        let p = d.rem_euclid(180) * (180 - d.rem_euclid(180));
        let v = (16 * r * p / (40500 - p) + 2) / 4; // Bhaskara's
        if d.rem_euclid(360) < 180 { v } else { -v }
    };
    (sin(degrees + 90), sin(degrees))
}

/// A number for a label, with commas between the thousands and the 0 after it.
pub fn grouped(mut v: u32) -> [u8; 14] {
    let (mut back, mut n) = ([0u8; 14], 0);
    loop {
        if n % 4 == 3 {
            back[n] = b',';
            n += 1;
        }
        back[n] = b'0' + (v % 10) as u8;
        n += 1;
        v /= 10;
        if v == 0 {
            break;
        }
    }
    back[..n].reverse();
    back
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shares() {
        assert_eq!([share(0, 400, 1000), share(300, 400, 1000), share(400, 400, 100), share(900, 400, 100)], [0, 750, 100, 100]);
        assert_eq!([share(1, 100_000, 1000), share(5, 0, 1000), share(0, 0, 1000)], [1, 1, 0]);
        assert_eq!(share(u32::MAX - 1, u32::MAX, 1000), 999);
    }

    #[test]
    fn segments_light_up_whole() {
        assert_eq!([segments(0), segments(1), segments(8), segments(255)], [12, 1, 8, 24]);
        for count in 1..=24 {
            assert_eq!(segments_percent(0, count), 0);
            for lit in 1..=count {
                let (end, gap) = (segments_percent(lit, count) as u32 * SEGMENTS_LEN / 100, segment_end(lit, count));
                assert!((gap - SEGMENT_GAP..=gap).contains(&end), "{lit} of {count}: {end}, the gap ends at {gap}");
            }
        }
    }

    #[test]
    fn thousands_have_commas() {
        for (v, want) in [(0, "0"), (300, "300"), (1000, "1,000"), (12_345, "12,345"), (u32::MAX, "4,294,967,295")] {
            let got = grouped(v);
            assert_eq!(core::str::from_utf8(&got).unwrap().trim_end_matches('\0'), want);
            assert_eq!(got[13], 0);
        }
    }

    #[test]
    fn turns() {
        for r in [52, 90, 92, 132] {
            for d in -90..720 {
                let (sin, cos) = f64::from(d).to_radians().sin_cos();
                let (x, y) = turn(r, d);
                assert!((f64::from(x) - f64::from(r) * cos).abs() < 0.8 && (f64::from(y) - f64::from(r) * sin).abs() < 0.8, "{r} {d}");
            }
        }
    }

    #[test]
    fn a_stadium_fills_clockwise() {
        for r in [132, 92, 52] {
            assert_eq!(stadium(0, 160, r), [0; 5]);
            assert_eq!(stadium(1000, 160, r), [80, 180, 160, 180, 80]);
            assert_eq!(stadium(500, 160, r), [80, 180, 80, 0, 0]);
            for part in 1..=1000 {
                let (a, b) = (stadium(part - 1, 160, r), stadium(part, 160, r));
                assert!(a.iter().zip(&b).all(|(a, b)| a <= b), "{part}");
                // a part begins when the ones before it are full
                let full = [80, 180, 160, 180, 80];
                assert!((1..5).all(|i| b[i] == 0 || b[i - 1] == full[i - 1]), "{part}: {b:?}");
            }
        }
    }
}
