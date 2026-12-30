"""An install into the loader or the face app while that app is the watch face on screen (stub 38, wp2-stub update.rs):
the stock's upgrade screen covers it with the percent, the button does not close it, and when the install ends the face
starts from the new files. A host that goes silent loses the screen, and its late END still restarts the face.
Needs target/app-wp2.bin (scripts/build-fw), target/cinder/app-wp2.bin (scripts/build-fw cinder), target/loader.wp2app,
target/loader-v2.wp2app (the same with a higher --version: the firmware puts its own over a lower one) and face-clock
(scripts/build-app). Frames go to runs/face-update/."""
import asyncio
import struct
import unittest
import zlib
from unittest import skipUnless

from tests.e2e import harness
from tests.e2e.netsim import netsim, paired_nor
from tests.test_chan_key_e2e import k_session
from tests.test_demo_e2e import save_png
from wp2apps import firmware, h4, install, package, paths

OUT = paths.ROOT / "runs" / "face-update"
RUNNING, FOCUS, RELOAD, UPDATE_AT = (harness.STUB_RAM + off for off in (6, 0xB64, 0xB65, 0xD54))  # layout.rs
POPUP_ID = harness.POPUP_FLAGS + 2
SCREEN, PERCENT = 0x114, 0x3804852C  # docs/recon.md, "Upgrade screen"
CLOCK_VIEW = 0x10


@skipUnless(harness.E2E, "set WP2_E2E=1 (needs the emulator, netsimd and gdb)")
class FaceUpdateTest(unittest.TestCase):
    def test_fmc(self):
        self.update_under_the_face("fmc", paths.ROOT / "target/app-wp2.bin")

    def test_cinder(self):
        self.update_under_the_face("cinder", paths.ROOT / "target/cinder/app-wp2.bin")

    def update_under_the_face(self, name, app):
        OUT.mkdir(parents=True, exist_ok=True)
        pkg = lambda n: (paths.ROOT / "target" / f"{n}.wp2app").read_bytes()
        nor = firmware.stage_nor(paired_nor(), app.read_bytes())
        with netsim() as port, harness.Emu(f"{name}-face-update", nor=nor, hci_port=port) as emu:
            emu.wait_uart("launcher enter", 60)
            emu.keep_awake()
            for n in ("loader", "face-clock"):
                harness.cli_out(["install", paths.ROOT / "target" / f"{n}.wp2app", "--hci-port", port])
            harness.open_menu(emu)
            emu.send("t 1 200 180", pause=1.5)
            emu.send("t 0 200 180", pause=2)
            emu.send("t 1 233 290", "t 0 233 290", pause=3)  # Watch face
            emu.send("c 1", "c 0", pause=4)

            def shot(step):
                w, h, rgb = harness.round_panel(*emu.frame())
                save_png(OUT / f"{name}-{step}.png", w, h, rgb)
                return sum(b > 16 for b in rgb) // 3

            def screen():
                return emu.peek(harness.POPUP_FLAGS, 1)[0] & 1 and struct.unpack("<H", emu.peek(POPUP_ID, 2))[0] == SCREEN

            def on_face(step):
                self.assertFalse(screen(), f"{step}: the upgrade screen is still there")
                self.assertEqual(harness.focused(emu), CLOCK_VIEW, step)
                self.assertEqual((emu.peek(FOCUS, 1), emu.peek(RUNNING, 1)), (b"\x01", b"\x00"), step)
                self.assertEqual(emu.peek(RELOAD, 1), b"\x00", f"{step}: the old files still run")
                self.assertGreater(shot(step), 500, f"{step}: black face")

            async def send(s, slot, data, start, stop):
                if start == 0:
                    await install._call(s, install.BEGIN, struct.pack("<BII", slot, len(data), zlib.crc32(data)))
                for off, part in install.chunks(data):
                    if start <= off < stop:
                        await install._call(s, install.DATA, struct.pack("<I", off) + part)
                if stop >= len(data):
                    await install._call(s, install.END, b"\0")

            async def run():
                pause = lambda t: asyncio.to_thread(emu.sleep, t)
                async with h4.gatt_over_h4(port) as gatt, k_session(gatt) as s:
                    await pause(1)
                    on_face("1-face")
                    loader, clock = pkg("loader-v2"), pkg("face-clock")

                    await send(s, install.LOADER_SLOT, loader, 0, len(loader) // 2)
                    await pause(2)
                    shot("2-updating")
                    self.assertTrue(screen(), "no upgrade screen")
                    self.assertIn(emu.peek(PERCENT, 1)[0], (49, 50, 51))
                    await asyncio.to_thread(emu.send, "c 1", "c 0", pause=2)
                    self.assertTrue(screen(), "the button closed it")
                    # the host starts over
                    await send(s, install.LOADER_SLOT, loader, 0, len(loader))
                    await pause(3)
                    on_face("3-new-loader")
                    self.assertEqual((await install.info(s, install.LOADER_SLOT)).version, package.parse(loader).version)

                    mark = len(emu.uart())
                    await send(s, 0, clock, 0, len(clock))  # the face app itself
                    await pause(3)
                    on_face("4-new-app")
                    self.assertIn(f"view {CLOCK_VIEW} layout", emu.uart()[mark:], "the face did not start again")

                    half = len(clock) // 2
                    await send(s, 0, clock, 0, half)
                    await pause(3)
                    self.assertTrue(screen())
                    shot("5-updating-app")
                    await pause(16)
                    on_face("6-silent-host")
                    self.assertEqual(emu.peek(UPDATE_AT, 4), bytes(4))
                    sent = next(off for off, _ in install.chunks(clock) if off >= half)
                    await send(s, 0, clock, sent, len(clock))
                    await pause(3)
                    on_face("7-late-end")

            asyncio.run(run())
            uart = emu.uart()
            self.assertEqual(uart.count("*** Booting Zephyr"), 1, "the watch rebooted")
            self.assertNotIn("FATAL", uart.upper())


if __name__ == "__main__":
    unittest.main()
