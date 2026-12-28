"""Ember's Activity screen on the Watch Pro 2 (fw/wp2-stub/src/activity.rs): the rings, the arcs with
numbers by "Activity view" in Settings, the stock's pages next to it. Ember needs the de-fill QEMU (docs/firmwares.md)."""
import math
import struct
import unittest
from unittest import skipUnless

from tests.e2e import harness
from tests.test_demo_e2e import save_png
from wp2apps import firmware, paths

OUT = paths.ROOT / "runs/e2e/activity"
VIEW = 0x79
TOTALS, STEPS, KCAL, GOALS = 0x3800ACDC, 0x3800CB1C, 0x3800CB20, 0x38007904  # what the stock's getters read
LAUNCH = 0x10081319  # the app list's: the screen with the stock's pages next to it
REPAINT = 0x101AD11F  # (view): a PAINT
LOOK = b"/NAND:/wp2apps/rings.cfg"
ROW_Y = 158
RED, LIME, CYAN = (0xFA114F, 0xA6FF00, 0x00FFF6)


@skipUnless(harness.E2E, "set WP2_E2E=1 (needs the emulator and gdb)")
class ActivityTest(unittest.TestCase):
    def boot(self, name):
        OUT.mkdir(parents=True, exist_ok=True)
        app = (paths.ROOT / "target/ember/app-wp2.bin").read_bytes()
        return harness.Emu(name, nor=firmware.stage_nor(harness.stock_nor(), app))

    def ready(self, emu):
        emu.wait_uart("launcher enter", 400)
        harness.ready(emu)
        emu.keep_awake()

    def shot(self, emu, name):
        w, h, px = harness.round_panel(*emu.frame())
        save_png(OUT / f"{name}.png", w, h, px)
        return lambda x, y: tuple(px[3 * (y * w + x):3 * (y * w + x) + 3])

    def open(self, emu):
        emu.call(LAUNCH, thread=b"ui_s")
        emu.sleep(2)
        self.assertEqual(harness.focused(emu), VIEW)

    def today(self, emu, kcal, minutes, stand, steps):
        for at, v in ((KCAL, kcal), (TOTALS + 0x198, minutes), (STEPS, steps), (GOALS, 10000),
                      (GOALS + 8, 400), (GOALS + 0xC, 30)):
            emu.poke(at, struct.pack("<I", v))
        emu.poke(TOTALS + 0x1B0, bytes([stand]))
        emu.poke(GOALS + 0x18, bytes([12]))

    def color(self, got, want, where):
        """The same hue: how bright the panel is, is the emulator's matter."""
        rgb = (want >> 16, want >> 8 & 0xFF, want & 0xFF)
        self.assertGreater(max(got), 100, where)
        same = all(abs(a / max(got) - b / max(rgb)) < 0.06 for a, b in zip(got, rgb))
        self.assertTrue(same, f"{where}: {got}, expected {rgb}")

    def healthy(self, emu):
        uart = emu.uart()
        self.assertNotIn("FATAL", uart.upper())
        self.assertEqual(uart.count("*** Booting Zephyr"), 1, "guest rebooted")

    def repaint(self, emu):
        emu.call(REPAINT, VIEW)
        emu.sleep(1)

    def test_rings(self):
        with self.boot("activity") as emu:
            self.ready(emu)
            self.today(emu, 300, 15, 4, 6543)
            self.open(emu)
            px = self.shot(emu, "1-rings")
            for at, want in (((280, 102), RED), ((280, 142), LIME), ((280, 182), CYAN), ((280, 366), RED)):
                self.color(px(*at), want, at)
            self.assertLess(max(px(180, 326)), 40, "the rest of the exercise ring")
            self.today(emu, 1400, 30, 12, 12345)
            self.repaint(emu)
            px = self.shot(emu, "2-full")
            for at, want in (((180, 102), RED), ((180, 142), LIME), ((180, 182), CYAN)):
                self.color(px(*at), want, at)
            self.today(emu, 0, 0, 0, 0)
            self.repaint(emu)
            self.shot(emu, "3-empty")
            print("ui_service stack", harness.free_stack(emu, harness.thread(emu, b"ui_s")))
            self.healthy(emu)

    def settings(self, emu, name):
        """A tap on "Activity view", the row above the last one of Settings."""
        emu.call(harness.OPEN_VIEW, 0x44, 0)
        emu.sleep(2)
        for _ in range(12):
            harness.swipe(emu, 233, 400, 233, 120, pause=0.3)
        emu.sleep(1.5)
        before = emu.frame()
        self.shot(emu, name)
        emu.send(f"t 1 233 {ROW_Y}", f"t 0 233 {ROW_Y}", pause=1.5)
        self.assertEqual(harness.focused(emu), 0x44)
        self.shot(emu, f"{name}-tapped")
        self.assertTrue(emu.frame() != before, "the row still says the old look")
        emu.send("c 1", "c 0", pause=1.5)

    def test_setting(self):
        with self.boot("activity-setting") as emu:
            self.ready(emu)
            self.today(emu, 300, 15, 4, 6543)
            self.settings(emu, "s1")
            self.assertEqual(harness.read_file(emu, LOOK, 0), b"")
            self.open(emu)
            px = self.shot(emu, "4-arcs")
            lit = [max(px(*(round(c + 105 * f(math.radians(a))) for c, f in ((312, math.cos), (314, math.sin))))) > 60
                   for a in range(-36, 144, 18)]
            self.assertEqual(lit, [True] * 6 + [False] * 4, "6543 steps of 10000")
            self.today(emu, 1400, 30, 12, 12345)
            self.repaint(emu)
            self.shot(emu, "5-full-arcs")
            emu.send("c 1", "c 0", pause=1.5)
            self.settings(emu, "s2")
            self.assertIsNone(harness.read_file(emu, LOOK, 0))
            self.open(emu)
            self.color(self.shot(emu, "6-rings-again")(280, 102), RED, "the rings again")
            self.healthy(emu)

    def test_pages(self):
        with self.boot("activity-pages") as emu:
            self.ready(emu)
            self.today(emu, 300, 15, 4, 6543)
            self.open(emu)
            up, down = (233, 400, 233, 60), (233, 60, 233, 400)
            for n, (swipe, view) in enumerate(((up, 0x7A), (up, 0x7B), (down, 0x7A), (down, VIEW))):
                harness.swipe(emu, *swipe, steps=4, pause=1.5)
                px = self.shot(emu, f"p{n}")
                self.assertEqual(harness.focused(emu), view)
            self.color(px(280, 102), RED, "the rings again")
            free = []
            for _ in range(4):
                emu.send("c 1", "c 0", pause=2)
                self.assertNotEqual(harness.focused(emu), VIEW)
                free.append(harness.settle(emu)[0])
                self.open(emu)
            print("free", free)
            self.assertEqual(free[1], free[-1], "nothing leaks")
            self.healthy(emu)


if __name__ == "__main__":
    unittest.main()
