"""Workouts and the forecast for apps (docs/abi-1.4.md, "Exercise" and "Weather"): exercise-probe stores two, reads them
back, and the stock function the phone's sync reads them with hands out both, each with its header. The forecast is a
made-up block in the stock's cell. Needs target/{loader,exercise-probe}.wp2app."""
import struct
import unittest
from unittest import skipUnless

from tests.e2e import harness
from tests.test_back_e2e import tap_row
from tests.test_e2e import START, dismiss_popup
from wp2apps import paths

ELF = paths.ROOT / "sdk/target/thumbv7em-none-eabi/release/exercise-probe"
UNSYNCED = 0x380077F8 + 0x30  # u32 (docs/recon.md, "Exercise records")
SYNC_READ = 0x100C5FE1  # (out, bytes) -> bytes
WEATHER = 0x3800B810
RECORD, HEADER = 0xA0, 0x38
UI = b"ui_s"


@skipUnless(harness.E2E, "set WP2_E2E=1 (needs the emulator, netsimd, gdb and llvm-nm)")
class ExerciseTest(unittest.TestCase):
    def probe(self, emu):
        addr = harness.u32(emu, START + harness.APP_BLOCK_OFF) + harness.symbol(ELF, "PROBE")
        return struct.unpack("<6i", emu.peek(addr, 24))

    def test_records(self):
        with harness.installed(["loader", "exercise-probe"], name="exercise") as (emu, port):
            dismiss_popup(emu)
            harness.ready(emu)
            harness.open_apps(emu)
            tap_row(emu, 0)
            emu.sleep(2)
            self.assertEqual(self.probe(emu), (0, -1, -1, 1, 0, 999), "opening it stores nothing")
            forecast = bytearray(0x1B0)
            forecast[3:5], forecast[0xC] = bytes([31, 12]), 1
            struct.pack_into("<i", forecast, 0x10, -7)
            emu.poke(WEATHER, bytes(forecast))
            emu.send("t 1 233 233", "t 0 233 233", pause=1)
            self.assertEqual(self.probe(emu), (1, 1000, -1, 1, 0, -7))
            emu.send("t 1 233 233", "t 0 233 233", pause=1)
            self.assertEqual(self.probe(emu), (2, 2000, 1000, 1, 0, -7), "0 is the newest")

            self.assertEqual(harness.u32(emu, UNSYNCED), 2)
            out = emu.call(harness.UI_MEM_ALIGNED_ALLOC, 2, 8, 3 * RECORD, 0, thread=UI)
            self.assertEqual(emu.call(SYNC_READ, out, 3 * RECORD, thread=UI), 2 * RECORD)
            data = emu.peek(out, 2 * RECORD)
            emu.call(harness.UI_MEM_FREE, 2, out, thread=UI)
            for at, distance in ((0, 1000), (RECORD, 2000)):
                header, summary = data[at:at + HEADER], data[at + HEADER:at + RECORD]
                self.assertEqual(struct.unpack_from("<I", summary, 0x30)[0], distance)
                self.assertEqual(header[:7], summary[:6] + summary[8:9], "start, duration, type")
                self.assertGreater(struct.unpack_from("<I", header, 0x1C)[0], 1_500_000_000, "the end")
            self.assertEqual(harness.u32(emu, UNSYNCED), 0)
            uart = emu.uart()
            self.assertNotIn("ZEPHYR FATAL ERROR", uart)
            self.assertEqual(uart.count("*** Booting Zephyr"), 1, "guest rebooted")


if __name__ == "__main__":
    unittest.main()
