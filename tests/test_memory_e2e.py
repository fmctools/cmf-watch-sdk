"""Memory service in the emulator: mem-probe takes the largest arena the loader offers, then BLITs from it, opens
the speaker and starts a storage scan while it is held, and releases it. The stock reserve must hold throughout.
Needs target/{loader,mem-probe}.wp2app."""
import struct
import unittest
from unittest import skipUnless

from tests.e2e import harness
from tests.test_bitmap_e2e import lit
from tests.test_demo_e2e import save_png
from wp2apps import paths

ELF = paths.ROOT / "sdk/target/thumbv7em-none-eabi/release/mem-probe"
OUT = paths.ROOT / "runs" / "memory"
STOCK_MIN_FREE, STOCK_MIN_LARGEST = 1024 * 1024, 640 * 1024
NAMES = ["done", "open", "free", "largest", "grantable", "arena", "blit", "audio_open", "audio_close",
         "scan_begin", "scan_step", "free_after", "largest_after", "arena_after_release", "audio_write"]


@skipUnless(harness.E2E, "set WP2_E2E=1 (needs the emulator, netsimd, gdb and llvm-nm)")
class MemoryTest(unittest.TestCase):
    def test_max_arena_keeps_loader_services(self):
        OUT.mkdir(parents=True, exist_ok=True)
        with harness.installed(["loader", "mem-probe"], name="memory") as (emu, _port):
            harness.open_app(emu, row=0)
            at = harness.u32(emu, harness.STUB_RAM + harness.APP_BLOCK_OFF) + harness.symbol(ELF, "R")
            for _ in range(40):
                r = dict(zip(NAMES, struct.unpack("<16i", emu.peek(at, 64))))
                if r["done"]:
                    break
                emu.sleep(0.5)
            print("mem-probe:", r)
            w, h, rgb = emu.frame()
            save_png(OUT / "mem-probe.png", w, h, rgb)

            self.assertEqual(r["open"], 0)
            self.assertGreater(r["arena"], 16 * 1024, "no arena")
            self.assertLessEqual(r["arena"], r["grantable"])
            self.assertEqual(r["blit"], 0, "BLIT from the arena refused")
            self.assertGreater(lit(rgb, w, 232, 232), 0.9, "no red square from the arena")
            self.assertEqual(r["audio_open"], 0)
            self.assertGreater(r["audio_write"], 0, "the speaker ring was not allocated")
            self.assertEqual(r["audio_close"], 0)
            self.assertEqual(r["scan_begin"], 0)
            self.assertEqual(r["scan_step"], 0)
            self.assertGreaterEqual(r["free_after"], STOCK_MIN_FREE)
            self.assertGreaterEqual(r["largest_after"], STOCK_MIN_LARGEST)
            self.assertEqual(r["arena_after_release"], 0)
            emu.send("c 1", "c 0", pause=2)
            self.assertEqual(emu.peek(harness.STUB_RAM + 6, 1), b"\xff", "mem-probe did not exit")
            uart = emu.uart()
            self.assertNotIn("MllcFailedHook", uart)
            self.assertNotIn("ZEPHYR FATAL ERROR", uart)
            self.assertEqual(uart.count("*** Booting Zephyr"), 1, "guest rebooted")


if __name__ == "__main__":
    unittest.main()
