//! Sliding-window peak-hold filter for ambient light auto-brightness.
//!
//! Brightening is instantaneous; dimming holds the peak lux observed over the last `WINDOW_SECS` seconds
//! so brief sleeve covers or passing shadows do not plunge the screen to minimum brightness.
//! Calling `reset()` (or pausing longer than `STALE_GAP_MS`) discards history immediately so waking in a
//! dark room starts comfortably dim.

pub const WINDOW_SECS: usize = 7;
const MAGIC: u32 = 0x414C_5350; // "ALSP"
const STALE_GAP_MS: u32 = 2500;

#[repr(C)]
pub struct PeakHold {
    pub magic: u32,
    pub last_tick: u32,
    pub bucket_tick: u32,
    pub buckets: [u16; WINDOW_SECS],
    pub cur: u8,
    pub valid: u8,
    pub _pad: [u8; 2],
}

const _: () = assert!(core::mem::size_of::<PeakHold>() <= 0x30);

impl PeakHold {
    pub fn reset(&mut self) {
        self.magic = MAGIC;
        self.last_tick = 0;
        self.bucket_tick = 0;
        self.buckets = [0; WINDOW_SECS];
        self.cur = 0;
        self.valid = 0;
        self._pad = [0; 2];
    }

    /// Feeds a raw `lux` reading sampled at `now_ms` and returns the peak-held lux to pass to auto-brightness.
    pub fn feed(&mut self, now_ms: u32, lux: u32) -> u32 {
        if self.magic != MAGIC || self.valid == 0 || now_ms.wrapping_sub(self.last_tick) > STALE_GAP_MS {
            self.magic = MAGIC;
            self.buckets = [0; WINDOW_SECS];
            self.cur = 0;
            self.bucket_tick = now_ms;
            self.valid = 1;
        } else {
            let elapsed_s = now_ms.wrapping_sub(self.bucket_tick) / 1000;
            if elapsed_s >= WINDOW_SECS as u32 {
                self.buckets = [0; WINDOW_SECS];
                self.cur = 0;
                self.bucket_tick = now_ms;
            } else if elapsed_s > 0 {
                let mut cur = self.cur as usize;
                let mut s = 0u32;
                while s < elapsed_s {
                    cur = (cur + 1) % WINDOW_SECS;
                    self.buckets[cur] = 0;
                    s += 1;
                }
                self.cur = cur as u8;
                self.bucket_tick = self.bucket_tick.wrapping_add(elapsed_s * 1000);
            }
        }
        self.last_tick = now_ms;

        let clamped = if lux > u16::MAX as u32 { u16::MAX } else { lux as u16 };
        let cur = self.cur as usize;
        if clamped > self.buckets[cur] {
            self.buckets[cur] = clamped;
        }

        let mut max_b = 0u32;
        let mut i = 0usize;
        while i < WINDOW_SECS {
            let v = self.buckets[i] as u32;
            if v > max_b {
                max_b = v;
            }
            i += 1;
        }
        if lux > max_b { lux } else { max_b }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn new_hold() -> PeakHold {
        PeakHold {
            magic: 0,
            last_tick: 0,
            bucket_tick: 0,
            buckets: [0; WINDOW_SECS],
            cur: 0,
            valid: 0,
            _pad: [0; 2],
        }
    }

    #[test]
    fn instant_brighten_and_7s_hold_before_dim() {
        let mut h = new_hold();
        assert_eq!(h.feed(1000, 100), 100);
        // Brightening is immediate.
        assert_eq!(h.feed(1200, 1500), 1500);
        // Sleeve covers the sensor (0 lux) every 500 ms: holds 1500 until a full 7 s elapses.
        let mut t = 1700u32;
        while t < 8000 {
            assert_eq!(h.feed(t, 0), 1500, "t={t}");
            t += 500;
        }
        // At 8000 ms (7 full seconds after bucket 0's 1000 ms start), bucket 0 is evicted.
        assert_eq!(h.feed(8200, 0), 0);
    }

    #[test]
    fn repeated_sleeve_brushes_stay_steady() {
        let mut h = new_hold();
        assert_eq!(h.feed(0, 1200), 1200);
        assert_eq!(h.feed(1000, 0), 1200);
        assert_eq!(h.feed(2000, 0), 1200);
        // Brief peek of light resets the hold window cleanly.
        assert_eq!(h.feed(3000, 1100), 1200);
        assert_eq!(h.feed(4000, 0), 1200);
        assert_eq!(h.feed(5000, 0), 1200);
        assert_eq!(h.feed(6000, 0), 1200);
        assert_eq!(h.feed(6900, 0), 1200);
        // At 7000 ms, the 1200 peak expires, leaving the 1100 peek from t=3000.
        assert_eq!(h.feed(7000, 0), 1100);
        assert_eq!(h.feed(8000, 0), 1100);
        assert_eq!(h.feed(9000, 0), 1100);
        assert_eq!(h.feed(9900, 0), 1100);
        // At 10000 ms, the 1100 peek expires.
        assert_eq!(h.feed(10000, 0), 0);
    }

    #[test]
    fn reset_and_stale_gap_discard_history_immediately() {
        let mut h = new_hold();
        assert_eq!(h.feed(1000, 1500), 1500);
        h.reset();
        assert_eq!(h.valid, 0);
        assert!(h.buckets.iter().all(|&v| v == 0));
        // Waking in a dark room starts dim immediately.
        assert_eq!(h.feed(1500, 2), 2);

        // Stale gap (> 2500 ms without samples) also discards history immediately.
        assert_eq!(h.feed(2000, 1500), 1500);
        assert_eq!(h.feed(4600, 5), 5);
    }

    #[test]
    fn handles_tick_wraparound_and_large_lux() {
        let mut h = new_hold();
        let start = u32::MAX - 2000;
        assert_eq!(h.feed(start, 80_000), 80_000); // > u16::MAX returns raw lux immediately
        assert_eq!(h.feed(start.wrapping_add(1000), 0), u16::MAX as u32);
        assert_eq!(h.feed(start.wrapping_add(7000), 10), 10);
    }
}
