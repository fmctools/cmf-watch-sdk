"""Direct display (direct-cube): frames swap, survive a screen blank and wake, the crown exits, a relaunch draws again.
Needs target/{loader,direct-cube}.wp2app."""
import unittest
from unittest import skipUnless

from tests.e2e import harness
from tests import test_back_e2e as back
from tests.test_e2e import START


def running(emu):
    return emu.peek(START + 6, 1) != b"\xff"


def lit(frame):  # WHITE shows as (160, 160, 160) in the frame; the status clock alone is a few hundred px
    w, h, rgb = frame
    return sum(1 for i in range(0, len(rgb), 3) if rgb[i] > 100 and rgb[i + 1] > 100 and rgb[i + 2] > 100)


@skipUnless(harness.E2E, "set WP2_E2E=1 (needs the emulator, netsimd and gdb)")
class DirectCubeTest(unittest.TestCase):
    def assert_animates(self, emu, what):
        a = emu.frame()
        emu.sleep(1)
        b = emu.frame()
        self.assertGreater(lit(b), 1000, f"{what}: no cube on screen")
        self.assertNotEqual(a[2], b[2], f"{what}: the cube stands still")

    def test_cube_blank_exit_relaunch(self):
        with harness.installed(["loader", "direct-cube"], name="direct-cube") as (emu, port):
            back.ScreenOffTest.open(self, emu, port)
            emu.sleep(2)
            self.assert_animates(emu, "launch")
            back.save(emu, "direct-launch")

            back.ScreenOffTest.blank_and_wake(emu, port)
            self.assertTrue(running(emu), "the blank or the waking press stopped the app")
            self.assert_animates(emu, "after wake")
            back.save(emu, "direct-wake")

            emu.send("c 1", "c 0", pause=3)  # past WAKE_KEY_MS: a real press, the app returns
            self.assertFalse(running(emu), "the crown did not exit")

            back.tap_row(emu, 0)
            emu.sleep(2)
            self.assert_animates(emu, "relaunch")
            uart = emu.uart()
            self.assertNotIn("ZEPHYR FATAL ERROR", uart)
            self.assertEqual(uart.count("*** Booting Zephyr"), 1, "guest rebooted")
