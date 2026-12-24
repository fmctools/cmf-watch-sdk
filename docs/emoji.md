# Emoji

The stock notifications draw emoji from one font, `/NAND:C/emoji28.font` (52 Twemoji on the Watch Pro 2). FMC and
Cinder carry 519 of their own in flash (stub 30): the most used emoji and the newest. Watch Pro 2 only for now.

- An emoji the font lacks is drawn as U+1F53E: the stock reader loads that glyph at open as its stand-in
  (`FUN_10185BBC`, UART `wrong default emoji code, not found` without it, and then the font's first glyph stands
  in). `wp2apps.emoji.build` adds a grey outlined box there.
- Only code points from U+1F300 up show. Lower ones (❤ U+2764, ✅, ☀, ⭐) go to the text font, which has no colour.
  Sequences (👨‍👩‍👧, flags) are drawn as their parts. Skin tone modifiers (U+1F3FB..U+1F3FF) also go to the emoji font:
  they are added blank with advance 0, so 👋🏽 shows as 👋.
- Stubs 15 to 32 also took an emoji pack over BLE (slot `0xFD`, `/NAND:/wp2apps/M.pkg`, `wp2apps emoji`). That is gone:
  the slot answers `BadRequest`, and the stub deletes a pack left on the watch at the next boot.

## How it works

A firmware's `emoji` key (`firmware.toml`, Watch Pro 2) names a sheet: `fw/emoji/twemoji.png`, 30 × 30 cells, one per
character of `twemoji.txt` (fw/emoji/README.md: which 519, the Twemoji licence, `scripts/emoji-sheet` to draw it
again). `wp2apps build` turns it into a font in the stock format, then appends the font to `app.bin` as a ROM
(`wp2_core::emoji::Rom`): header and index as they are, the pixels run-length coded (707 KB for 519, about half). The
NOR app partition has about 950 KB after the stock app; 250 KB stay free.

- The stock text font `sans32` opens the emoji font at boot as its fallback for code points above U+1F2FF
  (`FUN_100DF9A0` → `FUN_10185A38` → `FUN_10182950`). That open reads the 16-byte header and the whole index into RAM
  (16 B per emoji, from a small stock heap), then reads each glyph's pixels with seek + read into a 24 KiB cache when
  it is drawn. File mapping is off (`0x101D73AA` returns 0).
- Stub header version 6 points `bl fs_open` at `0x101829A8` (inside `FUN_10182950`) at `wp2_emoji_open`
  (`fw/wp2-stub/src/emoji.rs`). The stock path still names the font for the cache size lookup (`0x101EACC0`:
  `emoji28.font` → `0x6000`).
- Stub header version 14 carries the ROM's address (`emoji_rom`, written by `firmware.add_emoji`). `wp2_emoji_open`
  hands the reader a file of its own instead of the stock path: `file.mp` is a mount whose file system table (`+0x1C`)
  has read, lseek, tell and close over the ROM, the position in `file.filep`. The stock `fs_read`, `fs_seek`, `fs_tell`
  and `fs_close` call through that table (`0x10107238`: `mp->fs->read`), so the reader needs no other hook, and nothing
  is written to FAT. A firmware without a ROM opens the stock file.

Not covered: the loader's `Api::emoji_read` (FILE cmd 5) reads the stock font, not the ROM.

## Format

The stock `emoji28.font`, all little-endian:

```text
header  u32 0, u32 count, 8 zero bytes
index   count x {u32 code point, u16 w = 30, u16 h = 30, u32 offset from the file start, u16 advance, u16 y}
pixels  w * h * 3 bytes per glyph: alpha << 18 | red << 12 | green << 6 | blue, 6 bits each
```

Stock entries have advance 33 and y 7; `wp2apps.emoji` writes the same. An advance of 0 makes a glyph take no room. The
stock reader trusts the font and opens it at every boot, so `wp2apps.emoji.check` refuses at build time what would hurt
it: more than 1024 entries, code points that don't ascend, a glyph that is not 30 × 30 (the reader sizes its cache slots
with a heuristic a bigger glyph could overflow), pixels outside the file.

## Emulator

`tests/test_emoji_e2e.py` compares the index the stock reader loaded (font object `0x380436F8`: `+0x30` index, `+0x34`
count, `+0x48` open) with the built-in font's, and leaves an old pack's files for the stub to delete. Recon on 2026-12-17
also asked the reader for the pixels of a font on FAT (`0x10183764` the entry, `0x101835D8` the pixels): byte for byte
that font's. The test leaves that out: called through gdb on a stock thread's stack the reader later stopped the guest
(watchdog). Nothing is drawn: the emulator stops on alpha images, and the glyph cache is not 64-byte aligned, which
stops its Display Engine model (`0x4006C020`, docs/recon.md). The real watch draws the stock emoji from the same cache.

## Credits

The emoji font's pixel format and the codepoint split at U+1F300 were first described by
[cmf-watch3pro-languages](https://github.com/chrispetrou/cmf-watch3pro-languages) (Watch 3 Pro, AGPL-3.0); read as
documentation only, no code taken.
