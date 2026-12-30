"""Ember on the Watch 3 Pro (docs/recon.md "Watch 3 Pro: Ember"): its quick settings, scroll bar, page dots, accent,
fonts, slot frame and deleted apps in the stock 1.0.1.77. Needs target/ember/app-wp3.bin (scripts/build-fw ember). Frames go to runs/ember-wp3/."""
import math
import re
import shutil
import struct
import subprocess
import unittest
from unittest import mock, skipUnless

from tests import test_music_e2e as media
from tests.e2e import harness
from tests.test_demo_e2e import save_png
from tests.test_ember_e2e import shade_clock, starts_at
from tests.test_wfguard_e2e import wp3_preview
from wp2apps import firmware, paths

APP = paths.ROOT / "target/ember/app-wp3.bin"
RES_E = APP.with_name("res_e-wp3.bin")
OUT = paths.ROOT / "runs" / "ember-wp3"
SHADE_VIEW, CLOCK_VIEW, FIND_PHONE_VIEW, SETTINGS_VIEW, SOUND_VIEW = 1, 0x10, 0x43, 0x44, 0x4F
FLASHLIGHT_VIEW, ASK_VIEW = 0x86, 0x98
LIST_VIEW, GRID_VIEW, EDITOR_VIEW = 0x12, 0xA0, 0xDB
STUB_RAM = 0x3871ECC0
ACCENT_CHOICE = STUB_RAM + 0xD4D  # StubRam::accent_choice
FACES = 0x38026CAC  # as in tests/test_ember_e2e.py
HOUR_FORMAT, GET_CHILD = 0x3800A393, 0x101E66BB  # docs/hour-format.md; lv_obj_get_child
DISPLAYWORKQ = 0x38017B10
ADDRESSES = dict(OS_MUTEX_LOCK=0x101DBA7F, CURRENT_THREAD=0x3805DC1C, OPEN_VIEW=0x1019DEB1, STUB_RAM=STUB_RAM)


def fixtures(run, res_e: bytes):
    """The emulator's fixtures with `res_e` in the NAND in place of the stock's: pages of 2048 bytes and 64 spare ones,
    64 a block; from its block 31 on res_e is 21 blocks further (the boot checks the sums, `no_faults`)."""
    src, page = paths.cmf_watch_utils() / "fixtures/wp3", 2112
    run.mkdir()
    for f in src.iterdir():
        if f.name != "nand-defaults.bin":
            (run / f.name).symlink_to(f)
    nand = bytearray((src / "nand-defaults.bin").read_bytes())
    at = next(m.start() for m in re.finditer(rb"sdfs\.bin", nand)
              if m.start() % page == 0 and re.match(rb"\d+\.ajs", nand[m.start() + 32:][:12]))
    for i in range(0, len(res_e), 2048):
        k = at + (i // 2048 + (21 * 64 if i // 2048 >= 31 * 64 else 0)) * page
        part = res_e[i:i + 2048]
        nand[k:k + len(part)] = part
    (run / "nand-defaults.bin").write_bytes(nand)
    return run


class Emu(harness.Emu):
    def __init__(self, name: str, app=APP, res_e=RES_E):  # res_e None: the stock's
        super().__init__(name, nor=b"")
        self.app, self.res_e = app, res_e

    def __enter__(self):
        cmf = paths.cmf_watch_utils()
        self.inputs.mkdir(parents=True)
        app, rom = wp3_preview(self.inputs, self.app)
        nand = fixtures(self.inputs / "fixtures", self.res_e.read_bytes()) if self.res_e else cmf / "fixtures/wp3"
        self.vm = subprocess.Popen(
            ["uv", "run", "--locked", "cmf-watch-utils", "emu", "run", "--profile", "wp3-stock", "--headless",
             "--allow-reboot", "--app", str(app), "--rom", str(rom), "--qmp-port", str(self.qmp_port),
             "--fixtures", str(nand), "--qemu", str(harness.fast_qemu(self.inputs)),
             "--seconds", str(self.seconds), "--audio", "none", "--output", str(self.run)], cwd=cmf)
        self.qmp = harness.Qmp(self.qmp_port)
        for _ in range(300):  # the first boot reboots out of the setup state
            if self.uart().count("launcher enter") == 2:
                break
            harness.time.sleep(0.3)
        else:
            raise TimeoutError("no second boot")
        self.sleep(3)
        return self


@skipUnless(harness.E2E and APP.is_file() and shutil.which("gdb"),
            "set WP2_E2E=1, gdb on PATH and build target/ember/app-wp3.bin (scripts/build-fw ember)")
class EmberWp3Test(unittest.TestCase):
    def setUp(self):
        OUT.mkdir(parents=True, exist_ok=True)
        patch = mock.patch.multiple(harness, **ADDRESSES)
        patch.start()
        self.addCleanup(patch.stop)
        self.enterContext(starts_at(0))
        self.emu = self.enterContext(Emu(f"ember-wp3-{self._testMethodName[5:]}"))

    def shot(self, name):
        w, h, px = harness.round_panel(*self.emu.frame())
        save_png(OUT / f"{self._testMethodName[5:]}-{name}.png", w, h, px)
        return lambda x, y: tuple(px[3 * (y * w + x):][:3])

    def tap(self, x, y, pause=1.0):
        self.emu.send(f"t 1 {x} {y}", f"t 0 {x} {y}", pause=pause)

    def button(self):
        self.emu.send("c 1", "c 0", pause=1.5)

    def on(self, view):
        self.assertEqual(harness.focused(self.emu), view)

    def no_faults(self):
        uart = self.emu.uart()
        self.assertEqual(uart.count("_res_file_check res:0"), 2, "the resources and their versions")
        self.assertNotIn("FATAL", uart.upper())
        self.assertNotIn("ASSERTION FAIL", uart)
        self.assertEqual(uart.count("*** Booting Zephyr"), 2, "guest rebooted")

    def pull(self):
        harness.swipe(self.emu, 233, 40, 233, 420, steps=4, pause=1.5)
        self.on(SHADE_VIEW)

    def test_quick_settings(self):
        emu = self.emu
        self.pull()
        off = self.shot("0-shade")
        self.assertGreater(min(off(361, 145)), 30, "a tile")
        clock = {}
        for twelve in (1, 0):  # the phone's setting, seen at the next pull
            harness.swipe(emu, 233, 430, 233, 40, steps=4, pause=1.5)
            emu.poke(HOUR_FORMAT, bytes([twelve]))
            self.pull()
            clock[twelve] = shade_clock(emu, GET_CHILD, 0x30)
            self.shot(f"0b-{'12' if twelve else '24'}-hours")
        self.assertRegex(clock[1], r"^12:\d\d$")
        self.assertRegex(clock[0], r"^00:\d\d$")
        for x, y, name in ((361, 172, "dnd"), (233, 272, "aod")):
            self.tap(x, y)
            on = self.shot(name)
            self.assertGreater(min(on(x, y - 30)), 2 * max(off(x, y - 30)), f"{name}: in the accent")
            self.tap(x, y)
            self.assertLess(max(self.shot(f"{name}-off")(x, y - 30)), 90, f"{name}: off again")
        self.tap(105, 172)
        self.assertNotEqual(self.shot("brightness")(130, 145), off(130, 145))
        for x, y, view, name in ((233, 172, FLASHLIGHT_VIEW, "flashlight"), (233, 86, ASK_VIEW, "power-saving"),
                                 (361, 272, SETTINGS_VIEW, "settings")):
            self.tap(x, y, pause=2)
            self.on(view)
            self.shot(name)
            self.button()
            self.on(CLOCK_VIEW)
            self.pull()
        harness.swipe(emu, 233, 430, 233, 40, steps=4, pause=1.5)
        self.on(CLOCK_VIEW)
        self.no_faults()

    def test_scroll_bar(self):
        emu = self.emu
        emu.call(harness.OPEN_VIEW, SETTINGS_VIEW, 0)
        emu.sleep(2)

        def bar(name):
            at = self.shot(name)
            return [y for y in range(170, 297) if at(455, y)[0] > 100]

        self.assertEqual(bar("0-rest"), [])
        emu.send("t 1 200 300", "t 1 200 270", "t 1 200 240", "t 1 200 230", pause=1)
        top = bar("1-top")
        self.assertTrue(top and top[0] < 200, top)
        emu.send("t 0 200 262", pause=3)
        self.assertEqual(bar("2-gone"), [])
        for _ in range(9):
            harness.swipe(emu, 200, 400, 200, 80, pause=0.3)
        end = bar("3-end")
        self.assertTrue(end and end[-1] > 260, end)
        self.no_faults()

    def test_page_dots(self):
        emu = self.emu

        def dots(name):
            at = self.shot(name)
            return sum(min(at(x, y)) > 60 for y in range(440, 462) for x in range(170, 297))

        def free():
            start, size = struct.unpack("<2I", emu.peek(DISPLAYWORKQ + harness.STACK_INFO, 8))
            stack = emu.peek(start, size)[4:]
            return len(stack) - len(stack.lstrip(b"\xaa"))

        rest = dots("0-rest")
        emu.send("t 1 400 233", "t 1 330 233", "t 1 260 233", pause=0)
        self.shot("1-drag")
        emu.send("t 1 160 233", "t 0 100 233", pause=0.4)
        self.assertGreater(dots("2-moved"), rest + 100)
        emu.sleep(3)
        gone = dots("3-gone")
        for page in range(3):
            harness.swipe(emu, 400, 233, 60, 233, steps=4, pause=0.4)
            self.shot(f"4-page{page}")
        self.assertLess(gone, 100)
        self.button()  # a swipe cut short: the dots' message finds no view, the next show asks again
        harness.swipe(emu, 400, 233, 60, 233, steps=4, pause=0.4)
        self.assertGreater(dots("5-again"), 100)
        self.assertGreaterEqual(free(), 256, "displayworkq has 272 B left in the stock on this walk")
        self.no_faults()

    def test_accent(self):
        emu = self.emu

        def check(label, choice, view, like, scroll=False):
            emu.poke(ACCENT_CHOICE, bytes([choice]))  # each time: without its file any loader view puts it back to 0
            emu.call(harness.OPEN_VIEW, view, 0)
            emu.sleep(1.5)
            if scroll:
                harness.swipe(emu, 200, 380, 200, 120, steps=4, pause=2)
            self.on(view)
            at = self.shot(f"{label}-{view:x}")
            px = [at(x, y) for y in range(0, 466, 2) for x in range(0, 466, 2)]
            self.assertGreater(sum(like(*p) for p in px), 25, f"{label} on {view:#x}")
            self.assertEqual(sum(r > 120 and g < 60 and b < 40 for r, g, b in px), 0, f"orange on {view:#x}")
            self.button()

        teal = lambda r, g, b: g > r + 25 and b > r + 25
        check("teal", 5, FIND_PHONE_VIEW, teal)
        check("teal", 5, SOUND_VIEW, teal, scroll=True)  # a switch that is on
        check("amber", 3, FIND_PHONE_VIEW, lambda r, g, b: r > b + 40 and g > b + 25)
        # the face's color, if it has a Colour page
        att, entry = emu.peek(FACES + 6, 1)[0], FACES + 0xC + 16 * emu.peek(FACES + 5, 1)[0]
        emu.poke(FACES + 6, bytes([att | 2]))
        emu.poke(entry + 7, b"\x05")
        check("face-green", 0, FIND_PHONE_VIEW, lambda r, g, b: g > r + 20 and g > b + 10)
        emu.poke(FACES + 6, bytes([att]))
        self.no_faults()

    def test_face_color(self):
        """A step to another color in the face editor puts the accent back to the face's; opening the editor does not. This emulator has no
        /NAND: volume, so the setting is checked in RAM only."""
        emu = self.emu
        choice = lambda: emu.peek(ACCENT_CHOICE, 1)[0]
        color = lambda: emu.peek(FACES + 0xC + 16 * emu.peek(FACES + 5, 1)[0] + 7, 1)[0]
        emu.poke(FACES + 6, bytes([emu.peek(FACES + 6, 1)[0] | 2]))  # a Colour page
        emu.send("t 1 233 233", pause=1.5)
        emu.send("t 0 233 233", pause=1.5)
        self.tap(233, 420, pause=2)
        self.on(EDITOR_VIEW)
        self.shot("editor")
        emu.poke(ACCENT_CHOICE, b"\x03")
        before = color()
        self.assertEqual(choice(), 3)
        harness.swipe(emu, 233, 330, 233, 130, steps=3, pause=1)
        self.shot("next")
        self.assertNotEqual(color(), before)
        self.assertEqual(choice(), 0)
        self.no_faults()

    def test_stock_apps(self):
        """The deleted ones are gone from the List and the Grid (frames), and their views go back at once."""
        emu, (gone, kept) = self.emu, ((0x6A, 0xCD), (0xF6, 0x81, 0x61, 0x1C))
        self.button()
        self.on(LIST_VIEW)
        self.shot("0-list")
        self.button()
        for view in gone:
            emu.call(harness.OPEN_VIEW, view, 0)
            emu.sleep(2)
            self.on(CLOCK_VIEW)
        for view in kept:
            emu.call(harness.OPEN_VIEW, view, 0)
            emu.sleep(2)
            self.on(view)
            self.shot(f"1-{view:x}")
            self.button()
            self.on(CLOCK_VIEW)
        emu.call(harness.OPEN_VIEW, GRID_VIEW, 0)
        emu.sleep(2)
        self.tap(233, 330)
        self.button()
        self.button()
        self.on(LIST_VIEW)
        self.shot("2-grid")
        for i in range(3):
            harness.swipe(emu, 233, 380, 233, 100, steps=4, pause=1)
        at = self.shot("3-grid-end")
        self.assertGreater(sum(max(at(x, y)) > 60 for x in range(0, 466, 4) for y in range(0, 466, 4)), 200)
        self.no_faults()

    def test_player(self):
        """As tests/test_player_e2e.py on this watch: its own properties, its Quick Gestures setting (0xBB)."""
        emu, view = self.emu, 0x90
        ids = dict(S=STUB_RAM, VOL=STUB_RAM + 0xFE0, REC=STUB_RAM + 0xFE8, UX2SYS_GETTERS=0x10220DE4, PHONE_LINK=0x34,
                   MEDIA_AVAILABLE=0x53, MEDIA_PLAYING=0x54, MEDIA_CMD=0x55, MEDIA_INFO=0x56, VOLUME=0x57)
        self.enterContext(mock.patch.multiple(media, **ids))
        proc = struct.unpack_from("<I", APP.read_bytes(), firmware.WP3_STUB_OFFSET + 0x5C)[0]

        def repaint():
            emu.call(0x101D5721, view)  # posts PAINT, as the launcher does on the phone's media events (0xD3)
            emu.sleep(1.5)

        emu.call(harness.OPEN_VIEW, view, 0)
        emu.sleep(2)
        self.on(view)
        self.shot("0-no-phone")
        media.fake_media(emu)
        media.fake_volume(emu)
        repaint()
        self.shot("1-playing")
        for x, y, cmd in ((233, 240, 2), (233, 240, 1), (95, 240, 3), (371, 240, 4), (285, 356, 5), (181, 356, 6)):
            n = media.recorded(emu)[1]
            self.tap(x, y)
            self.assertEqual(media.recorded(emu), (cmd, n + 1))
        for step, cmd in ((-80, 5), (80, 6)):
            n = media.recorded(emu)[1]
            emu.send(*[f"r {step}"] * 6, pause=0.5)
            self.assertEqual(media.recorded(emu), (cmd, n + 1), "the crown")
        emu.poke(STUB_RAM + 0xF30, "夜に駆ける".encode().ljust(0x41, b"\0") + "Кино".encode().ljust(0x41, b"\0"))
        repaint()
        self.shot("2-scripts")
        # 0xBB: the gesture on with next (3); the user's button (0x40000001) with previous (2) in its first slot
        get, at = STUB_RAM + 0xEC0, STUB_RAM + 0xFF0
        emu.poke(get, struct.pack("<10H", 0x2101, 0x7001, 0x2103, 0x8341, 0x2102, 0x7241, 0x8141, 0x2000, 0x4770, 0))
        emu.poke(media.UX2SYS_GETTERS + 0xBB * 12 + 4, struct.pack("<I", get | 1))
        for key, cmd in ((0x20000036, 4), (0x40000001, 3)):
            emu.poke(at, struct.pack("<2I", key, 0))
            n = media.recorded(emu)[1]
            emu.call(proc, view, 13, at, thread=b"ui_s")
            self.assertEqual((harness.u32(emu, at + 4), media.recorded(emu)), (1, (cmd, n + 1)), hex(key))
        for _ in range(3):
            self.button()
            self.on(CLOCK_VIEW)
            emu.call(harness.OPEN_VIEW, view, 0)
            emu.sleep(2)
            self.on(view)
        # the card next to the face is another view with the same proc; both are laid out here
        emu.call(harness.OPEN_VIEW, 0x10A, 0)
        emu.sleep(2)
        self.on(0x10A)
        self.shot("3-card")
        n = media.recorded(emu)[1]
        self.tap(371, 240)
        self.assertEqual(media.recorded(emu), (4, n + 1))
        self.button()
        self.no_faults()

    def test_slot_frame(self):
        """DataPulse's Function page: a round slot in our dashes, a half disc as the stock draws it."""
        emu = self.emu
        emu.send("t 1 233 233", pause=1.5)
        emu.send("t 0 233 233", pause=1.5)
        for _ in range(6):
            harness.swipe(emu, 380, 233, 120, 233, steps=4, pause=1)
        self.tap(233, 420, pause=2)
        self.on(EDITOR_VIEW)
        at = self.shot("editor")
        ring = [max(at(round(353.5 + 32 * math.cos(a / 40)), round(234.5 + 32 * math.sin(a / 40)))) > 90 for a in range(251)]
        self.assertGreater(sum(a != b for a, b in zip(ring, ring[1:])), 16, "dashes")
        line = [at(x, 273)[0] for x in range(120, 350)]
        self.assertGreater(min(line), 60, "the half disc's line has no gaps")
        self.no_faults()


if __name__ == "__main__":
    unittest.main()
