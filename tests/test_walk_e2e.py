"""A walk the watch offers to record counts from where it began (stub 66, fw/wp2-stub/src/walk.rs, docs/recon.md "Workout
detection"). The emulator has no steps: made-up results of the step counter go to the stock's own handler, and the stub's log
is moved back in time in place of waiting. Needs target/{,ember/}app-wp2.bin (scripts/build-fw); Ember needs the de-fill QEMU
(docs/firmwares.md)."""
import struct
import unittest
from unittest import skipUnless

from tests.e2e import harness
from tests.test_demo_e2e import save_png
from wp2apps import firmware, paths

OUT = paths.ROOT / "runs/e2e/walk"
UI = b"ui_s"
RESULT = 0x100E2EE9  # the sensors' results: (14 = the step counter, result)
EVERYDAY, NOTICED, OUTDOOR = 0x3E9, 0x66, 0x3EB  # what the algorithm was asked for
TODAY = (0x3800ACDC, 0x3800AE80, 0x3800AE84)  # steps, kcal, metres
KEPT = 0x3800CB1C  # the same three of before the last restart, which the emulator's own results (no steps) go on top of
SUMMARY, CLOCK, LAP = 0x3800CAB0, 0x38019D9C, 0x380025FC
UNSYNCED, SYNC_READ, RECORD, HEADER = 0x380077F8 + 0x30, 0x100C5FE1, 0xA0, 0x38
SET_SPORT, START, END = 0x1007F4B9, 0x100771D9, 0x1007724D  # the sport of the next workout; the workout screen's
BLOCK = harness.STUB_RAM + 0xC16  # StubRam.open_new
WORKOUT = 0x64


@skipUnless(harness.E2E, "set WP2_E2E=1 (needs the emulator and gdb)")
class WalkTest(unittest.TestCase):
    def shot(self, emu, name):
        OUT.mkdir(parents=True, exist_ok=True)
        w, h, px = harness.round_panel(*emu.frame())
        save_png(OUT / f"{self.name}-{name}.png", w, h, px)

    def result(self, emu, kind, steps=0, metres=0, kcal=0, noticed=0):
        data = bytearray(0x200)
        struct.pack_into("<I", data, 0x74, kind)
        struct.pack_into("<I", data, 0x80, noticed)
        struct.pack_into("<3f", data, 0x88, steps, metres, kcal)
        emu.poke(self.buf, bytes(data))
        emu.call(RESULT, 14, self.buf, thread=UI)
        self.assertEqual(emu.peek(self.buf, len(data)), data, "the sensor's result is as it was")

    def minute(self, emu, steps):
        """A minute later the watch has counted `steps` more, 75 cm each."""
        began, at = struct.unpack("<2I", emu.peek(self.block, 8))
        emu.poke(self.block, struct.pack("<2I", (began - 60000) & 0xFFFFFFFF, (at - 60000) & 0xFFFFFFFF))
        self.steps += steps
        self.today(emu)

    def today(self, emu):
        day = (self.steps, self.steps // 25, self.steps * 3 // 4)
        emu.poke(KEPT, struct.pack("<3I", *day))
        for at, v in zip(TODAY, day):
            emu.poke(at, struct.pack("<I", v))
        self.result(emu, EVERYDAY)

    def summary(self, emu):
        raw = emu.peek(SUMMARY, 0x68)
        return struct.unpack_from("<2IB", raw) + struct.unpack_from("<2I", raw, 0x2C)  # start, s, sport, steps, metres

    def workout(self, image, noticed):
        """An offer 12 minutes into a walk, taken."""
        self.name = image.split("/")[0] if "/" in image else "fmc"
        nor = firmware.stage_nor(harness.stock_nor(), (paths.ROOT / "target" / image).read_bytes())
        with harness.Emu(f"walk-{self.name}", nor=nor) as emu:
            emu.wait_uart("launcher enter", 400)
            harness.ready(emu)
            emu.keep_awake()
            self.block = 0x38000000 + 0x80 * struct.unpack("<H", emu.peek(BLOCK, 2))[0]
            self.assertGreater(self.block, 0x38000000, "no memory for the log")
            seen = [harness.u32(emu, self.block + 4)]
            for _ in range(4):
                emu.sleep(2)
                seen.append(harness.u32(emu, self.block + 4))
            print("the step counter's results, ms of uptime:", seen)
            self.buf = emu.call(harness.UI_MEM_ALIGNED_ALLOC, 2, 8, 0x200, 0, thread=UI)
            self.steps = 2000
            self.today(emu)
            for steps in (0, 0, 0, 0, *(120,) * 12):
                self.minute(emu, steps)

            self.result(emu, NOTICED, noticed=noticed)
            harness.wait_popup(emu, True)
            emu.sleep(1)
            self.shot(emu, "1-offer")
            emu.send("t 1 233 355", "t 0 233 355", pause=2)
            self.assertEqual(harness.focused(emu), WORKOUT)
            for _ in range(20):
                if emu.peek(CLOCK, 1)[0] == 1:
                    break
                emu.sleep(0.5)
            emu.keep_awake()  # a workout has a timeout of its own, and emu.call waits for a UI that is awake
            self.shot(emu, "2-runs")
            start, secs, sport, steps, metres = self.summary(emu)
            print("runs", start, secs, sport, steps, metres)
            before = harness.u32(emu, self.block + 0x180) // 1000  # Walk.before.ms
            self.assertEqual(sport, noticed, "the first button: a walk outdoors, a run outdoors")
            self.assertTrue(12 * 60 <= secs <= 13 * 60 + 30, secs)
            self.assertEqual((steps, metres), (1440, 1080))
            self.assertEqual(emu.peek(LAP, 2), b"\x02\0", "the first kilometre is behind")
            harness.wait_popup(emu, False)

            for _ in range(5):  # the emulator's own result, without a step, may come in between
                self.result(emu, OUTDOOR, 300, 225, 12)
                now, day = self.summary(emu), harness.u32(emu, TODAY[0])
                if now[3] != 1440:
                    break
            self.assertEqual(now[3:], (1740, 1305))
            self.assertEqual(now[0], start)
            self.assertIn(day, (self.steps, self.steps + 300), "the day has the walk before the tap once")

            emu.call(END, 0, thread=UI)
            emu.sleep(2)
            self.assertEqual(harness.u32(emu, UNSYNCED), 1)
            out = emu.call(harness.UI_MEM_ALIGNED_ALLOC, 2, 8, 2 * RECORD, 0, thread=UI)
            self.assertEqual(emu.call(SYNC_READ, out, 2 * RECORD, thread=UI), RECORD)
            data = emu.peek(out, RECORD)
            kept = data[HEADER:]
            end, = struct.unpack_from("<I", data, 0x1C)
            self.assertEqual(struct.unpack_from("<I", data)[0], start, "the phone gets the beginning")
            secs, steps, metres = (struct.unpack_from("<I", kept, at)[0] for at in (4, 0x2C, 0x30))
            # the workout's clock is the uptime, and the emulator's calendar does 0.43 s in a second of it (docs/recon.md
            # "Emulator RTC"): only the part after the tap may be short
            live = secs - before
            print("calendar", end - start, "clock", secs, "after the tap", live)
            self.assertTrue(-2 <= secs - (end - start) <= live + 2, (start, secs, end))
            self.assertGreaterEqual(steps, 1440)
            step, pace, speed, cadence = (struct.unpack_from("<H", kept, at)[0] for at in (0x16, 0x1A, 0x1E, 0x22))
            self.assertEqual((step, pace, speed, cadence),
                             (metres * 100 // steps, secs * 1000 // metres, metres * 3600 // secs, steps * 60 // secs))
            print("stored", secs, steps, metres, step, pace, speed, cadence)

            self.minute(emu, 120)
            emu.call(SET_SPORT, noticed, thread=UI)
            emu.call(START, thread=UI)
            emu.sleep(2)
            secs, sport, steps = self.summary(emu)[1:4]
            self.assertTrue(secs < 30 and sport == noticed and steps == 0, "nobody asked this one to start earlier")
            uart = emu.uart()
            self.assertNotIn("ZEPHYR FATAL ERROR", uart)
            self.assertEqual(uart.count("*** Booting Zephyr"), 1, "guest rebooted")

    def test_ember(self):
        self.workout("ember/app-wp2.bin", 1)

    def test_fmc(self):
        self.workout("app-wp2.bin", 2)


if __name__ == "__main__":
    unittest.main()
