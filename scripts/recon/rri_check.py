"""What the stock's beat intervals (RRI) are worth for HRV (docs/recon-health.md, "Beat intervals"): the stock detector
0x101A759C run in Unicorn on a synthetic pulse wave with known beats, against wp2apps.rri on the same samples.

    uv run python scripts/recon/thumb_dis.py 0x101A759C 1     # once: runs/recon/app.bin
    uv run --with unicorn python scripts/recon/rri_check.py

Synthetic input only."""
import math
import random
import struct
from pathlib import Path

from unicorn import UC_ARCH_ARM, UC_MODE_THUMB, Uc
from unicorn import arm_const as arm

from wp2apps import rri

IMAGE = Path(__file__).resolve().parents[2] / "runs/recon/app.bin"
DETECT, BUF, RETURN = 0x101A759C, 0x20001000, 0x20000100


def stock(samples):
    """[(sample index, RRI ms)] of the stock detector."""
    uc = Uc(UC_ARCH_ARM, UC_MODE_THUMB | 1 << 5)  # MCLASS
    uc.mem_map(0x10000000, 0x300000)
    uc.mem_write(0x10000000, IMAGE.read_bytes())
    uc.mem_map(0x38000000, 0x100000)
    uc.mem_map(0x20000000, 0x10000)
    out = []
    for i, sample in enumerate(samples):
        uc.mem_write(BUF, struct.pack("<5i2I", 0, 0, 0, sample, 0, 60, 100))  # x, y, z, ppg, 0; last bpm, 100
        for reg, v in ((arm.UC_ARM_REG_R0, BUF + 0x40), (arm.UC_ARM_REG_R1, BUF), (arm.UC_ARM_REG_R2, BUF + 0x14),
                       (arm.UC_ARM_REG_R3, 3), (arm.UC_ARM_REG_SP, 0x2000F000), (arm.UC_ARM_REG_LR, RETURN | 1)):
            uc.reg_write(reg, v)
        uc.emu_start(DETECT | 1, RETURN)
        ms = struct.unpack("<4i", uc.mem_read(BUF + 0x40, 16))[1]
        if ms:
            out.append((i, ms))
    return out


def rmssd(xs):
    d = [b - a for a, b in zip(xs, xs[1:])]
    return math.sqrt(sum(x * x for x in d) / len(d))


def case(bpm, spread, seconds=600, seed=1, noise=3.0):
    rnd = random.Random(seed)
    samples, truth = rri.synthetic(seconds, bpm, spread, rnd, noise)
    got = [ms for _, ms in stock(samples)]
    ours = [ms for _, ms in rri.intervals(samples)]
    line = f"{bpm:>4} {rmssd(truth):>7.1f}"
    for xs in (got, ours):
        line += f"  {len(xs) / len(truth):>6.0%} {rmssd(xs) if len(xs) > 2 else float('nan'):>7.1f}"
    print(line)


if __name__ == "__main__":
    print("       true    stock           raw samples\n bpm   RMSSD    beats   RMSSD   beats   RMSSD")
    for bpm in (42, 50, 60, 75):
        for spread in (0, 15, 40):
            case(bpm, spread)
