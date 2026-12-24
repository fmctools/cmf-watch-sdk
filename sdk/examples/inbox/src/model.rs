//! The stub's two files (docs/abi-1.4.md "Notifications"): `nlog`, a ring of messages, and `ncfg`, the switch of the
//! archive and the vibration rules.

pub const LOG: &str = "nlog";
pub const CFG: &str = "ncfg";
pub const REC: usize = 256;
pub const RECS: u32 = 512;
const RULE: usize = 12;

/// The apps the watch tells apart (docs/recon-cinder-stage3.md "App types"); the last one is every other app.
pub const APPS: [(u8, &str); 13] = [
    (0x00, "Messages"), (0xFD, "Phone"), (0x0C, "Telegram"), (0x08, "WhatsApp"), (0x0A, "WA Business"),
    (0x0D, "Messenger"), (0x12, "Instagram"), (0x15, "Discord"), (0x14, "LINE"), (0x19, "Twitter"),
    (0x1B, "Gmail"), (0x1D, "Outlook"), (0xFF, "Other apps"),
];

pub fn app(kind: u8) -> &'static str {
    APPS.iter().find(|a| a.0 == kind).map_or("App", |a| a.1)
}

pub struct Pattern {
    pub name: &'static str,
    /// on, off, count, gap, total ms; total 0 = silent
    pub ms: [u16; 5],
}

const fn p(name: &'static str, on: u16, off: u16, count: u16, gap: u16, total: u16) -> Pattern {
    Pattern { name, ms: [on, off, count, gap, total] }
}

/// The choices after "Default" (the watch's own buzz, no rule).
pub const PATTERNS: [Pattern; 7] = [
    p("Short", 120, 100, 1, 100, 120),
    p("Long", 800, 100, 1, 100, 800),
    p("Double", 150, 130, 2, 130, 430),
    p("Triple", 150, 130, 3, 130, 710),
    p("Heartbeat", 90, 110, 2, 450, 1030),
    p("Rapid", 60, 60, 8, 100, 900),
    p("Silent", 0, 0, 0, 0, 0),
];

/// (starts at, lasts) ms of pulse `i`, as the watch plays it.
pub fn pulse(ms: &[u16; 5], i: u16) -> Option<(u16, u16)> {
    let [on, off, count, gap, total] = *ms;
    if count == 0 {
        return None;
    }
    let at = i / count * (count * on + (count - 1) * off + gap) + i % count * (on + off);
    (at < total).then_some((at, on))
}

/// `ncfg`: the switch and a pattern per app of `APPS` (0 = the watch's own, i = PATTERNS[i - 1]).
pub struct Config {
    pub archive: bool,
    pub choice: [u8; APPS.len()],
}

pub const CFG_LEN: usize = 4 + RULE * APPS.len();

impl Config {
    pub fn read(b: &[u8]) -> Option<Config> {
        let [b'N', flags, _, _, rules @ ..] = b else { return None };
        let mut c = Config { archive: flags & 1 != 0, choice: [0; APPS.len()] };
        for r in rules.chunks_exact(RULE) {
            let ms = core::array::from_fn(|i| u16::from_le_bytes([r[2 + 2 * i], r[3 + 2 * i]]));
            let at = (APPS.iter().position(|a| a.0 == r[0]), PATTERNS.iter().position(|p| p.ms == ms));
            if let (Some(app), Some(pattern)) = at {
                c.choice[app] = pattern as u8 + 1;
            }
        }
        Some(c)
    }

    pub fn write(&self, out: &mut [u8; CFG_LEN]) -> usize {
        out[..4].copy_from_slice(&[b'N', self.archive.into(), 0, 0]);
        let mut n = 4;
        for (app, c) in APPS.iter().zip(self.choice) {
            let Some(pattern) = c.checked_sub(1).and_then(|c| PATTERNS.get(usize::from(c))) else { continue };
            out[n] = app.0;
            out[n + 1] = 0;
            for (i, v) in pattern.ms.iter().enumerate() {
                out[n + 2 + 2 * i..n + 4 + 2 * i].copy_from_slice(&v.to_le_bytes());
            }
            n += RULE;
        }
        n
    }

    pub fn pattern(&self, app: usize) -> &'static str {
        self.choice[app].checked_sub(1).map_or("Default", |c| PATTERNS[usize::from(c)].name)
    }
}

/// The newest message's number, 0 for none; `seq(i)` reads record i's, 0 past the file's end. Older ones count down
/// from it, RECS of them at most.
pub fn newest(mut seq: impl FnMut(u32) -> u32) -> u32 {
    let (mut last, mut lo, mut hi) = (seq(0), 0, RECS);
    while hi - lo > 1 {
        let mid = (lo + hi) / 2;
        match seq(mid) {
            s if s > last => (last, lo) = (s, mid),
            _ => hi = mid,
        }
    }
    last
}

/// Where message `seq` lies in `nlog`.
pub fn offset(seq: u32) -> usize {
    ((seq - 1) % RECS) as usize * REC
}

#[derive(Clone, Copy)]
pub struct Message(pub [u8; REC]);

impl Message {
    pub fn seq(&self) -> u32 {
        self.word(0)
    }
    pub fn kind(&self) -> u8 {
        self.0[5]
    }
    pub fn time(&self) -> u32 {
        self.word(8)
    }
    pub fn title(&self) -> &str {
        text(&self.0[12..72])
    }
    pub fn text(&self) -> &str {
        text(&self.0[72..])
    }
    fn word(&self, at: usize) -> u32 {
        u32::from_le_bytes([self.0[at], self.0[at + 1], self.0[at + 2], self.0[at + 3]])
    }
}

/// `s` in two at a space, the first part at most `max` bytes.
pub fn split(s: &str, max: usize) -> (&str, &str) {
    if s.len() <= max {
        return (s, "");
    }
    let end = s.floor_char_boundary(max);
    let end = s[..end].rfind(' ').filter(|&i| i > max / 2).unwrap_or(end);
    (&s[..end], s[end..].trim_start())
}

/// Up to the NUL; the stock cuts a long text in the middle of a character.
fn text(b: &[u8]) -> &str {
    let b = &b[..b.iter().position(|&c| c == 0).unwrap_or(b.len())];
    match core::str::from_utf8(b) {
        Ok(s) => s,
        Err(e) => core::str::from_utf8(&b[..e.valid_up_to()]).unwrap_or(""),
    }
}

/// "22 Dec, 14:05" from seconds since 1970 (the watch's local time).
pub fn when(t: u32, out: &mut [u8; 13]) -> &str {
    const MONTHS: &[u8; 36] = b"JanFebMarAprMayJunJulAugSepOctNovDec";
    // days to a date: Howard Hinnant's civil_from_days, for years after 1970
    let z = t / 86_400 + 719_468;
    let doe = z % 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (day, month) = (doy - (153 * mp + 2) / 5 + 1, (mp + 2) % 12);
    let two = |v: u32| [b'0' + (v / 10) as u8, b'0' + (v % 10) as u8];
    *out = *b"00 Jan, 00:00";
    out[..2].copy_from_slice(&two(day));
    out[3..6].copy_from_slice(&MONTHS[3 * month as usize..][..3]);
    out[8..10].copy_from_slice(&two(t / 3600 % 24));
    out[11..].copy_from_slice(&two(t / 60 % 60));
    core::str::from_utf8(&out[usize::from(out[0] == b'0')..]).unwrap_or("")
}

#[cfg(test)]
mod tests {
    use super::*;
    use wp2_core::notes;

    #[test]
    fn the_stub_reads_what_we_write() {
        assert_eq!((REC, RECS, RULE), (notes::REC, notes::RECS, notes::RULE));
        assert!(CFG_LEN <= notes::CFG_MAX);
        let mut c = Config { archive: true, choice: [0; APPS.len()] };
        for (i, p) in PATTERNS.iter().enumerate() {
            c.choice[i] = i as u8 + 1;
            assert_eq!(c.pattern(i), p.name);
        }
        let mut b = [0; CFG_LEN];
        let n = c.write(&mut b);
        assert!(notes::archive(&b[..n]));
        for (i, a) in APPS.iter().enumerate() {
            let want = match PATTERNS.get(i) {
                None => notes::Buzz::Stock,
                Some(p) if p.ms[4] == 0 => notes::Buzz::None,
                Some(p) => notes::Buzz::Pattern([p.ms[0], p.ms[1], p.ms[2], p.ms[3], p.ms[4], 0]),
            };
            assert_eq!(notes::buzz(&b[..n], a.0), want, "{}", a.1);
        }
        let back = Config::read(&b[..n]).unwrap();
        assert!(back.archive && back.choice == c.choice);
        assert!(Config::read(b"").is_none());
        for seq in [1, 2, 512, 513, 5000] {
            assert_eq!(offset(seq) as u32, notes::offset(seq));
        }
    }

    #[test]
    fn pulses_end_with_the_pattern() {
        for p in &PATTERNS {
            let last = (0..20).map_while(|i| pulse(&p.ms, i)).last();
            assert_eq!(last.map_or(0, |(at, on)| at + on), p.ms[4], "{}", p.name);
        }
        assert_eq!((0..9).map_while(|i| pulse(&PATTERNS[4].ms, i)).count(), 4);
    }

    #[test]
    fn dates() {
        let s = |t| when(t, &mut [0; 13]).to_string();
        assert_eq!(s(0), "1 Jan, 00:00");
        assert_eq!(s(951_827_696), "29 Feb, 12:34");
        assert_eq!(s(1_798_034_700), "23 Dec, 14:05");
    }

    #[test]
    fn long_text_in_two() {
        assert_eq!(split("see you", 7), ("see you", ""));
        assert_eq!(split("see you later", 9), ("see you", "later"));
        assert_eq!(split("ааааа", 5), ("аа", "ааа"));
    }

    #[test]
    fn a_cut_text() {
        let mut m = Message([0; REC]);
        m.0[72..76].copy_from_slice("аб".as_bytes());
        m.0[75] = 0;
        assert_eq!((m.text(), m.title()), ("а", ""));
    }
}
