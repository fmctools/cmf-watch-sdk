"""An app that breaks (sdk/examples/crash-probe, 0.5 s after its start) does not take the watch with it: a CPU fault
ends the app, and one that resets the watch from the face or a page next to it is not started again after two boots
(wp2-loader crash.rs). Needs target/app-wp2.bin and target/loader.wp2app (scripts/build-fw), crash-probe
(scripts/build-app). Frames go to runs/crash/. Each test takes about a minute: run them in parallel."""
import unittest
from unittest import skipUnless

from tests.e2e import harness
from tests.test_demo_e2e import save_png
from wp2apps import paths

OUT = paths.ROOT / "runs" / "crash"
FACE, FACE_FLAG = b"/NAND:/wp2apps/face", b"/NAND:/wp2apps/face.grd"
RESET = b"/NAND:/wp2apps/0_reset"
RUNNING = harness.STUB_RAM + 6
CLOCK_VIEW = 0x10
BOOT = "*** Booting Zephyr"


def boots(emu) -> int:
    return emu.uart().count(BOOT)


@skipUnless(harness.E2E, "set WP2_E2E=1 (needs the emulator, netsimd and gdb)")
class CrashTest(unittest.TestCase):
    def setUp(self):
        OUT.mkdir(parents=True, exist_ok=True)

    def assert_stock_face(self, emu):
        self.assertEqual(harness.focused(emu), CLOCK_VIEW)
        self.assertEqual(emu.peek(RUNNING, 1), b"\xff", "the broken face still runs")
        self.assertIsNone(harness.read_file(emu, FACE, 1), "the broken app is still the face")

    def test_fault_in_the_menu(self):
        with harness.installed(["loader", "crash-probe"], "crash-menu") as (emu, _):
            harness.open_menu(emu)
            before = boots(emu)
            for i in range(2):  # the vectors are the stock's again and taken again
                emu.send("t 1 200 180", "t 0 200 180", pause=1.5)
                save_png(OUT / f"menu-{i}.png", *emu.frame())
                emu.sleep(3)
                self.assertEqual(emu.peek(RUNNING, 1), b"\xff")
            self.assertEqual(boots(emu), before, "the watch rebooted")
            save_png(OUT / "menu-after.png", *emu.frame())

    def test_fault_in_the_face(self):
        with harness.installed(["loader", "crash-probe"], "crash-face") as (emu, port):
            harness.ready(emu)
            harness.write_file(emu, FACE, 0, b"\0", create=True)
            harness.reboot(emu, port)
            before = boots(emu)
            emu.sleep(12)
            self.assertEqual(boots(emu), before, "the watch rebooted")
            save_png(OUT / "face.png", *emu.frame())
            self.assert_stock_face(emu)
            self.assertIsNone(harness.read_file(emu, FACE_FLAG, 8))

    def test_fault_in_a_page(self):
        with harness.installed(["loader", "crash-probe"], "crash-page") as (emu, port):
            harness.ready(emu)
            before = boots(emu)
            harness.cli_out(["cards", "set", "view:0xF8", "--hci-port", port])
            emu.sleep(5)
            harness.ready(emu)
            self.assertEqual(harness.focused(emu), CLOCK_VIEW)
            harness.swipe(emu, 60, 233, 400, 233, steps=8)
            save_png(OUT / "page.png", *emu.frame())
            self.assertEqual(emu.peek(RUNNING, 1), b"\xff")
            self.assertEqual(boots(emu), before, "the watch rebooted")

    def test_reset_in_the_face(self):
        with harness.installed(["loader", "crash-probe"], "crash-reset") as (emu, port):
            harness.ready(emu)
            harness.write_file(emu, RESET, 0, b"\1", create=True)
            harness.write_file(emu, FACE, 0, b"\0", create=True)
            before = boots(emu)
            harness.reboot(emu, port)
            emu.sleep(20)
            emu.keep_awake()
            # the reboot, and the one reset it takes to see that the face is bad
            self.assertEqual(boots(emu), before + 2)
            save_png(OUT / "reset.png", *emu.frame())
            self.assert_stock_face(emu)


if __name__ == "__main__":
    unittest.main()
