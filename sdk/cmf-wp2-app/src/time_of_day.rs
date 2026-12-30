//! Times of day written the way the watch is set: 12 or 24 hours.
//!
//! The watch keeps the choice itself (Nothing X syncs it from the phone). Read it with [`Api::hour_format`] when the
//! app opens and on `RESUME`, and format with [`time`], [`hour`] or [`of_day`]. Keep raw hours (0-23) for sums and
//! messages; this is for what the screen shows. An older loader answers `None`: `unwrap_or` the format the app
//! always had.
//!
//! ```text
//! 24 hours   "09:05"     "09:00"
//! 12 hours   "9:05 AM"   "9 AM"
//! ```
//!
//! [`Api::hour_format`]: crate::Api::hour_format

use crate::HourFormat;

/// `hour` (0-23) on a 12 hour clock and whether it's PM: 0 is 12 AM, 12 is 12 PM.
pub fn twelve(hour: u8) -> (u8, bool) {
    let h = hour % 24;
    (if h % 12 == 0 { 12 } else { h % 12 }, h >= 12)
}

/// A formatted time of day, at most 8 bytes of ASCII.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct TimeText {
    buf: [u8; 8],
    len: u8,
}

impl TimeText {
    fn new() -> TimeText {
        TimeText { buf: [0; 8], len: 0 }
    }

    fn push(&mut self, b: &[u8]) -> &mut TimeText {
        let at = self.len as usize;
        let end = (at + b.len()).min(self.buf.len());
        self.buf[at..end].copy_from_slice(&b[..end - at]);
        self.len = end as u8;
        self
    }

    fn two(&mut self, n: u8) -> &mut TimeText {
        self.push(&[b'0' + n / 10 % 10, b'0' + n % 10])
    }

    fn one_or_two(&mut self, n: u8) -> &mut TimeText {
        if n >= 10 { self.two(n) } else { self.push(&[b'0' + n]) }
    }

    fn am_pm(&mut self, pm: bool) -> &mut TimeText {
        self.push(if pm { b" PM" } else { b" AM" })
    }

    pub fn as_str(&self) -> &str {
        core::str::from_utf8(&self.buf[..self.len as usize]).unwrap_or("")
    }
}

impl core::fmt::Display for TimeText {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl core::fmt::Debug for TimeText {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        core::fmt::Debug::fmt(self.as_str(), f)
    }
}

/// "09:05" or "9:05 AM".
pub fn time(format: HourFormat, hour: u8, minute: u8) -> TimeText {
    let mut t = TimeText::new();
    match format {
        HourFormat::TwentyFour => {
            t.two(hour % 24).push(b":").two(minute % 60);
        }
        HourFormat::Twelve => {
            let (h, pm) = twelve(hour);
            t.one_or_two(h).push(b":").two(minute % 60).am_pm(pm);
        }
    }
    t
}

/// A whole hour, for a narrow label: "09:00" or "9 AM" (no minutes on 12 hours, so it fits where "09:00" did).
pub fn hour(format: HourFormat, hour: u8) -> TimeText {
    match format {
        HourFormat::TwentyFour => time(format, hour, 0),
        HourFormat::Twelve => {
            let (h, pm) = twelve(hour);
            let mut t = TimeText::new();
            t.one_or_two(h).am_pm(pm);
            t
        }
    }
}

/// [`time`] of minutes from midnight, any day: 1445 is 00:05, -1 is 23:59.
pub fn of_day(format: HourFormat, minutes: i32) -> TimeText {
    let m = minutes.rem_euclid(1440);
    time(format, (m / 60) as u8, (m % 60) as u8)
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use HourFormat::{Twelve, TwentyFour};

    #[test]
    fn noon_and_midnight() {
        assert_eq!(twelve(0), (12, false));
        assert_eq!(twelve(12), (12, true));
        assert_eq!(twelve(11), (11, false));
        assert_eq!(twelve(23), (11, true));
        assert_eq!(twelve(24), (12, false), "past the day wraps");
        assert_eq!(time(Twelve, 0, 0).as_str(), "12:00 AM");
        assert_eq!(time(Twelve, 12, 0).as_str(), "12:00 PM");
        assert_eq!(time(TwentyFour, 0, 0).as_str(), "00:00");
        assert_eq!(time(TwentyFour, 12, 0).as_str(), "12:00");
    }

    #[test]
    fn twelve_am_is_not_twelve_pm() {
        assert_eq!(time(Twelve, 0, 30).as_str(), "12:30 AM");
        assert_eq!(time(Twelve, 12, 30).as_str(), "12:30 PM");
        assert_eq!(hour(Twelve, 0).as_str(), "12 AM");
        assert_eq!(hour(Twelve, 12).as_str(), "12 PM");
        assert_eq!(of_day(Twelve, 0).as_str(), "12:00 AM");
        assert_eq!(of_day(Twelve, 12 * 60).as_str(), "12:00 PM");
        assert_eq!(of_day(Twelve, 12 * 60 - 1).as_str(), "11:59 AM");
    }

    #[test]
    fn formats() {
        assert_eq!(time(TwentyFour, 9, 5).as_str(), "09:05");
        assert_eq!(time(TwentyFour, 23, 59).as_str(), "23:59");
        assert_eq!(time(Twelve, 9, 5).as_str(), "9:05 AM");
        assert_eq!(time(Twelve, 23, 59).as_str(), "11:59 PM");
        assert_eq!(of_day(TwentyFour, 1440 * 3 + 65).as_str(), "01:05");
        assert_eq!(of_day(Twelve, -1).as_str(), "11:59 PM");
        assert_eq!(std::format!("{}", time(Twelve, 10, 0)), "10:00 AM");
        assert_eq!(std::format!("{:?}", time(Twelve, 10, 0)), "\"10:00 AM\"");
    }

    #[test]
    fn narrow_labels() {
        assert_eq!(hour(TwentyFour, 7).as_str(), "07:00");
        assert_eq!(hour(Twelve, 7).as_str(), "7 AM");
        assert_eq!(hour(Twelve, 13).as_str(), "1 PM");
        // the widest 12 hour labels are no wider than "09:00"
        for h in 0..24 {
            assert!(hour(Twelve, h).as_str().len() <= 5, "{}", hour(Twelve, h));
            assert!(time(Twelve, h, 59).as_str().len() <= 8);
        }
        assert_eq!(hour(Twelve, 23).as_str(), "11 PM");
    }
}
