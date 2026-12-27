"""Alarms and notifications for apps (stub 28, docs/abi-1.4.md "Alarms") with the timer example: a one-minute timer
rings from a dark watch face, while it is open itself, and over another app (which stays; a notification names the
timer and the watch buzzes until it is closed), and after a reboot. Needs target/app-wp2.bin (scripts/build-fw), target/{timer,hello}.wp2app (scripts/build-app). Frames go to
runs/alarm/."""
import asyncio
import re
import struct
import unittest
from unittest import skipUnless

from tests import test_back_e2e  # not its classes: unittest would run them here
from tests.e2e import harness
from tests.test_api_e2e import session
from tests.test_demo_e2e import save_png
from wp2apps import paths

OUT = paths.ROOT / "runs" / "alarm"
RUNNING = harness.STUB_RAM + 6
ALARMS = harness.STUB_RAM + 0xC4C  # wp2_core::layout::StubRam alarms: 24 × u32, light, due, told
POPUP = 0x3800FAF4  # u8 flags, u16 ids at +2 / +4 (docs/recon.md, set_popup_msgbox)
FACE = 0x10
ALARM_IRQ = 0x101212F9  # the alarm8hz driver's callback (docs/recon.md, "Period tasks")
ALARM_DEV = 0x100E5DDC  # literal: where period_task keeps the driver
KEPT = b"/NAND:/wp2apps/alarm.cfg"
UTC_NOW = 0x100C148D
CLOCK_MS = 0x100E5B59
DND = 0x380077F8 + 0xEC  # all day
ROW = lambda i: 180 + 128 * i


@skipUnless(harness.E2E, "set WP2_E2E=1 (needs the emulator, netsimd and gdb)")
class AlarmTest(unittest.TestCase):
    def setUp(self):
        OUT.mkdir(parents=True, exist_ok=True)

    def running(self, emu):
        return emu.peek(RUNNING, 1)[0]

    def alarms(self, emu):
        """(the slots with an alarm set, due bits)"""
        words = struct.unpack("<27I", emu.peek(ALARMS, 108))
        return [i for i, at in enumerate(words[:24]) if at], words[25]

    def start_timer(self, emu):
        """Slot 0's timer, "1 min", from the menu."""
        harness.open_app(emu, 0)
        self.assertEqual(self.running(emu), 0)
        save_png(OUT / "list.png", *emu.frame())
        emu.send(f"t 1 200 {ROW(0)}", f"t 0 200 {ROW(0)}", pause=1)
        self.assertEqual(self.alarms(emu), ([0], 0), "the timer set no alarm")
        plan = int(re.findall(r"period_task_set_timeout_ms alarm_msec (\d+)", emu.uart())[-1])
        self.assertLessEqual(plan, 60_000, "the hardware alarm is planned later than the timer")
        save_png(OUT / "countdown.png", *emu.frame())

    def interrupt(self, emu, now=True):
        """The emulator counts the 8 Hz clock but never raises its alarm, so the test calls the driver's interrupt
        callback. `now`: the alarm of slot 0 is moved to the past, else the test has waited for it."""
        if now:
            emu.poke(ALARMS, struct.pack("<I", 1))
        emu.call(ALARM_IRQ, harness.u32(emu, harness.u32(emu, ALARM_DEV)))

    def wait_ring(self, emu, what, seconds=10):
        for _ in range(2 * seconds):
            if what():
                return
            emu.sleep(0.5)
        self.fail("the alarm never came: " + "".join(emu.uart()[-600:]))

    def assert_rings_and_stops(self, emu, name):
        mark = len(emu.motor())
        emu.sleep(4)
        self.assertGreater(len(emu.motor()) - mark, 4, "it does not keep buzzing")
        save_png(OUT / f"{name}.png", *emu.frame())
        emu.send("t 1 233 233", "t 0 233 233", pause=2)
        self.assertEqual(self.running(emu), 0xFF, "the tap did not stop it")
        mark = len(emu.motor())
        emu.sleep(2)
        self.assertEqual(len(emu.motor()), mark, "still buzzing")
        self.assertEqual(self.alarms(emu), ([], 0))
        self.assertNotIn("FATAL", emu.uart().upper())

    def test_rings_from_the_dark_face(self):
        with harness.installed(["loader", "timer"], name="alarm-dark") as (emu, port):
            async def bind():  # its "Paired" popup is closed before the timer opens
                async with session(port):
                    pass
            asyncio.run(bind())
            self.start_timer(emu)
            emu.send("c 1", "c 0", pause=2)  # the app ends
            self.assertEqual(self.running(emu), 0xFF)
            emu.send("c 1", "c 0", pause=2)
            self.assertEqual(harness.focused(emu), FACE)

            def dark():
                mark = len(emu.uart())
                self.assertEqual(self.alarms(emu), ([0], 0), "it rang before the screen was off")
                self.interrupt(emu)
                self.wait_ring(emu, lambda: self.running(emu) == 0)
                self.wait_ring(emu, lambda: "display blanking off" in emu.uart()[mark:])
                self.assertEqual(harness.focused(emu), 0xF0)
                self.assert_rings_and_stops(emu, "dark")
            test_back_e2e.ScreenOffTest.blank_and_wake(emu, port, during=dark)

    def test_rings_in_the_open_app_and_cancel(self):
        with harness.installed(["loader", "timer"], name="alarm-open") as (emu, _):
            self.start_timer(emu)
            emu.send(f"t 1 200 {ROW(0)}", f"t 0 200 {ROW(0)}", pause=1)  # Cancel
            self.assertEqual(self.alarms(emu), ([], 0))
            emu.send(f"t 1 200 {ROW(0)}", f"t 0 200 {ROW(0)}", pause=1)
            self.assertEqual(self.alarms(emu), ([0], 0))
            mark = len(emu.motor())
            emu.sleep(50)
            self.interrupt(emu, now=False)
            emu.sleep(2)
            self.assertEqual((self.alarms(emu), len(emu.motor())), (([0], 0), mark), "it rang early")
            emu.sleep(10)
            self.interrupt(emu, now=False)
            self.wait_ring(emu, lambda: len(emu.motor()) > mark)
            self.assert_rings_and_stops(emu, "open")

    def test_nobody_comes(self):
        """The timer gives up after two minutes and leaves a notification (Api::notify)."""
        with harness.installed(["loader", "timer"], name="alarm-missed") as (emu, _):
            self.start_timer(emu)
            self.interrupt(emu)
            self.wait_ring(emu, lambda: emu.motor())
            self.wait_ring(emu, lambda: emu.peek(POPUP, 1)[0] & 3, seconds=130)
            emu.sleep(1)
            save_png(OUT / "missed.png", *emu.frame())
            self.assertEqual(self.running(emu), 0xFF)
            self.assertNotIn("FATAL", emu.uart().upper())

    def test_another_app_stays(self):
        with harness.installed(["loader", "timer", "hello"], name="alarm-other") as (emu, _):
            self.start_timer(emu)
            emu.send("c 1", "c 0", pause=2)
            emu.send(f"t 1 200 {ROW(1)}", f"t 0 200 {ROW(1)}", pause=2)
            self.assertEqual(self.running(emu), 1, "hello did not start")
            self.interrupt(emu)
            self.wait_ring(emu, lambda: emu.peek(POPUP, 1)[0] & 3)
            emu.sleep(1)
            save_png(OUT / "other.png", *emu.frame())
            self.assertEqual(self.running(emu), 1, "the alarm closed the running app")
            # nobody closes it: a minute of buzzing, twice more 5 minutes apart (the test does not wait for them)
            for left in ([0], [0], []):
                self.assertEqual(self.alarms(emu), (left, 1), "the timer still has to get it")
                mark = len(emu.motor())
                emu.sleep(6)
                self.assertGreater(len(emu.motor()) - mark, 6, "it does not keep buzzing")
                if left:
                    self.interrupt(emu)
                    emu.sleep(2)
            harness.close_popup(emu)
            emu.sleep(1)
            self.assertEqual(self.alarms(emu), ([], 1))
            mark = len(emu.motor())
            emu.sleep(3)
            self.assertEqual(len(emu.motor()), mark, "still buzzing")
            self.assertEqual(self.running(emu), 1)
            emu.send("c 1", "c 0", pause=2)
            self.wait_ring(emu, lambda: self.alarms(emu) == ([], 0))
            emu.sleep(1)
            save_png(OUT / "told.png", *emu.frame())
            self.assertEqual(self.running(emu), 0, "the timer did not get its alarm")
            self.assertEqual(len(emu.motor()), mark, "it rang a second time")
            self.assertEqual(harness.read_file(emu, KEPT, 4), bytes(4))
            self.assertNotIn("FATAL", emu.uart().upper())

    def test_do_not_disturb_over_another_app(self):
        with harness.installed(["loader", "timer", "hello"], name="alarm-dnd") as (emu, _):
            self.start_timer(emu)
            emu.send("c 1", "c 0", pause=2)
            emu.send(f"t 1 200 {ROW(1)}", f"t 0 200 {ROW(1)}", pause=2)
            emu.poke(DND, struct.pack("<I", 1))
            mark = len(emu.motor())
            self.interrupt(emu)
            emu.sleep(8)
            save_png(OUT / "dnd.png", *emu.frame())
            print("popup under do-not-disturb", emu.peek(POPUP, 1)[0] & 3)
            self.assertGreater(len(emu.motor()) - mark, 6, "silent")

    def test_a_reboot_keeps_it(self):
        """Two reboots: one before the timer is due, one after it was (the time in the file is moved to the past)."""
        with harness.installed(["loader", "timer"], name="alarm-reboot") as (emu, port):
            self.start_timer(emu)
            at = struct.unpack("<I", harness.read_file(emu, KEPT, 4))[0]
            self.assertAlmostEqual(at, emu.call(UTC_NOW) + 55, delta=10)
            harness.write_file(emu, KEPT, 0, struct.pack("<I", at + 3600))
            harness.reboot(emu, port)
            harness.ready(emu)
            self.assertEqual(self.alarms(emu), ([0], 0), "the reboot lost the alarm")
            # still to come by the clock of the boot, or it would be taken for a missed one: the time zone was loaded
            self.assertEqual(harness.read_file(emu, KEPT, 4), struct.pack("<I", at + 3600))
            delay = struct.unpack("<I", emu.peek(ALARMS, 4))[0] - (emu.call(CLOCK_MS) & 0xFFFFFFFF)
            self.assertAlmostEqual(delay / 1000, at + 3600 - emu.call(UTC_NOW), delta=30)
            harness.write_file(emu, KEPT, 0, struct.pack("<I", at - 3600))
            harness.reboot(emu, port)
            harness.ready(emu)
            self.assertEqual(harness.read_file(emu, KEPT, 4), bytes(4), "a missed alarm gets one chance")
            if self.running(emu) != 0:
                self.assertEqual(self.alarms(emu)[0], [0], "the missed alarm is gone")
                self.interrupt(emu)
            self.wait_ring(emu, lambda: self.running(emu) == 0)
            self.assert_rings_and_stops(emu, "missed-in-a-reboot")


if __name__ == "__main__":
    unittest.main()
