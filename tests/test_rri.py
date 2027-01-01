import random
import struct
import unittest

from wp2apps import install, rri


def recording(samples, utc=1_800_000_000, n=25, ms=1000):
    return rri.SESSION.pack(b"PPG2", 5000, utc) + b"".join(
        rri.HEAD.pack(5000 + i // n * ms, 0, len(samples[i:i + n]), 61, rri.FULL)
        + b"".join(struct.pack("<H3h", x, 1, -2, 1000) for x in samples[i:i + n]) for i in range(0, len(samples), n))


def true_rmssd(ms):
    return (sum((b - a) ** 2 for a, b in zip(ms, ms[1:])) / (len(ms) - 1)) ** 0.5


class RriTest(unittest.TestCase):
    def test_intervals_of_known_beats(self):
        for bpm, spread in ((42, 40), (60, 15), (75, 40)):
            samples, truth = rri.synthetic(300, bpm, spread, random.Random(bpm))
            got = rri.intervals(samples)
            self.assertAlmostEqual(len(got), len(truth), delta=3)
            self.assertAlmostEqual(rri.rmssd(got), true_rmssd(truth), delta=3)

    def test_report(self):
        samples, truth = rri.synthetic(900, 55, 30, random.Random(1))
        # the sensor's clock 2 % fast: its second is 980 ms of the watch's
        data = recording(samples, ms=980)
        got = rri.report(data)
        self.assertEqual((got["samples_a_second"], got["recorded"], got["saturated"]), (25.51, 1.0, 0))
        self.assertGreaterEqual(got["good_windows"], 2)
        self.assertAlmostEqual(got["bpm"], 55 / 0.98, delta=0.6)
        self.assertAlmostEqual(got["rmssd_ms"], true_rmssd(truth) * 0.98, delta=4)
        # an hour's gap: no interval over it, and a cut last record is left out
        both = data + recording(samples, utc=1_800_004_500, ms=980)
        self.assertEqual(rri.report(both[:-7])["good_windows"], 2 * got["good_windows"])
        # a record cut in the middle of the file: the next session is found
        self.assertEqual(rri.report(data[:-7] + recording(samples, utc=1_800_004_500, ms=980))["good_windows"],
                         2 * got["good_windows"])
        self.assertEqual(rri.frames(data)[1][:3], (1_800_000_000_980, 0, 61))
        self.assertEqual(rri.frames(data)[1].accel[0], (1, -2, 1000))
        with self.assertRaises(ValueError):
            rri.report(b"")

    def test_frames_at_rest(self):
        # wp2_core::ppg's own test: the same bytes
        data = rri.SESSION.pack(b"PPG2", 0, 2) + bytes(
            [1, 0, 0, 0, 0, 3, 62, 1, 0xE5, 5, 9, 0, 0xFA, 0xFF, 0xF4, 1, 0xD0, 7, 127, 0x80]
            + [2, 0, 0, 0, 0, 2, 62, 2, 0xFF, 0xFF, 0, 0x80, 0, 0x80, 0, 0x80, 0xD0, 7, 0x50, 8])
        self.assertEqual(rri.frames(data), [
            (2001, 0, 62, (2000, 2127, 1999), [(9, -6, 500)], 1509), (2002, 0, 62, (2000, 2128), [(-32768,) * 3], 65535)])
        self.assertEqual(len(rri.frames(data[:-1])), 1)
        self.assertEqual(rri.frames(data[:19] + b"\x03" + data[20:]), [])


def records(start, stages, stress=()):
    """The stock's sleep and stress records of one night: stages (type, seconds)."""
    raw, at, end = bytearray(install.SLEEP_SIZE + install.STRESS_SIZE), start, start + sum(n for _, n in stages)
    raw[4], raw[9], raw[0xA0] = 81, 1, len(stages)
    struct.pack_into("<I", raw, 0x38, start)
    struct.pack_into("<I", raw, 0x4C, end)
    for i, (kind, seconds) in enumerate(stages):
        struct.pack_into("<IHBB", raw, 0xA4 + 8 * i, at, seconds, kind, 0)
        at += seconds
    for half, value in stress:
        raw[install.SLEEP_SIZE + 1 + half] = raw[install.SLEEP_SIZE + 0x68] = value
    return bytes(raw)


def activity():
    """What stub 65 has after them, with kcal and stand of the goals not set."""
    raw = bytearray(install.ACTIVITY_SIZE + install.GOALS_SIZE + install.SPO2_SIZE)
    struct.pack_into("<I", raw, 0, 4321)
    struct.pack_into("<3I2B", raw, 0x18 + 16 * 9, 800, 30, 600, 7, 1)
    struct.pack_into("<I", raw, 0x198, 17)
    struct.pack_into("<3IB", raw, 0x1A4, 210, 3100, 0, 5)
    struct.pack_into("<I", raw, install.ACTIVITY_SIZE, 8000)
    raw[install.ACTIVITY_SIZE + install.GOALS_SIZE + 20] = 97
    return bytes(raw)


class Watch:
    """ble.rs's reads: `lost` replies do not come, `old`: stub 62."""
    def __init__(self, data, lost=(), old=False):
        self.data, self.lost, self.old, self.asked, self.out, self.sent = data, lost, old, 0, [], 0

    async def request(self, c1, c2, ask, expect, timeout=6.0):
        self.asked += 1
        at = struct.unpack_from("<I", ask, 1)[0]
        if len(ask) == 6 and self.old:
            return b"\1"
        for _ in range(ask[5] if len(ask) == 6 else 1):
            part = self.data[at:at + 124]
            self.sent += 1
            if self.sent not in self.lost:
                self.out.append(struct.pack("<BI", 0, at) + part)
            at += 124
            if len(part) < 124:
                break
        return await self.reply(expect)

    async def reply(self, expect, timeout=6.0):
        if not self.out:
            raise TimeoutError
        return self.out.pop(0)


class ReadTest(unittest.IsolatedAsyncioTestCase):
    async def test_windows(self):
        data = random.Random(1).randbytes(124 * 100)  # a whole number of replies: the last one is empty
        for lost, old, asked in (((), False, 4), ((5, 40), False, 5), ((), True, 102)):
            watch = Watch(data, lost, old)
            self.assertEqual(await install.ppg_read(watch, 0), data)
            self.assertEqual(watch.asked, asked)
        self.assertEqual(await install.ppg_read(Watch(data), 0, 1000), data[:1000])

    def test_day(self):
        raw = records(1_800_001_020, [(2, 1800), (1, 3600), (0, 60), (3, 1200)], [(20, 35)])
        day = install.day(raw, 20)
        self.assertEqual(day["sleep"], [(1_800_001_000, 1_800_007_660)])
        self.assertEqual([k for *_, k in day["stages"]], ["light", "deep", "awake", "rem"])
        self.assertEqual((day["score"], day["naps"], day["stress"]["last"], day["stress"]["half_hours"][20]), (81, [], 35, 35))
        self.assertEqual(install.day(bytes(len(raw)))["sleep"], [])
        self.assertIsNone(install.day(b""))
        self.assertNotIn("goals", day)
        more = install.day(raw + activity(), 20)
        self.assertEqual({k: more[k] for k in day}, day)
        hours = more["activity"].pop("hours")
        self.assertEqual((more["activity"], hours[9], sum(hours)), ({"steps": 4321, "kcal": 210, "exercise": 17, "stand": 5}, 800, 800))
        self.assertEqual(more["goals"], {"steps": 8000, "kcal": 0, "exercise": 30, "stand": 0})
        self.assertEqual((more["oxygen"][20], len(more["oxygen"])), (97, 48))
        self.assertIsNone(install.day(raw + activity()[:-1]))
        half = bytearray(raw)  # half of an older night
        struct.pack_into("<I", half, 0xA4 + 16, 1_800_001_020)
        self.assertIsNone(install.day(bytes(half)))


if __name__ == "__main__":
    unittest.main()
