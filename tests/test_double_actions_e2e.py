"""What a double press of the crown does besides starting an app (stub 36, fw/wp2-stub/src/key.rs), on Cinder: the
picker's actions, do-not-disturb, play / pause, the flashlight and find my phone; an app started by it gets SHORTCUT.
And an app's card in a slot of a watch face (`Api::app_widget`, `Api::open_app`) with the Card face of the apps repo.
Needs target/cinder/app-wp2.bin (scripts/build-fw cinder), target/{loader,motor-hold,disconn-alert}.wp2app and
target/card.wp2app (the apps repo's). Frames go to runs/double/."""
import struct
import unittest
from unittest import skipUnless

from tests.e2e import harness
from tests.test_demo_e2e import save_png
from tests.test_inbox_e2e import DND, cinder, pulses, stack_free
from tests.test_music_e2e import REC, fake_media, fake_volume
from wp2apps import paths

OUT = paths.ROOT / "runs" / "double"
RUNNING = harness.STUB_RAM + 6
DOUBLE, FACE_FILE = b"/NAND:/wp2apps/dbl.cfg", b"/NAND:/wp2apps/face"
FACE, SETTINGS, FLASHLIGHT, FIND_PHONE = 16, 0x44, 0x86, 0x43
SHORTCUT = 16


def double_press(emu):
    """Two crown presses on the face. A busy host may merge them into one, which opens the app list: back and again."""
    for _ in range(4):
        emu.send("c 1", "c 0", "c 1", "c 0", pause=4)
        if harness.focused(emu) != harness.APPLIST_VIEW:
            return
        emu.send("c 1", "c 0", pause=3)
    raise RuntimeError("the emulator merges the presses")


@skipUnless(harness.E2E, "set WP2_E2E=1 (needs the emulator, netsimd and gdb)")
class DoubleActionsTest(unittest.TestCase):
    def setUp(self):
        OUT.mkdir(parents=True, exist_ok=True)

    def test_actions(self):
        with cinder(["loader", "motor-hold"], "double-actions") as (emu, _):
            shot = lambda n: save_png(OUT / f"{n}.png", *emu.frame())
            tap = lambda y: emu.send(f"t 1 233 {y}", f"t 0 233 {y}", pause=3)
            press = lambda: emu.send("c 1", "c 0", pause=3)
            pick = lambda byte: harness.write_file(emu, DOUBLE, 0, bytes([byte]) + b"x\0", create=True)

            harness.ready(emu)
            emu.call(harness.OPEN_VIEW, SETTINGS, 0)
            emu.sleep(2)
            for _ in range(12):
                harness.swipe(emu, 233, 400, 233, 120, pause=0.5)
            emu.sleep(2)
            tap(330)
            self.assertEqual(harness.focused(emu), 0xF0)
            shot("picker")
            harness.swipe(emu, 233, 400, 233, 144, steps=20)
            shot("picker-2")
            tap(PICK_Y(3) - 256 + 20)
            self.assertEqual(harness.read_file(emu, DOUBLE, 26), b"\x82Do not disturb\0")
            shot("settings")
            press()
            self.assertEqual(harness.focused(emu), FACE)

            dnd = lambda: harness.u32(emu, DND)
            mark = len(emu.motor())
            double_press(emu)
            self.assertEqual((dnd(), harness.focused(emu)), (1, FACE))
            self.assertEqual(len(pulses(emu.motor()[mark:])), 1)
            mark = len(emu.motor())
            double_press(emu)
            self.assertEqual((dnd(), harness.focused(emu)), (0, FACE))
            self.assertEqual(len(pulses(emu.motor()[mark:])), 2)

            pick(0x80)
            double_press(emu)
            self.assertEqual(harness.focused(emu), FLASHLIGHT)
            shot("flashlight")
            press()
            self.assertEqual(harness.focused(emu), FACE)
            pick(0x83)
            double_press(emu)
            self.assertEqual(harness.focused(emu), FIND_PHONE)
            shot("find-phone")
            press()
            self.assertEqual(harness.focused(emu), FACE)

            pick(0)  # motor-hold
            double_press(emu)
            self.assertEqual(emu.peek(RUNNING, 1), b"\0")
            self.assertEqual(harness.read_marker(emu)[:1], [SHORTCUT])
            self.assertNotIn("FATAL", emu.uart().upper())

    def test_play_pause(self):
        with cinder(["loader"], "double-play") as (emu, _):
            harness.ready(emu)
            harness.write_file(emu, DOUBLE, 0, b"\x81x\0", create=True)
            mark = len(emu.motor())
            double_press(emu)
            self.assertEqual((harness.focused(emu), emu.motor()[mark:]), (FACE, []), "no phone: no answer")
            fake_media(emu)
            fake_volume(emu)
            double_press(emu)
            self.assertEqual(struct.unpack("<2I", emu.peek(REC, 8)), (2, 1), "it plays: pause, once")
            self.assertEqual(harness.focused(emu), FACE)
            self.assertNotIn("FATAL", emu.uart().upper())

    def test_app_on_the_face(self):
        with cinder(["loader", "disconn-alert", "card"], "face-slots") as (emu, _):
            shot = lambda n: save_png(OUT / f"{n}.png", *emu.frame())
            harness.ready(emu)
            harness.open_app(emu, 0)  # writes its widget: "BLE Alert" OFF
            emu.send("c 1", "c 0", pause=2)
            harness.write_file(emu, FACE_FILE, 0, b"\1", create=True)
            emu.send("c 1", "c 0", pause=4)
            self.assertEqual((harness.focused(emu), emu.peek(RUNNING, 1)), (FACE, b"\1"))
            shot("card")
            emu.send("t 1 233 60", pause=1.5)
            emu.send("t 0 233 60", pause=2)
            shot("card-edit")
            for i in range(4):  # DAY → WEEK, HEART RATE, STEPS, the first app
                emu.send("t 1 140 362", "t 0 140 362", pause=1.5)
                shot(f"card-edit-{i}")
            emu.send("t 1 233 40", "t 0 233 40", pause=2)
            shot("card-app")
            free = stack_free(emu)
            print("stack free", free)
            self.assertGreater(free, 1024)
            emu.send("t 1 140 362", "t 0 140 362", pause=4)
            shot("card-opened")
            self.assertEqual((harness.focused(emu), emu.peek(RUNNING, 1)), (0xF0, b"\0"))
            emu.send("c 1", "c 0", pause=3)
            emu.send("c 1", "c 0", pause=4)
            self.assertEqual((harness.focused(emu), emu.peek(RUNNING, 1)), (FACE, b"\1"))
            shot("card-back")
            self.assertNotIn("FATAL", emu.uart().upper())


PICK_Y = lambda row: 180 + 128 * row  # "Off", the four actions, the apps (wp2-loader menu.rs)

if __name__ == "__main__":
    unittest.main()
