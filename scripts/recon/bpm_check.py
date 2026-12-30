"""What the stock's heart rate does with a known pulse (docs/recon-health.md, "Heart rate"): the driver's step 0x101048A0
run in Unicorn, a frame of 25 samples a second, as the watch calls it.

    uv run python scripts/recon/thumb_dis.py 0x101048A0 1     # once: runs/recon/app.bin
    uv run --with unicorn python scripts/recon/bpm_check.py

Synthetic input only."""
import math
import random
import struct
from pathlib import Path

from unicorn import UC_ARCH_ARM, UC_HOOK_CODE, UC_MODE_THUMB, Uc, UcError
from unicorn import arm_const as arm

IMAGE = Path(__file__).resolve().parents[2] / "runs/recon/app.bin"
G = 256  # the driver keeps the upper 12 bits of the sensor's 16 (0x101050F0); the range of 8 g is a guess
REST, SPORT = 0, 8  # wp2_core::heart::mode
STEP, RESET, FRAME, ACCEL, RETURN = 0x101048A0, 0x1019F200, 0x20001000, 0x20002000, 0x20000100
# logs, the RRI handler and what the driver calls when it has no reading: they leave the algorithm
SKIP = (0x101BA194, 0x1014C818, 0x101973B0, 0x101BF144)


class Stock:
    def __init__(self):
        uc = self.uc = Uc(UC_ARCH_ARM, UC_MODE_THUMB | 1 << 5)  # MCLASS
        uc.mem_map(0x10000000, 0x300000)
        uc.mem_write(0x10000000, IMAGE.read_bytes())
        for at, size in ((0x2FF00000, 0x100000), (0x30000000, 0x100000), (0x38000000, 0x800000), (0x20000000, 0x10000),
                         (0xE000E000, 0x1000)):
            uc.mem_map(at, size)
        uc.mem_write(0xE000ED88, struct.pack("<I", 0xF << 20))
        try:
            uc.reg_write(arm.UC_ARM_REG_C1_C0_2, 0xF << 20)
        except UcError:
            pass
        uc.reg_write(arm.UC_ARM_REG_FPEXC, 1 << 30)
        for at in SKIP:
            uc.mem_write(at, b"\x00\x20\x70\x47")  # movs r0, #0; bx lr
        # the ROM's library: a table of pointers at 0x7030, here to Python (+0x40 memcpy, +0x44 memset)
        uc.mem_map(0, 0x10000)
        uc.mem_write(0x7030, b"".join(struct.pack("<I", (0x100 + 4 * i) | 1) for i in range(64)))
        uc.mem_write(0x100, b"\x70\x47\x70\x47" * 64)  # bx lr
        uc.hook_add(UC_HOOK_CODE, self.rom, begin=0x100, end=0x1FF)
        self.bpm = 0
        self.call(RESET)

    @staticmethod
    def rom(uc, at, _size, _data):
        r0, r1, r2 = (uc.reg_read(r) for r in (arm.UC_ARM_REG_R0, arm.UC_ARM_REG_R1, arm.UC_ARM_REG_R2))
        what = at - 0x100
        if what == 0x40:
            uc.mem_write(r0, bytes(uc.mem_read(r1, r2)))
        elif what == 0x44:
            uc.mem_write(r0, bytes([r1 & 0xFF]) * r2)
        else:
            raise NotImplementedError(f"ROM +{what:#x}")

    def call(self, fn, *args, stack=0):
        uc, sp = self.uc, 0x2000F000
        uc.mem_write(sp, struct.pack("<I", stack))
        for reg, v in zip((arm.UC_ARM_REG_R0, arm.UC_ARM_REG_R1, arm.UC_ARM_REG_R2, arm.UC_ARM_REG_R3), args):
            uc.reg_write(reg, v & 0xFFFFFFFF)
        uc.reg_write(arm.UC_ARM_REG_SP, sp)
        uc.reg_write(arm.UC_ARM_REG_LR, RETURN | 1)
        uc.emu_start(fn | 1, RETURN)
        v = uc.reg_read(arm.UC_ARM_REG_R0)
        return v - (1 << 32) if v >> 31 else v

    def frame(self, ppg, accel, mode=1):
        n = len(ppg)
        self.uc.mem_write(FRAME, bytes(0x1C) + struct.pack(f"<{n}I", *ppg))
        self.uc.mem_write(ACCEL, struct.pack("<I", n))
        for i in range(3):
            self.uc.mem_write(ACCEL + 4 + 0x140 * i, struct.pack(f"<{n}i", *(a[i] for a in accel)))
        self.bpm = self.call(STEP, self.bpm, FRAME, n, ACCEL, stack=mode)
        return self.bpm


def run(bpm, seconds, amp=150, arm_hz=lambda t: 0, arm_g=0, leak=0, seed=1, mode=REST):
    """[the stock's bpm a second] for a pulse of bpm(t); an arm that swings at arm_hz(t), `leak` of it in the pulse signal."""
    rnd, s, phase, swing, out = random.Random(seed), Stock(), 0.0, 0.0, []
    for sec in range(seconds):
        ppg, accel = [], []
        for i in range(25):
            t = sec + i / 25
            phase += bpm(t) / 60 / 25
            swing += arm_hz(t) / 25
            p = phase % 1
            wave = sum(math.exp(-(((p - c + 0.5) % 1 - 0.5) / w) ** 2) * a for c, w, a in ((0.2, 0.1, 1), (0.5, 0.12, 0.35)))
            move = math.sin(2 * math.pi * swing) if arm_hz(t) else 0
            ppg.append(max(0, min(4095, round(2000 + amp * wave + leak * move + 40 * math.sin(t / 5) + rnd.gauss(0, 3)))))
            accel.append([round(G * arm_g * move + rnd.gauss(0, 3)), round(rnd.gauss(0, 3)), round(G + rnd.gauss(0, 3))])
        out.append(s.frame(ppg, accel, mode))
    return out


def line(name, values):
    print(f"{name:34}", *(f"{v:>3.0f}" for v in values[9::10]), flush=True)


if __name__ == "__main__":
    modes = (("rest", REST), ("sport", SPORT))
    print("steady pulse, still arm: the stock's bpm every 10 s")
    for bpm in (80, 120, 150, 160, 170, 180):
        for name, mode in modes:
            line(f"{bpm}, {name}", run(lambda t: bpm, 90, mode=mode))
    print("\na set: 90 to 150 in 20 s from the 60th second, down from the 110th; the arm moves from the 60th to the 100th")

    def pulse(t):
        return 90 + 60 * min(1, max(0, (t - 60) / 20)) - 40 * min(1, max(0, (t - 110) / 40))
    line("true", [pulse(t + 1) for t in range(180)])
    for hz in (0, 0.5, 1.0, 1.7):
        for name, mode in modes:
            line(f"arm at {hz} Hz ({hz * 60:.0f} a minute), {name}",
                 run(pulse, 180, arm_hz=lambda t: hz if 60 <= t < 100 else 0, arm_g=0.5, leak=150, mode=mode))
