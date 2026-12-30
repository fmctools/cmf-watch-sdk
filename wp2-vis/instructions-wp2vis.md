# wp2-vis — Menu Visibility for CMF Watch Pro 2

**Menu Visibility** lets you hide or show any of the 25 stock menu items directly on the watch from **Menu visibility** (`view 0xF1`) inside the stock app menu (`view 0x12`, in both **List** and **Grid** menu styles), persisting the hidden-item bitmask to `/NAND:/wp2vis/.stock-hidden`.

## How It Works

1. **Stub hooks (`fw/wp2-core`, `fw/wp2-stub`, `src/wp2apps/firmware.py`)**:
   - **List & Grid filtering (`fw/wp2-stub/src/applist.rs`)**: Hooks both List (`wp2_applist_layout`) and Grid (`wp2_applist_grid`) app-list layouts to read `/NAND:/wp2vis/.stock-hidden`, show **Custom Apps** (`0xF0`) and **Menu visibility** (`0xF1`, when `/NAND:/wp2vis/V.pkg` is present), hide toggled-off stock items (`LV_OBJ_FLAG_HIDDEN`), and compact visible items without gaps.
   - **View dispatch (`fw/wp2-stub/src/vis.rs`)**: Registers `VIS_VIEW_ID` (`0xF1`) in StubHeader v28 (`vis_proc`, stub 58) to load `/NAND:/wp2vis/V.pkg` into `ResFbHeap` with state in `VisRam` (`VIS_RAM = STUB_RAM + 0xFB8`).
   - **BLE slot (`fw/wp2-stub/src/ble.rs`)**: Serves `VIS_SLOT` (`0xF9`, `/NAND:/wp2vis/V.pkg`) over `INFO` / `BEGIN` / `DATA` / `END` / `DELETE` without touching `LOADER_SLOT` (`0xFF`) or app slots.
2. **Watch UI (`wp2-vis/vis-ui` → `target/vis-ui.wp2app`)**:
   - Relocatable `no_std` binary (`ui_main`) loaded from `/NAND:/wp2vis/V.pkg`.
   - Renders the 25 stock menu rows with pill switches; tapping any row updates `/NAND:/wp2vis/.stock-hidden` and `VisRam.stock_hidden_mask` immediately.
   - Right-swipe pops back to `view 0x12` natively.

## Prerequisites

Follow the repository environment setup in [README.md](../README.md) (`rustup` with `thumbv7em-none-eabi`, `llvm-objcopy` from LLVM / `rustup component add llvm-tools`, `uv`, and `../cmf-watch-utils` with `runtime/`, `fixtures/`, and `dumps/binaries/firmware/JX402_V1.0.0.73.bin` for firmware/emulator steps).

## Build & Install

### 1. Build the patched firmware and App Loader

```bash
scripts/build-fw fmc
# Or build an OTA firmware image:
scripts/build-fw fmc --ota
```

Prepare a patched NOR image for emulator runs:

```bash
uv run --locked wp2apps nor ../cmf-watch-utils/fixtures/nor.bin --app target/app-wp2.bin --output target/nor-wp2.bin
```

### 2. Build the Menu Visibility UI (`target/vis-ui.wp2app`)

```bash
uv run --locked python wp2-vis/wp2vis.py build
```

### 3. Install / Inspect / Remove over BLE or Emulator H4

Find your watch BLE address first (`uv run --locked wp2apps scan`), then upload `vis-ui.wp2app` to `VIS_SLOT` (`0xF9`):

```bash
# Real watch (only with explicit owner approval):
uv run --locked python wp2-vis/wp2vis.py install --address AA:BB:CC:DD:EE:FF
uv run --locked python wp2-vis/wp2vis.py status --address AA:BB:CC:DD:EE:FF
uv run --locked python wp2-vis/wp2vis.py remove --address AA:BB:CC:DD:EE:FF

# Or against QEMU + netsimd H4 port P:
uv run --locked python wp2-vis/wp2vis.py install --hci-port P
```

After `wp2vis.py remove`, the **Menu visibility** row disappears cleanly from `0x12` and only `Custom Apps` remains until reinstalled. Future updates to `vis-ui` only require `wp2vis.py install` (no firmware re-flash).

## Verification

### Unit tests

```bash
uv run --locked python -m unittest discover -s tests -v
(cd fw && cargo test -p wp2-core --target <host-triple>)
(cd wp2-vis/vis-ui && cargo test --target-dir ../../target/vis-ui --target <host-triple>)
```

### Emulator E2E verification

After building `target/nor-wp2.bin` and `target/vis-ui.wp2app`, run the headless QEMU verification script (opens `0x12`, launches **Menu visibility**, toggles `Exercise` + `Exercise Records`, verifies `mask == 0x3` before and after cold reboot, and asserts zero Zephyr fatal / MLLC errors):

```bash
uv run --locked python wp2-vis/verify_emu.py --save-images wp2-vis/images
```

| App list (`0x12`) before | Menu visibility (`0xF1`) | Toggled off | App list (`0x12`) after | After cold reboot |
|---|---|---|---|---|
| ![App list before](images/1_applist_before.png) | ![Visibility screen](images/2_visibility.png) | ![Visibility toggled](images/3_visibility_toggled.png) | ![App list after](images/4_applist_after.png) | ![App list after reboot](images/5_applist_after_reboot.png) |
