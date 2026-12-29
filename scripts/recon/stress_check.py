"""Stock stress score (docs/recon-health.md): the step routine 0x100ECE54 run in Unicorn against `score()` below.

    uv run python scripts/recon/extract.py          # once: runs/recon/app.bin
    uv run --with unicorn python scripts/recon/stress_check.py [CASES]

Synthetic inputs only. Two stock overflows are expected and modelled: a raw score of 0 gives no result, a
negative one wraps and comes out as a high score.
"""

import random
import struct
import sys
from pathlib import Path

from unicorn import UC_ARCH_ARM, UC_HOOK_CODE, UC_MODE_THUMB, Uc
from unicorn import arm_const as arm

IMAGE = Path(__file__).resolve().parents[2] / "runs/recon/app.bin"
STEP, STATE, INPUTS, RESULT_CB = 0x100ECE54, 0x3801D0B4, 0x3801D2F8, 0x3801D154
ACCEL = (0x3801D160, 0x3801D1E0, 0x3801D260)
CALLBACK, RETURN = 0x20000000, 0x20000100
# age up to, norm (h), least hours that count
SLEEP = ((15, 8.5, 7), (25, 8, 6), (45, 7.5, 6), (55, 8, 6), (65, 8.5, 7), (75, 9.5, 8), (85, 10.5, 9), (255, 11.5, 10))


def clamp(v, lo, hi):
    return max(lo, min(hi, v))


def sdnn(rri):
    rri = [x for x in rri if 240 <= x <= 1500]
    if not rri:
        return 0
    mean = sum(rri) / len(rri)
    return (sum((x - mean) ** 2 for x in rri) / len(rri)) ** 0.5


def raw_score(age, rri, sleep_h, steps, hr, sport_min, strength):
    """One sample, before the 20..85 clamp. The wrist is still (else the hr part is 0)."""
    s = sdnn(rri)
    hrv = 10 - s / 6 if s <= 60 else 6 - s / 10 if s <= 120 else 2 - s / 15
    total = 45 + (0 if len(rri) <= 3 else clamp(int(hrv), -15, 15))
    if age <= 10:
        return total
    norm, least = next((n, h) for top, n, h in SLEEP if age <= top)
    total += 10 if sleep_h < least else -6 if sleep_h > least + 3 else clamp(int((norm - sleep_h) * 4), -6, 10)
    if age <= 85:
        cap = 8000 if age <= 55 else 6000 if age <= 65 else 4000 if age <= 75 else 2000
        total += -8 if steps > cap else 8 - steps // (cap // 16)
    else:  # the stock divides a negative number as unsigned: any 1..1000 steps give +8
        total += -8 if steps > 1000 else 8 if steps else 0
    total += -10 if hr <= 60 else 10 if hr > 100 else int(hr * 0.1 - 6)
    if age <= 85:
        total += -6 if sport_min > 120 else -(sport_min // 20)
        total += 2 if strength <= 30 else 1 if strength <= 45 else 0 if strength <= 60 else -1 if strength <= 75 else -2
    return total


def score(*args):
    mean = ((raw_score(*args) & 0xFFFF) * 10 & 0xFFFF) // 10 & 0xFF  # ten equal samples in a u16
    return clamp(mean, 20, 85) if mean else None


def stock(age, rri, sleep_h, steps, hr, sport_min, strength):
    """(steps run, type, value) of the stock routine, or None without a result in 40 steps."""
    uc = Uc(UC_ARCH_ARM, UC_MODE_THUMB)
    uc.ctl_set_cpu_model(arm.UC_CPU_ARM_CORTEX_A15)
    uc.reg_write(arm.UC_ARM_REG_C1_C0_2, uc.reg_read(arm.UC_ARM_REG_C1_C0_2) | 0xF << 20)
    uc.reg_write(arm.UC_ARM_REG_FPEXC, 1 << 30)
    for base, size in ((0x10000000, 0x400000), (0x20000000, 0x20000), (0x2FF00000, 0x100000), (0x38000000, 0x100000)):
        uc.mem_map(base, size)
    uc.mem_write(0x10000000, IMAGE.read_bytes())
    uc.mem_write(CALLBACK, b"\x70\x47")  # bx lr

    def poke(addr, fmt, *v):
        uc.mem_write(addr, struct.pack("<" + fmt, *v))

    poke(RESULT_CB, "I", CALLBACK | 1)
    poke(0x3804C077, "B", 1)  # running
    poke(0x3801D328, "I", 1)  # on the wrist
    poke(STATE + 0x9C, "B", age)
    poke(INPUTS, f"{len(rri)}H", *rri)
    poke(INPUTS + 0x20, "BBB", 0, len(rri), sleep_h)
    poke(INPUTS + 0x24, "I", steps)
    poke(INPUTS + 0x28, "B", hr)
    poke(INPUTS + 0x2A, "HH", sport_min, strength)
    out = []

    def on_result(u, *_):
        out.append(struct.unpack("<II", u.mem_read(u.reg_read(arm.UC_ARM_REG_R0) + 8, 8)))

    uc.hook_add(UC_HOOK_CODE, on_result, begin=CALLBACK, end=CALLBACK + 1)
    for n in range(1, 41):
        poke(0x3804C078, "B", 32)  # a full window of a wrist at rest, 1 g
        for axis in ACCEL:
            poke(axis, "32f", *[0.577] * 32)
        for reg, v in ((arm.UC_ARM_REG_R0, n * 1100), (arm.UC_ARM_REG_R1, 0), (arm.UC_ARM_REG_SP, 0x2001F000)):
            uc.reg_write(reg, v)
        uc.reg_write(arm.UC_ARM_REG_LR, RETURN | 1)
        uc.emu_start(STEP | 1, RETURN, count=2_000_000)
        if out:
            return (n, *out[0])
    return None


def main():
    cases = int(sys.argv[1]) if len(sys.argv) > 1 else 1000
    rnd = random.Random(1)
    wrong = 0
    for _ in range(cases):
        beat, spread = rnd.choice([600, 800, 1000]), rnd.choice([5, 30, 80, 200, 400])
        args = (
            rnd.choice([8, 10, 11, 15, 16, 25, 26, 45, 46, 55, 56, 65, 66, 75, 76, 85, 86, 90]),
            [max(1, int(rnd.gauss(beat, spread))) for _ in range(rnd.choice([2, 3, 4, 16, 16, 16]))],
            rnd.randint(0, 14),
            rnd.choice([0, 1, 499, 500, 1000, 1001, 2000, 4001, 6000, 8000, 8001, rnd.randint(0, 12000)]),
            rnd.choice([0, 60, 61, 75, 100, 101]),
            rnd.choice([0, 19, 20, 119, 120, 121]),
            rnd.choice([0, 30, 31, 45, 46, 60, 61, 75, 76]),
        )
        want, got = score(*args), stock(*args)
        if (got and got[1:]) != (want and (1, want)):
            wrong += 1
            print("differs:", args, "stock", got, "model", want)
    print(f"{cases} cases, {wrong} differ")
    return wrong != 0


if __name__ == "__main__":
    sys.exit(main())
