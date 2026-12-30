"""The heart rate is measured in a sport's mode while the stock Heart Rate (as an app, a workout) has the sensor, and at
rest without it (stub 59, docs/recon-health.md "Heart rate"). The emulator has no PPG model: the driver's call at every
frame is made with gdb and stopped where the driver takes over. Needs target/{,ember/,cinder/}app-wp2.bin
(scripts/build-fw)."""
import re
import unittest
from unittest import skipUnless

from tests.e2e import harness
from tests.e2e.netsim import netsim, paired_nor
from wp2apps import firmware, paths

FRAME, DRIVER = 0x101050DC, firmware.STOCK_HEART
MODE, OWNER = 0x2FFAB1F3, 0x3804B30F
HEART_VIEW = 0x14
SPORT_MODE = 0x10105150  # the stock's setter, at a sport's start and end


@skipUnless(harness.E2E, "set WP2_E2E=1 (needs the emulator, netsimd and gdb)")
class HeartModeTest(unittest.TestCase):
    def driver(self, emu):
        """(mode, what to do) the driver gets for a frame of the sensor, and the mode after it."""
        regs = [f"r{i}" for i in range(13)] + ["sp", "lr", "pc", "xpsr"]
        ui = f"*(unsigned *)(*(unsigned *){harness.CURRENT_THREAD:#x} + 0x78) == {int.from_bytes(b'ui_s', 'little'):#x}"
        out = emu.gdb(f"tbreak *{harness.OS_MUTEX_LOCK & ~1:#x} if {ui}", "continue", *(f"set $saved_{r} = ${r}" for r in regs),
                      "set $sp = ((unsigned) $sp - 256) & ~7", f"set $pc = {FRAME:#x}", f"tbreak *{DRIVER:#x}", "continue",
                      'printf "driver %d %d at %#x\\n", $r0, $r1, $pc', *(f"set ${r} = $saved_{r}" for r in regs))
        mode, what, at = re.search(r"driver (\d+) (\d+) at (\w+)", out).groups()
        self.assertEqual(int(at, 16), DRIVER)
        return int(mode), int(what), emu.peek(MODE, 1)[0]

    def modes(self, image):
        nor = firmware.stage_nor(paired_nor(), (paths.ROOT / "target" / image).read_bytes())
        with netsim() as port, harness.Emu(f"heart-mode-{image.split("/")[0]}", nor=nor, hci_port=port) as emu:
            emu.wait_uart("launcher enter", 180)
            harness.ready(emu)
            owner = lambda: emu.peek(OWNER, 1)[0]  # noqa: E731
            self.assertEqual((owner(), self.driver(emu)), (0, (0, 1, 0)), "a background check")
            emu.call(harness.OPEN_VIEW, HEART_VIEW, 0)
            emu.sleep(2)
            self.assertEqual((owner(), self.driver(emu)), (1, (8, 1, 8)), "the stock Heart Rate")
            self.assertEqual(self.driver(emu), (8, 1, 8))
            emu.call(SPORT_MODE, 1)
            self.assertEqual(self.driver(emu), (1, 1, 1), "a sport's own mode")
            emu.call(SPORT_MODE, 0)
            self.assertEqual(self.driver(emu), (8, 1, 8))
            emu.send("c 1", "c 0", pause=2)
            self.assertEqual((owner(), self.driver(emu)), (0, (0, 1, 0)), "closed: the background checks again")
            uart = emu.uart()
            self.assertNotIn("ZEPHYR FATAL ERROR", uart)
            self.assertEqual(uart.count("*** Booting Zephyr"), 1, "guest rebooted")

    def test_fmc(self):
        self.modes("app-wp2.bin")

    def test_ember(self):
        self.modes("ember/app-wp2.bin")

    def test_cinder(self):
        self.modes("cinder/app-wp2.bin")


if __name__ == "__main__":
    unittest.main()
