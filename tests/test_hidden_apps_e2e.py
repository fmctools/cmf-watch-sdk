"""Hiding stock apps (stub 43, Cinder and Ember; docs/firmwares.md "Hidden stock apps"): a long press on a stock row of the
app list opens the loader's sheet, "Hide" writes /NAND:/wp2apps/hide.cfg and pops back to the list without the row;
"Hidden apps" at the end of the stock Settings lists it, a tap there shows it again. Settings itself cannot be hidden.
Needs target/<firmware>/app-wp2.bin (scripts/build-fw), target/loader.wp2app and hello (scripts/build-app). Frames go to
runs/hidden/."""
import unittest
from unittest import skipUnless

from tests import test_grid_e2e as grid
from tests.e2e import harness
from tests.e2e.netsim import netsim, paired_nor
from tests.test_demo_e2e import save_png
from wp2apps import firmware, paths

OUT = paths.ROOT / "runs" / "hidden"
HIDDEN = b"/NAND:/wp2apps/hide.cfg"
LOADER, SETTINGS, SPO2, VITALITY = 0xF0, 0x44, 0x73, 0xE8
ROW_Y = lambda row: harness.APPS_ROW_Y + 104 * row
HIDE_Y = 284  # the sheet's first row (wp2-loader menu.rs SHEET_TOP)
FIRST_Y = 180  # the first row of the loader's list
LIST_END_Y = 340  # Settings with the app list at its end
LAST_ROW_Y = 330  # the last row of Settings with the list at its end


@skipUnless(harness.E2E, "set WP2_E2E=1 (needs the emulator, netsimd and gdb)")
class HiddenAppsTest(unittest.TestCase):
    def boot(self, name, fw):
        OUT.mkdir(parents=True, exist_ok=True)
        self.name = name
        nor = firmware.stage_nor(paired_nor(), (paths.ROOT / f"target/{fw}/app-wp2.bin").read_bytes())
        port = self.enterContext(netsim())
        emu = self.enterContext(harness.Emu(f"hidden-{name}", nor=nor, hci_port=port))
        emu.wait_uart("launcher enter", 60)
        emu.keep_awake()
        for app in ("loader", "hello"):
            harness.cli_out(["install", paths.ROOT / "target" / f"{app}.wp2app", "--hci-port", port])
        harness.ready(emu)
        return emu

    def shot(self, emu, n):
        save_png(OUT / f"{self.name}-{n}.png", *emu.frame())

    def tap(self, emu, x, y):
        emu.send(f"t 1 {x} {y}", f"t 0 {x} {y}", pause=3)

    def hold(self, emu, x, y):
        emu.send(f"t 1 {x} {y}", pause=1.5)
        emu.send(f"t 0 {x} {y}", pause=2)

    def mask(self, emu):
        return int.from_bytes(harness.read_file(emu, HIDDEN, 4) or b"", "little")

    def healthy(self, emu):
        uart = emu.uart()
        self.assertNotIn("FATAL", uart.upper())
        self.assertEqual(uart.count("*** Booting Zephyr"), 1, "guest rebooted")

    def hide_and_show(self, fw):
        emu = self.boot(fw, fw)
        harness.to_app_list(emu, bottom=False)
        self.shot(emu, "1-list")
        # rows: hello, Heart Rate, Blood Oxygen (stock row 3), Active Score
        self.hold(emu, 200, ROW_Y(2))
        self.assertEqual(harness.focused(emu), LOADER, "the long press did not open the sheet")
        self.shot(emu, "2-sheet")
        self.tap(emu, 233, HIDE_Y)
        self.assertEqual(self.mask(emu), 1 << 3)
        self.assertEqual(harness.focused(emu), harness.APPLIST_VIEW, "Hide did not pop back to the list")
        self.shot(emu, "3-hidden")
        self.tap(emu, 233, ROW_Y(2))
        self.assertEqual(harness.focused(emu), VITALITY, "Active Score is not in Blood Oxygen's place")

        # Settings, the last row of the list, has no sheet
        harness.ready(emu)
        harness.to_app_list(emu, bottom=True)
        self.shot(emu, "4-list-end")
        self.hold(emu, 200, LIST_END_Y)
        self.assertNotEqual(harness.focused(emu), LOADER, "Settings offers to be hidden")

        emu.call(harness.OPEN_VIEW, SETTINGS, 0)
        emu.sleep(2)
        for _ in range(12):
            harness.swipe(emu, 233, 400, 233, 120, pause=0.5)
        emu.sleep(2)
        self.shot(emu, "5-settings")
        self.tap(emu, 233, LAST_ROW_Y)
        self.assertEqual(harness.focused(emu), LOADER, "the row did not open the hidden apps")
        self.shot(emu, "6-hidden-apps")
        self.tap(emu, 233, FIRST_Y)
        self.assertEqual(self.mask(emu), 0)
        self.assertEqual(harness.focused(emu), LOADER)
        self.shot(emu, "7-none")
        harness.to_app_list(emu, bottom=False)
        self.shot(emu, "8-back")
        self.tap(emu, 233, ROW_Y(2))
        self.assertEqual(harness.focused(emu), SPO2, "Blood Oxygen did not come back")
        self.healthy(emu)

    def test_cinder(self):
        self.hide_and_show("cinder")

    def test_ember(self):
        self.hide_and_show("ember")

    def test_grid(self):
        emu = self.boot("grid", "cinder")
        grid.grid_view(emu)
        self.shot(emu, "1")
        self.hold(emu, *grid.CENTRE[2])  # hello, Heart Rate, Blood Oxygen
        self.assertEqual(harness.focused(emu), LOADER)
        self.shot(emu, "2-sheet")
        self.tap(emu, 233, HIDE_Y)
        self.assertEqual(self.mask(emu), 1 << 3)
        self.assertEqual(harness.focused(emu), harness.APPLIST_VIEW)
        self.shot(emu, "3-hidden")
        grid.tap(emu, 2)
        self.assertEqual(harness.focused(emu), VITALITY)
        self.healthy(emu)


if __name__ == "__main__":
    unittest.main()
