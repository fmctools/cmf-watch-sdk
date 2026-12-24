"""The emoji built into the firmware (docs/emoji.md): the sheet in fw/emoji to the stock emoji font format, and that to
the ROM appended to app.bin."""
from pathlib import Path
import struct

from . import icon

HEAD = struct.Struct("<II8x")
ENTRY = struct.Struct("<IHHIHH")  # code point, w, h, offset, advance, y
SIDE = 30
GLYPH = SIDE * SIDE * 3
MAX_COUNT = 1024  # the index sits in RAM (16 B per glyph) from a small stock heap
ADVANCE, Y = 33, 7  # as every stock entry
# the stock text font draws code points up to here itself (2 bpp, no colour): a glyph there never shows
TEXT_FONT_END = 0x1F2FF
SAMPLES = 4  # per axis and output pixel when a bigger PNG is scaled down
# the stock reader loads this glyph at open and draws it for every emoji the font lacks (docs/emoji.md); without it
# the font's first glyph would stand in for them
MISSING = 0x1F53E
# skin tone modifiers fall in the emoji font too: blank and zero-width, 👍🏽 shows as 👍 (a tone with no entry would
# draw the MISSING box after it)
TONES = range(0x1F3FB, 0x1F400)


def pixel(r: int, g: int, b: int, a: int) -> bytes:
    """8-bit RGBA to the font's 24-bit alpha << 18 | red << 12 | green << 6 | blue, little-endian."""
    return ((a >> 2) << 18 | (r >> 2) << 12 | (g >> 2) << 6 | b >> 2).to_bytes(3, "little")


def scale(w: int, h: int, rgba: bytes) -> bytes:
    """A square RGBA image to SIDE x SIDE: the mean of SAMPLES^2 points per pixel, colour weighted by alpha."""
    if w != h:
        raise ValueError(f"{w}x{h} is not square")
    if w == SIDE:
        return rgba
    out = bytearray()
    for oy in range(SIDE):
        for ox in range(SIDE):
            acc = [0, 0, 0, 0]
            for sy in range(SAMPLES):
                y = min(h - 1, ((oy * SAMPLES + sy) * 2 + 1) * h // (2 * SIDE * SAMPLES))
                for sx in range(SAMPLES):
                    x = min(w - 1, ((ox * SAMPLES + sx) * 2 + 1) * w // (2 * SIDE * SAMPLES))
                    r, g, b, a = rgba[(y * w + x) * 4:(y * w + x) * 4 + 4]
                    acc[0] += r * a
                    acc[1] += g * a
                    acc[2] += b * a
                    acc[3] += a
            alpha = acc[3]
            n = SAMPLES * SAMPLES
            out += bytes((acc[0] // alpha, acc[1] // alpha, acc[2] // alpha, alpha // n) if alpha else (0, 0, 0, 0))
    return bytes(out)


def glyph(w: int, h: int, rgba: bytes) -> bytes:
    px = scale(w, h, rgba)
    return b"".join(pixel(*px[i:i + 4]) for i in range(0, len(px), 4))


def missing() -> bytes:
    """A grey outlined box, the stand-in for emoji the font lacks (MISSING)."""
    grey, clear = (154, 154, 154, 255), (0, 0, 0, 0)
    edge = lambda v: v in (4, 5, SIDE - 6, SIDE - 5)  # noqa: E731
    inside = lambda v: 4 <= v <= SIDE - 5  # noqa: E731
    return b"".join(pixel(*(grey if inside(x) and inside(y) and (edge(x) or edge(y)) else clear))
                    for y in range(SIDE) for x in range(SIDE))


def build(glyphs: dict[int, bytes]) -> bytes:
    """code point -> GLYPH bytes (glyph()) to a font, index ascending; MISSING is added when there is none, the
    TONES always, blank and zero-width."""
    glyphs = {MISSING: missing(), **glyphs, **{t: bytes(GLYPH) for t in TONES}}
    if not 1 <= len(glyphs) <= MAX_COUNT:
        raise ValueError(f"{len(glyphs)} glyphs; a font holds 1..{MAX_COUNT}")
    cps = sorted(glyphs)
    start = HEAD.size + ENTRY.size * len(cps)
    out = bytearray(HEAD.pack(0, len(cps)))
    for i, cp in enumerate(cps):
        if len(glyphs[cp]) != GLYPH:
            raise ValueError(f"U+{cp:04X}: {len(glyphs[cp])} bytes, not {GLYPH}")
        out += ENTRY.pack(cp, SIDE, SIDE, start + i * GLYPH, 0 if cp in TONES else ADVANCE, Y)
    for cp in cps:
        out += glyphs[cp]
    return bytes(out)


def rom(font: bytes) -> bytes:
    """A checked font as built into a firmware (wp2_core::emoji::Rom): the header and index as they are, each glyph's
    pixels as runs of up to 255 alike."""
    cps = check(font)
    head = HEAD.size + ENTRY.size * len(cps)
    for i in range(len(cps)):
        if ENTRY.unpack_from(font, HEAD.size + i * ENTRY.size)[3] != head + i * GLYPH:
            raise ValueError("glyphs out of index order")  # what build() writes; the ROM finds glyph i there
    starts, runs = [], bytearray()
    for g in range(len(cps)):
        starts.append(len(runs))
        px = font[head + g * GLYPH:head + (g + 1) * GLYPH]
        i = 0
        while i < len(px):
            n = 1
            while i + 3 * n < len(px) and n < 255 and px[i + 3 * n:i + 3 * n + 3] == px[i:i + 3]:
                n += 1
            runs += bytes((n,)) + px[i:i + 3]
            i += 3 * n
    starts.append(len(runs))
    body = font[:head] + struct.pack(f"<{len(starts)}I", *starts) + runs
    return b"WP2E" + struct.pack("<III", head + len(cps) * GLYPH, head, 16 + len(body)) + body


def check(data: bytes) -> list[int]:
    """The code points of a font the stock reader can take; it trusts the file and opens it at every boot, so ValueError says
    what would hurt it."""
    if len(data) < HEAD.size:
        raise ValueError("shorter than the header")
    zero, count = HEAD.unpack_from(data)
    if zero or data[8:16] != bytes(8) or not 1 <= count <= MAX_COUNT:
        raise ValueError("bad header")
    end = HEAD.size + count * ENTRY.size
    if len(data) < HEAD.size + count * (ENTRY.size + GLYPH):
        raise ValueError("shorter than its glyphs")
    cps, prev = [], 0
    for i in range(count):
        cp, w, h, off, _, _ = ENTRY.unpack_from(data, HEAD.size + i * ENTRY.size)
        if cp <= prev or cp > 0x10FFFF:
            raise ValueError(f"entry {i}: code points must ascend")
        if (w, h) != (SIDE, SIDE):
            raise ValueError(f"U+{cp:04X}: {w}x{h}, not {SIDE}x{SIDE}")
        if off < end or off + GLYPH > len(data):
            raise ValueError(f"U+{cp:04X}: pixels outside the file")
        cps.append(cp)
        prev = cp
    return cps


SHEET_COLUMNS = 32  # scripts/emoji-sheet


def from_sheet(png: Path) -> dict[int, bytes]:
    """The built-in emoji (fw/emoji, scripts/emoji-sheet): SIDE x SIDE cells of the sheet, SHEET_COLUMNS per row, one
    per character of the .txt next to it, in its order."""
    cps = [ord(c) for c in png.with_suffix(".txt").read_text().strip()]
    w, h, rgba = icon.read_png(png.read_bytes())
    if w != SHEET_COLUMNS * SIDE or h < -(-len(cps) // SHEET_COLUMNS) * SIDE:
        raise ValueError(f"{png}: {w}x{h} does not hold {len(cps)} cells of {SIDE} px, {SHEET_COLUMNS} a row")
    glyphs = {}
    for i, cp in enumerate(cps):
        x0, y0 = i % SHEET_COLUMNS * SIDE, i // SHEET_COLUMNS * SIDE
        cell = b"".join(rgba[((y0 + y) * w + x0) * 4:((y0 + y) * w + x0 + SIDE) * 4] for y in range(SIDE))
        glyphs[cp] = glyph(SIDE, SIDE, cell)
    return glyphs
