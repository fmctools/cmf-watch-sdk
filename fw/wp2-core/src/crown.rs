//! Proportional fast crown scroll scaling with sub-step remainder carry and flick boost.

/// Raw MT3511 optical displacement counts per stock rotation event.
pub const UNIT: u16 = 20;
/// Idle gap (ms) after which any carried sub-step remainder is cleared.
pub const IDLE_RESET_MS: u32 = 200;
/// Maximum scroll steps emitted for a single sensor packet.
pub const MAX_STEPS: u16 = 12;

/// Converts raw optical displacement magnitudes into proportional scroll steps
/// with remainder carry across consecutive same-direction ticks and a gentle flick boost.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct CrownScaler {
    pub last_dir: u8,
    pub rem: u16,
    pub last_ms: u32,
}

impl CrownScaler {
    pub const fn new() -> Self {
        Self { last_dir: 0, rem: 0, last_ms: 0 }
    }

    pub fn feed(&mut self, now_ms: u32, dir: u8, mag: u16) -> u16 {
        if dir != self.last_dir || now_ms.wrapping_sub(self.last_ms) > IDLE_RESET_MS {
            self.rem = 0;
        }
        self.last_dir = dir;
        self.last_ms = now_ms;

        let total = (mag as u32) + (self.rem as u32);
        let base = (total / UNIT as u32).max(1);
        self.rem = (total % UNIT as u32) as u16;
        let bonus = if mag >= 60 { ((mag - 40) / 25) as u32 } else { 0 };
        let steps = base + bonus;
        if steps > MAX_STEPS as u32 { MAX_STEPS } else { steps as u16 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slow_one_to_one_and_remainder_carry() {
        let mut s = CrownScaler::new();
        assert_eq!(s.feed(100, 1, 20), 1);
        assert_eq!(s.rem, 0);
        assert_eq!(s.feed(120, 1, 30), 1);
        assert_eq!(s.rem, 10);
        assert_eq!(s.feed(140, 1, 30), 2);
        assert_eq!(s.rem, 0);
        // Tiny sub-unit mag still emits at least 1 step.
        assert_eq!(s.feed(160, 1, 5), 1);
        assert_eq!(s.rem, 5);
    }

    #[test]
    fn direction_flip_and_idle_gap_reset_remainder() {
        let mut s = CrownScaler::new();
        assert_eq!(s.feed(1000, 1, 35), 1);
        assert_eq!(s.rem, 15);
        assert_eq!(s.feed(1020, 2, 25), 1);
        assert_eq!(s.rem, 5);
        assert_eq!(s.feed(1300, 2, 35), 1);
        assert_eq!(s.rem, 15);
        // Wrap-around timestamp handling.
        s.last_ms = u32::MAX - 50;
        assert_eq!(s.feed(20, 2, 25), 2);
        assert_eq!(s.rem, 0);
    }

    #[test]
    fn fast_flick_boost_and_cap() {
        let mut s = CrownScaler::new();
        assert_eq!(s.feed(100, 1, 59), 2);
        assert_eq!(s.feed(120, 1, 60), 3);
        s = CrownScaler::new();
        assert_eq!(s.feed(100, 1, 60), 3);
        assert_eq!(s.feed(120, 1, 90), 6);
        assert_eq!(s.feed(140, 1, 100), 7);
        assert_eq!(s.feed(160, 1, 140), 11);
        assert_eq!(s.feed(180, 1, 400), MAX_STEPS);
    }
}
