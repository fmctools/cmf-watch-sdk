"""Beat intervals (RRI) and RMSSD from the raw pulse samples of the stub's recorder (docs/recon-health.md, "Beat
intervals"; `wp2apps ppg`). Heart data: never log, commit or report a real recording."""
import itertools
import math
import statistics
import struct
from typing import NamedTuple

RATE = 25  # samples a second (docs/recon-health.md)
HEAD = struct.Struct("<IBBBB")  # wp2_core::ppg: ms, algorithm mode, samples, the stock's bpm, kind
REST = struct.Struct("<H3h")  # of the kinds without the accelerometer's samples: motion, its mean x, y, z
FULL, DELTAS, RAW = range(3)
SESSION = struct.Struct("<4sII")  # "PPG2", ms, UTC seconds
WINDOW_MS = 300_000


def synthetic(seconds, bpm, spread, rnd, noise=3.0):
    """(12-bit samples, true intervals in ms): a pulse a beat with a dicrotic notch, slow drift and sensor noise; `spread`
    is the deviation of an interval in ms."""
    beats, intervals = [0.4], []
    while beats[-1] < seconds + 2:
        ms = max(300.0, rnd.gauss(60000 / bpm, spread))
        intervals.append(ms)
        beats.append(beats[-1] + ms / 1000)
    out, k = [], 0
    for i in range(int(seconds * RATE)):
        t = i / RATE
        while beats[k + 1] < t - 1:
            k += 1
        wave = sum(math.exp(-((t - b) / 0.09) ** 2) + 0.35 * math.exp(-((t - b - 0.30) / 0.10) ** 2)
                   for b in beats[k:k + 5])
        out.append(round(2000 + 60 * math.sin(t / 5) + 150 * wave + rnd.gauss(0, noise)))
    return out, [ms for b, ms in zip(beats[1:], intervals) if b < seconds]


def intervals(samples, rate=RATE):
    """[(sample index, interval ms)]: the steepest rise of each pulse, placed between the samples by a parabola.
    The rise is sharper than the top, so its place is steadier. A gap of over 2 s starts anew."""
    # ponytail: fixed window and threshold, tune on a real night's recording
    slope = [b - a for a, b in zip(samples, samples[1:])]
    slope = [sum(slope[max(0, i - 1):i + 2]) / len(slope[max(0, i - 1):i + 2]) for i in range(len(slope))]
    out, last = [], None
    window = 2 * RATE
    for i in range(1, len(slope) - 1):
        top = slope[i]
        if not (slope[i - 1] < top >= slope[i + 1]) or top <= 0:
            continue
        if top < 0.6 * max(slope[max(0, i - window):i + window]):
            continue
        a, c = slope[i - 1], slope[i + 1]
        at = i + (a - c) / (2 * (a - 2 * top + c))
        if last is not None:
            ms = (at - last) * 1000 / rate
            if ms < 300:
                continue
            if ms <= 2000:
                out.append((i, ms))
        last = at
    return out


def rmssd(pairs):
    """RMSSD in ms over neighbouring intervals; a pair that differs by over 20 % is a missed or false beat."""
    good = [(b - a) ** 2 for (_, a), (_, b) in zip(pairs, pairs[1:]) if abs(b - a) <= 0.2 * statistics.mean((a, b))]
    return math.sqrt(sum(good) / len(good)) if good else None


class Frame(NamedTuple):
    ms: int  # UTC
    mode: int
    bpm: int  # the stock's
    ppg: tuple
    accel: list  # (x, y, z) a sample, or the mean alone
    motion: int | None  # the accelerometer's way from sample to sample, None with all of its samples


def _length(kind, n):
    """Of a frame's part after HEAD; 0: not a frame."""
    if not 0 < n <= 40:
        return 0
    return {FULL: 8 * n, DELTAS: REST.size + 1 + n, RAW: REST.size + 2 * n}.get(kind, 0)


def _frame(body, zero, ms, mode, n, bpm, kind):
    if kind == FULL:
        rows = list(struct.iter_unpack("<H3h", body))
        return Frame(zero + ms, mode, bpm, tuple(r[0] for r in rows), [r[1:] for r in rows], None)
    motion, *mean = REST.unpack_from(body)
    if kind == RAW:
        ppg = struct.unpack_from(f"<{n}H", body, REST.size)
    else:
        first, *steps = struct.unpack_from(f"<H{n - 1}b", body, REST.size)
        ppg = tuple(itertools.accumulate(steps, initial=first))
    return Frame(zero + ms, mode, bpm, ppg, [tuple(mean)], motion)


def frames(data):
    """Every frame of a recording. After a cut record (the battery ran out) it goes on at the next session."""
    out, at, zero = [], data.find(b"PPG2"), 0
    while 0 <= at and at + HEAD.size <= len(data):
        if data[at:at + 4] == b"PPG2" and at + SESSION.size <= len(data):
            _, start, utc = SESSION.unpack_from(data, at)
            zero = utc * 1000 - start
            at += SESSION.size
            continue
        ms, mode, n, bpm, kind = HEAD.unpack_from(data, at)
        size = _length(kind, n)
        end = at + HEAD.size + size
        cut = data.find(b"PPG2", at, min(end, len(data)))
        if not size or mode > 0x1A or cut >= 0:
            at = data.find(b"PPG2", at + 1)
            continue
        if end > len(data):
            break
        out.append(_frame(data[at + HEAD.size:end], zero, ms, mode, n, bpm, kind))
        at = end
    return out


def runs(recs):
    """The frames that follow each other without a gap (off the wrist, the sensor busy with SpO2)."""
    out = []
    for rec in recs:
        if out and 0 <= rec.ms - out[-1][-1].ms <= 1.25 * len(rec.ppg) * 1000 / RATE + 300:
            out[-1].append(rec)
        else:
            out.append([rec])
    return out


def report(data):
    recs = frames(data)
    if not recs:
        raise ValueError("empty recording")
    parts = runs(recs)
    # the sensor's own clock: its samples over the watch's time, from the runs of a minute or more
    long = [r for r in parts if r[-1].ms - r[0].ms >= 60_000]
    rate = sum(len(f.ppg) for r in long for f in r[1:]) * 1000 / sum(r[-1].ms - r[0].ms for r in long) if long else RATE
    windows = {}
    for r in parts:
        samples = [x for f in r for x in f.ppg]
        for i, ms in intervals(samples, rate):
            windows.setdefault(int(r[0].ms + i * 1000 / rate - recs[0].ms) // WINDOW_MS, []).append((i, ms))
    good = []
    for beats in windows.values():
        clean = sum(abs(b - a) <= 0.2 * (a + b) / 2 for (_, a), (_, b) in zip(beats, beats[1:]))
        # ponytail: a window counts with 80 % of its time in beats and 90 % of them clean; tune on real nights
        if sum(ms for _, ms in beats) >= 0.8 * WINDOW_MS and clean >= 0.9 * len(beats):
            good.append((rmssd(beats), 60000 / statistics.mean(ms for _, ms in beats)))
    span = recs[-1].ms - recs[0].ms
    return {
        "hours": round(span / 3_600_000, 2),
        "samples_a_second": round(rate, 3),
        "recorded": round(sum(r[-1].ms - r[0].ms for r in parts) / span, 3) if span else 0,
        "saturated": sum(x >= 4095 for f in recs for x in f.ppg),
        "beats": sum(map(len, windows.values())),
        "windows": span // WINDOW_MS + 1, "good_windows": len(good),
        "rmssd_ms": round(statistics.median(g[0] for g in good), 1) if good else None,
        "bpm": round(statistics.median(g[1] for g in good), 1) if good else None,
        "stock_bpm": statistics.median([f.bpm for f in recs if f.bpm] or [0]) or None,
        "lowest_bpm": round(min(g[1] for g in good), 1) if good else None,
    }
