"""An app as the watch face (stub 20, wp2-stub view.rs wp2_face_presenter): the long-press sheet's "Watch face" row
makes hello the face (the clock view 16 runs it through the loader), the row again gives the stock face back, and
deleting the face app over BLE leaves the stock face. The always-on display of face-clock: its grey frame gets to the panel
and follows the minutes. With an app page next to the face app the one on screen has the loader (stub 35, FMC and
Cinder). Needs target/app-wp2.bin (scripts/build-fw), target/cinder/app-wp2.bin (scripts/build-fw cinder),
target/loader.wp2app, hello and face-clock (scripts/build-app). Frames go to runs/face-app/."""
import time
import unittest
from unittest import skipUnless

from tests.e2e import harness
from tests.e2e.netsim import netsim, paired_nor
from tests.test_demo_e2e import save_png
from wp2apps import firmware, paths

OUT = paths.ROOT / "runs" / "face-app"
RUNNING = harness.STUB_RAM + 6
OWNER = harness.STUB_RAM + 0xB62  # StubRam.loader_view
ROW_Y = lambda row: harness.APPS_ROW_Y + 104 * row
CLOCK_VIEW = 0x10
ONLY_ROW_Y = 290  # its first row, not scrolled
UX2SYS_SET = 0x100E08B9
AOD_MODE, AOD_FROM, AOD_TO = 0x6D, 0x6F, 0x70  # mode 1: on between the two minutes, all day when they are equal
SCRATCH = harness.STUB_RAM + 0xE20
FACE_ROW_Y = 328  # the sheet's third row (Watch face) after slow_drag(400 -> 200): menu.rs sheet_y(2) + 56 - 200


def toggle_face(test, emu, only=False):
    """The "Watch face" row of the first app's sheet: its third, or the first of an app that declares nothing else."""
    harness.to_app_list(emu, bottom=False)
    emu.send(f"t 1 200 {ROW_Y(0)}", pause=1.5)
    emu.send(f"t 0 200 {ROW_Y(0)}", pause=2)
    if not only:
        emu.send("t 1 233 400", *[f"t 1 233 {y}" for y in range(390, 190, -10)], pause=1)
        emu.send("t 0 233 200", pause=2)
    y = ONLY_ROW_Y if only else FACE_ROW_Y
    emu.send(f"t 1 233 {y}", f"t 0 233 {y}", pause=3)
    emu.send("c 1", "c 0", pause=4)  # the crown press goes back to the face
    test.assertEqual(harness.focused(emu), CLOCK_VIEW)


@skipUnless(harness.E2E, "set WP2_E2E=1 (needs the emulator, netsimd and gdb)")
class FaceAppTest(unittest.TestCase):
    def test_app_as_the_face(self):
        OUT.mkdir(parents=True, exist_ok=True)
        nor = firmware.stage_nor(paired_nor(), (paths.ROOT / "target/cinder/app-wp2.bin").read_bytes())
        with netsim() as port, harness.Emu("cinder", nor=nor, hci_port=port) as emu:
            emu.wait_uart("launcher enter", 60)
            emu.keep_awake()
            for name in ("loader", "hello"):
                harness.cli_out(["install", paths.ROOT / "target" / f"{name}.wp2app", "--hci-port", port])
            harness.ready(emu)
            running = lambda: emu.peek(RUNNING, 1)

            toggle_face(self, emu)
            self.assertEqual(running(), b"\x00", "hello is not running as the face")
            save_png(OUT / "face.png", *emu.frame())

            toggle_face(self, emu)
            self.assertEqual(running(), b"\xff", "the stock face did not come back")
            save_png(OUT / "stock.png", *emu.frame())

            # the face app deleted from the host while the app list is on top: the next face is the stock one
            toggle_face(self, emu)
            self.assertEqual(running(), b"\x00")
            emu.send("c 1", "c 0", pause=4)
            self.assertEqual(harness.focused(emu), harness.APPLIST_VIEW)
            harness.cli_out(["remove", "--slot", "0", "--hci-port", port])
            emu.send("c 1", "c 0", pause=4)
            self.assertEqual(harness.focused(emu), CLOCK_VIEW)
            self.assertEqual(running(), b"\xff", "a deleted face app still runs")
            save_png(OUT / "deleted.png", *emu.frame())

    def test_always_on_display_follows_the_minutes(self):
        """The stock stops the UI timer in AOD: a frame that waits for it stays off the panel until the wake."""
        OUT.mkdir(parents=True, exist_ok=True)
        nor = firmware.stage_nor(paired_nor(), (paths.ROOT / "target/cinder/app-wp2.bin").read_bytes())
        with netsim() as port, harness.Emu("cinder-aod", nor=nor, hci_port=port) as emu:
            emu.wait_uart("launcher enter", 60)
            emu.keep_awake()
            for name in ("loader", "face-clock"):
                harness.cli_out(["install", paths.ROOT / "target" / f"{name}.wp2app", "--hci-port", port])
            harness.ready(emu)
            toggle_face(self, emu, only=True)
            self.assertEqual(emu.peek(RUNNING, 1), b"\x00", "face-clock is not running as the face")
            # the charger's box now: over a sleeping screen it would bring the stock AOD
            harness.popup(emu)
            harness.wait_popup(emu, True)
            harness.close_popup(emu)
            emu.sleep(2)
            # only now: the stock face's own AOD overlay stops the emulator (VG-Lite)
            for prop, value in ((AOD_MODE, 1), (AOD_FROM, 0), (AOD_TO, 0)):
                emu.poke(SCRATCH, value.to_bytes(4, "little"))
                with (emu.run / "input.txt").open("a") as f:
                    f.write("r 80\nr -80\n")  # input keeps the UI thread running for the call
                emu.call(UX2SYS_SET, prop, SCRATCH, 4, thread=b"ui_s")
            lit = lambda: sum(b > 16 for b in emu.frame()[2]) // 3
            awake = lit()
            emu.gdb(f"set *(unsigned *)*(unsigned *){harness.AWAKE_PTR:#x} = 1500")
            for _ in range(6):
                emu.sleep(2)
                if lit() < awake / 3:
                    break
            save_png(OUT / "aod.png", *emu.frame())
            self.assertTrue(0 < lit() < awake / 3, f"no always-on frame: {lit()} lit pixels, {awake} awake")
            first = emu.frame()[2]
            end = time.monotonic() + 80  # the watch's clock is the host's; guest seconds run faster while it idles
            while emu.frame()[2] == first:
                self.assertLess(time.monotonic(), end, "the always-on frame did not follow the minute")
                time.sleep(2)
            save_png(OUT / "aod-next.png", *emu.frame())
            self.assertTrue(0 < lit() < awake / 3)

    def test_page_beside_the_face_fmc(self):
        self.page_beside_the_face("fmc", paths.ROOT / "target/app-wp2.bin")

    def test_page_beside_the_face_cinder(self):
        self.page_beside_the_face("cinder", paths.ROOT / "target/cinder/app-wp2.bin")

    def page_beside_the_face(self, name, app):
        """face-clock (slot 0) is the face, hello (slot 1) the page next to it."""
        OUT.mkdir(parents=True, exist_ok=True)
        page = 0xF9
        nor = firmware.stage_nor(paired_nor(), app.read_bytes())
        with netsim() as port, harness.Emu(f"{name}-face-page", nor=nor, hci_port=port) as emu:
            emu.wait_uart("launcher enter", 60)
            emu.keep_awake()
            for pkg in ("loader", "face-clock", "hello"):
                harness.cli_out(["install", paths.ROOT / "target" / f"{pkg}.wp2app", "--hci-port", port])
            harness.cli_out(["cards", "set", f"view:{page:#x}", "widgets:0x40", "--hci-port", port])

            def on_screen(step, view, slot):
                w, h, rgb = harness.round_panel(*emu.frame())
                save_png(OUT / f"{name}-{step}.png", w, h, rgb)
                self.assertEqual(harness.focused(emu), view, step)
                self.assertEqual(int.from_bytes(emu.peek(OWNER, 2), "little"), view, f"{step}: another view's loader")
                self.assertEqual(emu.peek(RUNNING, 1)[0], slot, f"{step}: the wrong app runs")
                # hello draws one line of text, face-clock a whole dial
                self.assertGreater(sum(b > 16 for b in rgb) // 3, 500, f"{step}: black screen")

            harness.open_menu(emu)
            emu.send("t 1 200 180", pause=1.5)
            emu.send("t 0 200 180", pause=2)
            emu.send(f"t 1 233 {ONLY_ROW_Y}", f"t 0 233 {ONLY_ROW_Y}", pause=3)  # Watch face
            emu.send("c 1", "c 0", pause=4)
            on_screen("1-face", CLOCK_VIEW, 0)
            for turn in ("2", "3"):
                harness.swipe(emu, 420, 233, 40, 233, steps=4)
                on_screen(f"{turn}-page", page, 1)
                harness.swipe(emu, 40, 233, 420, 233, steps=4)
                on_screen(f"{turn}-face-again", CLOCK_VIEW, 0)
            # past the page to the widget card and back over it
            harness.swipe(emu, 420, 233, 40, 233, steps=4)
            harness.swipe(emu, 420, 233, 40, 233, steps=4)
            harness.swipe(emu, 40, 233, 420, 233, steps=4)
            on_screen("4-page-from-card", page, 1)
            emu.send("c 1", "c 0", pause=4)  # the crown goes home from a page
            on_screen("5-home", CLOCK_VIEW, 0)
            uart = emu.uart()
            self.assertEqual(uart.count("*** Booting Zephyr"), 1, "the watch rebooted")
            self.assertNotIn("FATAL", uart.upper())



if __name__ == "__main__":
    unittest.main()
