"""The notification archive and the vibration per app (stub 36, fw/wp2-stub/src/notes.rs) with the inbox example, on
Cinder: its first start turns the archive on; every message lands in `<slot>_nlog` once, also over a reboot; a picked
pattern replaces the stock's buzz for that app only. Needs target/cinder/app-wp2.bin (scripts/build-fw cinder),
target/{loader,inbox}.wp2app. Frames go to runs/inbox/."""
import asyncio
import struct
import subprocess
import unittest
from contextlib import contextmanager
from unittest import skipUnless

from tests import test_back_e2e  # not its classes: unittest would run them here
from tests.e2e import harness
from tests.e2e.netsim import netsim, paired_nor
from tests.test_api_e2e import session
from tests.test_demo_e2e import save_png
from wp2apps import firmware, paths

blank_and_wake = test_back_e2e.ScreenOffTest.blank_and_wake
OUT = paths.ROOT / "runs" / "inbox"
NOW = 0x100C148D  # the stock's time for a message
STORE, POPUP = 0x100C45A5, 0x101B9EEF  # (record, len); (0x105, 0)
DND = 0x380077F8 + 0xEC  # u32, all day (docs/recon.md)
TELEGRAM, GMAIL = 0x0C, 0x1B
CFG, LOG = b"/NAND:/wp2apps/0_ncfg", b"/NAND:/wp2apps/0_nlog"
LOADER_ELF = paths.ROOT / "fw/target/thumbv7em-none-eabi/release/wp2-loader"
SCRATCH = harness.STUB_RAM + 0xE20


@contextmanager
def cinder(names, name):
    nor = firmware.stage_nor(paired_nor(), (paths.ROOT / "target/cinder/app-wp2.bin").read_bytes())
    with netsim() as port, harness.Emu(name, nor=nor, hci_port=port) as emu:
        emu.wait_uart("launcher enter", 60)
        emu.keep_awake()
        for n in names:
            install = ["install", paths.ROOT / "target" / f"{n}.wp2app", "--hci-port", port]
            try:
                harness.cli_out(install)
            except RuntimeError:
                harness.cli_out(install)  # the first connection after the boot is lost now and then
        yield emu, port


def message(emu, kind, title, text):
    """A phone message as the ANCS parser leaves it: into the stock's list, then the popup, closed again. Its pulses:
    [ms on]."""
    title, text = title.encode(), text.encode()
    rec = bytes([kind, 0]) + struct.pack(">I", emu.call(NOW)) + bytes([len(title)]) + title + text
    emu.poke(SCRATCH, rec)
    mark = len(emu.motor())
    emu.call(STORE, SCRATCH, len(rec), thread=b"ui_s")
    emu.call(POPUP, 0x105, 0, thread=b"ui_s")
    harness.wait_popup(emu, True)
    emu.sleep(2)
    log = emu.motor()[mark:]
    harness.close_popup(emu)
    emu.sleep(1)
    return pulses(log)


def stack_free(emu):
    """Bytes of the running app's 8 KiB stack it has never used: the kernel fills a new one with 0xAA."""
    nm = subprocess.run(["llvm-nm", LOADER_ELF], capture_output=True, text=True, check=True).stdout
    at = next(int(line.split()[0], 16) for line in nm.splitlines() if "THREAD_BUF" in line)
    buf = emu.peek(harness.u32(emu, harness.STUB_RAM + harness.LOADER_BLOCK_OFF) + at, 0x118 + 0x2000)
    start = buf.index(b"\xaa" * 32)
    end = start
    while buf[end] == 0xAA:
        end += 1
    return end - start


def pulses(log):
    """(ms, duty, …) rows → how long each pulse was on, ms."""
    out, on = [], None
    for at, duty, *_ in log:
        if duty and on is None:
            on = at
        elif not duty and on is not None:
            out.append(at - on)
            on = None
    return out


def record(emu, i):
    """Record i of the log: (seq, type, title, text), None past its end."""
    file, name, buf = SCRATCH + 0x20, SCRATCH, SCRATCH + 0x50
    emu.poke(name, LOG + b"\0")
    emu.poke(file, bytes(0x2C))
    ui = b"ui_s"
    if emu.call(harness.FS_OPEN, file, name, 1, thread=ui):
        return None
    emu.call(harness.FS_SEEK, file, 256 * i, 0, thread=ui)
    n = emu.call(harness.FS_READ, file, buf, 256, thread=ui)
    emu.call(harness.FS_CLOSE, file, thread=ui)
    if n != 256:
        return None
    r = emu.peek(buf, 256)
    text = lambda b: b.split(b"\0")[0].decode()
    return struct.unpack_from("<I", r)[0], r[5], text(r[12:72]), text(r[72:])


@skipUnless(harness.E2E, "set WP2_E2E=1 (needs the emulator, netsimd and gdb)")
class InboxTest(unittest.TestCase):
    def setUp(self):
        OUT.mkdir(parents=True, exist_ok=True)

    def test_vibration_per_app(self):
        with cinder(["loader", "inbox"], "inbox-buzz") as (emu, _):
            harness.ready(emu)
            stock = message(emu, TELEGRAM, "Before", "no app asked yet")
            print("stock buzz", stock)
            self.assertTrue(stock)
            self.assertIsNone(record(emu, 0), "an archive nobody asked for")
            harness.open_app(emu, 0)
            self.assertEqual(harness.read_file(emu, CFG, 64), b"N\1\0\0")
            save_png(OUT / "empty.png", *emu.frame())
            tap = lambda y: emu.send(f"t 1 233 {y}", f"t 0 233 {y}", pause=2)
            tap(250)  # Vibration, under the note
            save_png(OUT / "apps.png", *emu.frame())
            tap(410)  # Telegram, the third
            save_png(OUT / "patterns.png", *emu.frame())
            harness.swipe(emu, 233, 400, 233, 156, steps=20)
            mark = len(emu.motor())
            save_png(OUT / "patterns-2.png", *emu.frame())
            tap(290)
            emu.sleep(2)
            save_png(OUT / "picked.png", *emu.frame())
            cfg = harness.read_file(emu, CFG, 64)
            print("cfg", cfg, "preview", pulses(emu.motor()[mark:]))
            self.assertEqual((len(cfg), cfg[4]), (16, TELEGRAM))
            on, off, count, gap, total = struct.unpack_from("<5H", cfg, 6)
            for _ in range(5):
                emu.send("c 1", "c 0", pause=2)
                if harness.focused(emu) == 16:
                    break
            own = message(emu, TELEGRAM, "After", "a pattern of its own")
            other = message(emu, GMAIL, "Mail", "as before")
            print("own", own, "want", (on, off, count, gap, total), "other", other)
            self.assertEqual(len(own), count)
            self.assertTrue(all(abs(p - on) <= 20 for p in own), own)
            self.assertEqual(len(other), len(stock))
            emu.poke(DND, b"\1\0\0\0")
            self.assertEqual(message(emu, TELEGRAM, "Quiet", "do not disturb"), [])
            self.assertNotIn("FATAL", emu.uart().upper())

    def test_archive(self):
        with cinder(["loader", "inbox"], "inbox-log") as (emu, port):
            harness.ready(emu)
            harness.open_app(emu, 0)
            emu.send("c 1", "c 0", pause=2)
            emu.send("c 1", "c 0", pause=2)
            self.assertEqual(harness.focused(emu), 16)
            for i in range(1, 12):  # one more than the stock keeps
                message(emu, (TELEGRAM, GMAIL, 0)[i % 3], f"Sender {i}", f"Message number {i}. " + "Long text goes on. " * (i % 9))
            emu.keep_awake()  # the popups put the 25 s auto-sleep back; a dark guest never answers gdb
            got = [record(emu, i) for i in (0, 9, 10, 11)]
            self.assertEqual([g and (g[0], g[2]) for g in got],
                             [(1, "Sender 1"), (10, "Sender 10"), (11, "Sender 11"), None])
            harness.open_app(emu, 0)
            save_png(OUT / "list.png", *emu.frame())
            tap = lambda y: emu.send(f"t 1 233 {y}", f"t 0 233 {y}", pause=2)
            tap(290)
            save_png(OUT / "message.png", *emu.frame())
            self.assertGreater(stack_free(emu), 1024)
            emu.send("c 1", "c 0", pause=2)
            for i in range(2, 7):
                harness.swipe(emu, 233, 400, 233, 100, steps=6)
                save_png(OUT / f"list-{i}.png", *emu.frame())
            emu.send("c 1", "c 0", pause=2)
            harness.reboot(emu, port)
            harness.ready(emu)
            message(emu, TELEGRAM, "Sender 12", "after the reboot")
            self.assertEqual([r and (r[0], r[2]) for r in (record(emu, 11), record(emu, 12))], [(12, "Sender 12"), None])
            self.assertNotIn("FATAL", emu.uart().upper())

    def test_archived_at_the_wake(self):
        """A message without a popup (eco mode) while the screen is dark goes to the archive when it wakes up."""
        with cinder(["loader", "inbox"], "inbox-wake") as (emu, port):
            async def bind():  # its "Paired" popup is closed by ready
                async with session(port):
                    pass
            asyncio.run(bind())
            harness.ready(emu)
            harness.open_app(emu, 0)
            emu.send("c 1", "c 0", pause=2)
            emu.send("c 1", "c 0", pause=2)

            def dark():
                emu.poke(SCRATCH, bytes([TELEGRAM, 0]) + struct.pack(">I", 1_800_000_000) + b"\5Quietno popup")
                emu.call(STORE, SCRATCH, 20)
            blank_and_wake(emu, port, during=dark)
            self.assertEqual(harness.focused(emu), 16)
            self.assertEqual(record(emu, 0), (1, TELEGRAM, "Quiet", "no popup"))
            self.assertNotIn("FATAL", emu.uart().upper())


if __name__ == "__main__":
    unittest.main()
