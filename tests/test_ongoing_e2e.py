"""Ongoing activities (stub 46, docs/abi-1.4.md "Ongoing activity") with the timer example: a running timer is a chip at
6 o'clock on the watch face whose ring runs out by itself; a tap on it opens the timer; cancelled, at its end and with
the app deleted it goes. ongoing-probe's arc turns, under its own icon. Over a face app too. Needs
target/{,cinder/,ember/}app-wp2.bin (scripts/build-fw), target/{loader,timer,ongoing-probe,face-clock}.wp2app. Frames go to runs/ongoing/."""
import math
import unittest
from contextlib import contextmanager
from unittest import skipUnless

from tests.e2e import harness
from tests.e2e.netsim import netsim, paired_nor
from tests.test_demo_e2e import save_png
from tests.test_face_app_e2e import toggle_face
from wp2apps import firmware, paths

OUT = paths.ROOT / "runs" / "ongoing"
RUNNING = harness.STUB_RAM + 6
STATE = harness.STUB_RAM + 0xDF0  # StubRam.ongoing_state
FACE, MENU = 0x10, 0xF0
CHIP = (233, 428)
ROW = lambda i: 180 + 128 * i


@skipUnless(harness.E2E, "set WP2_E2E=1 (needs the emulator, netsimd and gdb)")
class OngoingTest(unittest.TestCase):
    def setUp(self):
        OUT.mkdir(parents=True, exist_ok=True)

    @contextmanager
    def watch(self, name, app, *names):
        nor = firmware.stage_nor(paired_nor(), (paths.ROOT / "target" / app).read_bytes())
        with netsim() as port, harness.Emu(f"ongoing-{name}", nor=nor, hci_port=port) as emu:
            emu.wait_uart("launcher enter", 60)
            emu.keep_awake()
            for n in names:
                harness.cli_out(["install", paths.ROOT / "target" / f"{n}.wp2app", "--hci-port", port])
            self.shot = lambda what: save_png(OUT / f"{name}-{what}.png", *harness.round_panel(*emu.frame()))
            yield emu, port
            self.assertNotIn("FATAL", emu.uart().upper())

    def ring(self, emu):
        """How much of the ring is lit, clockwise from 12 o'clock, 0..1; None = no ring there."""
        w, _, px = emu.frame()

        def round_at(r):
            for i in range(72):
                a = math.radians(5 * i + 2.5)
                at = 3 * (round(CHIP[1] - 0.5 - r * math.cos(a)) * w + round(CHIP[0] - 0.5 + r * math.sin(a)))
                yield max(px[at:at + 3])

        seen = list(round_at(23))
        # the ring, its track included, and black between it and the icon; the face may still be fading in
        if min(seen) < 20 or max(round_at(19.5)) > 20:
            return None
        return sum(v > 90 for v in seen) / 72

    def tap(self, emu, x, y, pause=2):
        emu.send(f"t 1 {x} {y}", f"t 0 {x} {y}", pause=pause)

    def to_face(self, emu):
        for _ in range(4):
            if harness.focused(emu) == FACE:
                return
            emu.send("c 1", "c 0", pause=2)
        self.fail(f"no face: view {harness.focused(emu)}")

    def start(self, emu, row):
        harness.open_app(emu, 0)
        self.tap(emu, 200, ROW(row), pause=1)
        self.assertNotEqual(harness.u32(emu, STATE), 0, "the timer set no activity")

    def chip(self, name, app):
        with self.watch(name, app, "loader", "timer") as (emu, port):
            self.assertIsNone(self.ring(emu))
            self.start(emu, 0)  # 1 min
            self.to_face(emu)
            self.assertEqual(emu.peek(RUNNING, 1), b"\xff")
            first = self.ring(emu)
            self.shot("face")
            self.assertIsNotNone(first, "no chip on the face")
            emu.sleep(12)
            later = self.ring(emu)
            self.shot("later")
            self.assertAlmostEqual(first - later, 0.2, delta=0.08, msg=f"{first} -> {later}")

            # it goes with the page, and is there again
            emu.send(*[f"t 1 {x} 233" for x in range(400, 200, -25)], pause=0.5)
            self.shot("dragged")
            emu.send("t 0 225 233", pause=3)
            self.to_face(emu)
            self.assertIsNotNone(self.ring(emu))

            self.tap(emu, *CHIP)
            self.shot("opened")
            self.assertEqual((harness.focused(emu), emu.peek(RUNNING, 1)), (MENU, b"\x00"), "the tap did not open it")
            emu.send("c 1", "c 0", pause=2)
            self.assertEqual(harness.focused(emu), FACE, "its end does not come back to the face")
            self.assertIsNotNone(self.ring(emu))
            for _ in range(60):  # the end, with nobody there
                if self.ring(emu) is None:
                    break
                emu.sleep(1)
            self.shot("over")
            emu.sleep(1)  # it shrinks first
            self.assertEqual((self.ring(emu), harness.u32(emu, STATE)), (None, 0))

    def test_ember(self):
        self.chip("ember", "ember/app-wp2.bin")

    def test_fmc(self):
        self.chip("fmc", "app-wp2.bin")

    def test_cancel_and_delete(self):
        with self.watch("cinder", "cinder/app-wp2.bin", "loader", "timer") as (emu, port):
            self.start(emu, 1)  # 3 min
            self.to_face(emu)
            self.assertGreater(self.ring(emu), 0.9)
            self.tap(emu, *CHIP)
            self.tap(emu, 200, ROW(0), pause=1)  # Cancel
            self.assertEqual(harness.u32(emu, STATE), 0)
            self.to_face(emu)
            self.assertIsNone(self.ring(emu))

            self.start(emu, 1)
            self.to_face(emu)
            self.assertIsNotNone(self.ring(emu))
            harness.cli_out(["remove", "--slot", "0", "--hci-port", port])
            emu.keep_awake()
            emu.sleep(3)
            self.assertEqual((self.ring(emu), harness.u32(emu, STATE)), (None, 0), "the deleted app's chip stays")

    def test_turning_arc(self):
        with self.watch("probe", "ember/app-wp2.bin", "loader", "ongoing-probe") as (emu, port):
            harness.open_app(emu, 0)
            self.to_face(emu)
            for i in range(4):
                self.shot(f"turning-{i}")
                self.assertTrue(0.05 < self.ring(emu) < 0.45, self.ring(emu))
                emu.sleep(0.4)

    def test_over_a_face_app(self):
        with self.watch("faceapp", "cinder/app-wp2.bin", "loader", "face-clock", "timer") as (emu, port):
            harness.ready(emu)
            toggle_face(self, emu, only=True)
            self.shot("before")
            harness.to_app_list(emu, bottom=False)
            self.tap(emu, 200, harness.APPS_ROW_Y + 104, pause=3)
            self.assertEqual(emu.peek(RUNNING, 1), b"\x01", "the timer did not start")
            self.tap(emu, 200, ROW(1), pause=1)
            self.assertNotEqual(harness.u32(emu, STATE), 0)
            self.to_face(emu)
            emu.sleep(3)
            self.shot("face")
            self.assertEqual(emu.peek(RUNNING, 1), b"\x00")
            self.assertGreater(self.ring(emu), 0.9)
            self.tap(emu, *CHIP, pause=3)
            self.assertEqual((harness.focused(emu), emu.peek(RUNNING, 1)), (MENU, b"\x01"))


if __name__ == "__main__":
    unittest.main()
