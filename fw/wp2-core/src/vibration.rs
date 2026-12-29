//! "Custom" of the stock's Haptic (stub 54, Watch Pro 2): vibration-lab's knobs for the watch's own motor. The
//! strength and the frequency are every stock vibration's (the stub's hook on the one call that switches the motor on,
//! fw/wp2-stub/src/vibration.rs), the pattern and its pulse a message's; a call, an alarm or a timer keeps its own rhythm.
//! PATH: VERSION, on (0 / 1), a choice per field; no file or a damaged one = off. The loader's screen
//! (fw/wp2-loader/src/vibration.rs) writes it and StubRam::vibration, the stub reads it at boot.
use crate::pwm::{pulse, pwm_params};

pub const PATH: &[u8] = b"/NAND:/wp2apps/vib.cfg\0";
const VERSION: u8 = 1;
pub const BYTES: usize = 6;

pub const STRENGTH: usize = 0;
pub const FREQUENCY: usize = 1;
pub const PATTERN: usize = 2;
pub const PULSE: usize = 3;
pub const FIELDS: usize = 4;
/// choices per field, vibration-lab's: 5..100 %, FREQUENCIES, PATTERNS, 5..100 ms
pub const COUNTS: [u8; FIELDS] = [20, FREQUENCIES.len() as u8, PATTERNS.len() as u8, 20];
pub const FREQUENCIES: [u16; 8] = [31, 62, 125, 250, 500, 1000, 4000, 16000];
const PATTERNS: [&[u8]; 3] = [b"Long", b"Tick", b"Double"];
const LONG_MS: u16 = 1000;
const GAP_MS: u16 = 80;

/// Vibration::flags: "Custom" is the choice in Haptic
pub const ON: u8 = 1;
/// Strengths of 255 no stock vibration has (its levels are 255, 250, 89, 0), for the previews in Haptic, which play whatever
/// the choice is: SAMPLE is ours, a level's own minus one (`plain`) the stock's
pub const SAMPLE: u32 = 253;
const PLAIN: [u32; 3] = [254, 249, 88];

/// The strength that previews a stock level of `strength`.
pub fn plain(strength: u32) -> u32 {
    strength.saturating_sub(1)
}

/// In StubRam, all zero until the stub read the file.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Vibration {
    pub flags: u8,
    pub choice: [u8; FIELDS],
    pub spare: [u8; 3],
}

/// 50 %, the stock's 31 Hz, two pulses of 100 ms: felt on the wrist, unlike the lab's 20 % for 20 ms
pub const DEFAULT: Vibration = Vibration { flags: 0, choice: [9, 0, 2, 19], spare: [0; 3] };

impl Vibration {
    pub fn decode(raw: &[u8]) -> Vibration {
        match *raw {
            [VERSION, on @ 0..=1, a, b, c, d] if [a, b, c, d].iter().zip(COUNTS).all(|(v, n)| *v < n) => {
                Vibration { flags: on, choice: [a, b, c, d], spare: [0; 3] }
            }
            _ => DEFAULT,
        }
    }

    pub fn encode(&self) -> [u8; BYTES] {
        let [a, b, c, d] = self.choice;
        [VERSION, self.flags & ON, a, b, c, d]
    }

    /// The PWM clock register, period and pulse in place of the stock's for its `strength` of 255; None = the stock's.
    pub fn motor(&self, strength: u32) -> Option<(u32, u32, u32)> {
        if strength == 0 || strength != SAMPLE && (self.flags & ON == 0 || PLAIN.contains(&strength)) {
            return None;
        }
        let (clock, period) = pwm_params(*FREQUENCIES.get(usize::from(self.choice[FREQUENCY]))?)?;
        let duty = (u16::from(self.choice[STRENGTH]) + 1) * 50;
        Some((clock, period.into(), pulse(period, duty).into()))
    }

    /// The entry of the stock's pattern table: on, off, count, gap, total ms, 0.
    pub fn pattern(&self) -> [u16; 6] {
        let ms = (u16::from(self.choice[PULSE]) + 1) * 5;
        match self.choice[PATTERN] {
            0 => [LONG_MS, GAP_MS, 1, GAP_MS, LONG_MS, 0],
            1 => [ms, GAP_MS, 1, GAP_MS, ms, 0],
            _ => [ms, GAP_MS, 2, GAP_MS, 2 * ms + GAP_MS, 0],
        }
    }
}

/// Choice `i` of `field` as text ("50%", "31 Hz", "Double", "100 ms") at the start of `out`: its length.
pub fn text(field: usize, i: u8, out: &mut [u8]) -> usize {
    let (n, unit): (u16, &[u8]) = match field {
        STRENGTH => ((u16::from(i) + 1) * 5, b"%"),
        FREQUENCY => (FREQUENCIES[usize::from(i)], b" Hz"),
        PULSE => ((u16::from(i) + 1) * 5, b" ms"),
        _ => return put(out, PATTERNS[usize::from(i)]),
    };
    let mut digits = [0; 5];
    let (mut at, mut n) = (digits.len(), n);
    while n > 0 {
        at -= 1;
        digits[at] = b'0' + (n % 10) as u8;
        n /= 10;
    }
    let len = put(out, &digits[at..]);
    len + put(&mut out[len..], unit)
}

fn put(out: &mut [u8], s: &[u8]) -> usize {
    out[..s.len()].copy_from_slice(s);
    s.len()
}

pub const OPTIONS: usize = 128;

/// Every choice of `field`, a line each, NUL-terminated: a roller's options.
pub fn options(field: usize) -> [u8; OPTIONS] {
    let mut out = [0; OPTIONS];
    let mut at = 0;
    for i in 0..COUNTS[field] {
        if i > 0 {
            at += put(&mut out[at..], b"\n");
        }
        at += text(field, i, &mut out[at..]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(flags: u8, choice: [u8; FIELDS]) -> Vibration {
        Vibration { flags, choice, spare: [0; 3] }
    }

    #[test]
    fn file() {
        let v = with(ON, [6, 3, 1, 3]);
        assert_eq!(v.encode(), [1, 1, 6, 3, 1, 3]);
        assert_eq!(Vibration::decode(&v.encode()), with(ON, [6, 3, 1, 3]));
        assert_eq!(Vibration::decode(&DEFAULT.encode()), DEFAULT);
        for bad in [&[][..], &[1, 1, 6, 3, 1], &[2, 1, 6, 3, 1, 3], &[1, 2, 6, 3, 1, 3], &[1, 1, 20, 3, 1, 3],
                    &[1, 1, 6, 8, 1, 3], &[1, 1, 6, 3, 3, 3], &[1, 1, 6, 3, 1, 20], &[1, 1, 6, 3, 1, 3, 0]] {
            assert_eq!(Vibration::decode(bad), DEFAULT, "{bad:?}");
        }
    }

    #[test]
    fn motor() {
        assert_eq!(with(0, [9, 0, 0, 0]).motor(255), None, "off: the stock's");
        assert_eq!(with(0, [19, 3, 0, 0]).motor(SAMPLE), Some((0x201, 64000, 64000)));
        assert_eq!(with(ON, [9, 200, 0, 0]).motor(255), None, "no such frequency");
        for level in [255, 250, 89] {
            assert_eq!(with(ON, [9, 0, 0, 0]).motor(level), Some((0x303, 252, 126)));
            assert_eq!(with(ON, [9, 0, 0, 0]).motor(plain(level)), None, "the preview of a stock level");
        }
        assert_eq!((with(ON, [9, 0, 0, 0]).motor(0), plain(0)), (None, 0), "Off stays silent");
        for f in 0..COUNTS[FREQUENCY] {
            for s in 0..COUNTS[STRENGTH] {
                let (_, period, pulse) = with(ON, [s, f, 0, 0]).motor(255).unwrap();
                assert!(pulse > 0 && pulse <= period, "the PWM driver refuses pulse > period");
            }
        }
    }

    #[test]
    fn patterns() {
        assert_eq!(with(ON, [0, 0, 0, 3]).pattern(), [1000, 80, 1, 80, 1000, 0]);
        assert_eq!(with(ON, [0, 0, 1, 3]).pattern(), [20, 80, 1, 80, 20, 0]);
        assert_eq!(DEFAULT.pattern(), [100, 80, 2, 80, 280, 0]);
    }

    #[test]
    fn texts() {
        let all = |f| { let o = options(f); String::from_utf8(o[..o.iter().position(|&b| b == 0).unwrap()].to_vec()).unwrap() };
        assert_eq!(all(FREQUENCY), "31 Hz\n62 Hz\n125 Hz\n250 Hz\n500 Hz\n1000 Hz\n4000 Hz\n16000 Hz");
        assert_eq!(all(PATTERN), "Long\nTick\nDouble");
        assert!(all(STRENGTH).starts_with("5%\n10%\n") && all(STRENGTH).ends_with("\n100%"));
        assert!(all(PULSE).starts_with("5 ms\n") && all(PULSE).ends_with("\n100 ms"));
        for f in 0..FIELDS {
            assert_eq!(all(f).lines().count(), COUNTS[f].into());
        }
    }
}
