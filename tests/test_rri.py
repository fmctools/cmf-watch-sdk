import random
import struct
import unittest

from wp2apps import rri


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


if __name__ == "__main__":
    unittest.main()
