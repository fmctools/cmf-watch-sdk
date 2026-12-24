"""The phone disconnect alert (stub 31, fw/wp2-stub/src/ble.rs): nothing by default; with the file the disconn-alert
example writes (`<slot>_d_on`), a dropped BLE session gives a notification and two buzzes, and none under
do-not-disturb. Needs target/app-wp2.bin (scripts/build-fw), target/{loader,disconn-alert}.wp2app. Frames go to
runs/disconnect/."""
import asyncio
import unittest
from unittest import skipUnless

from tests.e2e import harness
from tests.test_api_e2e import session
from tests.test_demo_e2e import save_png
from wp2apps import paths

OUT = paths.ROOT / "runs" / "disconnect"
DND = 0x380077F8 + 0xEC  # u32, all day (docs/recon.md)


@skipUnless(harness.E2E, "set WP2_E2E=1 (needs the emulator, netsimd and gdb)")
class DisconnectTest(unittest.TestCase):
    def test_alert(self):
        OUT.mkdir(parents=True, exist_ok=True)
        with harness.installed(["loader", "disconn-alert"], name="disconnect") as (emu, port):
            def drop():
                """One BLE session that ends: (buzzes, the message popup opened)."""
                async def hold():
                    async with session(port):
                        await asyncio.sleep(1)
                asyncio.run(hold())
                harness.ready(emu)

            def dropped():
                mark, buzz = len(emu.uart()), len(emu.motor())
                drop()
                return "reset_work mbx_id:261" in emu.uart()[mark:], len(emu.motor()) - buzz

            drop()  # the bind's own "Paired" popup is out of the way
            self.assertEqual(dropped(), (False, 0), "an alert nobody turned on")

            harness.open_app(emu, 0)
            emu.send("t 1 233 200", "t 0 233 200", pause=2)  # the big ON / OFF button
            save_png(OUT / "app.png", *emu.frame())
            self.assertEqual(harness.read_file(emu, b"/NAND:/wp2apps/0_d_on", 1), b"1")
            emu.send("c 1", "c 0", pause=2)
            emu.send("c 1", "c 0", pause=2)
            popup, buzzes = dropped()
            self.assertTrue(popup, "no notification")
            self.assertGreaterEqual(buzzes, 4)
            emu.poke(DND, b"\1\0\0\0")
            self.assertEqual(dropped(), (False, 0), "an alert under do-not-disturb")
            self.assertNotIn("FATAL", emu.uart().upper())


if __name__ == "__main__":
    unittest.main()
