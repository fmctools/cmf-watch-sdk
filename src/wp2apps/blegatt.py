import sys
import time
from contextlib import asynccontextmanager

from bleak import BleakClient, BleakScanner

NAME = "CMF Watch Pro 2"
ATT_OVERHEAD = 3
# BlueZ (seen with bleak on Linux, a real Watch 3 Pro) delivers every notification twice, 1 to 4 ms apart. The second
# copy of the handshake's INFO reply then answers the next INFO ("unexpected stub version reply 00"). Genuine
# identical frames, such as INFO of two empty slots, come a request apart (about 120 ms).
REPEAT_WINDOW = 0.03
FILTER_REPEATS = sys.platform.startswith("linux")


class Repeats:
    """Drops the second copy of a notification delivered twice: equal bytes within REPEAT_WINDOW seconds. Only the
    second: a third identical one is passed on."""

    def __init__(self, clock=time.monotonic):
        self.clock, self.last = clock, None

    def repeat(self, data: bytes) -> bool:
        now = self.clock()
        if self.last and self.last[0] == data and now - self.last[1] < REPEAT_WINDOW:
            self.last = None
            return True
        self.last = (data, now)
        return False


def looks_like_cmf(name: str | None) -> bool:
    return bool(name) and "cmf" in name.lower()


class Gatt:
    """Same interface as h4.Gatt: write(uuid, data, response) and subscribe(uuid, callback)."""

    def __init__(self, client):
        self.client = client

    async def write(self, uuid: str, data: bytes, response: bool = True) -> None:
        # A frame longer than MTU-3 must go as a write with response: the OS then does an ATT long write
        # (Prepare/Execute) and the watch reassembles it. Split write commands do not work (emulator probe).
        if len(data) > self.client.mtu_size - ATT_OVERHEAD:
            response = True
        await self.client.write_gatt_char(uuid, data, response=response)

    async def subscribe(self, uuid: str, callback) -> None:
        # bleak picks notify or indicate from the characteristic's properties
        repeats = Repeats() if FILTER_REPEATS else None

        def notified(_sender, data):
            data = bytes(data)
            if repeats is None or not repeats.repeat(data):
                callback(data)

        await self.client.start_notify(uuid, notified)


async def scan(timeout: float = 5.0):
    found = await BleakScanner.discover(timeout=timeout, return_adv=True)
    return [(d.name or adv.local_name, adv.rssi, d.address) for d, adv in found.values()
            if looks_like_cmf(d.name or adv.local_name)]


@asynccontextmanager
async def gatt_over_ble(address: str | None, name: str = NAME, timeout: float = 20.0):
    target = address
    if target is None:
        target = await BleakScanner.find_device_by_filter(
            lambda d, adv: (d.name or adv.local_name or "").lower() == name.lower(), timeout=timeout)
        if target is None:
            raise ConnectionError(f"no advertisement named {name!r}")
    async with BleakClient(target, timeout=timeout) as client:
        yield Gatt(client)
