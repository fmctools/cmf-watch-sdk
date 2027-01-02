//! The emoji built into the firmware (docs/emoji.md): a font in the stock `emoji28.font` format, which the stub serves
//! to the stock text font's reader.
//!
//! ```text
//! header  u32 0, u32 count, 8 zero bytes
//! index   count x {u32 code point, u16 w, u16 h, u32 offset from the file start, u16 advance, u16 y}, ascending
//! pixels  w * h * 3 bytes per glyph, each `alpha << 18 | red << 12 | green << 6 | blue` (6 bits each), LE
//! ```

pub const HEAD: u32 = 16;
pub const ENTRY: u32 = 16;
/// Every glyph is 30 x 30, as the stock ones.
pub const SIDE: u16 = 30;
pub const GLYPH: u32 = SIDE as u32 * SIDE as u32 * 3;

/// A font built into the firmware (docs/emoji.md): the stub serves it to the stock reader as a file,
/// read from flash. The header and index are the font's; the pixels are run-length coded, so twice the emoji fit.
///
/// ```text
/// "WP2E", u32 size (the font as a file), u32 head (its header and index: 16 + count * 16), u32 rom (these bytes)
/// head    the font's header and index; glyph i's pixels at head + i * GLYPH
/// starts  (count + 1) x u32, each glyph's runs from the start of the runs
/// runs    {u8 n, 3-byte pixel}: n pixels alike
/// ```
///
/// `"WP3E"` uses the same outer header, `head` and `starts`, but each glyph block in `runs` is adaptive 16- or
/// 32-color palette + 1-byte-per-run RLE:
/// ```text
/// byte 0  (mode << 7) | pal_len   mode 0: 16-color, run = (b >> 4) + 1, idx = b & 0x0F
///                                 mode 1: 32-color, run = (b >> 5) + 1, idx = b & 0x1F
/// palette pal_len x 3 bytes (stock 6-bit ARGB little-endian)
/// stream  1 byte per run
/// ```
pub struct Rom<'a> {
    size: u32,
    head: &'a [u8],
    starts: &'a [u8],
    runs: &'a [u8],
    pal: bool,
}

pub const ROM_MAGIC: [u8; 4] = *b"WP2E";
pub const ROM_MAGIC_PAL: [u8; 4] = *b"WP3E";
pub const ROM_HEAD: usize = 16;

/// Base code point where single-codepoint `< U+1F300` BMP emojis are remapped inside Watch 3 Pro's `WP3E` ROM,
/// because the stock text engine only routes `>= U+1F300` to the color emoji fallback font.
pub const BMP_REMAP_BASE: u32 = 0x1FF00;

/// Sorted ascending list of all 226 single-codepoint Twemoji v17.0.3 emojis in `0x203C..=0x1F2FF` (excluding `0x2122` ™).
/// Entry `i` is packed at code point `BMP_REMAP_BASE + i` in `fw/emoji/twemoji-wp3.{png,txt}`.
pub const BMP_EMOJI: &[u32] = &[
    0x203C, 0x2049, 0x2139, 0x2194, 0x2195, 0x2196, 0x2197, 0x2198, 0x2199, 0x21A9, 0x21AA, 0x231A,
    0x231B, 0x2328, 0x23CF, 0x23E9, 0x23EA, 0x23EB, 0x23EC, 0x23ED, 0x23EE, 0x23EF, 0x23F0, 0x23F1,
    0x23F2, 0x23F3, 0x23F8, 0x23F9, 0x23FA, 0x24C2, 0x25AA, 0x25AB, 0x25B6, 0x25C0, 0x25FB, 0x25FC,
    0x25FD, 0x25FE, 0x2600, 0x2601, 0x2602, 0x2603, 0x2604, 0x260E, 0x2611, 0x2614, 0x2615, 0x2618,
    0x261D, 0x2620, 0x2622, 0x2623, 0x2626, 0x262A, 0x262E, 0x262F, 0x2638, 0x2639, 0x263A, 0x2640,
    0x2642, 0x2648, 0x2649, 0x264A, 0x264B, 0x264C, 0x264D, 0x264E, 0x264F, 0x2650, 0x2651, 0x2652,
    0x2653, 0x265F, 0x2660, 0x2663, 0x2665, 0x2666, 0x2668, 0x267B, 0x267E, 0x267F, 0x2692, 0x2693,
    0x2694, 0x2695, 0x2696, 0x2697, 0x2699, 0x269B, 0x269C, 0x26A0, 0x26A1, 0x26A7, 0x26AA, 0x26AB,
    0x26B0, 0x26B1, 0x26BD, 0x26BE, 0x26C4, 0x26C5, 0x26C8, 0x26CE, 0x26CF, 0x26D1, 0x26D3, 0x26D4,
    0x26E9, 0x26EA, 0x26F0, 0x26F1, 0x26F2, 0x26F3, 0x26F4, 0x26F5, 0x26F7, 0x26F8, 0x26F9, 0x26FA,
    0x26FD, 0x2702, 0x2705, 0x2708, 0x2709, 0x270A, 0x270B, 0x270C, 0x270D, 0x270F, 0x2712, 0x2714,
    0x2716, 0x271D, 0x2721, 0x2728, 0x2733, 0x2734, 0x2744, 0x2747, 0x274C, 0x274E, 0x2753, 0x2754,
    0x2755, 0x2757, 0x2763, 0x2764, 0x2795, 0x2796, 0x2797, 0x27A1, 0x27B0, 0x27BF, 0x2934, 0x2935,
    0x2B05, 0x2B06, 0x2B07, 0x2B1B, 0x2B1C, 0x2B50, 0x2B55, 0x3030, 0x303D, 0x3297, 0x3299, 0xE50A,
    0x1F004, 0x1F0CF, 0x1F170, 0x1F171, 0x1F17E, 0x1F17F, 0x1F18E, 0x1F191, 0x1F192, 0x1F193, 0x1F194, 0x1F195,
    0x1F196, 0x1F197, 0x1F198, 0x1F199, 0x1F19A, 0x1F1E6, 0x1F1E7, 0x1F1E8, 0x1F1E9, 0x1F1EA, 0x1F1EB, 0x1F1EC,
    0x1F1ED, 0x1F1EE, 0x1F1EF, 0x1F1F0, 0x1F1F1, 0x1F1F2, 0x1F1F3, 0x1F1F4, 0x1F1F5, 0x1F1F6, 0x1F1F7, 0x1F1F8,
    0x1F1F9, 0x1F1FA, 0x1F1FB, 0x1F1FC, 0x1F1FD, 0x1F1FE, 0x1F1FF, 0x1F201, 0x1F202, 0x1F21A, 0x1F22F, 0x1F232,
    0x1F233, 0x1F234, 0x1F235, 0x1F236, 0x1F237, 0x1F238, 0x1F239, 0x1F23A, 0x1F250, 0x1F251,
];

/// Returns the remapped `>= U+1FF00` code point for a `< U+1F300` emoji in `BMP_EMOJI`, if present.
pub fn bmp_remap(cp: u32) -> Option<u32> {
    BMP_EMOJI.binary_search(&cp).ok().map(|i| BMP_REMAP_BASE + i as u32)
}

fn encode_utf8(cp: u32, out: &mut [u8; 4]) -> usize {
    if cp < 0x80 {
        out[0] = cp as u8;
        1
    } else if cp < 0x800 {
        out[0] = 0xC0 | ((cp >> 6) as u8);
        out[1] = 0x80 | ((cp & 0x3F) as u8);
        2
    } else if cp < 0x1_0000 {
        out[0] = 0xE0 | ((cp >> 12) as u8);
        out[1] = 0x80 | (((cp >> 6) & 0x3F) as u8);
        out[2] = 0x80 | ((cp & 0x3F) as u8);
        3
    } else {
        out[0] = 0xF0 | ((cp >> 18) as u8);
        out[1] = 0x80 | (((cp >> 12) & 0x3F) as u8);
        out[2] = 0x80 | (((cp >> 6) & 0x3F) as u8);
        out[3] = 0x80 | ((cp & 0x3F) as u8);
        4
    }
}

/// Copies UTF-8 notification text from `src` into `dst` (always NUL-terminated), stopping cleanly on character
/// boundaries without splitting multi-byte sequences:
/// - strips invisible variation selectors / zero-width joiners / keycap marks (`U+FE0E`, `U+FE0F`, `U+200B..=U+200F`,
///   `U+2060`, `U+FEFF`, `U+20E3`);
/// - normalizes iOS smart punctuation (`’`, `‘`, `“`, `”`, `—`, `–`, `…`, typographic spaces) to ASCII so the CJK
///   font does not render wide trailing gaps;
/// - remaps `< U+1F300` emojis in `BMP_EMOJI` into `BMP_REMAP_BASE+` so they hit the color `WP3E` emoji ROM.
/// Returns the number of bytes written before the trailing NUL.
pub fn sanitize_notification(dst: &mut [u8], src: &[u8]) -> usize {
    if dst.is_empty() {
        return 0;
    }
    let max_out = dst.len() - 1;
    let mut i = 0usize;
    let mut out = 0usize;
    let mut enc = [0u8; 4];

    while i < src.len() {
        let b0 = src[i];
        let (cp, step) = if b0 < 0x80 {
            (b0 as u32, 1)
        } else if (b0 & 0xE0) == 0xC0 {
            if i + 2 > src.len() {
                break;
            }
            let b1 = src[i + 1];
            if (b1 & 0xC0) != 0x80 {
                break;
            }
            ((((b0 & 0x1F) as u32) << 6) | ((b1 & 0x3F) as u32), 2)
        } else if (b0 & 0xF0) == 0xE0 {
            if i + 3 > src.len() {
                break;
            }
            let (b1, b2) = (src[i + 1], src[i + 2]);
            if (b1 & 0xC0) != 0x80 || (b2 & 0xC0) != 0x80 {
                break;
            }
            ((((b0 & 0x0F) as u32) << 12) | (((b1 & 0x3F) as u32) << 6) | ((b2 & 0x3F) as u32), 3)
        } else if (b0 & 0xF8) == 0xF0 {
            if i + 4 > src.len() {
                break;
            }
            let (b1, b2, b3) = (src[i + 1], src[i + 2], src[i + 3]);
            if (b1 & 0xC0) != 0x80 || (b2 & 0xC0) != 0x80 || (b3 & 0xC0) != 0x80 {
                break;
            }
            (
                (((b0 & 0x07) as u32) << 18)
                    | (((b1 & 0x3F) as u32) << 12)
                    | (((b2 & 0x3F) as u32) << 6)
                    | ((b3 & 0x3F) as u32),
                4,
            )
        } else {
            break;
        };
        i += step;

        let bytes: &[u8] = match cp {
            0xFE0E | 0xFE0F | 0x200B..=0x200F | 0x2060 | 0xFEFF | 0x20E3 => continue,
            0x2018 | 0x2019 | 0x201A | 0x201B | 0x2032 | 0xFF07 => b"'",
            0x201C | 0x201D | 0x201E | 0x201F | 0x2033 | 0xFF02 => b"\"",
            0x2012 | 0x2013 | 0x2014 | 0x2015 | 0x2212 => b"-",
            0x2026 => b"...",
            0x00A0 | 0x2002..=0x200A | 0x202F | 0x205F | 0x3000 => b" ",
            _ => {
                let mapped = bmp_remap(cp).unwrap_or(cp);
                let n = encode_utf8(mapped, &mut enc);
                &enc[..n]
            }
        };

        if out + bytes.len() > max_out {
            break;
        }
        dst[out..out + bytes.len()].copy_from_slice(bytes);
        out += bytes.len();
    }

    dst[out..].fill(0);
    out
}

impl<'a> Rom<'a> {
    /// The bytes a ROM takes, from its first ROM_HEAD; None when it is not one.
    pub fn len(first: &[u8; ROM_HEAD]) -> Option<usize> {
        let word = |i: usize| u32::from_le_bytes(first[i..i + 4].try_into().unwrap());
        (first[..4] == ROM_MAGIC || first[..4] == ROM_MAGIC_PAL).then(|| word(12) as usize)
    }

    pub fn parse(rom: &'a [u8]) -> Option<Rom<'a>> {
        let word = |i: usize| rom.get(i..i + 4).map(|w| u32::from_le_bytes(w.try_into().unwrap()));
        let magic = rom.get(..4)?;
        let pal = if magic == ROM_MAGIC {
            false
        } else if magic == ROM_MAGIC_PAL {
            true
        } else {
            return None;
        };
        if word(12)? as usize != rom.len() {
            return None;
        }
        let (size, head) = (word(4)?, word(8)? as usize);
        let count = head.checked_sub(HEAD as usize)? / ENTRY as usize;
        let head_end = ROM_HEAD.checked_add(head)?;
        let starts_end = head_end.checked_add((count + 1) * 4)?;
        Some(Rom {
            size,
            head: rom.get(ROM_HEAD..head_end)?,
            starts: rom.get(head_end..starts_end)?,
            runs: rom.get(starts_end..)?,
            pal,
        })
    }

    pub fn size(&self) -> u32 {
        self.size
    }

    /// Reads the font file from `pos` into `out`, as a file read would; returns the bytes read (0 at the end).
    pub fn read(&self, pos: u32, out: &mut [u8]) -> usize {
        let (mut pos, mut n) = (pos as usize, 0);
        while n < out.len() && pos < self.size as usize {
            let step = if pos < self.head.len() {
                let k = (self.head.len() - pos).min(out.len() - n);
                out[n..n + k].copy_from_slice(&self.head[pos..pos + k]);
                k
            } else {
                let rel = pos - self.head.len();
                self.glyph(rel / GLYPH as usize, rel % GLYPH as usize, &mut out[n..])
            };
            pos += step;
            n += step;
        }
        n
    }

    /// Glyph `g`'s pixels from byte `skip` on, into `out` up to the glyph's end; returns the bytes written. Runs
    /// that fall short of a glyph (a bad ROM) read as clear pixels.
    fn glyph(&self, g: usize, skip: usize, out: &mut [u8]) -> usize {
        let take = out.len().min(GLYPH as usize - skip);
        let start = |i: usize| self.starts.get(i * 4..i * 4 + 4).map(|w| u32::from_le_bytes(w.try_into().unwrap()));
        let runs = match (start(g), start(g + 1)) {
            (Some(a), Some(b)) => self.runs.get(a as usize..b as usize).unwrap_or(&[]),
            _ => &[],
        };
        out[..take].fill(0);
        let (mut at, end) = (0usize, skip + take);
        if !self.pal {
            for run in runs.chunks_exact(4) {
                let len = run[0] as usize * 3;
                for i in at.max(skip)..(at + len).min(end) {
                    out[i - skip] = run[1 + (i - at) % 3];
                }
                at += len;
                if at >= end {
                    break;
                }
            }
            return take;
        }
        let Some(&hdr) = runs.first() else { return take };
        let mode32 = (hdr & 0x80) != 0;
        let pal_len = (hdr & 0x7F) as usize;
        let pal_end = 1 + pal_len * 3;
        if pal_len == 0 || pal_end > runs.len() {
            return take;
        }
        let palette = &runs[1..pal_end];
        let stream = &runs[pal_end..];
        for &b in stream {
            let (run_px, idx) = if mode32 {
                (((b >> 5) as usize) + 1, (b & 0x1F) as usize)
            } else {
                (((b >> 4) as usize) + 1, (b & 0x0F) as usize)
            };
            let len = run_px * 3;
            let px = palette.get(idx * 3..idx * 3 + 3).unwrap_or(&[0, 0, 0]);
            for i in at.max(skip)..(at + len).min(end) {
                out[i - skip] = px[(i - at) % 3];
            }
            at += len;
            if at >= end {
                break;
            }
        }
        take
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(cps: &[u32]) -> Vec<u8> {
        let n = cps.len() as u32;
        let mut out = Vec::new();
        out.extend(0u32.to_le_bytes());
        out.extend(n.to_le_bytes());
        out.extend([0; 8]);
        for (i, cp) in cps.iter().enumerate() {
            out.extend(cp.to_le_bytes());
            out.extend(SIDE.to_le_bytes());
            out.extend(SIDE.to_le_bytes());
            out.extend((HEAD + n * ENTRY + i as u32 * GLYPH).to_le_bytes());
            out.extend(33u16.to_le_bytes());
            out.extend(7u16.to_le_bytes());
        }
        out.resize((HEAD + n * (ENTRY + GLYPH)) as usize, 0xAB);
        out
    }

    // the encoder as wp2apps.emoji.rom writes it
    fn rom(font: &[u8]) -> Vec<u8> {
        let count = u32::from_le_bytes(font[4..8].try_into().unwrap()) as usize;
        let head = 16 + count * 16;
        let (mut starts, mut runs) = (Vec::new(), Vec::new());
        for g in font[head..].chunks(GLYPH as usize) {
            starts.extend((runs.len() as u32).to_le_bytes());
            let px: Vec<&[u8]> = g.chunks(3).collect();
            let mut i = 0;
            while i < px.len() {
                let mut n = 1;
                while i + n < px.len() && n < 255 && px[i + n] == px[i] {
                    n += 1;
                }
                runs.push(n as u8);
                runs.extend(px[i]);
                i += n;
            }
        }
        starts.extend((runs.len() as u32).to_le_bytes());
        let mut out = ROM_MAGIC.to_vec();
        out.extend((font.len() as u32).to_le_bytes());
        out.extend((head as u32).to_le_bytes());
        out.extend(((16 + head + starts.len() + runs.len()) as u32).to_le_bytes());
        out.extend(&font[..head]);
        out.extend(starts);
        out.extend(runs);
        out
    }

    #[test]
    fn rom_reads_as_the_font_at_any_position_and_length() {
        let mut font = sample(&[0x1F308, 0x1F339, 0x1F600]);
        let start = 16 + 3 * 16;
        for (i, b) in font[start..].iter_mut().enumerate() {
            *b = if i % 900 < 300 { 0 } else { (i / 7 % 5) as u8 }; // clear rows, then short runs
        }
        let data = rom(&font);
        assert!(data.len() < font.len());
        let r = Rom::parse(&data).unwrap();
        assert_eq!(Rom::len(data[..16].try_into().unwrap()), Some(data.len()));
        for pos in [0, 5, 16, start - 3, start, start + 1, start + 2699, start + 2700, font.len() - 1] {
            for len in [1, 3, 16, 2700, 9000] {
                let mut out = vec![0xEE; len];
                let n = r.read(pos as u32, &mut out);
                let want = &font[pos..(pos + len).min(font.len())];
                assert_eq!(&out[..n], want, "pos {pos} len {len}");
            }
        }
        assert_eq!(r.read(font.len() as u32, &mut [0; 4]), 0);
    }

    #[test]
    fn rom_refuses_what_is_not_one_and_reads_bad_runs_as_clear() {
        let data = rom(&sample(&[0x1F308]));
        assert!(Rom::parse(&data[..data.len() - 1]).is_none());
        assert!(Rom::parse(b"WP2X").is_none());
        let mut short = data.clone();
        let runs_at = 16 + 32 + 8;
        short.truncate(runs_at + 4); // one run of the glyph's 900 pixels kept
        let len = short.len() as u32;
        short[12..16].copy_from_slice(&len.to_le_bytes());
        let r = Rom::parse(&short).unwrap();
        let mut out = vec![0xEE; GLYPH as usize];
        assert_eq!(r.read(32, &mut out), GLYPH as usize);
    }

    fn rom_pal(font: &[u8], mode32: bool) -> Vec<u8> {
        let count = u32::from_le_bytes(font[4..8].try_into().unwrap()) as usize;
        let head = 16 + count * 16;
        let (mut starts, mut runs) = (Vec::new(), Vec::new());
        let max_run = if mode32 { 8 } else { 16 };
        let shift = if mode32 { 5 } else { 4 };
        for g in font[head..].chunks(GLYPH as usize) {
            starts.extend((runs.len() as u32).to_le_bytes());
            let mut pal: Vec<[u8; 3]> = Vec::new();
            let px: Vec<[u8; 3]> = g.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect();
            let mut idxs = Vec::with_capacity(px.len());
            for p in px {
                let idx = if let Some(pos) = pal.iter().position(|&q| q == p) {
                    pos
                } else {
                    pal.push(p);
                    pal.len() - 1
                };
                idxs.push(idx as u8);
            }
            runs.push((if mode32 { 0x80 } else { 0 }) | (pal.len() as u8));
            for p in pal {
                runs.extend(p);
            }
            let mut i = 0;
            while i < idxs.len() {
                let mut n = 1;
                while i + n < idxs.len() && n < max_run && idxs[i + n] == idxs[i] {
                    n += 1;
                }
                runs.push((((n - 1) as u8) << shift) | idxs[i]);
                i += n;
            }
        }
        starts.extend((runs.len() as u32).to_le_bytes());
        let mut out = ROM_MAGIC_PAL.to_vec();
        out.extend((font.len() as u32).to_le_bytes());
        out.extend((head as u32).to_le_bytes());
        out.extend(((16 + head + starts.len() + runs.len()) as u32).to_le_bytes());
        out.extend(&font[..head]);
        out.extend(starts);
        out.extend(runs);
        out
    }

    #[test]
    fn rom_pal_reads_16_and_32_color_at_any_position_and_length() {
        for (mode32, colors) in [(false, 12usize), (true, 24usize)] {
            let mut font = sample(&[0x1F308, 0x1F600, 0x1FAF8]);
            let start = 16 + 3 * 16;
            for (g, glyph) in font[start..].chunks_mut(GLYPH as usize).enumerate() {
                for (i, p) in glyph.chunks_exact_mut(3).enumerate() {
                    let c = ((i / if i < 200 { 20 } else { 3 }) + g) % colors;
                    p[0] = c as u8;
                    p[1] = (c * 7) as u8;
                    p[2] = (c * 13 + 1) as u8;
                }
            }
            let data = rom_pal(&font, mode32);
            let r = Rom::parse(&data).unwrap();
            assert_eq!(Rom::len(data[..16].try_into().unwrap()), Some(data.len()));
            for pos in [0, 5, 16, start - 3, start, start + 1, start + 2699, start + 2700, font.len() - 1] {
                for len in [1, 3, 16, 2700, 9000] {
                    let mut out = vec![0xEE; len];
                    let n = r.read(pos as u32, &mut out);
                    let want = &font[pos..(pos + len).min(font.len())];
                    assert_eq!(&out[..n], want, "mode32 {mode32} pos {pos} len {len}");
                }
            }
            assert_eq!(r.read(font.len() as u32, &mut [0; 4]), 0);
        }
        // Invalid/truncated palette block reads as clear pixels instead of panicking.
        let mut bad = rom_pal(&sample(&[0x1F308]), false);
        let runs_at = 16 + 32 + 8;
        bad.truncate(runs_at + 1);
        bad[runs_at] = 10; // claims 10 palette entries with 0 bytes left
        let len = bad.len() as u32;
        bad[12..16].copy_from_slice(&len.to_le_bytes());
        let r = Rom::parse(&bad).unwrap();
        let mut out = vec![0xEE; GLYPH as usize];
        assert_eq!(r.read(32, &mut out), GLYPH as usize);
        assert!(out.iter().all(|&b| b == 0));
    }

    #[test]
    fn bmp_emoji_table_is_sorted_and_bounded() {
        assert!(BMP_EMOJI.len() <= 256);
        assert!(BMP_EMOJI.windows(2).all(|w| w[0] < w[1]));
        for cp in [0x203C, 0x2600, 0x2705, 0x2728, 0x274C, 0x2753, 0x2764, 0x2B50] {
            let mapped = bmp_remap(cp).unwrap();
            assert!((BMP_REMAP_BASE..BMP_REMAP_BASE + BMP_EMOJI.len() as u32).contains(&mapped));
        }
        assert_eq!(bmp_remap(0x1F602), None);
        assert_eq!(bmp_remap(b'A' as u32), None);
    }

    #[test]
    fn sanitize_notification_handles_imessage_quotes_and_truncation() {
        let input = "John reacted \u{2764}\u{FE0F} to \u{201C}violet\u{2019}s msg\u{201D} \u{203C}\u{FE0F} \u{2753} \u{2705} \u{2B50}\u{2026} \u{2014} ok\u{00A0}!\u{200D}";
        let mut buf = [0xAAu8; 181];
        let n = sanitize_notification(&mut buf, input.as_bytes());
        assert!(buf[n..].iter().all(|&b| b == 0));
        let out = core::str::from_utf8(&buf[..n]).unwrap();
        let heart = char::from_u32(bmp_remap(0x2764).unwrap()).unwrap();
        let bang = char::from_u32(bmp_remap(0x203C).unwrap()).unwrap();
        let q = char::from_u32(bmp_remap(0x2753).unwrap()).unwrap();
        let check = char::from_u32(bmp_remap(0x2705).unwrap()).unwrap();
        let star = char::from_u32(bmp_remap(0x2B50).unwrap()).unwrap();
        let want = format!("John reacted {heart} to \"violet's msg\" {bang} {q} {check} {star}... - ok !");
        assert_eq!(out, want);
        assert!(!out.contains('\u{FE0F}'));
        assert!(!out.contains('\u{200D}'));

        // Truncation right inside a 4-byte emoji stops cleanly at a char boundary.
        let mut exact = [0xEEu8; 9]; // max 8 payload bytes: "ab🚀cd" fits exactly
        let m0 = sanitize_notification(&mut exact, "ab🚀cd".as_bytes());
        assert_eq!(&exact[..m0], "ab🚀cd".as_bytes());
        assert!(exact[m0..].iter().all(|&b| b == 0));
        let mut short = [0xEEu8; 7]; // max 6 payload bytes: "ab🚀" (6B) fits, "cd" (2B) does not
        let m = sanitize_notification(&mut short, "ab🚀cd".as_bytes());
        assert_eq!(&short[..m], "ab🚀".as_bytes());
        assert!(short[m..].iter().all(|&b| b == 0));
        let mut tighter = [0xEEu8; 6]; // max 5 payload bytes: "ab" fits, "🚀" (4B) does not
        let m2 = sanitize_notification(&mut tighter, "ab🚀cd".as_bytes());
        assert_eq!(&tighter[..m2], b"ab");
        assert!(tighter[m2..].iter().all(|&b| b == 0));

        // Incomplete trailing UTF-8 sequence in source is dropped cleanly.
        let mut partial = [0xEEu8; 16];
        let m3 = sanitize_notification(&mut partial, b"hi\xF0\x9F");
        assert_eq!(&partial[..m3], b"hi");
        assert!(partial[m3..].iter().all(|&b| b == 0));
    }
}
