//! When the walk began that the watch offers to record (fw/wp2-stub/src/walk.rs): the last hour's steps, metres and kcal by
//! the minute, and the way back through them.

pub const MINUTES: usize = 60;
const MINUTE: u32 = 60_000;
/// steps of a minute somebody walks in
const WALKING: u32 = 50;
/// minutes with less than that in a row which are still the same walk: a traffic light, a shop window
const PAUSE: u32 = 3;
/// more steps a minute than a runner takes: the day's count was put back (a restart, the phone), nobody walked
const MOST: u32 = 300;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[repr(C)]
pub struct Sum {
    pub steps: u32,
    pub metres: u32,
    pub kcal: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[repr(C)]
struct Min {
    steps: u16,
    metres: u16,
    kcal: u16,
}

/// The part of the walk before the workout's start.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[repr(C)]
pub struct Before {
    pub ms: u32,
    pub sum: Sum,
}

#[derive(Clone, Copy)]
#[repr(C)]
pub struct Log {
    /// the newest minute, when it began and which one it is
    began: u32,
    /// the last sample
    at: u32,
    head: u8,
    primed: bool,
    last: Sum,
    minutes: [Min; MINUTES],
}

impl Log {
    /// `now` in ms of uptime, `day` what the watch has counted today. It may come at any pace: what was walked since the
    /// last time is spread evenly over the time.
    #[inline(never)]
    pub fn sample(&mut self, now: u32, day: Sum) {
        if !self.primed || now.wrapping_sub(self.began) / MINUTE > MINUTES as u32 {
            *self = Log { began: now, at: now, head: 0, primed: true, last: day, minutes: [Min::default(); MINUTES] };
            return;
        }
        // over midnight the day starts from 0
        let new = |now: u32, was: u32| if now < was { now } else { now - was };
        let mut walked = Sum {
            steps: new(day.steps, self.last.steps),
            metres: new(day.metres, self.last.metres),
            kcal: new(day.kcal, self.last.kcal),
        };
        let all = now.wrapping_sub(self.at).max(1);
        if walked.steps > MOST.saturating_mul(all / MINUTE + 1) {
            walked = Sum::default();
        }
        let mut done = 0;
        loop {
            let left = (self.began.wrapping_add(MINUTE)).wrapping_sub(self.at);
            let till = left.min(all);
            let part = |v: u32| {
                let upto = |t: u32| u64::from(v) * u64::from(t) / u64::from(all);
                (upto(till) - upto(done)) as u16
            };
            let m = &mut self.minutes[self.head as usize];
            m.steps = m.steps.saturating_add(part(walked.steps));
            m.metres = m.metres.saturating_add(part(walked.metres));
            m.kcal = m.kcal.saturating_add(part(walked.kcal));
            if left > all {
                break;
            }
            done = till;
            self.began = self.began.wrapping_add(MINUTE);
            self.head = (self.head + 1) % MINUTES as u8;
            self.minutes[self.head as usize] = Min::default();
        }
        (self.at, self.last) = (now, day);
    }

    /// Nothing before this belongs to the next workout.
    pub fn forget(&mut self) {
        self.primed = false;
    }

    /// `ago` minutes back, 0 = the one that goes on
    fn minute(&self, ago: usize) -> Min {
        self.minutes[(self.head as usize + MINUTES - ago) % MINUTES]
    }

    /// The walk up to `now`, right after a `sample` of that time; `waited`: minutes since the user said yes, in which the
    /// watch may have looked for satellites. Zeros: there was none.
    #[inline(never)]
    pub fn before(&self, now: u32, waited: u32) -> Before {
        let (mut found, mut still, mut walked) = (Before::default(), 0, 0);
        if !self.primed {
            return found;
        }
        let mut sum = Sum::default();
        let mut ms = now.wrapping_sub(self.began);
        for ago in 0..MINUTES {
            let m = self.minute(ago);
            let steps = u32::from(m.steps);
            let before = sum;
            sum.steps += steps;
            sum.metres += u32::from(m.metres);
            sum.kcal += u32::from(m.kcal);
            if ago == 0 {
                continue;
            }
            ms += MINUTE;
            if steps >= WALKING {
                (still, walked) = (0, walked + 1);
                found = Before { ms, sum };
                continue;
            }
            // the walk began within this minute: as much of it as its steps take at the walk's pace
            if still == 0 && walked > 0 && steps > 0 {
                let part = steps * MINUTE * walked / before.steps.max(1);
                found = Before { ms: ms - MINUTE + part.min(MINUTE), sum };
            }
            still += 1;
            if still > PAUSE + if walked == 0 { waited } else { 0 } {
                break;
            }
        }
        found
    }
}

/// The averages of a whole workout of `secs` as its summary has them: step length in cm, pace in s/km, speed in m/h, steps a
/// minute. None: there is nothing to divide by.
pub fn averages(secs: u32, steps: u32, metres: u32) -> Option<[u16; 4]> {
    if secs == 0 || steps == 0 || metres == 0 {
        return None;
    }
    let per = |a: u32, by: u32, b: u32| (u64::from(a) * u64::from(by) / u64::from(b)).min(0xFFFF) as u16;
    Some([per(metres, 100, steps), per(secs, 1000, metres), per(metres, 3600, secs), per(steps, 60, secs)])
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: u32 = 1000;

    struct Walker {
        log: Log,
        now: u32,
        day: Sum,
    }

    impl Walker {
        fn new(now: u32) -> Self {
            let mut w = Walker { log: unsafe { core::mem::zeroed() }, now, day: Sum { steps: 4000, metres: 3000, kcal: 150 } };
            w.log.sample(now, w.day);
            w
        }

        /// `secs` at 120 steps a minute or still, a sample every `every` s
        fn go(&mut self, secs: u32, walks: bool, every: u32) -> &mut Self {
            for s in 1..=secs {
                self.now = self.now.wrapping_add(S);
                if walks {
                    self.day.steps += 2;
                    self.day.metres = self.day.steps * 3 / 4;
                }
                if s % every == 0 {
                    self.log.sample(self.now, self.day);
                }
            }
            self.log.sample(self.now, self.day);
            self
        }

        fn before(&self, waited: u32) -> (u32, u32) {
            let b = self.log.before(self.now, waited);
            (b.ms / S, b.sum.steps)
        }
    }

    fn close(got: (u32, u32), secs: u32, steps: u32) {
        assert!(got.0.abs_diff(secs) <= 30 && got.1.abs_diff(steps) <= 60, "{got:?}, expected {secs} s, {steps} steps");
    }

    #[test]
    fn finds_the_start() {
        for every in [1, 7, 60] {
            for phase in [0, 20, 45] {
                let mut w = Walker::new(u32::MAX - 700 * S); // the uptime wraps on the way
                w.go(600 + phase, false, every).go(640, true, every);
                close(w.before(0), 640, 1280);
                let b = w.log.before(w.now, 0);
                assert!(b.sum.metres.abs_diff(960) <= 46, "{b:?}");
            }
        }
    }

    #[test]
    fn rare_samples() {
        let mut w = Walker::new(5 * S);
        w.go(600, false, 300).go(900, true, 300);
        close(w.before(0), 900, 1800);
    }

    #[test]
    fn short_stops_belong_to_it() {
        let mut w = Walker::new(0);
        w.go(900, false, 1).go(300, true, 1).go(120, false, 1).go(300, true, 1);
        close(w.before(0), 720, 1200);
        w.go(600, false, 1).go(300, true, 1);
        close(w.before(0), 300, 600);
    }

    #[test]
    fn nothing_to_take() {
        let mut w = Walker::new(0);
        assert_eq!(w.before(0), (0, 0));
        w.go(1200, false, 1);
        assert_eq!(w.before(0), (0, 0));
        w.go(600, true, 1).go(400, false, 1);
        assert_eq!(w.before(0), (0, 0), "the walk is over");
        assert!(w.before(5).0 > 900, "but not for who waits for satellites");
        w.log.forget();
        assert_eq!(w.before(5), (0, 0), "another workout ended");
        w.go(30, true, 1);
        assert_eq!(w.before(0), (0, 0));
    }

    #[test]
    fn the_day_is_put_back() {
        let mut w = Walker::new(0);
        w.go(600, false, 1);
        w.day.steps += 9000; // the day's count comes back after a restart
        w.go(120, false, 1);
        assert_eq!(w.before(0), (0, 0));
        w.go(300, true, 1);
        w.day = Sum::default(); // midnight
        w.go(300, true, 1);
        close(w.before(0), 600, 1200);
    }

    #[test]
    fn an_hour_at_most() {
        let mut w = Walker::new(0);
        w.go(3 * 3600, true, 1);
        let b = w.log.before(w.now, 0);
        assert!(b.ms <= 60 * MINUTE && b.ms >= 58 * MINUTE, "{b:?}");
    }

    #[test]
    fn average() {
        // 3 km in 30 min with 3600 steps: 83 cm, 10:00 a km, 6 km/h, 120 a minute
        assert_eq!(averages(1800, 3600, 3000), Some([83, 600, 6000, 120]));
        assert_eq!((averages(0, 1, 1), averages(1, 0, 1), averages(1, 1, 0)), (None, None, None));
    }
}
