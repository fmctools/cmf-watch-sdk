"""Ember's icons of the stock apps (fw/icons, scripts/icon-bake) in the app list and in the Grid, and of the rows of
Settings: the picture hook puts them over the decoded ones. Needs target/ember/app-wp2.bin (scripts/build-fw
ember). Frames go to runs/icons/. The boot picks the FMC type (icons.cfg = 1, stub 60) so these checks stay the
stub 51 set's; the default Hugeicons set is checked by its baked palette in the host tests."""
import re
import struct
import unittest
from unittest import skipUnless

from tests import test_grid_e2e as grid
from tests.e2e import harness
from tests.test_demo_e2e import save_png
from wp2apps import firmware, paths

OUT = paths.ROOT / "runs" / "icons"
PICTURES = 0x380437D8  # fw/wp2-stub/src/stock.rs
STUB = paths.ROOT / "fw/wp2-stub/src"
KEPT, ROWS, OURS = 15, 13, 4  # apps, rows of Settings, our own rows below them (Double press, Activity, Hidden apps, Icon type)
WHITE = b"\x9e\xf7"  # stock.rs GLYPH
WEATHER = 554  # a deleted app: its icon stays the stock's


def words(name, text):
    found = re.search(rf"\b{name}: \[u\d+; \d+\] = \[([^\]]*)\]", text)[1]
    return [int(n) for n in re.findall(r"\d+", found)]


@skipUnless(harness.E2E, "set WP2_E2E=1 (needs the emulator and gdb)")
class EmberIconsTest(unittest.TestCase):
    def boot(self, name):
        OUT.mkdir(parents=True, exist_ok=True)
        nor = firmware.stage_nor(harness.stock_nor(), (paths.ROOT / "target/ember/app-wp2.bin").read_bytes())
        emu = self.enterContext(harness.Emu(f"ember-icons-{name}", nor=nor))
        emu.wait_uart("launcher enter", 400)
        harness.ready(emu)
        # the FMC type (stub 60): icons.cfg = 1, read at boot, so the checks below stay the stub 51 set's
        harness.write_file(emu, b"/NAND:/wp2apps/icons.cfg", 0, b"\x01", create=True)
        harness.reboot(emu, emu.port)
        emu.keep_awake()
        return emu

    def shot(self, emu, name):
        save_png(OUT / f"{name}.png", *harness.round_panel(*emu.frame()))

    def check(self, emu, side, part):
        """The icons `part` of ICONS are ours: an app's in the stock's circle, a Settings row's in its white."""
        items = words("ICONS", (STUB / "stock.rs").read_text())
        starts = [0, *words("ENDS", (STUB / "icons/tables.rs").read_text())]
        baked = (STUB / "icons/icons.rle").read_bytes()
        self.assertEqual((len(items), len(starts)), (KEPT + ROWS, KEPT + ROWS + OURS + 1))
        found, node = {}, harness.u32(emu, PICTURES)
        while node:
            w = struct.unpack("<16I", emu.peek(node, 64))
            if w[1] in (*items, WEATHER) and w[4:7] == (side, side, 3):
                found[w[1]] = emu.peek(w[8], side * side * 3)
            node = w[15]
        for item, at in list(zip(items, starts))[part]:
            icon, px = baked[at:], found[item]
            pixels = [(px[i:i + 2], px[i + 2]) for i in range(0, len(px), 3)]
            app, values = side == 96, []
            for run in icon[32 if app else 0:]:
                values += [run >> 4] * ((run & 15) + 1)
                if len(values) >= side * side:
                    break
            if app:
                self.assertEqual((pixels[0][1], pixels[side * side // 2 + side // 2][1]), (0, 255), f"{item}: the circle")
                self.assertEqual([c for c, _ in pixels], [icon[v * 2:][:2] for v in values], f"{item}: the colors")
            else:
                self.assertEqual([a for _, a in pixels], [v * 17 for v in values], f"{item}: the shape")
                self.assertEqual({c for c, _ in pixels}, {WHITE}, f"{item}: the color")
        if side == 40:
            return self.healthy(emu)
        light = {px for px in struct.iter_unpack("<HB", found[WEATHER]) if px[1] == 255}
        self.assertIn(0x2966, {c for c, _ in light}, "a deleted app's icon is the stock's grey")
        self.healthy(emu)

    def healthy(self, emu):
        uart = emu.uart()
        self.assertNotIn("FATAL", uart.upper())
        self.assertEqual(uart.count("*** Booting Zephyr"), 1, "guest rebooted")

    def test_list(self):
        emu = self.boot("list")
        harness.to_app_list(emu, bottom=False)
        self.shot(emu, "list-0")
        for i in range(1, 5):
            harness.swipe(emu, 233, 400, 233, 90, steps=8, pause=2)
            self.shot(emu, f"list-{i}")
        self.check(emu, 96, slice(KEPT))

    def test_grid(self):
        emu = self.boot("grid")
        grid.grid_view(emu)
        self.shot(emu, "grid-0")
        for i in range(1, 3):
            harness.swipe(emu, 233, 400, 233, 90, steps=8, pause=2)
            self.shot(emu, f"grid-{i}")
        self.check(emu, 96, slice(KEPT))

    def test_settings(self):
        emu = self.boot("settings")
        emu.call(harness.OPEN_VIEW, grid.SETTINGS_VIEW, 0)
        emu.sleep(2)
        self.shot(emu, "settings-0")
        for i in range(1, 7):
            harness.swipe(emu, 233, 380, 233, 110, steps=8, pause=1.5)
            self.shot(emu, f"settings-{i}")
        self.check(emu, 40, slice(KEPT, None))
        # our rows' pictures go with the view
        free = []
        for _ in range(OURS):
            emu.send("c 1", "c 0", pause=1.5)
            free.append(harness.settle(emu)[0])
            emu.call(harness.OPEN_VIEW, grid.SETTINGS_VIEW, 0)
            emu.sleep(2)
        self.assertEqual(free[1], free[2], "nothing leaks")


if __name__ == "__main__":
    unittest.main()
