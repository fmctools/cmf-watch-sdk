"""Self-contained helper for building and managing Menu Visibility UI (V.pkg, slot 0xF9) in cmf-watch-sdk."""

import argparse
import asyncio
from pathlib import Path
import subprocess
import sys

from wp2apps import blegatt, h4, install, link, package, paths

VIS_SLOT = 0xF9
STUB_MIN_VIS = 40
ROOT = paths.ROOT
VIS_UI_DIR = ROOT / "wp2-vis" / "vis-ui"
VIS_TARGET = ROOT / "target" / "vis-ui"
ELF_PATH = VIS_TARGET / "thumbv7em-none-eabi" / "release" / "vis-ui"
BIN_PATH = ROOT / "target" / "vis-ui.bin"
PKG_PATH = ROOT / "target" / "vis-ui.wp2app"


def build_vis_ui(version: int = 1) -> Path:
    (ROOT / "target").mkdir(parents=True, exist_ok=True)
    subprocess.run(["cargo", "build", "--release", "--target-dir", str(VIS_TARGET)], cwd=VIS_UI_DIR, check=True)
    subprocess.run(
        ["llvm-objcopy", "-O", "binary", "--set-section-flags", ".data=alloc,load,contents", ELF_PATH, BIN_PATH],
        check=True,
    )
    image = BIN_PATH.read_bytes()
    elf = ELF_PATH.read_bytes()
    entry = package.check_elf(image, elf)
    data = package.pack(
        image,
        name="vis-ui",
        version=version,
        kind=package.KIND_LOADER,
        entry=entry,
        relocs=package.relocations(elf),
    )
    PKG_PATH.write_bytes(data)
    return PKG_PATH


async def with_watch(args, action):
    transport = blegatt.gatt_over_ble(args.address) if args.hci_port is None else h4.gatt_over_h4(args.hci_port)
    async with transport as gatt:
        session = link.Session()
        await gatt.open(session.feed)
        try:
            await session.connect(gatt.write)
            return await action(session)
        finally:
            await gatt.close()


async def do_install(s, pkg_path: Path) -> None:
    st = await install.stub(s)
    if st.version < STUB_MIN_VIS:
        raise ValueError(f"watch runs stub {st.version}; Menu Visibility requires stub {STUB_MIN_VIS}+")
    data = pkg_path.read_bytes()
    pkg = package.parse(data)
    await install.upload(s, VIS_SLOT, data, st.data_opcode)
    info = await install.info(s, VIS_SLOT)
    print(f"installed {pkg.name} v{pkg.version} ({len(data)} bytes) -> slot {VIS_SLOT:#x}: {info}")


async def do_status(s) -> None:
    st = await install.stub(s)
    vis = await install.info(s, VIS_SLOT)
    print(f"stub={st.version} abi_minor={st.abi_minor} model={st.model} vis_slot={VIS_SLOT:#x} -> {vis}")


async def do_remove(s) -> None:
    await install.remove(s, VIS_SLOT)
    print(f"removed slot {VIS_SLOT:#x} (/NAND:/wp2vis/V.pkg)")


def main(argv=None) -> int:
    ap = argparse.ArgumentParser(prog="wp2vis", description="Menu Visibility UI builder and BLE/H4 installer")
    sub = ap.add_subparsers(dest="cmd", required=True)

    p_build = sub.add_parser("build", help="build target/vis-ui.wp2app")
    p_build.add_argument("--version", type=int, default=1)

    for name in ("install", "status", "remove"):
        p = sub.add_parser(name)
        tgt = p.add_mutually_exclusive_group(required=True)
        tgt.add_argument("--address", help="BLE device address (or scan with `wp2apps scan`)")
        tgt.add_argument("--hci-port", type=int, help="Netsim HCI port for emulator")
        if name == "install":
            p.add_argument("package", nargs="?", type=Path, default=PKG_PATH)

    args = ap.parse_args(argv)
    if args.cmd == "build":
        out = build_vis_ui(args.version)
        print(out)
        return 0
    if args.cmd == "install":
        asyncio.run(with_watch(args, lambda s: do_install(s, args.package)))
    elif args.cmd == "status":
        asyncio.run(with_watch(args, do_status))
    else:
        asyncio.run(with_watch(args, do_remove))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
