"""The built-in emoji (src/wp2apps/emoji.py, docs/emoji.md): the sheet to the stock emoji font format, and the ROM."""
from pathlib import Path
import struct
import unittest

from wp2apps import emoji


class EmojiTest(unittest.TestCase):
    def test_pixel_format(self):
        self.assertEqual(emoji.pixel(255, 0, 0, 255), (63 << 18 | 63 << 12).to_bytes(3, "little"))
        self.assertEqual(emoji.pixel(0, 0, 255, 0), (63).to_bytes(3, "little"))

    def test_font_round_trip(self):
        red = emoji.glyph(30, 30, bytes((255, 0, 0, 255)) * 900)
        green = emoji.glyph(30, 30, bytes((0, 255, 0, 255)) * 900)
        data = emoji.build({0x1F339: green, 0x1F308: red})
        tones = list(emoji.TONES)
        self.assertEqual(emoji.check(data), [0x1F308, 0x1F339, *tones, emoji.MISSING])
        entries = {e[0]: e for e in (emoji.ENTRY.unpack_from(data, 16 + 16 * i) for i in range(8))}
        cp, w, h, off, adv, y = entries[0x1F308]
        self.assertEqual((w, h, adv, y), (30, 30, 33, 7))
        self.assertEqual(data[off:off + emoji.GLYPH], red)
        self.assertEqual(len(data), 16 + 8 * (16 + emoji.GLYPH))
        # a tone takes no room and draws nothing, whatever it was given
        _, _, _, off, adv, _ = entries[0x1F3FD]
        self.assertEqual((adv, data[off:off + emoji.GLYPH]), (0, bytes(emoji.GLYPH)))
        own = emoji.build({emoji.MISSING: red, 0x1F3FB: red})
        self.assertEqual(emoji.check(own), [*tones, emoji.MISSING])
        self.assertEqual(own.count(red), 1, "a font's own stand-in stays, a tone is blank")

    def test_check_refuses_what_would_hurt_the_stock_reader(self):
        good = bytearray(emoji.build({0x1F308: bytes(emoji.GLYPH), 0x1F339: bytes(emoji.GLYPH)}))
        self.assertEqual(len(emoji.check(bytes(good))), 8)
        cases = {"count": (4, struct.pack("<I", 9)), "width": (16 + 4, struct.pack("<H", 31)),
                 "order": (32, struct.pack("<I", 0x1F300)), "offset": (16 + 8, struct.pack("<I", 20))}
        for name, (at, raw) in cases.items():
            bad = bytearray(good)
            bad[at:at + len(raw)] = raw
            with self.subTest(name), self.assertRaises(ValueError):
                emoji.check(bytes(bad))
        with self.assertRaises(ValueError):
            emoji.check(bytes(good[:-1]))
        with self.assertRaises(ValueError):
            emoji.build({n: bytes(emoji.GLYPH) for n in range(0x1F600, 0x1F600 + emoji.MAX_COUNT)})

    def test_scale_keeps_colour_and_edges(self):
        # 72x72 (Twemoji's size): left half opaque blue, right half transparent
        rgba = b"".join(bytes((0, 0, 255, 255)) * 36 + bytes(4) * 36 for _ in range(72))
        out = emoji.scale(72, 72, rgba)
        self.assertEqual(len(out), 30 * 30 * 4)
        self.assertEqual(out[:4], bytes((0, 0, 255, 255)))
        self.assertEqual(out[29 * 4:30 * 4], bytes(4))
        with self.assertRaises(ValueError):
            emoji.scale(72, 36, bytes(72 * 36 * 4))

    def test_rom_decodes_to_the_font(self):
        font = emoji.build({0x1F308: emoji.glyph(30, 30, bytes((255, 0, 0, 255)) * 450 + bytes(4) * 450)})
        rom = emoji.rom(font)
        self.assertEqual(rom[:4], b"WP2E")
        size, head, length = struct.unpack_from("<III", rom, 4)
        self.assertEqual((size, length), (len(font), len(rom)))
        self.assertLess(len(rom), len(font) // 10)
        # wp2_core::emoji::Rom::read, in short
        count = (head - 16) // 16
        starts = struct.unpack_from(f"<{count + 1}I", rom, 16 + head)
        runs = rom[16 + head + 4 * (count + 1):]
        pixels = b"".join(bytes(runs[i + 1:i + 4]) * runs[i] for i in range(0, len(runs), 4))
        self.assertEqual(rom[16:16 + head] + pixels, font)
        self.assertEqual(starts[-1], len(runs))

    def test_built_in_sheet(self):
        sheet = Path(__file__).resolve().parents[1] / "fw/emoji/twemoji.png"
        glyphs = emoji.from_sheet(sheet)
        self.assertEqual(len(glyphs), 519)
        self.assertIn(0x1F602, glyphs)  # 😂, the most used
        self.assertTrue(all(cp > emoji.TEXT_FONT_END for cp in glyphs))
        font = emoji.build(glyphs)
        self.assertEqual(len(emoji.check(font)), 519 + 1 + len(emoji.TONES))
        self.assertLess(len(emoji.rom(font)), 0xD0000)  # with room to spare in the NOR app partition

    def test_wp3e_rom_pal_round_trip(self):
        red = emoji.glyph(30, 30, bytes((255, 0, 0, 255)) * 450 + bytes(4) * 450)
        font = emoji.build({0x1F308: red}, max_count=emoji.WP3_MAX_COUNT)
        rom = emoji.rom_pal(font, max_count=emoji.WP3_MAX_COUNT)
        self.assertEqual(rom[:4], b"WP3E")
        size, head, length = struct.unpack_from("<III", rom, 4)
        self.assertEqual((size, length), (len(font), len(rom)))
        self.assertLess(len(rom), len(font) // 20)
        sheet = Path(__file__).resolve().parents[1] / "fw/emoji/twemoji-wp3.png"
        glyphs = emoji.from_sheet(sheet)
        self.assertEqual(len(glyphs), 1419)
        self.assertIn(0x1F602, glyphs)
        wp3_font = emoji.build(glyphs, max_count=emoji.WP3_MAX_COUNT)
        wp3_rom = emoji.rom_pal(wp3_font, max_count=emoji.WP3_MAX_COUNT, max_bytes=0x88000)
        self.assertEqual(wp3_rom[:4], b"WP3E")
        self.assertLessEqual(len(wp3_rom), 0x88000)


if __name__ == "__main__":
    unittest.main()
