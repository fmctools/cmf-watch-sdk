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
pub struct Rom<'a> {
    size: u32,
    head: &'a [u8],
    starts: &'a [u8],
    runs: &'a [u8],
}

pub const ROM_MAGIC: [u8; 4] = *b"WP2E";
pub const ROM_HEAD: usize = 16;

impl<'a> Rom<'a> {
    /// The bytes a ROM takes, from its first ROM_HEAD; None when it is not one.
    pub fn len(first: &[u8; ROM_HEAD]) -> Option<usize> {
        let word = |i: usize| u32::from_le_bytes(first[i..i + 4].try_into().unwrap());
        (first[..4] == ROM_MAGIC).then(|| word(12) as usize)
    }

    pub fn parse(rom: &'a [u8]) -> Option<Rom<'a>> {
        let word = |i: usize| rom.get(i..i + 4).map(|w| u32::from_le_bytes(w.try_into().unwrap()));
        if rom.get(..4)? != ROM_MAGIC || word(12)? as usize != rom.len() {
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
}
