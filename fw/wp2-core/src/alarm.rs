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

/// `StubRam.alarm`'s delay for "the app has its ALARM": it leaves the file (stub 45).
pub const TAKEN: u32 = u32::MAX;

/// The first alarm after a boot, once the launcher is up.
pub const BOOT_MS: u32 = 20_000;

/// An alarm kept over a reboot, due at `at` (UTC seconds): ms from `now` until it rings, and whether it was missed while
/// the watch was off. None = no alarm, or a clock that cannot tell (not set after an empty battery).
pub fn restore(at: u32, now: u32) -> Option<(u32, bool)> {
    if at < crate::wfguard::CLOCK_SET || now < crate::wfguard::CLOCK_SET {
        return None;
    }
    let ms = u64::from(at.saturating_sub(now)) * 1000;
    (ms <= u64::from(DELAY_MAX)).then(|| ((ms as u32).max(BOOT_MS), at <= now))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn over_a_reboot() {
        let t = 1_798_000_000;
        assert_eq!(restore(t + 3600, t), Some((3_600_000, false)));
        assert_eq!(restore(t + 1, t), Some((BOOT_MS, false)), "not before the launcher is up");
        assert_eq!((restore(t, t), restore(t - 86_400, t)), (Some((BOOT_MS, true)), Some((BOOT_MS, true))));
        assert_eq!((restore(0, t), restore(t, 100), restore(t + 25 * 86_400, t)), (None, None, None));
    }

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
