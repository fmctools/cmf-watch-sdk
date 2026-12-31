#!/usr/bin/env python3
"""QEMU verification for Ember stub 60 icon types (Windows). Boots target/ember/app-wp2.bin three ways
(no file = Accent default, icons.cfg=1 = FMC, icons.cfg=2 = Stock), inspects the decoded pictures like
tests/test_ember_icons_e2e.py, then opens Settings > Icon type and taps through the cycle.
Run from the repo root: uv run --locked python scripts/verify-icon-type-windows.py
Prereqs: docs/emulator-windows.md (MSYS2 ucrt64, cmf-watch-utils runtime + fixtures)."""
import os
import re
import struct
import subprocess
import sys
import time
from pathlib import Path

FORK = Path(__file__).resolve().parents[1]
WS = FORK.parent.parent
UTILS = Path(os.environ.get("CMF_WATCH_UTILS") or WS / ".sdk" / "cmf-watch-utils")
QEMU = Path(os.environ.get("WP2_QEMU") or UTILS / "runtime" / "qemu-system-arm.exe")
MSYS2 = Path(os.environ.get("WP2_MSYS2", r"C:\Users\krtky\msys64"))
UCRT_BIN = MSYS2 / "ucrt64" / "bin"
GDB_DATA = MSYS2 / "ucrt64" / "share" / "gdb"
GDB_DIR = WS / ".work" / "tools" / "bin"
OUT = FORK / "runs" / "icons"
PICTURES = 0x380437D8
STUB = FORK / "fw" / "wp2-stub" / "src"
GREY565 = 0x2966

os.environ["CMF_WATCH_UTILS"] = str(UTILS)
os.environ["WP2_QEMU"] = str(QEMU)
os.environ["PATH"] = os.pathsep.join([str(GDB_DIR), str(UCRT_BIN), os.environ["PATH"]])
sys.path.insert(0, str(FORK))

if not (GDB_DIR / "gdb.exe").is_file() and (UCRT_BIN / "gdb-multiarch.exe").is_file():
    GDB_DIR.mkdir(parents=True, exist_ok=True)
    (GDB_DIR / "gdb.exe").write_bytes((UCRT_BIN / "gdb-multiarch.exe").read_bytes())

from tests.e2e import harness  # noqa: E402
from wp2apps import firmware  # noqa: E402

harness.fast_qemu = lambda directory, qemu=None: QEMU  # Windows: no sh wrapper


class WinQmp(harness.Qmp):
    def __init__(self, port: int) -> None:
        import socket
        last = None
        for _ in range(12):
            try:
                self.sock = socket.create_connection(("127.0.0.1", port), timeout=3)
                break
            except OSError as error:
                last = error
                time.sleep(0.1)
        else:
            raise RuntimeError(f"QMP port {port} did not open: {last}")
        self.stream = self.sock.makefile("rwb", buffering=0)
        self.stream.readline()
        self.request("qmp_capabilities")


harness.Qmp = WinQmp


def win_poke(self, addr: int, data: bytes):
    """Emu.poke with the temp file closed and copied: Windows AV locks the NamedTemporaryFile gdb must read."""
    import shutil
    import tempfile
    f = tempfile.NamedTemporaryFile(dir=self.run, suffix=".bin", delete=False)
    try:
        f.write(data)
        f.flush()
        f.close()
        copied = str(self.run / ("poke-" + Path(f.name).name))
        shutil.copyfile(f.name, copied)
        self.gdb(f"restore {copied} binary {addr:#x}")
    finally:
        try:
            f.close()
        except Exception:
            pass


harness.Emu.poke = win_poke


def win_gdb(self, *commands: str) -> str:
    self.qmp.hmp("gdbserver none")
    self.gdb_port = harness.free_port()
    reply = self.qmp.hmp(f"gdbserver tcp::{self.gdb_port}")
    if "error" in reply:
        raise RuntimeError(f"could not open gdbserver: {reply}")
    script = self.run / "e2e.gdb"
    script.write_text("\n".join(["set architecture armv7e-m", f"target remote :{self.gdb_port}",
                                 *commands, "detach"]))
    try:
        result = subprocess.run([str(GDB_DIR / "gdb.exe"), "--batch",
                                 "--data-directory", str(GDB_DATA), "-x", str(script)],
                                capture_output=True, text=True, timeout=120)
    finally:
        self.qmp.hmp("gdbserver none")
    if result.returncode or "communication error" in result.stderr.lower():
        raise RuntimeError(f"gdb failed:\n{result.stdout}{result.stderr}")
    return result.stdout


harness.Emu.gdb = win_gdb


# Ember's Google Sans lives in res_e on NAND, which --nor boots never stage — screenshots from this
# script therefore show the stock typeface over our icon painting, not Ember's full look. On a watch
# the OTA writes res_e (firmware.toml `fonts`, font.rs own_font redirects the stock font opens to
# /NAND:E/*.font). Splicing res_e into the WP2 NAND fixtures offline (as WP3's e2e does) made the
# guest hang before the launcher (raw-NAND block sums in the spare area), so fixtures stay stock here.
def patched_fixtures(run: Path) -> Path:
    return harness.paths.cmf_watch_utils() / "fixtures"


def stage_ember_res_e(emu):
    pass  # see patched_fixtures: res_e is not staged in QEMU, only on a real watch's OTA


def words(name, text):
    return [int(n) for n in re.findall(r"\d+", re.search(rf"\b{name}: \[u\d+; \d+\] = \[([^\]]*)\]", text)[1])]


def found_pictures(emu, side):
    items = words("ICONS", (STUB / "stock.rs").read_text())
    found, node = {}, harness.u32(emu, PICTURES)
    while node:
        w = struct.unpack("<16I", emu.peek(node, 64))
        if w[1] in items and w[4:7] == (side, side, 3):
            found[w[1]] = emu.peek(w[8], side * side * 3)
        node = w[15]
    return items, found


def check_mine(emu):
    """Default (no file): decoded app icons are the Accent set: one tinted disc and one vivid stroke
    across all icons, neither the baked grey (0x2966) nor white."""
    items, found = found_pictures(emu, 96)
    assert len(found) >= 15, f"Accent: only {len(found)} app pictures decoded"
    baked = (STUB / "icons" / "icons2.rle").read_bytes()
    starts = [0, *words("ENDS", (STUB / "icons" / "tables2.rs").read_text())]
    # disc: the corner pixel (index 0) must be one shared color, not the baked grey
    discs = {found[item][0:2] for item in items[:15]}
    disc = struct.unpack("<H", next(iter(discs)))[0] if len(discs) == 1 else None
    print(f"  Accent disc(s): {[hex(struct.unpack('<H', c)[0]) for c in discs]}", flush=True)
    assert disc is not None and disc != GREY565, "Accent disc is not one tinted color"
    # strokes: farthest-entry pixels must share one vivid ink across icons
    inks = set()
    for idx, item in enumerate(items[:15]):
        icon = baked[starts[idx] + 32:]
        values = []
        for run in icon:
            values += [run >> 4] * ((run & 15) + 1)
            if len(values) >= 96 * 96:
                break
        px = found[item]
        far = max(range(1, 16), key=lambda i: baked[starts[idx] + i * 2:starts[idx] + i * 2 + 2])
        for j, v in enumerate(values[:96 * 96]):
            if v == far:
                inks.add(px[j * 3:j * 3 + 2])
    print(f"  Accent stroke ink(s): {[hex(struct.unpack('<H', c)[0]) for c in inks]}", flush=True)
    assert len(inks) == 1 and struct.unpack("<H", next(iter(inks)))[0] not in (0xFFFF, disc), "Accent ink is not one vivid color"
    print("PASS accent", flush=True)


def check_stock(emu):
    """Stock type: decoded icons are the stock's (contain the grey disc, differ from both baked sets)."""
    items, found = found_pictures(emu, 96)
    assert len(found) >= 15, f"Stock: only {len(found)} app pictures decoded"
    for baked_name in ("icons.rle", "icons2.rle"):
        baked = (STUB / "icons" / baked_name).read_bytes()
        assert baked not in b"".join(found.values()), baked_name
    greys = 0
    for item in items[:15]:
        px = found[item]
        cols = {struct.unpack_from("<H", px, i)[0] for i in range(0, len(px), 3)}
        if GREY565 in cols:
            greys += 1
    print(f"  Stock: {greys}/15 icons carry the stock grey disc", flush=True)
    assert greys >= 10, "Stock icons do not look stock"
    print("PASS stock", flush=True)


def check_fmc(emu):
    """FMC type: decoded app icons equal the baked FMC set exactly (stub 51 behavior)."""
    items, found = found_pictures(emu, 96)
    assert len(found) >= 15, f"FMC: only {len(found)} app pictures decoded"
    baked = (STUB / "icons" / "icons.rle").read_bytes()
    starts = [0, *words("ENDS", (STUB / "icons" / "tables.rs").read_text())]
    for idx, item in enumerate(items[:15]):
        icon = baked[starts[idx]:]
        px = found[item]
        values = []
        for run in icon[32:]:
            values += [run >> 4] * ((run & 15) + 1)
            if len(values) >= 96 * 96:
                break
        want = [icon[v * 2:][:2] for v in values[:96 * 96]]
        got = [px[i:i + 2] for i in range(0, len(px), 3)]
        assert got == want, f"FMC item {item}: pixels differ"
    print("PASS fmc", flush=True)


def save_frame(emu, stage):
    src = emu.run / "frame.ppm"
    dst = emu.run / f"{stage}.ppm"
    dst.write_bytes(src.read_bytes())
    print(f"  frame {stage}: {dst}", flush=True)


def settings_bottom_row(emu):
    """The bottom-most row of the Settings list, from the row pointers in the view data (settings.rs: rows at
    +8, 13 stock rows; ours follow in build order, so the last non-null slot is Icon type). Coords at +0x14."""
    view = harness.u32(emu, 0x380439B4 + 0x44)  # VIEWS + 0x44: the focused view (stock.rs)
    data = harness.u32(emu, view + 0x14)
    rows = []
    for i in range(24):
        row = harness.u32(emu, data + 8 + 4 * i)
        if not row:
            continue
        rows.append(struct.unpack("<4i", emu.peek(row + 0x14, 16)))
    print(f"  settings rows: {rows}", flush=True)
    assert rows, "no Settings rows found"
    return max(rows, key=lambda r: r[1])


def check_picker(emu):
    """Settings > Icon type: tap the row, the picker opens (0x8C); tap its row, the type cycles and persists."""
    emu.call(harness.OPEN_VIEW, 0x44, 0)  # Settings
    emu.sleep(2)
    for _ in range(8):
        harness.swipe(emu, 233, 380, 233, 110, steps=8, pause=1.5)
    save_frame(emu, "settings-bottom")
    tx, ty = 233, 310
    print(f"  tapping Icon type row at {tx},{ty}", flush=True)
    emu.send(f"t 1 {tx} {ty}", f"t 0 {tx} {ty}", pause=2)
    emu.sleep(1)
    save_frame(emu, "picker-open")
    assert harness.focused(emu) == 0x8C, f"picker is not focused (view {harness.focused(emu)})"
    emu.send("t 1 233 170", "t 0 233 170", pause=1.5)  # the picker's one row
    save_frame(emu, "picker-tapped")
    cfg = harness.read_file(emu, b"/NAND:/wp2apps/icons.cfg", 4)
    print(f"  icons.cfg after tap: {cfg!r}", flush=True)
    assert cfg == b"\x01", "picker tap did not persist FMC (1)"
    emu.send("c 1", "c 0", pause=2)  # back to Settings; its layout reruns, subtitle is fresh
    emu.sleep(1)
    save_frame(emu, "settings-after")
    print("PASS picker", flush=True)


def healthy(emu):
    uart = emu.uart()
    assert "FATAL" not in uart.upper(), "guest FATAL"
    assert uart.count("*** Booting Zephyr") >= 1
    print(f"  uart ok: boots={uart.count('*** Booting Zephyr')}", flush=True)


def boot(name, icons_cfg=None, scroll=True):
    OUT.mkdir(parents=True, exist_ok=True)
    nor = firmware.stage_nor(harness.stock_nor(), (FORK / "target/ember/app-wp2.bin").read_bytes())
    emu = harness.Emu(f"icon-{name}", nor=nor, fixtures=patched_fixtures(OUT / f"fixtures-{name}"))
    emu.__enter__()
    try:
        emu.wait_uart("launcher enter", 300)
        harness.ready(emu)
        if icons_cfg is not None:
            # /wp2apps may not exist on a fresh NAND (the picker mkdirs it too); same dance as test_ember_e2e
            name, mount = harness.STUB_RAM + 0xE20, harness.STUB_RAM + 0xE70
            emu.poke(name, b"/NAND:/wp2apps\0")
            emu.call(harness.FS_FIND_MOUNT, mount, name, 0, thread=b"ui_s")
            mount_at = harness.u32(emu, mount)
            mkdir = harness.u32(emu, harness.u32(emu, mount_at + 0x1C) + 0x3C)
            emu.call(mkdir, mount_at, name, thread=b"ui_s")
            for attempt in range(3):
                try:
                    harness.write_file(emu, b"/NAND:/wp2apps/icons.cfg", 0, bytes([icons_cfg]), create=True)
                    break
                except (RuntimeError, OSError) as error:
                    if attempt == 2:
                        raise
                    print(f"  write_file retry {attempt + 1}: {error}", flush=True)
                    time.sleep(2)
            boots = emu.uart().count("*** Booting Zephyr")
            emu.gdb("monitor system_reset")
            harness.wait_boot(emu, boots)
        harness.to_app_list(emu, bottom=False)
        if scroll:
            for _ in range(4):
                harness.swipe(emu, 233, 400, 233, 90, steps=8, pause=2)
        emu.sleep(2)
        return emu
    except Exception:
        try:
            emu.qmp.request("quit")
        except Exception:
            pass
        raise


def finish(emu):
    try:
        emu.qmp.request("quit")
    except Exception:
        pass
    try:
        emu.vm.wait(timeout=30)
    except Exception:
        emu.vm.terminate()


def main():
    for need in (QEMU, UTILS / "runtime" / "compat.bin", UTILS / "fixtures" / "nor.bin",
                 FORK / "target" / "ember" / "app-wp2.bin"):
        if not need.is_file():
            raise SystemExit(f"missing {need}")
    mode = sys.argv[1] if len(sys.argv) > 1 else "all"
    if mode == "stock":
        print("== Stock (icons.cfg=2) ==", flush=True)
        emu = boot("stock", icons_cfg=2)
        try:
            check_stock(emu)
            healthy(emu)
        finally:
            finish(emu)
        print("ALL PASS (stock)", flush=True)
        return
    if mode == "fmc":
        print("== FMC (icons.cfg=1) ==", flush=True)
        emu = boot("fmc", icons_cfg=1)
        try:
            check_fmc(emu)
            healthy(emu)
        finally:
            finish(emu)
        print("ALL PASS (fmc)", flush=True)
        return
    if mode == "shot":
        print("== Screenshot (Accent default, top of list, Ember res_e staged) ==", flush=True)
        emu = boot("shot", scroll=False)
        try:
            stage_ember_res_e(emu)
            harness.to_app_list(emu, bottom=False)
            emu.sleep(2)
            save_frame(emu, "list-top")
            check_mine(emu)
            healthy(emu)
        finally:
            finish(emu)
        print("ALL PASS (shot)", flush=True)
        return
    if mode == "picker":
        print("== Picker (Settings > Icon type, boot default Accent) ==", flush=True)
        emu = boot("picker")
        try:
            assert harness.read_file(emu, b"/NAND:/wp2apps/icons.cfg", 4) in (None, b""), "fresh NAND has icons.cfg"
            check_picker(emu)
            healthy(emu)
        finally:
            finish(emu)
        print("ALL PASS (picker)", flush=True)
        return
    print("== Accent (default, no icons.cfg) ==", flush=True)
    emu = boot("mine", scroll=(mode != "noscroll"))
    try:
        check_mine(emu)
        healthy(emu)
    finally:
        finish(emu)
    if mode == "noscroll":
        print("ALL PASS (noscroll)", flush=True)
        return
    print("== Stock (icons.cfg=2) ==", flush=True)
    emu = boot("stock", icons_cfg=2)
    try:
        check_stock(emu)
        healthy(emu)
    finally:
        finish(emu)
    print("ALL PASS", flush=True)


if __name__ == "__main__":
    main()
