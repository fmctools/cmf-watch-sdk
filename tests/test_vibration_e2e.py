"""Custom vibration (stub 54): "Custom" in the roller of the stock's Haptic. Its check button opens the loader's screen
(fw/wp2-loader/src/vibration.rs), where a field's roller plays a sample at each step and the back swipe closes it and saves
/NAND:/wp2apps/vib.cfg; then the stock's own vibrations have the strength and frequency (fw/wp2-stub/src/vibration.rs) and a
message the pattern, a Haptic level of Off stays silent and the setting is there after a reboot. Another choice in Haptic turns
it off. Needs target/app-wp2.bin and target/loader.wp2app (scripts/build-fw). Frames go to the run directory."""
import unittest
from unittest import skipUnless

from tests.e2e import harness
from tests.test_demo_e2e import save_png
from tests.test_inbox_e2e import TELEGRAM, message

SETTINGS, HAPTIC, LOADER = 0x44, 0x56, 0xF0
CFG = b"/NAND:/wp2apps/vib.cfg"
VIBRATION = harness.STUB_RAM + 0xC18  # flags, a choice per field
MOTOR_PLAY = 0x100FB331
LEVEL = 0x38007824  # property 0x24, docs/recon.md
ROW_Y = 181  # "Haptic" after five swipes
CHECK_Y = 410  # Haptic's button
STRENGTH, FREQUENCY = 176, 298  # the first rows of our screen
STANDARD, WEAK, CUSTOM = 1, 2, 3  # the roller's rows
HAPTIC_ROW = 0x38019A8C


@skipUnless(harness.E2E, "set WP2_E2E=1 (needs the emulator, netsimd and gdb)")
class VibrationTest(unittest.TestCase):
    def test_custom_vibration(self):
        with harness.installed(["loader"], name="vibration") as (emu, port):
            harness.ready(emu)
            shot = lambda n: save_png(emu.run / f"{n}.png", *emu.frame())
            tap = lambda y, pause=2: emu.send(f"t 1 233 {y}", f"t 0 233 {y}", pause=pause)
            back = lambda: harness.swipe(emu, 120, 233, 400, 233, steps=4)

            def played(act):
                """The motor's (permille, Hz) of each pulse `act` brought."""
                before = len(emu.motor())
                act()
                emu.sleep(1)
                return [(duty, hz) for _, duty, hz in emu.motor()[before:] if duty]

            def settings():
                emu.call(harness.OPEN_VIEW, SETTINGS, 0)
                emu.sleep(2)
                for _ in range(5):
                    harness.swipe(emu, 233, 380, 233, 200, pause=1.5)

            stock = lambda strength: played(lambda: emu.call(MOTOR_PLAY, 0, strength, 0))
            self.assertEqual(emu.peek(VIBRATION, 5), bytes([0, 9, 0, 2, 19]), "no file: the default")
            self.assertEqual(stock(250), [(980, 30)])

            def turn(row):
                """Haptic's roller to `row` by the crown: every pulse on the way, with the crown's own ticks of 6 ms."""
                def lines():
                    for _ in range(60):  # some events each, 6 of one direction are a step
                        at = harness.u32(emu, HAPTIC_ROW)
                        if at == row:
                            return
                        emu.send(f"r {-80 if at < row else 80}", pause=0)
                    self.fail(f"the crown did not reach row {row}")
                return played(lines)

            settings()
            shot("a1-settings")
            tap(ROW_Y)
            self.assertEqual(harness.focused(emu), HAPTIC)
            shot("a2-haptic")
            pulses = turn(WEAK)
            self.assertEqual(pulses[-1], (345, 30), pulses)
            pulses = turn(CUSTOM)
            self.assertEqual([hz for _, hz in pulses[-2:]], [31, 31], pulses)
            shot("a3-custom")
            self.assertEqual(emu.peek(VIBRATION, 1), b"\0", "a turn alone chose it")
            tap(CHECK_Y)
            self.assertEqual(harness.focused(emu), LOADER)
            self.assertEqual(harness.read_file(emu, CFG, 6), bytes([1, 1, 9, 0, 2, 19]))
            shot("a3-page")
            tap(STRENGTH)
            shot("a4-roller")
            pulses = played(lambda: emu.send(*["r -80"] * 14, pause=2))
            shot("a5-turned")
            choice = emu.peek(VIBRATION + 1, 1)[0]
            self.assertGreater(choice, 9, "the crown did not turn the roller")
            self.assertTrue(pulses and abs(pulses[-1][0] - 50 * (choice + 1)) <= 5, (choice, pulses))
            back()
            self.assertEqual(harness.focused(emu), LOADER, "back left the screen, not the roller")
            self.assertEqual(harness.read_file(emu, CFG, 6), bytes([1, 1, choice, 0, 2, 19]))
            shot("a6-back")

            tap(FREQUENCY)
            harness.swipe(emu, 233, 330, 233, 200)
            shot("a7-frequency")
            freq = emu.peek(VIBRATION + 2, 1)[0]
            self.assertGreater(freq, 0, "the finger did not turn the roller")
            back()
            for _ in range(3):
                harness.swipe(emu, 233, 380, 233, 200, pause=1.5)
            shot("a8-end")
            back()
            self.assertEqual(harness.focused(emu), HAPTIC)
            shot("a9-haptic-on")
            back()
            self.assertEqual(harness.focused(emu), SETTINGS)
            shot("b1-settings-on")

            want = [31, 62, 125, 250, 500, 1000, 4000, 16000][freq]
            (duty, hz), = stock(250)
            self.assertTrue(abs(duty - 50 * (choice + 1)) <= 5 and abs(hz - want) <= 1, (duty, hz, want))
            self.assertEqual(stock(0), [], "the Haptic level Off")
            emu.send("c 1", "c 0", pause=2)  # Settings -> clock
            buzz = message(emu, TELEGRAM, "Custom", "two pulses of 100 ms")
            self.assertTrue(len(buzz) == 2 and all(abs(ms - 100) <= 10 for ms in buzz), buzz)
            harness.reboot(emu, port)
            self.assertEqual(emu.peek(VIBRATION, 5), bytes([1, choice, freq, 2, 19]))

            harness.ready(emu)
            for view in (SETTINGS, HAPTIC):
                emu.call(harness.OPEN_VIEW, view, 0)
                emu.sleep(2)
            turn(STANDARD)
            tap(CHECK_Y)
            self.assertEqual(harness.focused(emu), SETTINGS)
            self.assertEqual(harness.u32(emu, LEVEL), 1)
            self.assertEqual(harness.read_file(emu, CFG, 6), bytes([1, 0, choice, freq, 2, 19]))
            self.assertEqual(stock(250), [(980, 30)])
            self.assertNotIn("FATAL", emu.uart().upper())


if __name__ == "__main__":
    unittest.main()
