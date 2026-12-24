//! Alarm times of apps (fw/wp2-stub/src/alarm.rs): u32 ms of the stock's 8 Hz clock | 1, 0 = none. They wrap after
//! 49 days, so a time counts as past for 24 days: DELAY_MAX.

pub const DELAY_MAX: u32 = 24 * 86_400_000;

pub fn due(at: u32, now: u32) -> bool {
    at != 0 && now.wrapping_sub(at) as i32 >= 0
}

/// ms to the nearest time, -1 = none
pub fn next_ms(times: impl Iterator<Item = u32>, now: u32) -> i32 {
    times.filter(|&at| at != 0).map(|at| (at.wrapping_sub(now) as i32).max(0)).min().unwrap_or(-1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times() {
        assert!(!due(0, 5) && !due(7, 5) && due(5, 5) && due(3, 5));
        assert_eq!(next_ms([0, 0].into_iter(), 5), -1);
        assert_eq!(next_ms([0, 9, 7].into_iter(), 5), 2);
        assert_eq!(next_ms([9, 3].into_iter(), 5), 0, "past due: now");
        // over the wrap
        let now = u32::MAX - 10;
        let at = now.wrapping_add(100) | 1;
        assert!(!due(at, now) && due(at, now.wrapping_add(101)));
        assert!((100..=101).contains(&next_ms([at].into_iter(), now)));
        let far = now.wrapping_add(DELAY_MAX) | 1;
        assert!(!due(far, now) && next_ms([far].into_iter(), now) > 0);
    }
}
