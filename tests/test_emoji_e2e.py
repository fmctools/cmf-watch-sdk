"""Emoji (docs/emoji.md, stub 30): FMC boots with its built-in emoji (fw/emoji, served from flash): the stock emoji font
reader, the one sans32 draws notifications with, has their index. The emoji pack of stubs 15..32 is gone: its slot is
refused, and the files an old stub left are deleted at boot, unread. The emulator cannot draw the glyphs (alpha images
stop it) and calling the reader through gdb on a stock thread's stack is not safe, so the test reads the reader's index
in RAM: the code points and file offsets it will fetch pixels by. Needs target/app-wp2.bin and target/loader.wp2app
(scripts/build-fw)."""
import asyncio
import struct
import unittest
from unittest import skipUnless

from tests.e2e import harness
from wp2apps import cli, emoji, install, paths

EMOJI_FONT = 0x380436F8  # the stock reader's single font object: +0x30 index, +0x34 count, +0x48 open
PACK_SLOT = 0xFD
PACK_FILES = (b"/NAND:/wp2apps/M.pkg", b"/NAND:/wp2apps/M.new")


def index(emu) -> bytes | None:
    """The index the reader loaded at boot, None when the font is not open."""
    base, count = struct.unpack("<2I", emu.peek(EMOJI_FONT + 0x30, 8))
    return emu.peek(base, count * emoji.ENTRY.size) if harness.u32(emu, EMOJI_FONT + 0x48) == 1 else None


def font_index(data: bytes) -> bytes:
    count = struct.unpack_from("<I", data, 4)[0]
    return data[emoji.HEAD.size:emoji.HEAD.size + count * emoji.ENTRY.size]


BUILT_IN = font_index(emoji.build(emoji.from_sheet(paths.ROOT / "fw/emoji/twemoji.png")))


@skipUnless(harness.E2E, "set WP2_E2E=1 (needs the emulator, netsimd, gdb and llvm-nm)")
class EmojiTest(unittest.TestCase):
    def test_built_in_and_no_pack(self):
        with harness.installed(["loader"], name="emoji") as (emu, port):
            self.assertEqual(index(emu), BUILT_IN)  # read from flash through the stub's file table
            self.assertNotIn("wrong default emoji code", emu.uart())

            args = type("Args", (), {"hci_port": port, "address": None})()
            pack = emoji.build({0x1F600: bytes(emoji.GLYPH)})
            for call in (lambda s: install.upload(s, PACK_SLOT, pack), lambda s: install.remove(s, PACK_SLOT)):
                with self.assertRaisesRegex(ValueError, "BAD_REQUEST"):
                    asyncio.run(cli.with_watch(args, call))
                harness.ready(emu)

            for path in PACK_FILES:  # an installed pack and one that waits for this boot
                harness.write_file(emu, path, 0, pack[:64], create=True)
                self.assertEqual(harness.read_file(emu, path, 64), pack[:64])
            harness.reboot(emu, port)
            harness.ready(emu)
            self.assertEqual(index(emu), BUILT_IN)
            self.assertEqual([harness.read_file(emu, path, 64) for path in PACK_FILES], [None, None])


if __name__ == "__main__":
    unittest.main()
