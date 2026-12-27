"""The battery over Bluetooth (fw/wp2-stub/src/bat.rs, stub 45): a host reads the watch's own percent and power state
from the battery service, and gets both as notifications at the power manager's next check once they changed. The stock
answers 100 % for ever. The rest of the GATT table still works behind the three new attributes. Needs target/app-wp2.bin."""
import asyncio
import struct
import unittest
from unittest import skipUnless

from tests.e2e import harness
from tests.e2e.netsim import netsim
from wp2apps import h4

LEVEL, STATUS = h4.BASE.format(0x2A19), h4.BASE.format(0x2BED)
SERVICE_CHANGED = h4.BASE.format(0x2A05)
CAPACITY = 0x101CE6FD  # power_supply_get_battery_capacity
LEVEL_CELL = 0x38002B4E  # what the stock's 0x2A19 answers; 100 from its .data
LAST_STATE = harness.STUB_RAM + 0xDE4  # StubRam last_bas_ps
POWER_THREAD = 0x1014A4FE  # the check's call site, in the power manager


async def read(gatt, uuid: str) -> bytes:
    return (await gatt._att(struct.pack("<BH", 0x0A, gatt.chars[uuid][0])))[1:]


@skipUnless(harness.E2E, "set WP2_E2E=1 (needs the emulator, netsimd and gdb)")
class BatteryBleTest(unittest.TestCase):
    def test_level_and_state(self):
        nor = harness.patched_paired_nor()
        with netsim() as port, harness.Emu("battery-ble", nor=nor, hci_port=port) as emu:
            emu.wait_uart("launcher enter", 90)
            emu.keep_awake()
            percent = emu.call(CAPACITY)
            self.assertTrue(0 <= percent <= 100, percent)
            emu.gdb(f"tbreak *{POWER_THREAD:#x}", "continue",
                    f"set $t = *(unsigned *){harness.CURRENT_THREAD:#x}",
                    'printf "thread %08x\\n", $t', f"set {{unsigned}}{emu_scratch():#x} = $t")
            thread = harness.u32(emu, emu_scratch())

            async def host():
                got = {LEVEL: [], STATUS: []}
                async with h4.gatt_over_h4(port) as gatt:
                    self.assertIn(SERVICE_CHANGED, gatt.chars)
                    level, status = await read(gatt, LEVEL), await read(gatt, STATUS)
                    for uuid, seen in got.items():
                        await gatt.subscribe(uuid, seen.append)
                    # what the last check left: another percent and no state, as if both had just changed
                    await asyncio.to_thread(emu.poke, LEVEL_CELL, bytes([percent ^ 1]))
                    await asyncio.to_thread(emu.poke, LAST_STATE, bytes(2))
                    for _ in range(120):
                        if all(got.values()):
                            break
                        await asyncio.sleep(0.5)
                return level, status, got

            level, status, got = asyncio.run(host())
            self.assertEqual(level, bytes([percent]))
            state = struct.unpack("<xH", status)[0]
            self.assertEqual(state & 1, 1, "battery present")
            self.assertIn(state >> 5 & 3, (1, 2, 3))
            self.assertEqual((got[LEVEL], got[STATUS]), ([level], [status]))
            print("battery", percent, "state", status.hex(), "thread", emu.peek(thread + 0x78, 12),
                  "free stack", harness.free_stack(emu, thread))
            self.assertGreater(harness.free_stack(emu, thread), 200)
            harness.ready(emu)
            harness.cli_out(["cards", "get", "--hci-port", port])  # the wewear service, behind the longer one
            self.assertNotIn("FATAL", emu.uart())


def emu_scratch() -> int:
    return harness.STUB_RAM + 0xE80


if __name__ == "__main__":
    unittest.main()
