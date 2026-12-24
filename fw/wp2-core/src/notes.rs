//! The notification archive and the vibration per app (stub 36, docs/abi-1.4.md "Notifications"): what the stub's
//! hooks (fw/wp2-stub/src/notes.rs) decide. An app turns both on with its file `ncfg`:
//!
//! `'N', flags, 0, 0`, then up to `RULES` rules of 12 bytes: `type u8, 0, on u16, off u16, count u16, gap u16,
//! total u16` (ms, LE). FLAG_ARCHIVE keeps every message in the app's file `nlog`. A rule replaces the stock buzz for
//! messages of that app type (docs/recon-cinder-stage3.md "App types"): `count` pulses of `on` ms with `off` between,
//! again after `gap`, until `total`; total 0 = no buzz.
//!
//! `nlog` is a ring of `RECS` records of `REC` bytes, record `(seq - 1) % RECS`: seq u32 LE (from 1), then the stock's list
//! entry (ENTRY bytes: +1 type, +4 time u32, +8 title, +0x44 text, both NUL-terminated).

/// the stock's list entry (docs/recon.md) and how many it keeps
pub const ENTRY: usize = 0xFC;
pub const ENTRIES: usize = 10;
pub const REC: usize = 4 + ENTRY;
pub const RECS: u32 = 512;
pub const FLAG_ARCHIVE: u8 = 1;
pub const RULE: usize = 12;
pub const RULES: usize = 32;
pub const CFG_MAX: usize = 4 + RULES * RULE;

/// What the entry says, without its place in the stock's list (+0) and what the stock keeps at +2.
pub fn digest(e: &[u8; ENTRY]) -> u32 {
    // | 1: 0 is "nothing seen"
    crate::pkg::crc32(crate::pkg::crc32(0, &e[1..2]), &e[4..]) | 1
}

pub fn archive(cfg: &[u8]) -> bool {
    matches!(cfg, [b'N', flags, _, _, ..] if flags & FLAG_ARCHIVE != 0)
}

#[derive(Debug, PartialEq)]
pub enum Buzz {
    Stock,
    None,
    /// an entry of the stock's pattern table: on, off, count, gap u16, total u32
    Pattern([u16; 6]),
}

/// The buzz of a message of app type `kind`; a rule out of range is the stock's.
pub fn buzz(cfg: &[u8], kind: u8) -> Buzz {
    let [b'N', _, _, _, rules @ ..] = cfg else { return Buzz::Stock };
    let Some(r) = rules.chunks_exact(RULE).find(|r| r[0] == kind) else { return Buzz::Stock };
    let u = |i: usize| u16::from_le_bytes([r[i], r[i + 1]]);
    let (on, off, count, gap, total) = (u(2), u(4), u(6), u(8), u(10));
    match total {
        0 => Buzz::None,
        // the motor's limits: a pulse the hand feels, no pulse over 2 s, 10 s in all
        ..=10_000 if (20..=2000).contains(&on) && off >= 20 && gap >= 20 && (1..=20).contains(&count) => {
            Buzz::Pattern([on, off, count, gap, total, 0])
        }
        _ => Buzz::Stock,
    }
}

/// The seq of the newest record in `nlog`, 0 for none. `seq(i)` reads record i's, 0 past the file's end.
pub fn newest(mut seq: impl FnMut(u32) -> u32) -> u32 {
    // the ring rises from record 0 up to the newest one, then falls to the oldest, or to nothing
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

/// Where record `seq` lies in `nlog`.
pub fn offset(seq: u32) -> u32 {
    (seq - 1) % RECS * REC as u32
}

/// The list's entries not in `seen`, oldest first: their indices in `out`, their count.
pub fn fresh(list: &[[u8; ENTRY]; ENTRIES], digests: &[u32; ENTRIES], seen: &[u32; ENTRIES], out: &mut [u8; ENTRIES]) -> usize {
    let mut n = 0;
    // +0 = 1 for the newest entry, ENTRIES for the oldest, 0 for a free one
    for place in (1..=ENTRIES as u8).rev() {
        for i in 0..ENTRIES {
            if list[i][0] == place && n < ENTRIES && !seen.contains(&digests[i]) {
                out[n] = i as u8;
                n += 1;
            }
        }
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(kind: u8, v: [u16; 5]) -> Vec<u8> {
        let mut r = vec![kind, 0];
        r.extend(v.iter().flat_map(|x| x.to_le_bytes()));
        r
    }

    #[test]
    fn rules() {
        let mut cfg = vec![b'N', FLAG_ARCHIVE, 0, 0];
        cfg.extend(rule(0x0C, [100, 80, 3, 400, 900]));
        cfg.extend(rule(0x1B, [0; 5]));
        cfg.extend(rule(8, [5000, 80, 1, 400, 900])); // 5 s in one pulse
        assert!(archive(&cfg));
        assert_eq!(buzz(&cfg, 0x0C), Buzz::Pattern([100, 80, 3, 400, 900, 0]));
        assert_eq!((buzz(&cfg, 0x1B), buzz(&cfg, 8), buzz(&cfg, 0)), (Buzz::None, Buzz::Stock, Buzz::Stock));
        assert_eq!(buzz(&cfg[..10], 0x0C), Buzz::Stock, "a cut rule");
        assert!(!archive(b"N\x02\0\0") && !archive(b"X\x01\0\0") && !archive(b""));
    }

    #[test]
    fn newest_in_a_ring() {
        let find = |last: u32| {
            let mut ring = vec![0; last.min(RECS) as usize];
            for s in 1..=last {
                ring[offset(s) as usize / REC] = s;
            }
            newest(|i| ring.get(i as usize).copied().unwrap_or(0))
        };
        for last in [1, 2, 3, 300, RECS - 1, RECS, RECS + 1, RECS + 300, 2 * RECS - 1, 2 * RECS, 5 * RECS + 7] {
            assert_eq!(find(last), last);
        }
        assert_eq!(find(0), 0);
        assert_eq!((offset(1), offset(RECS)), (0, (RECS - 1) * REC as u32));
    }

    #[test]
    fn new_entries_oldest_first() {
        let mut list = [[0u8; ENTRY]; ENTRIES];
        for (i, place) in [(0, 2), (3, 1), (7, 3)] {
            (list[i][0], list[i][8]) = (place, b'a' + i as u8);
        }
        let digests = list.map(|e| digest(&e));
        let mut out = [0; ENTRIES];
        assert_eq!(fresh(&list, &digests, &[0; ENTRIES], &mut out), 3);
        assert_eq!(out[..3], [7, 0, 3]);
        let mut seen = [0; ENTRIES];
        seen[5] = digests[0];
        assert_eq!(fresh(&list, &digests, &seen, &mut out), 2);
        assert_eq!(out[..2], [7, 3]);
        // a newer message moves the entry down the list: the same message
        let mut moved = list[0];
        (moved[0], moved[2]) = (9, 1);
        assert_eq!(digest(&moved), digests[0]);
    }
}
