"""Cinder's deleted stock apps (firmwares/cinder/firmware.toml drop_views, keep_widgets; docs/recon.md "Cinder: deleted
stock apps"): a dropped view closes itself again, opened directly or through the stock launch path a list row or a
widget tap takes, and the cards lose the widgets and pages of deleted apps. Needs target/cinder/app-wp2.bin
(scripts/build-fw cinder). Frames go to runs/cinder-delete/."""
import re
import unittest
from unittest import skipUnless

from tests.e2e import harness
from tests.e2e.netsim import netsim, paired_nor
from tests.test_demo_e2e import save_png
from wp2apps import firmware, paths

OUT = paths.ROOT / "runs" / "cinder-delete"
CLOCK_VIEW = 16
SPORTLIST_VIEW = 0x6A  # Exercise, dropped
WEATHER_ROW = 0x1007F699  # the Weather row's launch function: jumps to 0x5A (dropped)
WEATHER_VIEW = 0x5A
MUSIC_VIEW = 0x90
# what Cinder's cards_read keeps of this list: activity (0x5d) alone, heart rate (0x19), sleep (0x2e)
# and blood oxygen (0x23), the music and steps (0x04) tiles, the Music page
CARDS = ["widgets:0x5d,0x61", "widgets:0x19,0x2e,0x23", "view:0x5a", "widgets:0x5c,0x04,0x5a/2", "view:0x90"]
PAGES = "208 209 210 144"


@skipUnless(harness.E2E, "set WP2_E2E=1 (needs the emulator, netsimd and gdb)")
class CinderDeleteTest(unittest.TestCase):
    def test_deleted_apps_are_gone(self):
        OUT.mkdir(parents=True, exist_ok=True)
        nor = firmware.stage_nor(paired_nor(), (paths.ROOT / "target/cinder/app-wp2.bin").read_bytes())
        with netsim() as port, harness.Emu("cinder-delete", nor=nor, hci_port=port) as emu:
            emu.wait_uart("launcher enter", 400)
            harness.ready(emu)

            # the cards: deleted widgets and pages are dropped as the pager reads the list
            mark = len(emu.uart())
            for attempt in range(3):  # ponytail: a loaded host drops the BLE session now and then; retry
                try:
                    harness.cli_out(["cards", "set", *CARDS, "--hci-port", port])
                    break
                except RuntimeError:
                    if attempt == 2:
                        raise
                    harness.ready(emu)
            harness.ready(emu)
            for card in range(4):
                harness.swipe(emu, 420, 233, 40, 233, steps=4)
                save_png(OUT / f"card{card + 1}.png", *emu.frame())
            uart = emu.uart()[mark:]
            self.assertNotIn("wgt_reg not found", uart)
            self.assertEqual(re.findall(r"CardList: ([\d ]+)", uart)[-1].split(), PAGES.split())
            self.assertEqual(harness.focused(emu), MUSIC_VIEW, "the fourth page is the Music page")
            emu.send("c 1", "c 0", pause=3)
            harness.ready(emu)

            # a dropped view, opened directly and through the stock launch path a list row or a widget tap takes:
            # its gone_view closes it again and the face is back in focus
            for name, opener in (("open", lambda: emu.call(harness.OPEN_VIEW, SPORTLIST_VIEW, 0)),
                                 ("launch", lambda: emu.call(WEATHER_ROW, thread=b"ui_s"))):
                with self.subTest(name):
                    mark = len(emu.uart())
                    opener()
                    emu.sleep(3)
                    jumps = re.findall(r"view_stack: jump (\d+) -> (\d+)", emu.uart()[mark:])
                    gone = str(SPORTLIST_VIEW if name == "open" else WEATHER_VIEW)
                    self.assertEqual(jumps, [(str(CLOCK_VIEW), gone), (gone, str(CLOCK_VIEW))])
                    self.assertEqual(harness.focused(emu), CLOCK_VIEW)
            save_png(OUT / "face.png", *emu.frame())

            # the watch is still usable: the app list opens
            harness.to_app_list(emu, bottom=False)
            save_png(OUT / "list.png", *emu.frame())
            self.assertEqual(harness.focused(emu), harness.APPLIST_VIEW)
            self.assertNotIn("FATAL", emu.uart().upper())


if __name__ == "__main__":
    unittest.main()
