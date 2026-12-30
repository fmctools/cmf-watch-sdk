"""/NAND2:, the FAT volume in res_e (stub nand2.rs, docs/recon.md "res_e as a second FAT volume"), on Ember. The fixture
NAND carries the stock res_e (the Exercise videos): the stub must leave it alone. With a res_e as Ember's OTA writes it
(here only the App Loader in it) the next boot makes the volume, moves the installed apps there and replaces the older
loader; new installs follow and the apps start from it. Needs target/ember/app-wp2.bin and target/loader.wp2app
(scripts/build-fw ember; WP2_NAND2_FW=cinder runs it on Cinder), target/hello.wp2app and target/vibration-lab.wp2app (scripts/build-app)."""
import json
import os
import struct
import unittest
from contextlib import contextmanager
from unittest import skipUnless

from tests.e2e import harness
from tests.e2e.netsim import netsim, paired_nor
from tests.test_demo_e2e import save_png
from wp2apps import firmware, package, paths

PART_GET = 0x100F727D
DISK_REGISTER = 0x100F4F09
DISK_NAND = 0x380019E8
DISK_READ, DISK_WRITE, DISK_IOCTL = 0x101BB773, 0x101BB7A1, 0x101BB7CF  # disk_access_write(name, buf, sector, n); ioctl 5 = CTRL_SYNC
ALLOC = 0x10146A3D
FS_UNLINK = 0x1010764D
S_SD = 0x1022D2EB  # "SD": a disk name no disk takes on the WP2
UI = b"ui_s"
TARGET = paths.ROOT / "target"
FW = os.environ.get("WP2_NAND2_FW", "ember")


def volume(port) -> str:
    return json.loads(harness.cli_out(["volume", "--hci-port", port]))["state"]


def write_res_e(emu, sdfs: bytes):
    """`sdfs` at res_e's start, through a raw disk over the partition."""
    entry = emu.call(PART_GET, 2, 14, thread=UI)
    off = struct.unpack("<I", emu.peek(entry + 0xC, 4))[0]
    sectors = -(-len(sdfs) // 0x200)
    d = bytearray(emu.peek(DISK_NAND, 0x20))
    d[0:8] = bytes(8)
    struct.pack_into("<I", d, 8, S_SD)
    struct.pack_into("<II", d, 0x10, off >> 9, sectors)
    disk = emu.call(ALLOC, 0x20, thread=UI)
    emu.poke(disk, bytes(d))
    assert emu.call(DISK_REGISTER, disk, thread=UI) == 0
    name = harness.STUB_RAM + 0xE20
    buf = emu.call(harness.UI_MEM_ALIGNED_ALLOC, 2, 64, sectors * 0x200, 0, thread=UI)
    emu.poke(name, b"SD\0")
    emu.poke(buf, sdfs.ljust(sectors * 0x200, b"\0"))
    assert emu.call(DISK_WRITE, name, buf, 0, sectors, thread=UI) == 0
    emu.call(DISK_IOCTL, name, 5, 0, thread=UI)
    emu.call(harness.UI_MEM_FREE, 2, buf, thread=UI)


def read_at(emu, path: bytes, off: int, size: int) -> bytes:
    file, name, buf = harness.STUB_RAM + 0xE40, harness.STUB_RAM + 0xE20, harness.STUB_RAM + 0xE70
    emu.poke(name, path + b"\0")
    emu.poke(file, bytes(0x2C))
    assert emu.call(harness.FS_OPEN, file, name, 1, thread=UI) == 0, path
    try:
        assert emu.call(harness.FS_SEEK, file, off, 0, thread=UI) == 0
        n = emu.call(harness.FS_READ, file, buf, size, thread=UI)
    finally:
        emu.call(harness.FS_CLOSE, file, thread=UI)
    return emu.peek(buf, n) if 0 < n <= size else b""


def reset(emu):
    boots = emu.uart().count("*** Booting Zephyr")
    emu.gdb("monitor system_reset")
    harness.wait_boot(emu, boots)
    uart = emu.uart()
    return uart[uart.rfind("*** Booting Zephyr"):]


@contextmanager
def with_apps(name, apps):
    """Ember on the stock res_e with an App Loader of version 1 and `apps`, then res_e as its OTA leaves it (before the
    reset that makes the volume); yields (emu, hci port)."""
    nor = firmware.stage_nor(paired_nor(), (TARGET / FW / "app-wp2.bin").read_bytes())
    with netsim() as port, harness.Emu(name, nor=nor, hci_port=port) as emu:
        emu.wait_uart("launcher enter", 60)
        emu.keep_awake()
        new = package.parse((TARGET / "loader.wp2app").read_bytes())
        old = emu.inputs / "loader-v1.wp2app"
        old.write_bytes(package.pack(new.image, name="loader", version=1, entry=new.entry, kind=new.kind, relocs=new.relocs))
        for path in (old, *(TARGET / f"{a}.wp2app" for a in apps)):
            harness.cli_out(["install", path, "--hci-port", port])
        # the stock res_e, 57 MB of SDFS past the reserve: the apps stay on /NAND:
        assert volume(port) == "blocked"
        harness.ready(emu)  # an idle guest after the BLE disconnect stalls emu.call
        assert not apps or harness.read_file(emu, b"/NAND:/wp2apps/0.pkg", 4)
        write_res_e(emu, firmware.sdfs({"L.pkg": (TARGET / "loader.wp2app").read_bytes()}))
        yield emu, port


def cut(emu, *stop):
    """Resets, lets the boot get into the move's first copy, then to the breakpoint `stop` sets, and resets there."""
    copy = harness.symbol(paths.ROOT / "fw/target/thumbv7em-none-eabi/release" / f"{FW}-wp2-stub", "nand2::copy")
    out = emu.gdb("monitor system_reset", f"tbreak *{copy:#x}", "continue", *stop, "continue", 'printf "cut at %x\\n", $pc',
                  "monitor system_reset")
    assert "cut at 10107" in out, out


@skipUnless(harness.E2E, "set WP2_E2E=1 (needs the emulator, netsimd and gdb)")
class Nand2Test(unittest.TestCase):
    def assertSame(self, emu, path, app):
        """Samples of the file against the package: res_e writes the FTL lost come back as the old videos' bytes."""
        want = (TARGET / f"{app}.wp2app").read_bytes()
        for off in [*range(0, len(want), 0x800), len(want) - 16]:
            self.assertEqual(read_at(emu, path, off, 16), want[off:off + 16], f"{path!r} at {off:#x}")

    def test_first_boot_moves_the_apps(self):
        with with_apps("nand2", ["hello"]) as (emu, port):
            boot = reset(emu)
            self.assertIn("/NAND:E check ok", boot)
            self.assertEqual(volume(port), "mounted")
            harness.ready(emu)
            self.assertIsNone(harness.read_file(emu, b"/NAND:/wp2apps/0.pkg", 4))
            self.assertSame(emu, b"/NAND2:/wp2apps/0.pkg", "hello")
            self.assertSame(emu, b"/NAND:/wp2apps/L.pkg", "loader")
            slots = json.loads(harness.cli_out(["list", "--hci-port", port]))["slots"]
            loader = package.parse((TARGET / "loader.wp2app").read_bytes())
            self.assertEqual((slots["0"]["name"], slots["L"]["version"]), ("hello", loader.version))
            # a new install goes to /NAND2:
            harness.cli_out(["install", TARGET / "vibration-lab.wp2app", "--hci-port", port])
            boot = reset(emu)
            self.assertIn("/NAND:E check ok", boot)
            self.assertEqual(volume(port), "mounted")
            harness.ready(emu)
            self.assertSame(emu, b"/NAND2:/wp2apps/0.pkg", "hello")
            self.assertSame(emu, b"/NAND2:/wp2apps/1.pkg", "vibration-lab")
            self.assertIsNone(harness.read_file(emu, b"/NAND:/wp2apps/1.pkg", 4))
            # hello starts from its row in the stock list, loaded from /NAND2:
            harness.to_app_list(emu, bottom=False)
            emu.send(f"t 1 233 {harness.APPS_ROW_Y}", f"t 0 233 {harness.APPS_ROW_Y}", pause=3)
            self.assertEqual(emu.peek(harness.STUB_RAM + 6, 1), b"\x00", "hello runs")
            save_png(paths.ROOT / "runs" / "nand2-hello.png", *emu.frame())
            self.assertEqual(emu.uart().upper().count("FATAL"), 0)

    def test_reads_between_writes(self):
        """The stock's sector cache wrote a page of /NAND2: it gave up for a /NAND: read to /NAND: (firmware.NAND2_CACHE)."""
        with with_apps("nand2-ftl", []) as (emu, port):
            reset(emu)
            self.assertEqual(volume(port), "mounted")
            harness.ready(emu)
            mem = emu.call(ALLOC, 0x400, thread=UI)
            out, src, name, buf = mem, mem + 0x40, mem + 0x80, mem + 0x200
            sectors = emu.call(harness.UI_MEM_ALIGNED_ALLOC, 2, 64, 0x8000, 0, thread=UI)

            def nand():
                """/NAND:'s first 32 KB of file data, where /NAND2:'s first files are on its own disk."""
                emu.poke(name, b"NAND\0")
                self.assertEqual(emu.call(DISK_READ, name, sectors, 520, 64, thread=UI), 0)
                return emu.peek(sectors, 0x8000)

            before = nand()
            emu.poke(out, bytes(0x80) + b"/NAND2:/wp2apps/t\0")
            self.assertEqual(emu.call(harness.FS_OPEN, out, name, 0x12, thread=UI), 0)
            emu.poke(name, b"/NAND:/wp2apps/L.pkg\0")
            self.assertEqual(emu.call(harness.FS_OPEN, src, name, 1, thread=UI), 0)
            for i in range(10):
                emu.poke(buf, bytes([0x40 + i]) * 0x200)
                self.assertEqual(emu.call(harness.FS_WRITE, out, buf, 0x200, thread=UI), 0x200)
                emu.call(harness.FS_SEEK, src, 0x2000 * i, 0, thread=UI)
                self.assertEqual(emu.call(harness.FS_READ, src, buf, 0x200, thread=UI), 0x200)
            for f in (src, out):
                self.assertEqual(emu.call(harness.FS_CLOSE, f, thread=UI), 0)
            self.assertEqual(nand(), before, "/NAND: is untouched")
            reset(emu)
            harness.ready(emu)
            got = [read_at(emu, b"/NAND2:/wp2apps/t", 0x200 * i + 0x100, 4) for i in range(10)]
            self.assertEqual(got, [bytes([0x40 + i]) * 4 for i in range(10)])

    def test_reset_in_the_move(self):
        """The watch goes down in the middle of a file, then between a whole copy and the original's delete."""
        with with_apps("nand2-cut", ["hello", "vibration-lab"]) as (emu, port):
            cut(emu, f"tbreak *{harness.FS_WRITE & ~1:#x}", "ignore $bpnum 3")  # hello is one 4 KB chunk, then vibration-lab
            # the original's delete: its path is "/NAND:/…", the unlink before a copy has "/NAND2:/…"
            cut(emu, f"tbreak *{FS_UNLINK & ~1:#x} if *(char *)($r0 + 5) == 0x3a")
            boot = reset(emu)
            self.assertIn("/NAND:E check ok", boot)
            self.assertEqual(volume(port), "mounted")
            harness.ready(emu)
            for slot, app in ((b"0", "hello"), (b"1", "vibration-lab")):
                self.assertIsNone(harness.read_file(emu, b"/NAND:/wp2apps/" + slot + b".pkg", 4))
                self.assertSame(emu, b"/NAND2:/wp2apps/" + slot + b".pkg", app)
            self.assertSame(emu, b"/NAND:/wp2apps/L.pkg", "loader")


if __name__ == "__main__":
    unittest.main()
