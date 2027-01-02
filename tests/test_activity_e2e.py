"""Ember's Activity screen on the Watch Pro 2 (fw/wp2-stub/src/activity.rs): the rings, the arcs with
numbers and the colors by "Activity" in Settings, the stock's pages next to it, the icons of the widgets. Ember needs the de-fill QEMU (docs/firmwares.md)."""
import math
import struct
import unittest
from unittest import skipUnless

from tests.e2e import harness
from tests.e2e.netsim import netsim, paired_nor
from tests.test_demo_e2e import save_png
from wp2apps import firmware, paths

OUT = paths.ROOT / "runs/e2e/activity"
APP = paths.ROOT / "target/ember/app-wp2.bin"
VIEW = 0x79
TOTALS, STEPS, KCAL, GOALS = 0x3800ACDC, 0x3800CB1C, 0x3800CB20, 0x38007904  # what the stock's getters read
LAUNCH = 0x10081319  # the app list's: the screen with the stock's pages next to it
REPAINT = 0x101AD11F  # (view): a PAINT
SETTINGS = b"/NAND:/wp2apps/rings.cfg"
MENU, ROW_Y, VIEW_Y, COLORS_Y = 0x8F, 158, 170, 298  # our settings; their row in Settings, the two rows in them
RED, LIME, CYAN = (0xFA114F, 0xA6FF00, 0x00FFF6)


@skipUnless(harness.E2E, "set WP2_E2E=1 (needs the emulator and gdb)")
class ActivityTest(unittest.TestCase):
    def boot(self, name, nor=None, **kw):
        OUT.mkdir(parents=True, exist_ok=True)
        return harness.Emu(name, nor=firmware.stage_nor(nor or harness.stock_nor(), APP.read_bytes()), **kw)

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

    def today(self, emu, kcal, minutes, stand, steps, stand_goal=12):
        for at, v in ((KCAL, kcal), (TOTALS + 0x198, minutes), (STEPS, steps), (GOALS, 10000),
                      (GOALS + 8, 400), (GOALS + 0xC, 30)):
            emu.poke(at, struct.pack("<I", v))
        emu.poke(TOTALS + 0x1B0, bytes([stand]))
        emu.poke(GOALS + 0x18, bytes([stand_goal]))

    def color(self, got, want, where):
        """The same hue: how bright the panel is, is the emulator's matter."""
        rgb = (want >> 16, want >> 8 & 0xFF, want & 0xFF)
        self.assertGreater(max(got), 100, where)
        same = all(abs(a / max(got) - b / max(rgb)) < 0.06 for a, b in zip(got, rgb))
        self.assertTrue(same, f"{where}: {got}, expected {rgb}")

    def healthy(self, emu, boots=1):
        uart = emu.uart()
        self.assertNotIn("FATAL", uart.upper())
        self.assertEqual(uart.count("*** Booting Zephyr"), boots, "guest rebooted")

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

    def settings(self, emu, y, name):
        """A tap on a row of Settings > "Activity", three rows above the last one there. -> what the file says"""
        emu.call(harness.OPEN_VIEW, 0x44, 0)
        emu.sleep(2)
        for _ in range(12):
            harness.swipe(emu, 233, 400, 233, 120, pause=0.3)
        emu.sleep(1)
        harness.swipe(emu, 233, 120, 233, 376, steps=8, pause=2)
        self.shot(emu, f"{name}-list")
        emu.send(f"t 1 233 {ROW_Y}", f"t 0 233 {ROW_Y}", pause=2)
        self.assertEqual(harness.focused(emu), MENU)
        before = emu.frame()
        self.shot(emu, f"{name}-menu")
        emu.send(f"t 1 180 {y}", f"t 0 180 {y}", pause=1.5)
        self.shot(emu, f"{name}-tapped")
        self.assertTrue(emu.frame() != before, "the row still says the old value")
        harness.swipe(emu, 10, 233, 400, 233, pause=1.5)
        self.assertEqual(harness.focused(emu), 0x44)
        emu.send("c 1", "c 0", pause=1.5)
        return harness.read_file(emu, SETTINGS, 1)

    def test_setting(self):
        with self.boot("activity-setting") as emu:
            self.ready(emu)
            self.today(emu, 300, 15, 4, 6543)
            self.assertEqual(self.settings(emu, VIEW_Y, "s1"), b"\x01")
            self.open(emu)
            px = self.shot(emu, "4-arcs")
            on = lambda px, y, r, a: max(px(round(312 + r * math.cos(math.radians(a))),
                                            round(y + r * math.sin(math.radians(a))))) > 60
            segments = lambda px: [on(px, 152, 105, a) for a in range(232, 412, 15)]
            self.assertEqual(segments(px), [True] * 4 + [False] * 8, "4 stand hours of 12")
            self.assertEqual([on(px, 314, 90, a) for a in (0, 60, 115)], [True, True, False], "6543 steps of 10000")
            for hours, name in ((11, "5-eleven-hours"), (12, "5-full-arcs")):
                self.today(emu, 1400, 30, hours, 12345)
                self.repaint(emu)
                self.assertEqual(segments(self.shot(emu, name)), [i < hours for i in range(12)], name)
            self.today(emu, 300, 15, 5, 6543, stand_goal=8)  # laid out anew: a segment for each hour
            emu.send("c 1", "c 0", pause=1.5)
            self.open(emu)
            px = self.shot(emu, "5-goal-of-8")
            self.assertEqual([on(px, 152, 105, 226 + 22.5 * i + 10) for i in range(8)], [True] * 5 + [False] * 3)
            self.assertFalse(any(on(px, 152, 105, 226 + 180 * i // 8 - 1) for i in range(1, 8)), "the gaps")
            emu.send("c 1", "c 0", pause=1.5)
            self.assertEqual(self.settings(emu, VIEW_Y, "s2"), b"\x00")
            self.open(emu)
            self.color(self.shot(emu, "6-rings-again")(280, 102), RED, "the rings again")
            self.healthy(emu)

    def test_colors(self):
        with self.boot("activity-colors") as emu:
            self.ready(emu)
            self.today(emu, 1400, 30, 12, 12345)
            self.open(emu)  # so that its pictures are in the cache
            self.color(self.shot(emu, "7-apple")(180, 142), LIME, "exercise")
            emu.send("c 1", "c 0", pause=1.5)
            self.assertEqual(self.settings(emu, COLORS_Y, "s3"), b"\x02")
            self.open(emu)
            px = self.shot(emu, "8-accent")
            for at, want in (((180, 142), 0xFFFFFF), ((180, 182), 0xFFFFFF)):
                self.color(px(*at), want, at)
            harness.swap_app(emu, APP.read_bytes())  # a restart
            harness.ready(emu)
            self.today(emu, 1400, 30, 12, 12345)
            self.open(emu)
            self.color(self.shot(emu, "8-accent-restarted")(180, 142), 0xFFFFFF, "kept over a restart")
            emu.send("c 1", "c 0", pause=1.5)
            self.assertEqual(self.settings(emu, COLORS_Y, "s4"), b"\x00")
            self.open(emu)
            self.color(self.shot(emu, "9-apple-again")(180, 142), LIME, "exercise")
            self.healthy(emu, boots=2)

    def test_widgets(self):
        """The icons of the grey widgets, in both colors; the ones filled with the accent keep theirs."""
        near = lambda px, x, y: max((px(i, j) for i in range(x - 14, x + 15) for j in range(y - 14, y + 15)),
                                    key=lambda c: max(c) + 2 * (max(c) - min(c)))  # the most colorful pixel there
        wide, round_ = ((365, 102), (365, 280)), ((144, 121), (322, 121), (144, 299))
        cards = (("7,13", zip(wide, (RED, CYAN))), ("19,1", zip(wide, (LIME,))), ("8,14,20,2", zip(round_, (RED, CYAN, LIME))))
        cards = [(ids, list(icons)) for ids, icons in cards]
        with netsim() as port, self.boot("activity-widgets", nor=paired_nor(), hci_port=port) as emu:
            self.ready(emu)
            harness.cli_out(["cards", "set", *(f"widgets:{ids}" for ids, _ in cards), "--hci-port", port])
            self.ready(emu)
            for mode in ("apple", "accent"):
                for n, (_, icons) in enumerate(cards):
                    harness.swipe(emu, 420, 233, 40, 233, steps=4, pause=1.2)
                    px = self.shot(emu, f"w-{mode}-{n}")
                    for at, want in icons:
                        self.color(near(px, *at), want if mode == "apple" else 0xFFFFFF, (mode, n, at))
                emu.send("c 1", "c 0", pause=1.5)
                emu.call(harness.OPEN_VIEW, MENU, 0)
                emu.sleep(2)
                emu.send(f"t 1 180 {COLORS_Y}", f"t 0 180 {COLORS_Y}", pause=1.5)
                emu.send("c 1", "c 0", pause=1.5)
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
