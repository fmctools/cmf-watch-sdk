"""The stock's text fonts: LVGL's binary font (lv_font_conv --format bin: tables head, cmap, loca, glyf) as the stock
reader 0x10182DCC takes it (docs/recon.md "Text fonts"). `merge` puts our letters into a stock font."""

from pathlib import Path
import re
import struct
from typing import NamedTuple

MIN_RUN = 8  # code points in a row that get a cmap range of their own


class Glyph(NamedTuple):
    adv: int  # whole pixels: the stock reader drops the fraction
    x: int
    y: int  # from the baseline, up
    w: int
    h: int
    data: bytes  # packed pixels (`compress`)


class Font(NamedTuple):
    head: bytes  # the whole head table
    glyphs: dict[int, Glyph]  # by code point

    @property
    def bpp(self) -> int:
        return self.head[0x25]


def _tables(b: bytes) -> dict[bytes, tuple[int, int]]:
    tables, at = {}, 0
    while at < len(b):
        size, tag = struct.unpack_from("<I4s", b, at)
        if size < 8 or at + size > len(b):
            raise ValueError("not an LVGL binary font")
        tables[tag], at = (at, size), at + size
    return tables


def _cmap(b: bytes, at: int) -> dict[int, int]:
    out = {}
    for i in range(struct.unpack_from("<I", b, at + 8)[0]):
        data, first, span, gid, count, kind = struct.unpack_from("<IIHHHB", b, at + 12 + 16 * i)
        if kind == 0:
            out |= {first + j: gid + b[at + data + j] for j in range(span) if b[at + data + j] or not j}
        elif kind == 2:
            out |= {first + j: gid + j for j in range(span)}
        elif kind == 3:
            out |= {first + c: gid + j for j, c in enumerate(struct.unpack_from(f"<{count}H", b, at + data))}
        else:
            raise ValueError(f"cmap format {kind}: the stock reader has none")
    return out


def _signed(v: int, bits: int) -> int:
    return v - (1 << bits) if v >> (bits - 1) else v


def parse(b: bytes) -> Font:
    t = _tables(b)
    head = b[:t[b"head"][1]]
    long_loca, _, frac, _, xy, wh, adv = head[0x22:0x29]
    at, _ = t[b"loca"]
    count, = struct.unpack_from("<I", b, at + 8)
    start, size = t[b"glyf"]
    loca = (*struct.unpack_from(f"<{count}{'I' if long_loca else 'H'}", b, at + 12), size)
    bits = adv + 2 * xy + 2 * wh
    glyphs = {}
    for code, gid in _cmap(b, t[b"cmap"][0]).items():
        raw = b[start + loca[gid]:start + loca[gid + 1]]
        rest = len(raw) * 8 - bits
        v = int.from_bytes(raw, "big")
        f = v >> rest
        h, f = f & (1 << wh) - 1, f >> wh
        w, f = f & (1 << wh) - 1, f >> wh
        y, f = f & (1 << xy) - 1, f >> xy
        x, f = f & (1 << xy) - 1, f >> xy
        data = ((v & (1 << rest) - 1) << -rest % 8).to_bytes((rest + 7) // 8, "big")
        a = (f >> 4 if frac else f) if adv else struct.unpack_from("<H", head, 0x1E)[0] >> 4 * frac
        glyphs[code] = Glyph(a, _signed(x, xy), _signed(y, xy), w, h, data)
    return Font(head, glyphs)


def write(font: Font) -> bytes:
    """Glyph ids follow the code points: glyph 1, the stock reader's stand-in for a missing letter, is the first."""
    codes = sorted(font.glyphs)
    if codes[0] != 0x20:
        raise ValueError("the first glyph is not the space")
    glyphs = [font.glyphs[c] for c in codes]
    # no wider than the stock's own fields unless a glyph needs it
    xy = max(font.head[0x26], *(max(v, ~v).bit_length() + 1 for g in glyphs for v in (g.x, g.y)))
    wh = max(font.head[0x27], *(max(g.w, g.h).bit_length() for g in glyphs))
    adv = max(8, *(g.adv.bit_length() for g in glyphs))
    if max(xy, wh) > 7:
        raise ValueError("a glyph is too big for the stock reader")
    bits = adv + 2 * xy + 2 * wh
    glyf, loca = bytearray(8), [8]  # glyph 0, none
    for g in glyphs:
        v = g.adv
        for value, width in ((g.x, xy), (g.y, xy), (g.w, wh), (g.h, wh)):
            v = v << width | value & (1 << width) - 1
        n = bits + len(g.data) * 8
        loca.append(len(glyf))
        glyf += ((v << len(g.data) * 8 | int.from_bytes(g.data, "big")) << -n % 8).to_bytes((n + 7) // 8, "big")

    runs: list[list[int]] = []  # [index of the first code, count]
    for i, code in enumerate(codes):
        if i and code == codes[i - 1] + 1:
            runs[-1][1] += 1
        else:
            runs.append([i, 1])
    ranges: list[list[int]] = []  # [first, count, sparse]
    for i, count in runs:
        last = ranges[-1] if ranges else None
        if count < MIN_RUN and last and last[2] and codes[i] - codes[last[0]] < 0xFFFF:
            last[1] += count
        else:
            ranges.append([i, count, count < MIN_RUN])
    cmap, lists = bytearray(), bytearray()
    for i, count, sparse in ranges:
        span = codes[i + count - 1] - codes[i] + 1
        at = 12 + 16 * len(ranges) + len(lists) if sparse else 0
        cmap += struct.pack("<IIHHHBx", at, codes[i], span, i + 1, count if sparse else 0, 3 if sparse else 2)
        if sparse:
            lists += struct.pack(f"<{count}H", *(c - codes[i] for c in codes[i:i + count]))

    def table(tag: bytes, body: bytes) -> bytes:
        body += bytes(-len(body) % 4)
        return struct.pack("<I4s", len(body) + 8, tag) + body

    head = bytearray(font.head)
    struct.pack_into("<H", head, 0xC, 3)
    head[0x22:0x25] = bytes((1, 1, 0))  # u32 loca, u16 glyph ids, whole-pixel advances
    head[0x26:0x29] = bytes((xy, wh, adv))
    return (bytes(head) + table(b"cmap", struct.pack("<I", len(ranges)) + cmap + lists)
            + table(b"loca", struct.pack(f"<I{len(loca)}I", len(loca), *loca)) + table(b"glyf", bytes(glyf[8:])))


def merge(stock: bytes, ours: bytes) -> bytes:
    """`stock` with every letter `ours` has: its own metrics, so no line of text moves. A digit font (`num*`, the only
    ones not packed) gets ours for the characters it has, and the space, which stands in for a missing one; its line is
    as high as the digits, so it grows by what ours are higher."""
    a, b = parse(stock), parse(ours)
    if a.bpp != b.bpp:
        raise ValueError("the two fonts differ in bits a pixel")
    if a.head[0x29] == 1:
        return write(Font(a.head, a.glyphs | b.glyphs))
    glyphs = {code: b.glyphs[code] for code in {0x20, *a.glyphs}}
    head = bytearray(a.head)
    head[0x29] = 1
    up, down = struct.unpack_from("<hh", head, 0x10)
    digits = [glyphs[code] for code in range(0x30, 0x3A)]
    struct.pack_into("<hh", head, 0x10, max(up, *(g.y + g.h for g in digits)), min(down, *(g.y for g in digits)))
    return write(Font(bytes(head), glyphs))


# fs.rs own_font opens the same; SDFS names are lower case. Of the digits only the widgets' (docs/firmwares.md "Ember")
OURS = re.compile(r"(font(?:18|24|28|30|32|34|36|44|48)|sans3[26])[a-z]?\.font|num(18m|24m|28m|36[lm])\.font", re.I)


def merged(stock: dict[str, bytes], folder: Path) -> dict[str, bytes]:
    """The stock's text fonts we have letters for, by name, with them: `folder` has one file a size (scripts/font-bake).
    The Watch 3 Pro's message font, sans36, is 2 bits a pixel: font36's letters at that."""
    def ours(size: str) -> bytes:
        return quarter((folder / "font36.font").read_bytes()) if size == "sans36" else (folder / f"{size}.font").read_bytes()
    return {name: merge(body, ours(m[1].lower() if m[1] else f"font{m[2][:2]}"))
            for name, body in stock.items() if (m := OURS.fullmatch(name))}


def quarter(font: bytes) -> bytes:
    """A font of 4 bits a pixel at 2."""
    f = parse(font)
    head = bytearray(f.head)
    head[0x25] = 2
    return write(Font(bytes(head), {code: glyph(g.adv, g.x, g.y, [[(v + 2) // 5 for v in row] for row in unpack(g, 4)], 2)
                                    for code, g in f.glyphs.items()}))


def glyph(adv: int, x: int, y: int, rows: list[list[int]], bpp: int) -> Glyph:
    """The stock reader reads no more of a packed bitmap than its unpacked size: a tiny one that packs to more gets
    blank rows below."""
    w = len(rows[0]) if rows else 0
    while len(data := compress(rows, bpp)) > (w * len(rows) * bpp + 7) // 8:
        rows, y = [*rows, [0] * w], y - 1
    return Glyph(adv, x, y, w, len(rows), data)


def compress(rows: list[list[int]], bpp: int) -> bytes:
    """LVGL 8.3's packing (its decompress() in lv_font_fmt_txt.c): each row XOR the one above, then runs. A value that
    equals the one before it starts a run: a 1 bit a further repeat, a 0 before the value that ends it. The 11th 1 is
    followed by a 6-bit N: 10 + N repeats in all, and the next value needs no 0."""
    seq = [v for row in rows[:1] for v in row]
    for above, row in zip(rows, rows[1:]):
        seq += [p ^ q for p, q in zip(above, row)]
    bits, i = [], 0
    while i < len(seq):
        n = 1
        while i + n < len(seq) and seq[i + n] == seq[i]:
            n += 1
        value = f"{seq[i]:0{bpp}b}"
        i += n
        while n:
            bits.append(value)
            if n == 1:
                break
            repeats = n - 2
            bits.append(value)
            if repeats <= 10:
                bits.append("1" * repeats + "0")
                break
            more = min(repeats - 10, 63)
            bits.append("1" * 11 + f"{more:06b}")
            n = repeats - 10 - more
    s = "".join(bits)
    s += "0" * (-len(s) % 8)
    return int("1" + s, 2).to_bytes(len(s) // 8 + 1, "big")[1:]


def unpack(g: Glyph, bpp: int) -> list[list[int]]:
    """The pixels of a packed glyph."""
    bits = "".join(f"{b:08b}" for b in g.data) + "0" * 64
    at, seq, total = 0, [], g.w * g.h

    def take(n: int) -> int:
        nonlocal at
        at += n
        return int(bits[at - n:at], 2) if at <= len(bits) else 0

    while len(seq) < total:
        v = take(bpp)
        seq.append(v)
        while len(seq) < total:
            follow = take(bpp)
            seq.append(follow)
            if follow != v:
                v = follow
                continue
            repeats = 0
            while repeats < 11 and take(1):
                repeats += 1
            seq += [v] * (repeats if repeats < 11 else 10 + take(6))
            break
    rows = [seq[y * g.w:(y + 1) * g.w] for y in range(g.h)]
    for above, row in zip(rows, rows[1:]):
        row[:] = [p ^ q for p, q in zip(above, row)]
    return rows
