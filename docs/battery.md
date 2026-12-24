# Battery use: measuring a mode

`wp2apps battery --address UUID --log runs/battery-stock.csv` reads the cell's voltage (`AT GETBATLV`, read-only, median
of five, no key exchange, so no popup lights the screen), turns it into percent with the stock's own table and prints the
drain per hour since the file's first line. One file per mode, one reading at the start and one at the end: every
reading wakes the radio.

1. Charge to 100 %, take the watch off the charger and wait 30 minutes: the voltage settles after charging.
2. Bluetooth off on the phone for every mode (the watch takes one host), same wrist or same table, same brightness.
   macOS may keep the watch connected after a reading: switch the Mac's Bluetooth off and on again.
3. Modes, 8 hours or more each: a stock face; the same with a face app; both again with the always-on display on.
4. Start every mode from a full charge and stay above 60 %, where one percent is 7 to 12 mV. Between 20 and 50 % it is
   3 to 6 mV, within the noise of a short run.

Compare the modes with each other; the numbers are an estimate from the voltage, not the gauge's percent.
