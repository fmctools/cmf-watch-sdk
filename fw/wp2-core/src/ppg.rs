//! The sensor recorder's file (fw/wp2-stub/src/ppg.rs), little-endian: a session (SESSION B: "PPG2", ms u32, UTC seconds
//! u32) and its frames, 25 samples a second: ms u32, mode u8, n u8, the stock's bpm u8, kind u8, then by the kind
//! - FULL: n times {pulse u16, accelerometer x, y, z i16}
//! - RAW: {motion u16, the accelerometer's mean x, y, z i16}, n times pulse u16
//! - DELTAS: the same, but only the first pulse is u16, each of the others an i8 to add to the one before it
//! motion: how far the accelerometer went from sample to sample, the three axes added up. ms is the watch's uptime.
//! Read by src/wp2apps/rri.py and the phone app.

/// the stock's own limit on a frame (0x101048CE)
pub const SAMPLES: usize = 40;
pub const SESSION: usize = 12;
pub const HEAD: usize = 8;
pub const REST: usize = 8;
pub const RECORD: usize = HEAD + 8 * SAMPLES;
pub const FULL: u8 = 0;
pub const DELTAS: u8 = 1;
pub const RAW: u8 = 2;

pub fn session(ms: u32, utc: u32) -> [u8; SESSION] {
    let mut out = *b"PPG2\0\0\0\0\0\0\0\0";
    out[4..8].copy_from_slice(&ms.to_le_bytes());
    out[8..].copy_from_slice(&utc.to_le_bytes());
    out
}

fn short(v: i32) -> [u8; 2] {
    (v.clamp(i16::MIN.into(), i16::MAX.into()) as i16).to_le_bytes()
}

/// Puts a frame at the start of `out`, returns its length. Every slice is as long as `ppg`, one sample or more. `full`:
/// with every sample of the accelerometer, 208 B a second; without them some 42, the pulse as exact.
pub fn record(out: &mut [u8; RECORD], ms: u32, mode: u8, bpm: u8, full: bool, ppg: &[u32], accel: [&[i32]; 3]) -> usize {
    let n = ppg.len().min(SAMPLES);
    let pulse = |i: usize| ppg[i].min(0xFFFF) as u16;
    out[..4].copy_from_slice(&ms.to_le_bytes());
    out[4..8].copy_from_slice(&[mode, n as u8, bpm, FULL]);
    if full {
        for (i, to) in out[HEAD..HEAD + 8 * n].chunks_exact_mut(8).enumerate() {
            to[..2].copy_from_slice(&pulse(i).to_le_bytes());
            for (to, axis) in to[2..].chunks_exact_mut(2).zip(accel) {
                to.copy_from_slice(&short(axis[i]));
            }
        }
        return HEAD + 8 * n;
    }
    let mut motion = 0u32;
    for (axis, to) in accel.iter().zip(out[HEAD + 2..HEAD + REST].chunks_exact_mut(2)) {
        for i in 1..n {
            motion = motion.saturating_add(axis[i].abs_diff(axis[i - 1]));
        }
        to.copy_from_slice(&short((axis[..n].iter().map(|&v| i64::from(v)).sum::<i64>() / n as i64) as i32));
    }
    out[HEAD..HEAD + 2].copy_from_slice(&(motion.min(0xFFFF) as u16).to_le_bytes());
    let to = &mut out[HEAD + REST..];
    to[..2].copy_from_slice(&pulse(0).to_le_bytes());
    let delta = |i: usize| i8::try_from(i32::from(pulse(i)) - i32::from(pulse(i - 1)));
    if (1..n).all(|i| delta(i).is_ok()) {
        for i in 1..n {
            to[1 + i] = delta(i).unwrap_or(0) as u8;
        }
        out[7] = DELTAS;
        return HEAD + REST + 1 + n;
    }
    for (i, to) in to[..2 * n].chunks_exact_mut(2).enumerate() {
        to.copy_from_slice(&pulse(i).to_le_bytes());
    }
    out[7] = RAW;
    HEAD + REST + 2 * n
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_frame() {
        let mut out = [0xAA; RECORD];
        let n = record(&mut out, 0x01020304, 1, 62, true, &[2000, 70_000], [&[10, 7], &[-5, 40_000], &[0, i32::MIN]]);
        assert_eq!(out[..n], [4, 3, 2, 1, 1, 2, 62, FULL, 0xD0, 7, 10, 0, 0xFB, 0xFF, 0, 0,
                              0xFF, 0xFF, 7, 0, 0xFF, 0x7F, 0, 0x80]);
        assert_eq!(record(&mut out, 0, 0, 0, true, &[1; 60], [&[0; 60]; 3]), RECORD);
        assert_eq!(out[5], 40);
        assert_eq!(session(1, 0x02000000), *b"PPG2\x01\0\0\0\0\0\0\x02");
    }

    #[test]
    fn one_frame_at_rest() {
        let mut out = [0xAA; RECORD];
        let n = record(&mut out, 1, 0, 62, false, &[2000, 2127, 1999], [&[10, 7, 10], &[-5, -5, -8], &[0, 1000, 500]]);
        assert_eq!(out[..n], [1, 0, 0, 0, 0, 3, 62, DELTAS, 0xE5, 5, 9, 0, 0xFA, 0xFF, 0xF4, 1, 0xD0, 7, 127, 0x80]);
        let n = record(&mut out, 1, 0, 62, false, &[2000, 2128], [&[0, i32::MIN]; 3]);
        assert_eq!(out[7..n], [RAW, 0xFF, 0xFF, 0, 0x80, 0, 0x80, 0, 0x80, 0xD0, 7, 0x50, 8]);
        assert_eq!(record(&mut out, 1, 0, 62, false, &[7], [&[0]; 3]), 18);
        assert_eq!(record(&mut out, 1, 0, 62, false, &[7; 25], [&[0; 25]; 3]), 42);
    }
}
