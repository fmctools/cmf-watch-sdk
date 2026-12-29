"""Ember's quick settings (docs/recon.md "Quick settings") and Google Sans Flex in the stock UI. A swipe down on the
face opens ours in place of the stock control centre; the tiles change the stock's own settings. Needs
target/ember/app-wp2.bin (scripts/build-fw ember). Frames go to runs/ember/."""
import os
import struct
import time
import unittest
from unittest import mock, skipUnless

from tests.e2e import harness
from tests.test_demo_e2e import save_png
from wp2apps import firmware, paths

OUT = paths.ROOT / "runs" / "ember"
CTRL_VIEW, CLOCK_VIEW, SETTINGS_VIEW, FLASHLIGHT_VIEW, ASK_VIEW = 1, 16, 0x44, 0x86, 0x98
LOADER_VIEW, FIND_PHONE_VIEW, START_TIME_VIEW, SOUND_VIEW, EDIT_VIEW = 0xF0, 0x43, 0x58, 0x4F, 0xDB
FACES = 0x3801AE50  # the face list: +5 the active entry; entries of 16 bytes from +0xC, their color at +7
FS_FIND_MOUNT = 0x10106FA1
USER = 0x380077F8  # user block 0: +0x28 brightness, +0xEC do not disturb all day
HOUR_FORMAT, GET_CHILD = 0x3800781B, 0x1012C3DD  # docs/hour-format.md; lv_obj_get_child


def starts_at(hour: int):
    """The watch's clock reads `hour`:05 when the emulator starts: its RTC is the host's local time."""
    now = time.gmtime()
    east = (hour * 60 + 5 - now.tm_hour * 60 - now.tm_min + 720) % 1440 - 720
    return mock.patch.dict(os.environ, TZ=f"TST{'-' if east >= 0 else '+'}{abs(east) // 60:02}:{abs(east) % 60:02}")


def shade_clock(emu, get_child: int, text: int) -> str:
    """The time the quick settings show; `text`: the label's text pointer, as lv_label_set_text has it."""
    label = emu.call(get_child, harness.u32(emu, harness.STUB_RAM + 0xD48), 0)  # StubRam::shade
    return emu.peek(harness.u32(emu, label + text), 6).split(b"\0")[0].decode()


def fake_battery(app: bytes, cell: int) -> bytes:
    """`app` with ux2sys's battery property (0x0A, handler 0x100E1DE8) read from `cell`: u8 percent, u8 charging."""
    at = 0x100E1DE8 - 0x10000000
    # ldr r3, =cell; ldrh r2, [r3]; strh r2, [r0]; movs r3, #0; strb r3, [r0, #2]; movs r0, #0; bx lr; nop
    code = struct.pack("<8HI", 0x4B03, 0x881A, 0x8002, 0x2300, 0x7083, 0x2000, 0x4770, 0xBF00, cell)
    return app[:at] + code + app[at + len(code):]


@skipUnless(harness.E2E, "set WP2_E2E=1 (needs the emulator and gdb)")
class EmberTest(unittest.TestCase):
    def test_quick_settings(self):
        OUT.mkdir(parents=True, exist_ok=True)
        nor = firmware.stage_nor(harness.stock_nor(), (paths.ROOT / "target/ember/app-wp2.bin").read_bytes())
        with starts_at(18), harness.Emu("ember", nor=nor) as emu:
            emu.wait_uart("launcher enter", 400)
            emu.keep_awake()

            def shot(name):
                save_png(OUT / f"{name}.png", *harness.round_panel(*emu.frame()))

            def tap(x, y, pause=1):
                emu.send(f"t 1 {x} {y}", f"t 0 {x} {y}", pause=pause)

            def pull():
                harness.swipe(emu, 233, 40, 233, 420, steps=4, pause=1.5)
                self.assertEqual(harness.focused(emu), CTRL_VIEW)

            shot("0-face")
            emu.send("t 1 233 40", "t 1 233 120", "t 1 233 200", "t 1 233 260", pause=0.5)
            shot("1-pulled-half")
            emu.send("t 1 233 380", "t 0 233 420", pause=1.5)
            self.assertEqual(harness.focused(emu), CTRL_VIEW)
            shot("2-shade")

            clock = {}
            for twelve in (1, 0):  # the phone's setting, seen at the next pull
                harness.swipe(emu, 233, 430, 233, 40, steps=4, pause=1.5)
                emu.poke(HOUR_FORMAT, bytes([twelve]))
                pull()
                clock[twelve] = shade_clock(emu, GET_CHILD, 0x2C)
                shot(f"2b-{'12' if twelve else '24'}-hours")
            self.assertRegex(clock[1], r"^6:\d\d$")
            self.assertRegex(clock[0], r"^18:\d\d$")

            level = harness.u32(emu, USER + 0x28)
            tap(105, 172)
            self.assertNotEqual(harness.u32(emu, USER + 0x28), level, "brightness")
            shot("3-brightness")
            tap(361, 172)
            self.assertEqual(harness.u32(emu, USER + 0xEC), 1, "do not disturb")
            shot("4-dnd")
            tap(361, 172)
            self.assertEqual(harness.u32(emu, USER + 0xEC), 0)
            tap(233, 272)
            shot("4b-aod")
            tap(233, 272)
            for x, y, view, name in ((233, 172, FLASHLIGHT_VIEW, "flashlight"), (233, 86, ASK_VIEW, "power-saving")):
                tap(x, y, pause=2)
                self.assertEqual(harness.focused(emu), view, name)
                shot(f"4c-{name}")
                emu.send("c 1", "c 0", pause=2)
                self.assertEqual(harness.focused(emu), CLOCK_VIEW, name)
                pull()
            tap(361, 272, pause=2)
            self.assertEqual(harness.focused(emu), SETTINGS_VIEW)
            shot("5-settings")
            emu.send("c 1", "c 0", pause=2)
            self.assertEqual(harness.focused(emu), CLOCK_VIEW)
            emu.send("c 1", "c 0", pause=2)
            shot("6-app-list")
            emu.send("c 1", "c 0", pause=2)
            free = []
            for _ in range(4):
                pull()
                harness.swipe(emu, 233, 430, 233, 40, steps=4, pause=1.5)
                self.assertEqual(harness.focused(emu), CLOCK_VIEW, "pushed up again")
                free.append(harness.settle(emu)[0])
            print("free", free)
            self.assertEqual(free[1], free[-1], "nothing leaks")

            uart = emu.uart()
            self.assertNotIn("FATAL", uart.upper())
            self.assertEqual(uart.count("*** Booting Zephyr"), 1, "guest rebooted")

    def test_battery_icon(self):
        """The quick settings' battery icon: the nearest of seven steps, the bolt, the exclamation up to 10 %."""
        OUT.mkdir(parents=True, exist_ok=True)
        cell = harness.STUB_RAM + 0xE80  # past StubRam
        app = fake_battery((paths.ROOT / "target/ember/app-wp2.bin").read_bytes(), cell)
        with harness.Emu("ember-battery", nor=firmware.stage_nor(harness.stock_nor(), app)) as emu:
            emu.wait_uart("launcher enter", 400)
            emu.keep_awake()
            # percent, charging -> the glyph past U+E100: 1..6 bars, 7 full, 8 charging, 9 critical
            for percent, charging, glyph in ((10, 0, 9), (11, 0, 1), (22, 0, 2), (50, 0, 4), (80, 0, 6), (92, 0, 6),
                                             (93, 0, 7), (100, 0, 7), (5, 2, 8), (100, 3, 8)):
                emu.poke(cell, bytes([percent, charging]))
                harness.swipe(emu, 233, 40, 233, 420, steps=4, pause=1.5)
                self.assertEqual(harness.focused(emu), CTRL_VIEW)
                pill = emu.call(GET_CHILD, harness.u32(emu, harness.STUB_RAM + 0xD48), 1)
                icon, text = (emu.peek(harness.u32(emu, emu.call(GET_CHILD, pill, i) + 0x2C), 5).split(b"\0")[0].decode()
                              for i in (0, 1))
                save_png(OUT / f"battery-{percent}-{charging}.png", *harness.round_panel(*emu.frame()))
                self.assertEqual((text, ord(icon) - 0xE100), (f"{percent}%", glyph), (percent, charging))
                harness.swipe(emu, 233, 430, 233, 40, steps=4, pause=1.5)
            self.assertNotIn("FATAL", emu.uart().upper())

    def test_scroll_bar(self):
        """figOS's scroll bar in a stock list: at 3 o'clock, its thumb from end to end, away a second after."""
        OUT.mkdir(parents=True, exist_ok=True)
        nor = firmware.stage_nor(harness.stock_nor(), (paths.ROOT / "target/ember/app-wp2.bin").read_bytes())
        with harness.Emu("ember-scroll", nor=nor) as emu:
            emu.wait_uart("launcher enter", 400)
            harness.ready(emu)
            emu.keep_awake()
            emu.call(harness.OPEN_VIEW, SETTINGS_VIEW, 0)
            emu.sleep(2)

            def bar(name):
                """The rows of the bar's column that its thumb and its track are on."""
                w, h, px = harness.round_panel(*emu.frame())
                save_png(OUT / f"scroll-{name}.png", w, h, px)
                col = [(y, px[3 * (y * w + 455)]) for y in range(170, 297)]
                return [y for y, r in col if r > 100], [y for y, r in col if 20 < r < 70]  # (the panel is dimmed)

            self.assertEqual(bar("0-rest"), ([], []))
            emu.send("t 1 200 300", "t 1 200 270", "t 1 200 240", "t 1 200 230", pause=1)  # held: it stays
            top, track = bar("1-top")
            self.assertTrue(top and track and top[0] < 200 and track[-1] > 260, (top, track))
            emu.send("t 0 200 262", pause=3)
            self.assertEqual(bar("2-gone"), ([], []))
            for _ in range(12):
                harness.swipe(emu, 200, 400, 200, 80, pause=0.3)
            emu.sleep(2)
            emu.send("t 1 200 300", "t 1 200 280", "t 1 200 200", "t 1 200 120", pause=0.5)
            end, track = bar("3-pulled-past-the-end")
            self.assertTrue(end and track and end[-1] > 265 and track[0] < 200, (end, track))
            self.assertLess(len(end), len(top), "shorter past the end")
            emu.send("t 0 200 120", pause=3)
            self.assertEqual(bar("4-gone"), ([], []))
            emu.send("r 80", "r 80", pause=0.3)
            self.assertTrue(bar("5-crown")[0], "the crown shows it")
            uart = emu.uart()
            self.assertNotIn("FATAL", uart.upper())
            self.assertEqual(uart.count("*** Booting Zephyr"), 1, "guest rebooted")

    def test_slot_frame(self):
        """The editor's Function page: dashes around the slot in place of the face's red frame, and a tap still works."""
        OUT.mkdir(parents=True, exist_ok=True)
        nor = firmware.stage_nor(harness.stock_nor(), (paths.ROOT / "target/ember/app-wp2.bin").read_bytes())
        with harness.Emu("ember-slot", nor=nor) as emu:
            emu.wait_uart("launcher enter", 400)
            harness.ready(emu)
            emu.keep_awake()

            def shot(name):
                w, h, px = harness.round_panel(*emu.frame())
                save_png(OUT / f"slot-{name}.png", w, h, px)
                return w, px

            emu.send("t 1 233 233", pause=1.5)
            emu.send("t 0 233 233", pause=1)
            emu.send("t 1 233 420", "t 0 233 420", pause=1.5)
            harness.swipe(emu, 380, 233, 80, 233, steps=4, pause=1.5)
            w, px = shot("0-function")
            dashes = []
            for y in range(380, 392):  # the frame's bottom side
                lit = [max(px[3 * (y * w + x):][:3]) > 40 for x in range(75, 392)]
                dashes.append(sum(b and not a for a, b in zip([False, *lit], lit)))
            self.assertTrue(15 <= max(dashes) <= 30, dashes)
            emu.send("t 1 233 330", "t 0 233 330", pause=2)
            w, px = shot("1-list")
            self.assertGreater(sum(px[3 * (212 * w + 60):3 * (212 * w + 400)]), 340 * 3 * 20, "the list's first row")
            uart = emu.uart()
            self.assertNotIn("FATAL", uart.upper())
            self.assertEqual(uart.count("*** Booting Zephyr"), 1, "guest rebooted")

    def test_accent(self):
        """The Accent app's setting, or the face's color, in figOS's soft tones, all over the stock UI."""
        OUT.mkdir(parents=True, exist_ok=True)
        nor = firmware.stage_nor(harness.stock_nor(), (paths.ROOT / "target/ember/app-wp2.bin").read_bytes())
        with harness.Emu("ember-accent", nor=nor) as emu:
            emu.wait_uart("launcher enter", 400)
            harness.ready(emu)
            name, mount = harness.STUB_RAM + 0xE20, harness.STUB_RAM + 0xE70
            emu.poke(name, b"/NAND:/wp2apps\0")
            emu.call(FS_FIND_MOUNT, mount, name, 0, thread=b"ui_s")
            mount = harness.u32(emu, mount)
            mkdir = harness.u32(emu, harness.u32(emu, mount + 0x1C) + 0x3C)
            self.assertEqual(emu.call(mkdir, mount, name, thread=b"ui_s"), 0)

            def choose(choice, reset=False, custom=None):
                harness.write_file(emu, b"/NAND:/wp2apps/accent.cfg", 0,
                                   b"WPAC" + bytes([2, choice, 255 - choice, custom is not None]) + struct.pack("<H", custom or 0),
                                   create=True)
                if reset:
                    emu.gdb("monitor system_reset")
                    harness.wait_boot(emu, 1)
                    emu.sleep(3)
                else:  # what the stub sees when an app ran: it reads the setting again
                    emu.call(harness.OPEN_VIEW, LOADER_VIEW, 0)
                    emu.sleep(1.5)

            def check(label, view, like):
                """`view` has marks in the accent (`like(r, g, b)`) and none in the stock's orange."""
                emu.call(harness.OPEN_VIEW, view, 0)
                emu.sleep(2)
                self.assertEqual(harness.focused(emu), view)
                w, h, px = harness.round_panel(*emu.frame())
                save_png(OUT / f"accent-{label}-{view:x}.png", w, h, px)
                px = list(zip(px[::3], px[1::3], px[2::3]))
                self.assertGreater(sum(like(*p) for p in px), 100, f"{label} on {view:#x}")
                self.assertEqual(sum(r > 120 and g < 60 and b < 40 for r, g, b in px), 0, f"orange on {view:#x}")
                emu.send("c 1", "c 0", pause=1.5)

            # a picture, a label's color, and a switch that is on (white in the stock)
            choose(5)
            for view in (FIND_PHONE_VIEW, START_TIME_VIEW, SOUND_VIEW):
                check("teal", view, lambda r, g, b: g > r + 25 and b > r + 25)
            # the user's own color as it is: the soft green has twice this red and blue
            choose(0x80, custom=0x07E0)
            check("custom-green", FIND_PHONE_VIEW, lambda r, g, b: g > 60 and g > 2 * r and g > 2 * b)
            choose(3, reset=True)
            for view in (FIND_PHONE_VIEW, START_TIME_VIEW):
                check("amber", view, lambda r, g, b: r > b + 40 and g > b + 25)
            choose(0)
            active = emu.peek(FACES + 5, 1)[0]
            emu.poke(FACES + 0xC + 16 * active + 7, b"\x07")  # the face's green
            check("face-green", FIND_PHONE_VIEW, lambda r, g, b: g > r + 20 and g > b + 10)

            # a dot of the face editor (hold the face, its gear) has the color the system takes from it
            def panel():
                w, _, px = harness.round_panel(*emu.frame())
                return w, list(zip(px[::3], px[1::3], px[2::3]))

            choose(3)
            emu.send("c 1", "c 0", pause=1.5)
            emu.send("t 1 233 233", pause=1.5)
            emu.send("t 0 233 233", pause=1.5)
            emu.send("t 1 233 420", "t 0 233 420", pause=2)
            self.assertEqual(harness.focused(emu), EDIT_VIEW)
            choice = harness.STUB_RAM + 0xD4D  # StubRam.accent_choice
            self.assertEqual(emu.peek(choice, 1)[0], 3)  # not by opening the editor
            for _ in range(10):  # to the first dot
                harness.swipe(emu, 233, 130, 233, 330, steps=3, pause=0.5)
            self.assertEqual(emu.peek(choice, 1)[0], 0)  # the last choice wins: the face's color
            dots = {}
            for index in range(1, 11):
                self.assertEqual(emu.peek(FACES + 0xC + 16 * active + 7, 1)[0], index)
                w, px = panel()
                dots[index] = px[233 * w + 433]
                harness.swipe(emu, 233, 330, 233, 130, steps=3, pause=0.5)
            self.assertEqual(len(set(dots.values())), 10, dots)
            for _ in range(2):
                emu.send("c 1", "c 0", pause=1.5)
            emu.call(harness.OPEN_VIEW, LOADER_VIEW, 0)  # reads the file again
            emu.sleep(1.5)
            self.assertEqual(emu.peek(choice, 1)[0], 0)
            emu.send("c 1", "c 0", pause=1.5)
            for index, dot in dots.items():
                emu.poke(FACES + 0xC + 16 * active + 7, bytes([index]))
                emu.call(harness.OPEN_VIEW, FIND_PHONE_VIEW, 0)
                emu.sleep(1.5)
                self.assertGreater(panel()[1].count(dot), 100, f"dot {index} {dot}")
                emu.send("c 1", "c 0", pause=1)
            # the thread that loads pictures has 1256 bytes of stack; Cinder leaves about 548, a file read there 292
            self.assertGreater(harness.free_stack(emu, harness.thread(emu, b"res_")), 450)
            uart = emu.uart()
            self.assertNotIn("FATAL", uart.upper())
            self.assertEqual(uart.count("*** Booting Zephyr"), 2, "the reset above, no other")


if __name__ == "__main__":
    unittest.main()
