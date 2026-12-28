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
    """Drops the second copy of each notification on a link that delivers them twice, also when the copies interleave
    (A B A B). Only the second: a third identical one is passed on.

    The first REPEAT_WINDOW of the link's notifications decides whether it doubles them. Only the reply to the first
    request arrives then, so a copy is no genuine repeat. Later ones can be: the replies to pipelined messages
    (channel.Pipe) are equal bytes, and a link that delivers once must keep them all."""

    def __init__(self, clock=time.monotonic):
        self.clock, self.first, self.doubled = clock, None, None
        self.recent = []  # (uuid, data, time) still without their copy

    def repeat(self, uuid: str, data: bytes) -> bool:
        now = self.clock()
        if self.first is None:
            self.first = now
        if self.doubled is None and now - self.first >= REPEAT_WINDOW:
            self.doubled = False
        if self.doubled is False:
            return False
        self.recent = [r for r in self.recent if now - r[2] < REPEAT_WINDOW]
        for i, r in enumerate(self.recent):
            if r[:2] == (uuid, data):
                del self.recent[i]
                self.doubled = True
                return True
        self.recent.append((uuid, data, now))
        return False


def looks_like_cmf(name: str | None) -> bool:
    return bool(name) and "cmf" in name.lower()


class Gatt:
    """Same interface as h4.Gatt: write(uuid, data, response) and subscribe(uuid, callback)."""

    def __init__(self, client):
        self.client = client
        self.repeats = Repeats() if FILTER_REPEATS else None

    async def write(self, uuid: str, data: bytes, response: bool = True) -> None:
        # A frame longer than MTU-3 must go as a write with response: the OS then does an ATT long write
        # (Prepare/Execute) and the watch reassembles it. Split write commands do not work (emulator probe).
        if len(data) > self.client.mtu_size - ATT_OVERHEAD:
            response = True
        await self.client.write_gatt_char(uuid, data, response=response)

    async def subscribe(self, uuid: str, callback) -> None:
        # bleak picks notify or indicate from the characteristic's properties
        def notified(_sender, data):
            data = bytes(data)
            if self.repeats is None or not self.repeats.repeat(uuid, data):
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
