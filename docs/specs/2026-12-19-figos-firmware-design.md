# figOS firmware: figOS as the whole UI on the stock core

2026-12-19. Repos: `cmf-watch-sdk` (stub, platform layer, build), figOS upstream as a pinned dependency.

## Intent

The owner wants [figOS](https://github.com/lcoutodemos/figOS) (built from the fork [fmctools/figOS](https://github.com/fmctools/figOS), branch `wp2`, where the watch's patches live; Apache-2.0, a Wear OS-like shell for round
ESP32-S3 watches) as an alternative firmware for the Watch Pro 2: the watch boots into figOS's face, launcher,
tiles, quick settings and Settings; nothing of the stock UI shows. It is a firmware folder next to FMC and Cinder,
`firmwares/figos/`, installed and removed through the stock OTA like them. About shows `1.0.0.73-figos`.

## Goals (first version)

1. **Boot into figOS.** After the stock boot the figOS shell owns the panel, touch, crown and buttons. The stock
   face, launcher, app list and control centre never open.
2. **The figOS shell and its offline apps**: face, launcher, notifications list, tiles, quick settings, Settings,
   Timer/Stopwatch, Pomodoro, Level, Tilt maze, Notes, Lamp, Orbit. Weather comes later over the phone (goal 5).
3. **The stock core keeps running underneath**: BLE, pairing, time sync, ANCS, sensors, power, OTA.
4. **Back to stock always works**: the stock OTA path is untouched (AGENTS.md rule 3); a missing or broken figOS
   image boots the stock UI.
5. Later stages: notifications from ANCS into figOS's list, the phone (our companion) in place of Wi-Fi for
   figOS Link and weather, `.wasm` apps installed over BLE.

## Non-goals

- Replacing Zephyr, the BLE stack or the drivers (see "Why not a firmware from scratch").
- Wi-Fi, the captive portal, Improv, USB install: the watch has no Wi-Fi and no USB data.
- Audio output, mics, RGB LEDs: figOS features for boards we do not have. The watch has a vibration motor figOS
  boards lack; figOS gets a haptics call.
- Watch 3 Pro (later, its own addresses).
- Upstreaming to figOS. We keep our changes small and in our tree; upstream may take the platform hooks later.

## Why not a firmware from scratch

The core is Zephyr on an Actions ATS3089C with no public documentation: display, touch, NAND, PMIC, sensors and the
BLE controller would all have to be reverse engineered and rewritten, and the stock OTA path is what makes a bad
build recoverable. Every firmware in this repository (FMC, Cinder) keeps the stock core; figOS does too.

## Measured (2026-12-19)

- **Code.** figOS's own host-build source list, cross-compiled with `arm-none-eabi-gcc -Os` for Cortex-M33
  (unlinked, an upper bound): OS 556 KB `.text`, ~10 KB `.bss`; the 11 apps 287 KB (15-40 KB each). About 90 KB of
  the OS is Wi-Fi, figOS Link crypto, QR and WASM, dropped in the first version. Only `lk_crypto.c` (`getrandom`) and
  `portal_http.c` failed to build, both out of scope. figOS builds on a host already (`tools/host`, `HOST=1`), so it
  is not tied to ESP-IDF beyond a platform layer.
- **Fonts.** 1.6 MB of TTF (rasterised at run time); without Mona Sans / Monaspace ~0.6 MB.
- **Memory.** Stock in the emulator, `ResFbHeap` (6.46 MiB): on the face, idle, 2.07 MiB used (two RGB565 frames of
  424 KiB, 8×81 KiB, 193 KiB, small blocks), **4.39 MiB free in one block**. After a walk through the stock UI the
  free space stays at 1.53 MiB: the stock view cache keeps ~2.9 MiB. With figOS owning the UI the stock views never
  open, so the 4.4 MiB stays available.
- **figOS's own appetite** as shipped: two RGB888 frames 1.3 MB, transition snapshots ~1.1 MB, fonts. Too much as is;
  the platform layer below brings it to ~1.5-2 MB.

## Approach

```text
stock app.bin (Zephyr, BLE, drivers, view manager, OTA)
  └─ stub (firmwares/figos/wp2-stub, Rust, NOR)        boot hook: open the figOS view instead of the face
       └─ figOS image (/NAND:/wp2apps/figos.img, C)    loaded into ResFbHeap, runs in its own thread
            ├─ figOS upstream sources, pinned          components/figos/{core,ui,sys} + apps/*
            └─ platform layer (firmwares/figos/platform, C)  fig_* calls → the stub/loader services
```

- **Image on NAND, not NOR.** NOR has ~964 KiB after `app.bin` for the whole stub; figOS code and fonts would not
  fit. The stub already loads the loader from NAND into `ResFbHeap` and runs it there (executable under the default
  MPU map, `docs/recon.md`); figOS is the same mechanism with a bigger image (~0.6 MB code, fonts as separate files
  read on demand). A bonus: figOS updates over BLE without an OTA.
- **The loader's services are reused**, not the loader menu: its thread model, input queue, `present` / damage
  flush, `get_time`, `get_battery`, `screen_on`, motor, storage, the memory service (`docs/abi-1.4.md`). The stub
  starts figOS in a full-screen view at boot the way it starts an app from a Cinder row (`StubRam.launch`).
- **Platform layer** (`firmwares/figos/platform/`, our code, MIT): implements what `tools/host/src/board_host.c`
  and `rtos.c` implement for the simulator, against the watch:
  - display: figOS draws RGB565 straight into the stock frame buffer, one frame instead of two RGB888, and flushes
    its damage rectangles (figOS already draws only what changed);
  - input: touch, crown (figOS's rotary), the button, back;
  - time, battery, charging, screen on/off and wake from the stock;
  - storage: figOS `store`/`settings` on `/NAND:/figos/`;
  - motion (`fig_imu`) from the stock accelerometer (`docs/abi-1.4.md`, "Motion"); haptics from the motor;
  - FreeRTOS calls figOS uses (tasks, semaphores, ticks) on Zephyr through the stock's `os_*` wrappers;
  - `heap_caps_*` on the memory service; snapshots for transitions only when the heap has room.
- **figOS upstream** is a pinned git submodule (`third_party/figOS`), built with its own source list. Changes to
  its files are kept to `#if` hooks where the platform layer cannot do it from outside; each is listed in the
  firmware's README with the reason. Its LICENSE and NOTICE ship with the image.
- **Fallback.** No image, a bad header or a failed allocation → the stub leaves the boot alone and the stock UI
  comes up. A crash in figOS → reboot → after two failed boots in a row the stub skips figOS once (a counter in
  `StubRam`, as the watch face guard does).

## Stage 1 answers (docs/recon.md, "figOS firmware, stage 1")

1. **Taking the screen: figOS is view 16.** The firmware's view table serves the clock's id with the stub's proc.
   Every stock way back to the face (7 callers of the clock enter, the "Paired" popup, the button reset,
   late-resume) then lands in figOS; the boot ends there too. Without a usable figOS image the stub hands view 16
   to the stock clock presenter (`0x1006E3F5`), so the watch still has a face.
2. **Stock gestures**: the button and the right swipe go to figOS as keys it handles (the loader's `map_key`
   already does it for a running app). Pull-downs (control centre, notifications) are blocked by holding the
   stock gesture lock (`0x1018EE14`) while figOS owns the screen, and their views plus the widget cards
   (1, 22, 208-211) are refused in the view table so the view cache never builds them (~3.2 MiB).
   Stock msgboxes (incoming call, charging, alarms, OTA) still pop over figOS and close back to it: kept for the
   first version.
3. **Frame rate**: figOS draws into the direct display's two RGB565 frames (`api.display()`): 55-56 fps full
   frames in the emulator. Since stage 4 it draws into view 16's surface: 19-20 full frames a second in the emulator (it counts 8 ns an
   instruction, memory is free), from 12 with newlib-nano at -Os (docs/recon.md, "figOS firmware, stage 4").
   Hardware fps comes with the first watch test.

## Open questions

1. **Refusing the view-cache neighbours** at PRELOAD: does the cache retry, log, or give up quietly.
2. **The fallback presenter**: calling the stock clock's presenter from the stub's proc when figOS is missing.
3. **Uninvited stock views** beyond the ones seen: low battery, Find my phone, alarms; which to redirect into figOS
   later.
4. **Fonts** (stage 4): on NOR after `app.bin` (`firmware.toml` `blob`, read in place, docs/recon.md "figOS firmware,
   stage 4"); 21 of 38 instances plus Monaspace fit in the partition's tail, the rest are aliases
   (`platform/Makefile` `FONT_ALIASES`). Every instance back would need the res partitions or reading on demand.
5. **Toolchain.** C for Cortex-M33 in the build and in CI (`gcc-arm-embedded` from nix), linked as a
   position-dependent image at a heap address the stub chooses, or position-independent.

## Stages

Each stage ends with an e2e test on the emulator; nothing is written to a watch until the owner says so
(AGENTS.md rule 1).

1. **Recon** (done 2026-12-19, "Stage 1 answers" above).
2. **figOS builds for the watch** (done 2026-12-19): `third_party/figOS` pinned at `b82f042`;
   `firmwares/figos/shell` is the image: figOS built as its simulator builds it (`HOST=1`, its source list) plus
   `platform/` (FreeRTOS tasks as coroutines on the app thread, newlib's heap on the memory-service arena, the
   direct display, loader events as touch/crown/button), behind a loader app entry (`src/main.rs`).
   `scripts/build-figos` → `target/figos.bin`: 362 KiB code, 1.78 MiB read-only data (fonts), 23 KB data, 2.24 MB
   in all, 6247 `R_ARM_ABS32` relocations (C with `-mword-relocations`; newlib's libm linked ahead of
   `compiler_builtins`, whose math uses movw/movt). The stock's PendSV saves s16-s31 for any thread that used the
   FPU and nothing writes `PSPLIM`, so float code and stacks in the heap are safe on the app thread. Not run yet: the
   scheduler and the frame path are first exercised in stage 3 (their asm cannot run on the host).
3. **First screen** (done 2026-12-19): figOS's face (with its tour) is the first screen after boot in the emulator;
   the crown pages to the notification list, a swipe returns; one boot, no fault. Pieces: `SHELL_SLOT` `0xFC`
   (`/NAND:/wp2apps/S.pkg`, `KIND_SHELL`, up to 4 MiB; `wp2-core`, the stub's BEGIN, `wp2apps.package`), the loader
   starts it for `StubRam.launch = LAUNCH_SHELL` (`0x7F`) without a menu row; `firmwares/figos/wp2-stub` serves
   view 16 (sets `LAUNCH_SHELL` at PRELOAD, holds the gesture lock while focused) and refuses views 1, 22, 208-211
   through StubHeader version 7 (`face_proc`, `refuse_proc`, `refused`), which the patcher writes into the copied view
   table; the shell hides the status bar and owns the button. Found on the way (docs/recon.md, "figOS firmware,
   stage 3"): the stock printks from PendSV for a thread that ran > 10 ms, which panics, so the figOS firmware patches
   it out (`quiet_hog`); figOS needs about 2.5 MiB of arena (two RGB888 frames, the text cache, a snapshot), so 22 of
   38 fonts are linked as aliases of the 10 instances kept plus Monaspace (`platform/Makefile` `FONT_ALIASES`): the
   image is 1.17 MB, the arena 2.5-3.5 MiB, 1.05 MiB of ResFbHeap stays free for the stock. Not yet: the fallback
   when `S.pkg` or the loader is missing (the boot stays on the splash), fps.
4. **The shell**: the shell draws into view 16's surface instead of the loader's frames (docs/recon.md, "figOS
   firmware, stage 4"): arena 3.4 MiB, crown and touch through a sourceless hit image; the fonts moved to NOR (S.pkg
   621 KB, 1.47 MiB of ResFbHeap free with figOS running). Next: launcher, tiles, quick settings, Settings, the offline apps; fps and heap measured on a walk.
5. **Firmware**: `firmwares/figos/` with `firmware.toml`, `make fw FIRMWARE=figos`, the fallback e2e (no image,
   crash loop), the release as a draft like Cinder (its own FMC record of kind `custom`).
6. **Later**: ANCS notifications into figOS, the phone bridge for figOS Link and weather, `.wasm` apps over BLE.
