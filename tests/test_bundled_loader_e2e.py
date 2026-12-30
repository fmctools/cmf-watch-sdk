"""The firmware brings its App Loader (wp2-core bundled.rs): on a watch without one, the first boot installs it and it
runs; an older one is replaced at the next boot, the same or a newer one stays. FMC on both watches and Ember on the Watch
3 Pro (on the Watch Pro 2 Ember has it in res_e: tests/test_nand2_e2e.py). Needs scripts/build-fw fmc and ember."""
import struct
import unittest
from unittest import mock, skipUnless

from tests import test_ember_wp3_e2e as wp3
from tests.e2e import harness
from tests.test_demo_e2e import save_png
from tests.test_nand2_e2e import UI, read_at
from wp2apps import package, paths

TARGET = paths.ROOT / "target"
L_PKG = b"/NAND:/wp2apps/L.pkg"
WP3 = dict(wp3.ADDRESSES, FS_OPEN=0x10115F19, FS_CLOSE=0x101160C9, FS_READ=0x10116121, FS_SEEK=0x101161D9,
           FS_WRITE=0x1011617D)


def header(loader: bytes, version: int) -> bytes:
    """`loader`'s 64-byte header with another version: all the stub reads of an installed one."""
    pkg = package.parse(loader)
    return package.pack(pkg.image, name=pkg.name, version=version, entry=pkg.entry, kind=pkg.kind, relocs=pkg.relocs,
                        model=pkg.model)[:64]


@skipUnless(harness.E2E, "set WP2_E2E=1 (needs the emulator and gdb)")
class BundledLoaderTest(unittest.TestCase):
    def write(self, emu, data: bytes):
        """The first bytes of the installed loader."""
        file, name, buf = (harness.STUB_RAM + off for off in (0xE40, 0xE20, 0xE70))
        emu.poke(name, L_PKG + b"\0")
        emu.poke(file, bytes(0x2C))
        emu.poke(buf, data)
        self.assertEqual(emu.call(harness.FS_OPEN, file, name, 2, thread=UI), 0)
        self.assertEqual(emu.call(harness.FS_WRITE, file, buf, len(data), thread=UI), len(data))
        self.assertEqual(emu.call(harness.FS_CLOSE, file, thread=UI), 0)

    def check(self, emu, loader: bytes, view: int):
        def installed():
            for off in [*range(0, len(loader), 0x4000), len(loader) - 16]:
                self.assertEqual(read_at(emu, L_PKG, off, 32), loader[off:off + 32], f"at {off:#x}, size {len(loader):#x}")

        def reset():
            boots = emu.uart().count("*** Booting Zephyr")
            emu.qmp.request("system_reset")
            harness.wait_boot(emu, boots) if view == 0xF0 else self.wait_wp3(emu, boots)
            emu.sleep(3)

        installed()
        emu.call(harness.OPEN_VIEW, view, 0)
        emu.sleep(2)
        save_png(paths.ROOT / "runs" / f"{self._testMethodName}.png", *emu.frame())
        self.assertNotEqual(harness.u32(emu, harness.STUB_RAM + harness.LOADER_BLOCK_OFF), 0, "the loader runs")
        version = package.parse(loader).version
        self.write(emu, header(loader, version - 1))
        reset()
        installed()
        newer = header(loader, version + 1)
        self.write(emu, newer)
        reset()
        self.assertEqual(read_at(emu, L_PKG, 0, 64), newer)
        self.assertNotIn("FATAL", emu.uart().upper())

    def wait_wp3(self, emu, boots):
        for _ in range(400):
            uart = emu.uart()
            if uart.count("*** Booting Zephyr") > boots and "launcher enter" in uart[uart.rfind("*** Booting Zephyr"):]:
                return
            harness.time.sleep(0.3)
        raise TimeoutError("no reboot to the launcher")

    def test_fmc_wp2(self):
        with harness.Emu("bundled-wp2", nor=harness.patched_nor()) as emu:
            emu.wait_uart("launcher enter", 90)
            emu.keep_awake()
            self.check(emu, (TARGET / "loader.wp2app").read_bytes(), 0xF0)

    def wp3(self, app, res_e):
        with mock.patch.multiple(harness, **WP3), wp3.Emu(self._testMethodName[5:], app, res_e) as emu:
            self.check(emu, (TARGET / "loader-wp3.wp2app").read_bytes(), 0x147)

    def test_fmc_wp3(self):
        self.wp3(TARGET / "app-wp3.bin", None)

    def test_ember_wp3(self):
        self.wp3(wp3.APP, wp3.RES_E)


if __name__ == "__main__":
    unittest.main()
