"""bitfont: LVGL's packed glyphs and binary fonts, and Ember's fonts made of the stock's."""

import random
import re
import struct
import unittest

from wp2apps import bitfont, firmware, paths


def font(size: int, glyphs: dict[int, bitfont.Glyph], bpp: int = 4) -> bytes:
    head = bytearray(struct.pack("<I4sIHH", 48, b"head", 1, 3, size).ljust(48, b"\0"))
    head[0x25], head[0x29] = bpp, 1
    return bitfont.write(bitfont.Font(bytes(head), glyphs))


class BitfontTest(unittest.TestCase):
    def test_pack(self):
        rng = random.Random(1)
        for bpp in (2, 4):
            for _ in range(300):
                w, h, top = rng.randint(1, 40), rng.randint(1, 40), (1 << bpp) - 1
                density = rng.choice((0, 0.01, 0.1, 0.8))
                rows = [[rng.choice((1, top)) if rng.random() < density else 0 for _ in range(w)] for _ in range(h)]
                g = bitfont.glyph(9, -1, -2, rows, bpp)
                self.assertEqual(bitfont.unpack(g, bpp)[:h], rows)
                self.assertLessEqual(len(g.data), (g.w * g.h * bpp + 7) // 8)  # the stock reads no more
        # LVGL's own: value, repeat, ten 1 bits, the 11th with N = 63 (73 repeats), then the next value
        bits = "0000" "0000" + "1" * 11 + "111111" + "1111" + "000"
        self.assertEqual(bitfont.compress([[0] * 75 + [15]], 4), int(bits, 2).to_bytes(4, "big"))

    def test_write_and_merge(self):
        dot = lambda adv, n: bitfont.glyph(adv, 1, -3, [[n] * 3] * 4, 4)
        codes = [*range(0x20, 0x30), 0x41, 0x43, 0x410, 0x4E00, 0xFFEE]
        stock = font(24, {c: dot(10, 5) for c in codes})
        self.assertEqual(set(bitfont.parse(stock).glyphs), set(codes))
        out = bitfont.parse(bitfont.merge(stock, font(24, {c: dot(12, 9) for c in (0x20, 0x41, 0x42, 0x411)})))
        self.assertEqual({c: g.adv for c, g in out.glyphs.items()},
                         {c: 10 for c in codes} | {0x20: 12, 0x41: 12, 0x42: 12, 0x411: 12})
        self.assertEqual(bitfont.unpack(out.glyphs[0x411], 4), [[9] * 3] * 4)
        with self.assertRaises(ValueError):
            bitfont.merge(stock, font(32, {0x20: dot(8, 1)}, bpp=2))
        self.assertEqual(bitfont.unpack(bitfont.parse(bitfont.quarter(stock)).glyphs[0x41], 2), [[1] * 3] * 4)  # 5 of 15
        with self.assertRaises(ValueError):
            font(24, {0x41: dot(8, 1)})  # the first glyph stands in for a missing one: it has to be the space

    def test_our_letters_fit_the_stock_reader(self):
        for path in sorted((paths.ROOT / "fw/fonts").glob("*.font")):
            f = bitfont.parse(path.read_bytes())
            self.assertLessEqual({*range(0x20, 0x7F), *range(0x410, 0x450), 0x401, 0x451, 0x3A9, 0x5D0, 0xE01}, f.glyphs.keys())

    def test_the_apps_clock_fits_on_one_line(self):
        glyphs = bitfont.parse((paths.ROOT / "fw/fonts/font24.font").read_bytes()).glyphs
        width = int(re.search(r"LABEL_W: i32 = (\d+)", (paths.ROOT / "fw/wp2-loader/src/status.rs").read_text())[1])
        times = (f"{h}:{m:02}" for h in range(1, 13) for m in range(60))
        self.assertLessEqual(max(sum(glyphs[ord(c)].adv for c in t) for t in times), width)

    def test_stock_fonts_with_our_letters(self):
        for image, names, count in ((paths.FIRMWARE, ("res", "fonts"), 25), (paths.FIRMWARE_WP3, ("res", "fonts", "res_b"), 27)):
            with self.subTest(image.name):
                self.stock_fonts(image, names, count)

    def stock_fonts(self, image, names, count):
        try:
            stock = {n: b for r in paths.stock_resources(*names, image=image) for n, b in firmware.sdfs_files(r).items()}
        except FileNotFoundError as error:
            self.skipTest(str(error))
        ours = bitfont.merged(stock, paths.ROOT / "fw/fonts")
        self.assertEqual(len(ours), count, sorted(ours))
        for name, body in ours.items():
            a, b = bitfont.parse(stock[name]), bitfont.parse(body)
            if name.startswith("num"):  # the widgets' digits: all ours, and no digit past its line
                self.assertEqual(a.glyphs.keys() | {0x20}, b.glyphs.keys())
                up, down = struct.unpack_from("<hh", b.head, 0x10)
                for code in range(0x30, 0x3A):
                    g = b.glyphs[code]
                    self.assertTrue(down <= g.y and g.y + g.h <= up, (name, chr(code)))
                continue
            self.assertLessEqual(a.glyphs.keys(), b.glyphs.keys())
            self.assertEqual(a.head[:0x22], b.head[:0xC] + a.head[0xC:0xE] + b.head[0xE:0x22])  # the stock's metrics
            for code in {0x4E00, 0x4E2D, 0x0915, 0xFE8E} & a.glyphs.keys():  # not ours: the stock's pixels
                self.assertEqual(bitfont.unpack(a.glyphs[code], a.bpp), bitfont.unpack(b.glyphs[code], b.bpp))


if __name__ == "__main__":
    unittest.main()
