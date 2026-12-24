"""Double press of the crown (stub 25): the "Double press" row at the end of the stock Settings (fw/wp2-stub/src/
settings.rs) opens the loader's picker, a pick writes /NAND:/wp2apps/dbl.cfg and pops back to Settings, whose row then
shows the app; a double press on the face starts it, its back swipe returns to the stock app list (fw/wp2-stub/src/key.rs), a single press still opens the app list;
"Off" gives both presses back to the stock. Needs target/app-wp2.bin (scripts/build-fw) and the apps
(scripts/build-app). Frames go to the run directory."""
import json
import os
import unittest
from unittest import skipUnless

from tests.e2e import harness
from tests.test_demo_e2e import save_png

OFF_Y, LAST_Y = 180, 116  # picker rows: "Off", the actions, the apps; the last one with the list at its end (menu.rs)
RUNNING = harness.STUB_RAM + 6
DOUBLE = b"/NAND:/wp2apps/dbl.cfg"
FACE, SETTINGS = 16, 0x44
# the row with the list scrolled to its end: the last of 14 rows, above the bottom
ROW_Y = int(os.environ.get("WP2_DOUBLE_ROW_Y", "330"))


@skipUnless(harness.E2E, "set WP2_E2E=1 (needs the emulator, netsimd and gdb)")
class DoublePressTest(unittest.TestCase):
    def test_double_press(self):
        with harness.installed(["loader", "hello", "api-demo"], name="double-press") as (emu, port):
            harness.ready(emu)
            slots = {v["name"]: int(k) for k, v in json.loads(harness.cli_out(["list", "--hci-port", port]))["slots"].items()
                     if k != "L"}
            demo = slots["api-demo"]
            self.assertEqual(max(slots.values()), demo, "api-demo is not the picker's last row")
            shot = lambda n: save_png(emu.run / f"{n}.png", *emu.frame())
            tap = lambda y, pause=3: emu.send(f"t 1 233 {y}", f"t 0 233 {y}", pause=pause)
            press = lambda: emu.send("c 1", "c 0", pause=3)
            double = lambda: emu.send("c 1", "c 0", "c 1", "c 0", pause=4)

            def settings_end(name):
                harness.ready(emu)  # the "Paired" popup after `list` closed
                emu.call(harness.OPEN_VIEW, SETTINGS, 0)
                emu.sleep(2)
                for _ in range(12):
                    harness.swipe(emu, 233, 400, 233, 120, pause=0.5)
                emu.sleep(2)
                shot(name)

            settings_end("1-settings")
            tap(ROW_Y)
            self.assertEqual(harness.focused(emu), 0xF0, "the row did not open the picker")
            shot("2-picker")
            for _ in range(5):
                harness.swipe(emu, 233, 400, 233, 120, pause=0.5)
            emu.sleep(1)
            tap(LAST_Y)
            self.assertEqual(harness.read_file(emu, DOUBLE, 1), bytes([demo]))
            self.assertEqual(harness.focused(emu), SETTINGS, "the pick did not pop back to Settings")
            shot("3-settings-picked")

            press()  # Settings -> clock
            self.assertEqual(harness.focused(emu), FACE)
            press()  # one press: the app list, as the stock does
            self.assertEqual(harness.focused(emu), harness.APPLIST_VIEW)
            self.assertEqual(emu.peek(RUNNING, 1), b"\xff")
            press()  # back to the clock
            self.assertEqual(harness.focused(emu), FACE)

            double()
            shot("4-double")
            self.assertEqual(emu.peek(RUNNING, 1)[0], demo, "the double press did not start api-demo")
            # the back swipe from the rim: the app ends and the view pops to the stock app list the first press opened,
            # never to the loader's "Apps"
            emu.send(*(f"t 1 {x} 233" for x in range(40, 401, 60)), "t 0 400 233", pause=4)
            self.assertEqual(emu.peek(RUNNING, 1), b"\xff")
            self.assertEqual(harness.focused(emu), harness.APPLIST_VIEW, "the back swipe did not go back to the app list")
            press()  # app list -> clock
            shot("4b-back")

            settings_end("5-settings-again")
            tap(ROW_Y)
            tap(OFF_Y)
            self.assertIsNone(harness.read_file(emu, DOUBLE, 1))
            shot("6-settings-off")
            press()
            self.assertEqual(harness.focused(emu), FACE)
            double()
            self.assertEqual(emu.peek(RUNNING, 1), b"\xff", "a double press without a pick started an app")
            self.assertNotIn("FATAL", emu.uart().upper())


if __name__ == "__main__":
    unittest.main()
