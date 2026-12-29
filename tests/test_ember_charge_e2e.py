"""Ember's charging screen by @krtkygpta (fw/wp2-stub/src/charge.rs) in place of the stock's charger box: what it shows,
the ways it closes, a call over it, and that nothing is left behind. Needs target/ember/app-wp2.bin (scripts/build-fw
ember). Frames go to runs/ember-charge/."""
import struct
import unittest
from unittest import skipUnless

from tests.e2e import harness
from tests.test_demo_e2e import save_png
from tests.test_e2e import BTCALL_MSGBOX, MSGBOX_CLOSE, MSGBOX_POPUP
from wp2apps import firmware, paths

OUT = paths.ROOT / "runs" / "ember-charge"
CHARGE, BOX_IDS = 0x106, 0x3800FAF6
FACE, BOXES = 0x10, 62


@skipUnless(harness.E2E, "set WP2_E2E=1 (needs the emulator and gdb)")
class EmberChargeTest(unittest.TestCase):
    def test_charging_screen(self):
        OUT.mkdir(parents=True, exist_ok=True)
        nor = firmware.stage_nor(harness.stock_nor(), (paths.ROOT / "target/ember/app-wp2.bin").read_bytes())
        with harness.Emu("ember-charge", nor=nor) as emu:
            emu.wait_uart("launcher enter", 400)
            harness.ready(emu)

            def shot(name):
                w, h, px = harness.round_panel(*emu.frame())
                save_png(OUT / f"{name}.png", w, h, px)
                return lambda x, y: tuple(px[(y * w + x) * 3:][:3])

            def is_ours(name):
                at = shot(name)
                lit, track = at(459, 233), at(6, 233)  # 69 %: 3 o'clock is charged, 9 o'clock is not
                self.assertGreater(max(lit), 80, f"{name}: the arc")
                self.assertTrue(0 < max(track) < 40, f"{name}: the arc's track {track}")
                white = sum(min(at(x, y)) > 140 for x in range(170, 300) for y in range(110, 360))
                self.assertGreater(white, 3000, f"{name}: the digits")

            def opened(box=CHARGE):
                harness.wait_popup(emu, True)
                emu.sleep(2)
                self.assertEqual(harness.focused(emu), BOXES)
                self.assertEqual(struct.unpack("<H", emu.peek(BOX_IDS, 2))[0], box)

            def closed():
                harness.wait_popup(emu, False)
                emu.keep_awake()  # the stock leaves 5 s after the charger's box
                self.assertEqual(harness.focused(emu), FACE)
                return harness.settle(emu)[0]

            harness.popup(emu)
            opened()
            is_ours("plugged")
            harness.close_popup(emu)
            free = closed()

            emu.call(MSGBOX_POPUP, CHARGE, 0)
            opened()
            is_ours("again")
            emu.send("t 1 233 233", "t 0 233 233", pause=0)
            self.assertEqual(closed(), free, "it leaks")

            # a call takes the panel, as from the stock's screen (it has no data here: a black box)
            emu.call(MSGBOX_POPUP, CHARGE, 0)
            opened()
            emu.keep_awake()
            emu.call(MSGBOX_POPUP, BTCALL_MSGBOX, 0)
            opened(BTCALL_MSGBOX)
            self.assertLess(max(shot("call")(459, 233)), 10, "the charging screen covers the call")
            emu.keep_awake()  # this QEMU cannot enter deep sleep
            emu.call(MSGBOX_CLOSE, BTCALL_MSGBOX, 0)
            emu.sleep(2)
            # the face, or our screen again if the panel went dark in the call and woke
            self.assertIn(harness.focused(emu), (FACE, BOXES))

            uart = emu.uart()
            self.assertNotIn("FATAL", uart.upper())
            self.assertEqual(uart.count("*** Booting Zephyr"), 1, "guest rebooted")


if __name__ == "__main__":
    unittest.main()
