import unittest

from wp2apps.cli import CELL_MV, battery_percent


class BatteryPercentTest(unittest.TestCase):
    def test_percent(self):
        for i, mv in enumerate(CELL_MV):
            self.assertAlmostEqual(battery_percent(mv), i * 10)
        self.assertEqual((battery_percent(3000), battery_percent(4400)), (0, 100))
        self.assertAlmostEqual(battery_percent((CELL_MV[4] + CELL_MV[5]) / 2), 45)
