"""Continuous tracking (stub 62, ppg.rs, docs/recon-health.md "Beat intervals"): its row in Settings and a host switch it,
over a reboot too; on, the sensor stays on and is asked for again after the stock dropped it; frames of a synthetic
pulse go through the driver's own call on the sensor's thread, the host reads the file back and the beats come out of
it. The emulator has no model of the VC9202, so the frames are written with gdb. Needs target/{ember,cinder}/app-wp2.bin
(scripts/build-fw)."""
import asyncio
import json
import random
import re
import struct
import time
import types
import unittest
from unittest import skipUnless

from tests.e2e import harness
from tests.e2e.netsim import netsim, paired_nor
from tests.test_demo_e2e import save_png
from tests.test_rri import records
from wp2apps import cli, firmware, install, paths, rri

GOT_MESSAGE = 0x10196A8A  # sensor_service's loop, a message just taken
REQUEST, RELEASE = 0x101964C8, 0x10196510  # (algorithm, 0): a message to sensor_service; 5 = heart rate
CALL = firmware.PPG_CALLS[0]
DRIVER_FRAME = 0x700  # the stack of the driver between the two (0x10104B8C: 0x654)
REQUESTS, HR_CHECKS = 0x38048D16 + 5, 0x3801A5D4  # tests/test_hr_e2e.py
HR_OWNER, HR_WEAR = 0x3804B30F, 0x3804B30C
HR_CHECK = 0x101DA9E0  # the stock's look at it once a minute: at the fifth without a reading it drops every user
RAN_TASK = 0x100E5CE5  # behind its call of a task: our request is a tail call
RUN_TASKS = 0x100E5C58  # the period tasks' runner; the emulator never raises its alarm
TASKS = 0x3800FC08  # their table, 20 * 0x28 B (docs/recon.md, "Period tasks")
PULSE_TASK = 0x100E6495  # what heart_period_enable (0x100E6078) puts there
PPG_REC = harness.STUB_RAM + 0x1000 - 0x38 - 4  # layout.rs: the block, 0 = off
TRACK = b"/NAND:/wp2apps/track.cfg"
SETTINGS = 0x44
SLEEP, STRESS = 0x3800AED0, 0x3800BC14  # ppg.rs RECORDS
N, FRAME = 25, 0x1C + 4 * 40
SECONDS = 120


@skipUnless(harness.E2E, "set WP2_E2E=1 (needs the emulator, netsimd and gdb)")
class PpgTest(unittest.TestCase):
    def feed(self, emu, samples, mode=1):
        """The samples as frames of N through `bl` CALL on sensor_service, woken by one more request of the sensor."""
        frames = b"".join(bytes(0x1C) + struct.pack(f"<{N}I", *samples[i:i + N]) + bytes(4 * (40 - N))
                          for i in range(0, len(samples), N))
        accel = struct.pack("<I", N) + struct.pack("<80i", *range(-40, 40)) + bytes(0x280)
        buf = emu.call(harness.UI_MEM_ALIGNED_ALLOC, 2, 64, len(accel) + len(frames), 0)
        emu.poke(buf, accel + frames)
        regs = [f"r{i}" for i in range(13)] + ["sp", "lr", "pc", "xpsr"]
        spin = harness.STUB_RAM + 0xE00

        def save(name):
            return [f"set ${name}_{r} = ${r}" for r in regs]

        def restore(name):
            return [f"set ${r} = ${name}_{r}" for r in regs]
        ui = f"*(unsigned *)(*(unsigned *){harness.CURRENT_THREAD:#x} + 0x78) == {int.from_bytes(b'ui_s', 'little'):#x}"
        emu.gdb(f"tbreak *{harness.OS_MUTEX_LOCK & ~1:#x} if {ui}", "continue", *save("ui"),
                f"set *(unsigned short *){spin:#x} = 0xe7fe", "set $r0 = 5", "set $r1 = 0",
                "set $sp = ((unsigned) $sp - 256) & ~7", f"set $lr = {spin | 1:#x}", f"set $pc = {REQUEST:#x}",
                # its priority is the higher one: it may take the message before the request returns
                f"hbreak *{GOT_MESSAGE:#x}", f"tbreak *{spin:#x}", "continue",
                "set $first = $pc", f"if $first == {spin:#x}", *restore("ui"), "continue", "end",
                *save("sensor"), "set $i = 0", f"while $i < {len(frames) // FRAME}",
                f"set $sp = ((unsigned) $sensor_sp - {DRIVER_FRAME}) & ~7", f"set *(unsigned *)$sp = {mode}", "set $r0 = 60",
                f"set $r1 = {buf + len(accel):#x} + $i * {FRAME}", f"set $r2 = {N}", f"set $r3 = {buf:#x}",
                "set $xpsr = $xpsr | 0x01000000", f"set $pc = {CALL:#x}", f"tbreak *{CALL + 4:#x}", "continue",
                "set $i = $i + 1", "end", *restore("sensor"), "delete 2",
                f"if $first != {spin:#x}", "continue", *restore("ui"), "end")
        emu.call(RELEASE, 5, 0)
        emu.call(harness.UI_MEM_FREE, 2, buf)

    def boot(self, name, image):
        nor = firmware.stage_nor(paired_nor(), (paths.ROOT / "target" / image / "app-wp2.bin").read_bytes())
        port = self.enterContext(netsim())
        emu = self.enterContext(harness.Emu(name, nor=nor, hci_port=port))
        emu.wait_uart("launcher enter", 180)
        emu.keep_awake()
        self.clock = []

        def ppg(*args):
            for left in range(4, -1, -1):  # a busy host gives the guest too little time for the link's timeouts
                try:
                    got = json.loads(harness.cli_out(["ppg", *args, "--hci-port", port]))
                    break
                except RuntimeError:
                    if not left:
                        raise
                    for file in args[1:]:
                        file.unlink(missing_ok=True)
            self.clock.append(got.pop("clock_error", None))
            return got
        return emu, port, ppg

    def users(self, emu):
        return emu.peek(REQUESTS, 1)[0]

    def asked(self, emu):
        """Our own requests of the heart rate since the boot, "en" or "dis"; the stock's background check has its own. The one
        at the boot itself is not in the log."""
        emu.sleep(1)
        stub = firmware.APP_VBASE + firmware.STUB_OFFSET
        return [what for what, lr in re.findall(r"jx(en|dis)_algo_req id:5, lr:0x(\w+)", emu.uart().split("*** Booting Zephyr")[-1])
                if stub <= int(lr, 16) < stub + 0x20000 or int(lr, 16) == RAN_TASK]

    def as_stock(self, emu, samples):
        """What the watch does with the sensor while the switch is off: its users, the stock's count to its 5 minute limit
        over frames, and our requests after a look of the period tasks."""
        emu.call(RUN_TASKS, thread=b"ui_s")
        emu.poke(HR_CHECKS, struct.pack("<I", 4))
        self.feed(emu, samples[:100])
        emu.sleep(1)
        return self.users(emu), harness.u32(emu, HR_CHECKS), harness.u32(emu, PPG_REC)

    def row(self, image, y):
        emu, port, ppg = self.boot(f"track-{image}", image)

        def settings(shot):
            harness.ready(emu)
            emu.call(harness.OPEN_VIEW, SETTINGS, 0)
            emu.sleep(2)
            for _ in range(12):
                harness.swipe(emu, 233, 400, 233, 120, pause=0.5)
            emu.sleep(1)
            harness.swipe(emu, 233, 150, 233, 300, steps=8, pause=2)
            save_png(emu.run / f"{shot}.png", *emu.frame())
        settings("1-off")
        self.assertEqual(self.asked(emu), [])
        self.assertIsNone(harness.read_file(emu, TRACK, 1))
        off = emu.frame()
        emu.send(f"t 1 233 {y}", f"t 0 233 {y}", pause=2)
        save_png(emu.run / "2-on.png", *emu.frame())
        self.assertNotEqual(emu.frame(), off, "the row still says Off")
        self.assertEqual(harness.read_file(emu, TRACK, 1), b"\1", "the tap did not turn it on")
        self.assertEqual(self.asked(emu), ["en"])
        self.assertTrue(ppg("status")["hold"], "the host sees it")

        harness.reboot(emu, port)
        self.assertTrue(ppg("status")["hold"], "it is on after a reboot")
        harness.ready(emu)
        self.assertEqual(self.users(emu), 1, "and so is the sensor")
        self.assertIn("VC9202 Start Later---m0 h1", emu.uart().split("*** Booting Zephyr")[-1])
        emu.call(RUN_TASKS, thread=b"ui_s")
        self.assertEqual(self.asked(emu), [], "asked for twice")
        self.assertFalse(ppg("release")["hold"])
        harness.ready(emu)
        self.assertEqual((harness.read_file(emu, TRACK, 1), self.asked(emu)), (b"\0", ["dis"]))
        settings("3-off-by-host")
        self.assertTrue(ppg("hold")["hold"])
        settings("4-on-by-host")
        emu.send(f"t 1 233 {y}", f"t 0 233 {y}", pause=2)
        self.assertEqual((harness.read_file(emu, TRACK, 1), self.asked(emu)), (b"\0", ["dis", "en", "dis"]))
        save_png(emu.run / "5-off.png", *emu.frame())
        self.assertNotIn("ZEPHYR FATAL ERROR", emu.uart())
        self.assertEqual(emu.uart().count("*** Booting Zephyr"), 2)

    def test_row_ember(self):
        self.row("ember", 165)  # on the title

    def test_row_cinder(self):
        self.row("cinder", 300)

    def test_day_and_speed(self):
        """Stub 63: the stock's own sleep and stress, and a recording in windows of replies as in single ones."""
        emu, port, ppg = self.boot("ppg-day", "ember")
        self.assertEqual(ppg("day"), {"sleep": [], "naps": [], "stages": [], "score": 0,
                                      "stress": {"last": 0, "half_hours": [0] * 48}})
        harness.ready(emu)
        start = int(time.time()) - 8 * 3600
        night = [(2, 180), (1, 360), (3, 120), (4, 30)] * 25
        raw = records(start, night, [(20, 35), (21, 52)])
        emu.poke(SLEEP, raw[:install.SLEEP_SIZE])
        emu.poke(STRESS, raw[install.SLEEP_SIZE:])
        ppg("hold")
        harness.ready(emu)
        emu.poke(HR_OWNER, b"\2")  # with the accelerometer, 208 B a second
        self.feed(emu, rri.synthetic(SECONDS, 58, 30, random.Random(3))[0])
        emu.poke(HR_OWNER, b"\0")

        async def reads(s):
            status, took, got = await install.ppg(s, install.PPG_CUT), {}, set()
            for window in (1, 8, 32):
                t = time.monotonic()
                got.add(await install.ppg_read(s, 0, window=window))
                took[window] = time.monotonic() - t
            return status, took, got, await install.ppg_read(s, install.PPG_DAY)
        for left in range(4, -1, -1):  # as in `ppg`
            try:
                status, took, got, day = asyncio.run(cli.with_watch(types.SimpleNamespace(hci_port=port, address=None), reads))
                break
            except TimeoutError:
                if not left:
                    raise
        self.assertEqual(day, raw)
        self.assertEqual(install.day(day, status["clock_error"])["sleep"][0][0], start - status["clock_error"])
        self.assertEqual([len(x) for x in got], [status["ready"]], "the windows read something else")
        self.assertEqual(len(rri.frames(got.pop())), SECONDS)
        free = harness.free_stack(emu, harness.thread(emu, b"wewear_r"))
        print("\n" + "; ".join(f"{n} a request: {status['ready'] / t / 1000:.1f} KB/s" for n, t in took.items())
              + f"; the BLE thread never used {free} B")
        self.assertLess(took[32], took[1] / 2)
        self.assertGreater(free, 500)
        self.assertNotIn("ZEPHYR FATAL ERROR", emu.uart())
        self.assertEqual(emu.uart().count("*** Booting Zephyr"), 1, "guest rebooted")

    def test_record_and_read(self):
        samples, truth = rri.synthetic(SECONDS, 58, 30, random.Random(3))
        emu, port, ppg = self.boot("ppg", "ember")
        idle = {"hold": False, "failed": False, "ready": 0, "more": 0}
        self.assertEqual(ppg("status"), idle)
        harness.ready(emu)
        # the stock's own look at the pulse every 5 minutes is a user of the sensor too: it comes at any point of the test
        table = emu.peek(TASKS, 20 * 0x28)
        pulse = [i for i in range(20) if struct.unpack_from("<I", table, i * 0x28 + 4)[0] == PULSE_TASK]
        self.assertEqual(len(pulse), 1)
        emu.poke(TASKS + pulse[0] * 0x28 + 0x20, bytes(4))
        stock = self.as_stock(emu, samples)
        self.assertEqual(ppg("status"), idle, "off, nothing is recorded")
        harness.ready(emu)
        mark = len(emu.uart())
        on = {**idle, "hold": True}
        self.assertEqual(ppg("hold"), on)
        self.assertEqual(ppg("hold"), on)
        harness.ready(emu)
        self.assertEqual(self.asked(emu), ["en"])
        self.assertIn("VC9202 Start Later---m0 h1", emu.uart()[mark:])
        emu.poke(HR_CHECKS, struct.pack("<I", 4))
        self.feed(emu, samples)
        self.assertLess(harness.u32(emu, HR_CHECKS), 2, "the stock's 5 minute limit is held off")
        free = harness.free_stack(emu, harness.thread(emu, b"sensor_s"))
        size = ppg("status")["more"]
        out, more = emu.run / "day.ppg", emu.run / "more.ppg"
        self.assertEqual(ppg("pull", out)["bytes"], size)
        self.assertEqual(ppg("status"), {**on, "ready": size})

        # what comes after the cut waits for the next one; a host that did not clear gets the first again. A workout or an
        # app has the sensor: with the accelerometer
        harness.ready(emu)
        emu.poke(HR_OWNER, b"\2")
        self.feed(emu, samples[:500])
        emu.poke(HR_OWNER, b"\0")
        self.assertEqual(ppg("pull", more)["bytes"], size)
        self.assertEqual(more.read_bytes(), out.read_bytes())
        self.assertEqual(ppg("clear")["ready"], 0)
        more.unlink()
        ppg("pull", more)
        full = rri.frames(more.read_bytes())
        self.assertEqual([x for r in full for x in r.ppg], samples[:500])
        self.assertEqual({(r.motion, len(r.accel), r.accel[3]) for r in full}, {(None, N, (-37, 0, 0))})

        # off the wrist: nothing, and the stock drops everybody; worn again, we ask again
        harness.ready(emu)
        emu.poke(HR_WEAR, b"\0")
        emu.poke(HR_CHECKS, struct.pack("<I", 0))
        self.feed(emu, samples[:100])
        for _ in range(6):
            emu.call(HR_CHECK, thread=b"ui_s")
        emu.sleep(1)
        self.assertEqual(self.users(emu), 0, "the stock did not drop the heart rate")
        emu.call(RUN_TASKS, thread=b"ui_s")
        self.assertEqual(self.asked(emu), ["en"], "asked for off the wrist")
        emu.poke(HR_WEAR, b"\1")
        for _ in range(2):
            emu.call(RUN_TASKS, thread=b"ui_s")
            self.assertEqual(self.asked(emu), ["en", "en"], "asked for once when worn again")
        self.assertEqual(ppg("status")["more"], 0)

        # off: what was recorded stays for the host
        harness.ready(emu)
        self.feed(emu, samples[:500])
        ppg("clear")
        off = ppg("release")
        self.assertEqual((off["hold"], off["ready"]), (False, 0))
        self.assertGreater(off["more"], 500)
        harness.ready(emu)
        asked = self.asked(emu)
        self.assertEqual(self.as_stock(emu, samples), stock, "off again, it is not as if it never was on")
        self.assertEqual(self.asked(emu), asked, "asked for while off")
        self.assertEqual(ppg("status")["more"], off["more"], "recorded while off")
        more.unlink()
        self.assertEqual(ppg("pull", more)["bytes"], off["more"])
        self.assertEqual([x for r in rri.frames(more.read_bytes()) for x in r.ppg], samples[:500])

        recs = rri.frames(out.read_bytes())
        self.assertEqual(size, rri.SESSION.size + len(recs) * 42)
        self.assertEqual([x for r in recs for x in r.ppg], samples)
        self.assertEqual({(r.mode, r.motion, *r.accel) for r in recs}, {(1, N - 1, (-28, 0, 0))})
        self.assertEqual([r.ms for r in recs], sorted(r.ms for r in recs))
        self.assertAlmostEqual(recs[-1].bpm, 58, delta=8, msg="the stock's own")
        # the emulator's zone is not set, a day off; the error is the same at every request
        self.assertLess(max(self.clock) - min(self.clock), 30)
        self.assertLess(abs(recs[0].ms / 1000 - self.clock[0] - time.time()), 600)
        uart = emu.uart()
        rri_stock = [int(m) for m in re.findall(r"RRI-SDNN-STRESS= \[(\d+)-", uart) if int(m)]
        ours = rri.intervals([x for r in recs for x in r.ppg])
        true = rri.rmssd(list(enumerate(truth)))
        print(f"\nbeats {len(truth)}, ours {len(ours)}, stock {len(rri_stock)}; RMSSD {true:.1f}, ours "
              f"{rri.rmssd(ours):.1f}, stock {rri.rmssd(list(enumerate(rri_stock))):.1f}; sensor_service never used {free} B")
        self.assertAlmostEqual(len(ours), len(truth), delta=3)
        self.assertAlmostEqual(rri.rmssd(ours), true, delta=4)
        self.assertGreater(free, 1000)
        self.assertNotIn("ZEPHYR FATAL ERROR", uart)
        self.assertEqual(uart.count("*** Booting Zephyr"), 1, "guest rebooted")


if __name__ == "__main__":
    unittest.main()
