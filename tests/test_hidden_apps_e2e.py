"""Hiding apps, stock (stub 43) and installed (stub 47) ones, in Cinder and Ember (docs/firmwares.md "Hidden apps"): a long
press on a row of the app list opens the loader's sheet, "Hide" writes /NAND:/wp2apps/hide.cfg and pops back to the list
without the row; "Hidden apps" at the end of the stock Settings lists it: a tap there shows it again, a long press opens
its sheet. Settings itself cannot be hidden. Needs target/<firmware>/app-wp2.bin (scripts/build-fw), target/loader.wp2app,
hello and api-demo (scripts/build-app). Frames go to runs/hidden/."""
import unittest
from unittest import skipUnless

from tests import test_grid_e2e as grid
from tests.e2e import harness
from tests.e2e.netsim import netsim, paired_nor
from tests.test_demo_e2e import save_png
from wp2apps import firmware, paths

OUT = paths.ROOT / "runs" / "hidden"
HIDDEN = b"/NAND:/wp2apps/hide.cfg"
LOADER, SETTINGS, HEART, SPO2, VITALITY = 0xF0, 0x44, 0xB2, 0x73, 0xE8
EXERCISE, NO_RECORDS = 0x6A, 0x6E
DEMO = 1 << 33  # api-demo, in slot 1
ROW_Y = lambda row: harness.APPS_ROW_Y + 104 * row
HIDE_Y = 284  # the sheet's first row (wp2-loader menu.rs SHEET_TOP); api-demo declares nothing, so its Hide or Show too
DELETE_Y = 406  # the row after it
SLOT1 = b"/NAND2:/wp2apps/1.pkg"
FIRST_Y = 180  # the first row of the loader's list
LIST_END_Y = 340  # Settings with the app list at its end
LAST_ROW_Y = 330  # the last row of Settings with the list at its end


@skipUnless(harness.E2E, "set WP2_E2E=1 (needs the emulator, netsimd and gdb)")
class HiddenAppsTest(unittest.TestCase):
    def boot(self, name, fw, apps=("hello",)):
        OUT.mkdir(parents=True, exist_ok=True)
        self.name = name
        nor = firmware.stage_nor(paired_nor(), (paths.ROOT / f"target/{fw}/app-wp2.bin").read_bytes())
        port = self.enterContext(netsim())
        emu = self.enterContext(harness.Emu(f"hidden-{name}", nor=nor, hci_port=port))
        emu.wait_uart("launcher enter", 60)
        emu.keep_awake()
        for app in ("loader", *apps):
            harness.cli_out(["install", paths.ROOT / "target" / f"{app}.wp2app", "--hci-port", port])
        harness.ready(emu)
        self.port = port
        return emu

    def shot(self, emu, n):
        save_png(OUT / f"{self.name}-{n}.png", *emu.frame())

    def tap(self, emu, x, y):
        emu.send(f"t 1 {x} {y}", f"t 0 {x} {y}", pause=3)

    def hold(self, emu, x, y):
        emu.send(f"t 1 {x} {y}", pause=1.5)
        emu.send(f"t 0 {x} {y}", pause=2)

    def mask(self, emu):
        emu.keep_awake()  # Settings sets the auto-sleep time again, and this QEMU cannot enter deep sleep
        return int.from_bytes(harness.read_file(emu, HIDDEN, 8) or b"", "little")

    def healthy(self, emu):
        uart = emu.uart()
        self.assertNotIn("FATAL", uart.upper())
        self.assertEqual(uart.count("*** Booting Zephyr"), 1, "guest rebooted")

    def hidden_apps(self, emu, shot):
        """Settings > Hidden apps"""
        emu.keep_awake()
        emu.call(harness.OPEN_VIEW, SETTINGS, 0)
        emu.sleep(2)
        for _ in range(12):
            harness.swipe(emu, 233, 400, 233, 120, pause=0.5)
        emu.sleep(2)
        self.shot(emu, shot)
        self.tap(emu, 233, LAST_ROW_Y)
        self.assertEqual(harness.focused(emu), LOADER, "the row did not open the hidden apps")
        emu.keep_awake()

    def hide_row(self, emu, row, mask):
        harness.to_app_list(emu, bottom=False)
        self.hold(emu, 200, ROW_Y(row))
        self.assertEqual(harness.focused(emu), LOADER, "the long press did not open the sheet")
        self.shot(emu, f"sheet-{row}")
        self.tap(emu, 233, HIDE_Y)
        self.assertEqual(self.mask(emu), mask)
        self.assertEqual(harness.focused(emu), harness.APPLIST_VIEW, "Hide did not pop back to the list")

    def hide_and_show(self, fw, bit, view, after):
        """Hides the list's third row, stock row `bit` with view `view`; `after` is the view of the row below it."""
        emu = self.boot(fw, fw)
        harness.to_app_list(emu, bottom=False)
        self.shot(emu, "1-list")
        self.hold(emu, 200, ROW_Y(2))
        self.assertEqual(harness.focused(emu), LOADER, "the long press did not open the sheet")
        self.shot(emu, "2-sheet")
        self.tap(emu, 233, HIDE_Y)
        self.assertEqual(self.mask(emu), 1 << bit)
        self.assertEqual(harness.focused(emu), harness.APPLIST_VIEW, "Hide did not pop back to the list")
        self.shot(emu, "3-hidden")
        self.tap(emu, 233, ROW_Y(2))
        self.assertEqual(harness.focused(emu), after, "the next row is not in its place")

        # Settings, the last row of the list, has no sheet
        harness.ready(emu)
        harness.to_app_list(emu, bottom=True)
        self.shot(emu, "4-list-end")
        self.hold(emu, 200, LIST_END_Y)
        self.assertNotEqual(harness.focused(emu), LOADER, "Settings offers to be hidden")

        self.hidden_apps(emu, "5-settings")
        self.shot(emu, "6-hidden-apps")
        self.tap(emu, 233, FIRST_Y)
        self.assertEqual(self.mask(emu), 0)
        self.assertEqual(harness.focused(emu), LOADER)
        self.shot(emu, "7-none")
        harness.to_app_list(emu, bottom=False)
        self.shot(emu, "8-back")
        self.tap(emu, 233, ROW_Y(2))
        self.assertEqual(harness.focused(emu), view, "the app did not come back")
        self.healthy(emu)

    def test_cinder(self):
        self.hide_and_show("cinder", 3, SPO2, VITALITY)  # hello, Heart Rate, Blood Oxygen, Active Score

    def test_ember(self):
        self.hide_and_show("ember", 1, NO_RECORDS, HEART)  # hello, Exercise, Exercise Records, Heart Rate

    def test_installed(self):
        """api-demo and a stock app hidden together; the sheet over "Hidden apps" shows the one and deletes the other."""
        emu = self.boot("installed", "cinder", ("hello", "api-demo"))
        self.hide_row(emu, 1, DEMO)  # rows: hello, api-demo, Heart Rate, Blood Oxygen
        self.shot(emu, "1-hidden")
        self.hide_row(emu, 2, DEMO | 1 << 3)  # rows: hello, Heart Rate, Blood Oxygen
        self.tap(emu, 233, ROW_Y(1))
        self.assertEqual(harness.focused(emu), HEART, "Heart Rate is not in api-demo's place")
        # the stock's Heart Rate sets the auto-sleep time back as it closes: the button counts as a touch
        emu.send("c 1", "c 0", pause=2)

        harness.ready(emu)
        self.hidden_apps(emu, "2-settings")
        self.shot(emu, "3-list")  # Api Demo, Blood Oxygen
        self.hold(emu, 200, FIRST_Y + 128)
        self.shot(emu, "4-stock-sheet")
        self.assertEqual(self.mask(emu), DEMO | 1 << 3, "the long press showed the app")
        self.tap(emu, 233, HIDE_Y)
        self.assertEqual(self.mask(emu), DEMO)
        self.hold(emu, 200, FIRST_Y)
        self.shot(emu, "5-app-sheet")
        self.tap(emu, 233, HIDE_Y)
        self.assertEqual(self.mask(emu), 0)
        self.assertEqual(harness.focused(emu), LOADER)
        self.shot(emu, "6-none")

        self.hide_row(emu, 1, DEMO)
        self.hidden_apps(emu, "7-settings")
        self.hold(emu, 200, FIRST_Y)
        self.tap(emu, 233, DELETE_Y)
        self.shot(emu, "8-deleted")
        self.assertEqual(self.mask(emu), 0, "the deleted app is still hidden")
        self.assertIsNone(harness.read_file(emu, SLOT1, 8))
        self.healthy(emu)

    def test_removed_over_ble(self):
        """An update keeps the app hidden, the phone's DELETE does not: installed again, it shows. Then the grid."""
        emu = self.boot("ble", "ember", ("hello", "api-demo"))
        demo = ["install", paths.ROOT / "target/api-demo.wp2app", "--hci-port", self.port]
        self.hide_row(emu, 1, DEMO)
        harness.ready(emu)
        harness.cli_out(demo)
        harness.ready(emu)
        self.assertEqual(self.mask(emu), DEMO, "an update showed the app")
        grid.grid_view(emu)
        self.shot(emu, "1-grid")
        grid.tap(emu, 1)  # hello, Exercise
        self.assertEqual(harness.focused(emu), EXERCISE, "the grid shows the hidden app")
        harness.ready(emu)
        harness.cli_out(["remove", "--slot", "1", "--hci-port", self.port])
        harness.ready(emu)
        self.assertEqual(self.mask(emu), 0)
        harness.cli_out(demo)
        harness.ready(emu)
        grid.open_grid(emu)
        self.shot(emu, "2-grid")
        grid.tap(emu, 1)
        self.assertEqual(harness.focused(emu), LOADER, "api-demo did not come back")
        self.healthy(emu)

    def test_face(self):
        """hello as the watch face stays it when hidden; its sheet over "Hidden apps" gives the face back to the stock."""
        emu = self.boot("face", "cinder")

        def face():
            emu.keep_awake()
            return harness.read_file(emu, b"/NAND:/wp2apps/face", 1)

        def sheet_tap(n, y):  # its rows: Widget, Page, Watch face, Hide or Show, Delete, Cancel; 36 px a notch
            emu.send(*["r -80"] * 10, pause=2)
            self.shot(emu, n)
            self.tap(emu, 233, y)
        face_y, hide_y = (228 + 122 * i + 56 - 360 for i in (2, 3))
        harness.to_app_list(emu, bottom=False)
        self.hold(emu, 200, ROW_Y(0))
        sheet_tap("1-sheet", face_y)
        self.assertEqual(face(), b"\0")
        harness.to_app_list(emu, bottom=False)
        self.hold(emu, 200, ROW_Y(0))
        sheet_tap("2-sheet", hide_y)
        self.assertEqual((self.mask(emu), face()), (1 << 32, b"\0"))
        harness.ready(emu)
        self.shot(emu, "3-face")
        self.assertEqual(emu.peek(harness.STUB_RAM + 6, 1), b"\0", "the hidden app is not the face")
        self.hidden_apps(emu, "4-settings")
        self.hold(emu, 200, FIRST_Y)
        sheet_tap("5-sheet", face_y)
        self.assertIsNone(face())
        self.assertEqual(self.mask(emu), 1 << 32)
        self.healthy(emu)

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
