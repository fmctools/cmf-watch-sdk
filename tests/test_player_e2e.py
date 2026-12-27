"""Ember's player in place of the stock music screen (docs/recon.md "Music screen"): the three states, the buttons, the
crown and the Quick Gestures key against a phone made of RAM stubs (the emulator has no media), as a page next to the
face, the widget, and that nothing leaks. Needs target/ember/app-wp2.bin (scripts/build-fw ember). Frames go to runs/player/."""
import struct
import unittest
from unittest import skipUnless

from tests.e2e import harness
from tests.e2e.netsim import netsim, paired_nor
from tests.test_demo_e2e import save_png
from tests.test_music_e2e import (MEDIA_AVAILABLE, MEDIA_CMD, MEDIA_INFO, MEDIA_PLAYING, PHONE_LINK, REC, UX2SYS_GETTERS,
                                  VOL, VOLUME, fake_media, fake_volume, recorded)
from wp2apps import firmware, paths

OUT = paths.ROOT / "runs" / "player"
MUSIC_VIEW, CLOCK_VIEW = 0x90, 16
KEY = 13
REPAINT = 0x101AD11F  # (view): what the launcher calls for this view when the phone's media changes (event 0xD3)
GESTURE, GESTURE_NEXT = 0x20000036, 4  # the stock's key, and its setting in property 0x8F
PREVIOUS, PLAY, NEXT, QUIETER, LOUDER = (95, 240), (233, 240), (371, 240), (181, 356), (285, 356)
WIDGETS_VIEW = 0xD1  # the second card, its first widget at (61, 61), 344 x 166
WIDGET_PREVIOUS, WIDGET_PLAY, WIDGET_NEXT = (123, 181), (233, 181), (343, 181)
INFO = harness.STUB_RAM + 0xF30  # fake_media's
PROC = 0xDC  # `music` in the stub's header
WORD, STUBS = harness.STUB_RAM + 0xFF0, harness.STUB_RAM + 0xEC0


@skipUnless(harness.E2E, "set WP2_E2E=1 (needs the emulator and gdb)")
class PlayerTest(unittest.TestCase):
    def boot(self, name, nor=None, **kw):
        OUT.mkdir(parents=True, exist_ok=True)
        app = (paths.ROOT / "target/ember/app-wp2.bin").read_bytes()
        self.proc = struct.unpack_from("<I", app, firmware.STUB_OFFSET + PROC)[0]
        return harness.Emu(name, nor=firmware.stage_nor(nor or harness.stock_nor(), app), **kw)

    def shot(self, emu, name):
        w, h, px = harness.round_panel(*emu.frame())
        save_png(OUT / f"{name}.png", w, h, px)
        return px

    def message(self, emu, msg, data=0):
        return emu.call(self.proc, MUSIC_VIEW, msg, data, thread=b"ui_s")

    def fake(self, emu, prop, value, at):
        """The property reads as `value` (< 256)."""
        emu.poke(STUBS + at, struct.pack("<4H", 0x2100 | value, 0x6001, 0x2000, 0x4770))
        emu.poke(UX2SYS_GETTERS + prop * 12 + 4, struct.pack("<I", STUBS + at | 1))

    def healthy(self, emu):
        uart = emu.uart()
        self.assertNotIn("FATAL", uart.upper())
        self.assertEqual(uart.count("*** Booting Zephyr"), 1, "guest rebooted")

    def test_player(self):
        with self.boot("player") as emu:
            emu.wait_uart("launcher enter", 400)
            harness.ready(emu)
            emu.keep_awake()
            emu.call(harness.OPEN_VIEW, MUSIC_VIEW, 0)
            emu.sleep(2)
            self.assertEqual(harness.focused(emu), MUSIC_VIEW)
            no_phone = self.shot(emu, "0-no-phone")
            self.fake(emu, PHONE_LINK, 1, 0)
            emu.call(REPAINT, MUSIC_VIEW)
            emu.sleep(1)
            self.assertNotEqual(self.shot(emu, "1-nothing-playing"), no_phone)

            fake_media(emu)
            fake_volume(emu)
            emu.call(REPAINT, MUSIC_VIEW)
            emu.sleep(1.5)
            playing = self.shot(emu, "2-playing")

            def tap(xy, cmd):
                n = recorded(emu)[1]
                emu.send(f"t 1 {xy[0]} {xy[1]}", f"t 0 {xy[0]} {xy[1]}", pause=1)
                self.assertEqual(recorded(emu), (cmd, n + 1), xy)

            tap(PLAY, 2)
            self.assertNotEqual(self.shot(emu, "3-paused"), playing, "play, not pause")
            tap(PLAY, 1)
            tap(PREVIOUS, 3)
            tap(NEXT, 4)
            tap(LOUDER, 5)
            tap(QUIETER, 6)
            for step, cmd in ((-80, 5), (80, 6)):  # 80 scrolls a list down
                n = recorded(emu)[1]
                emu.send(*[f"r {step}"] * 6, pause=0.5)
                self.assertEqual(recorded(emu), (cmd, n + 1), "the crown")
            emu.poke(VOL, bytes([16, 15]))
            emu.poke(INFO, "Пачка сигарет, которая длиннее".encode()[:0x40].ljust(0x41, b"\0")
                     + "Кино".encode().ljust(0x41, b"\0"))
            emu.call(REPAINT, MUSIC_VIEW)
            emu.sleep(1)
            self.shot(emu, "4-cyrillic")
            emu.poke(INFO, "夜に駆ける".encode().ljust(0x41, b"\0") + "YOASOBI".encode().ljust(0x41, b"\0"))
            emu.call(REPAINT, MUSIC_VIEW)
            emu.sleep(1)
            self.shot(emu, "5-japanese")
            emu.send(f"t 1 {PLAY[0]} {PLAY[1]}", pause=0.6)
            self.shot(emu, "6-pressed")
            emu.send(f"t 0 {PLAY[0]} {PLAY[1]}", pause=1)

            # the Quick Gestures key: next, and the byte after it says taken; off: not taken
            for value, taken in ((GESTURE_NEXT, 1), (0, 0)):
                self.fake(emu, 0x8F, value, 8)
                n = recorded(emu)[1]
                emu.poke(WORD, struct.pack("<2I", GESTURE, 0))
                self.message(emu, KEY, WORD)
                self.assertEqual((harness.u32(emu, WORD + 4), recorded(emu)[1] - n), (taken, taken))

            free = []
            for _ in range(4):
                emu.send("c 1", "c 0", pause=2)
                self.assertNotEqual(harness.focused(emu), MUSIC_VIEW)
                free.append(harness.settle(emu)[0])
                emu.call(harness.OPEN_VIEW, MUSIC_VIEW, 0)
                emu.sleep(2)
                self.assertEqual(harness.focused(emu), MUSIC_VIEW)
            print("free", free, "ui_service stack", harness.free_stack(emu, harness.thread(emu, b"ui_s")))
            self.assertEqual(free[1], free[-1], "nothing leaks")
            self.healthy(emu)

    def test_page(self):
        nor = paired_nor()  # its own netsimd: two on one instance exit
        with netsim() as port, self.boot("player-page", nor, hci_port=port) as emu:
            emu.wait_uart("launcher enter", 400)
            harness.ready(emu)
            harness.cli_out(["cards", "set", "widgets:0x19,0x5d", "widgets:0x5c,0x19", "view:0x90", "--hci-port", port])
            harness.ready(emu)
            fake_media(emu)
            fake_volume(emu)
            for _ in range(2):
                harness.swipe(emu, 420, 233, 40, 233, steps=4)
                emu.sleep(1.5)
            self.assertEqual(harness.focused(emu), WIDGETS_VIEW)
            playing = self.shot(emu, "9-widget")
            # (a piece of the last page on this frame is the emulator's: docs/recon.md "old pixels after the dots")
            for xy, cmd in ((WIDGET_PLAY, 2), (WIDGET_PREVIOUS, 3), (WIDGET_NEXT, 4)):
                n = recorded(emu)[1]
                emu.send(f"t 1 {xy[0]} {xy[1]}", f"t 0 {xy[0]} {xy[1]}", pause=0.6)
                self.assertEqual((recorded(emu), harness.focused(emu)), ((cmd, n + 1), WIDGETS_VIEW))
            # the card's timer: a new track and a paused phone show by themselves, then no media
            emu.poke(INFO, "Пачка сигарет, которая длиннее".encode()[:0x40].ljust(0x41, b"\0")
                     + "Кино".encode().ljust(0x41, b"\0"))
            self.fake(emu, MEDIA_PLAYING, 0, 0)
            emu.sleep(2.5)
            self.assertNotEqual(self.shot(emu, "10-widget-paused"), playing)
            self.fake(emu, MEDIA_AVAILABLE, 0, 8)
            emu.sleep(2.5)
            self.shot(emu, "11-widget-nothing")
            fake_media(emu)
            emu.sleep(2.5)
            # a tap past the buttons opens the player over the card; the crown button closes it
            emu.send("t 1 233 80", "t 0 233 80", pause=2)
            self.assertEqual(harness.focused(emu), MUSIC_VIEW)
            self.shot(emu, "12-player-from-widget")
            emu.send("c 1", "c 0", pause=2)
            harness.ready(emu)
            fake_media(emu)
            for _ in range(4):
                if harness.focused(emu) == MUSIC_VIEW:
                    break
                harness.swipe(emu, 420, 233, 40, 233, steps=4)
            self.assertEqual(harness.focused(emu), MUSIC_VIEW)
            self.shot(emu, "7-page")
            emu.send("t 1 40 330", "t 1 160 330", "t 1 260 330", pause=0.5)
            self.shot(emu, "8-page-dragged")
            emu.send("t 0 420 330", pause=2)
            self.assertNotEqual(harness.focused(emu), MUSIC_VIEW, "a drag over the buttons moves the page")
            self.healthy(emu)


if __name__ == "__main__":
    unittest.main()
