# Stock health metrics: how the watch gets heart rate, stress, SpO2, sleep and activity

Firmware JX402 `1.0.0.73`, the `app.bin` of `docs/recon.md` (base `0x10000000`), read with capstone on 2026-12-22.
Confidence as there: **high** = code plus a second source, **medium** = code only, **low** = inferred from strings.
Nothing here was checked on a watch. Health values are personal data: never log, commit or report a real one.

"User block" is the struct at `0x380077F8`. The live heart-rate path (property 2, callback, owner) is in
`docs/recon.md`, "Heart rate".

## Background measurements

| Metric | Period | Enable | Task | Setting |
|---|---|---|---|---|
| Heart rate | 5 min (300,000 ms) | `0x100E6078` `heart_period_enable` | tick `0x100E61BC` | user block `+0x38` |
| SpO2 | 30 min (`0x1B7740` ms) | `0x100E6E48` `spo2_period_enable` | `0x100E71DC` | user block `+0x39` |
| Stress | 30 min (`0x1B7740` ms) | `0x100E82B0` `stress_period_enable` | `0x100E834C` `_stressTask_proess`, test through property `0x82` | user block `+0x64` |

A phone writes the settings (handler `0x100D514C`: type 1 heart rate, 2 SpO2, 4 stress; then 0 or 1).

All medium. The heart-rate task takes a wake lock and ticks once a second. Off the wrist for about 10 ticks: it gives up.
It waits up to 60 ticks for a reading, up to 120 when another algorithm holds the sensor, and every tenth measurement
runs longer (about a minute).

## Day records

| Record | ux2sys | Contents |
|---|---|---|
| Heart rate `0x3800BA30` | `0x0D` | 288 five-minute cells; `+0x120` per hour, 4 B (two max/min pairs); `+0x180` day max, `+0x181` day min, **`+0x183` last bpm** |
| Stress `0x3800BC14` | `0x80` | `+0x31 + 2h` hour max, `+0x32 + 2h` hour min; **`+0x68` last value** (u32, read by the stock view at `0x101B30EA`), `+0x6C`/`+0x6D` day max/min; half-hour averages from `+1`; sum, count, readings per level |
| SpO2 `0x3800B9C0` | `0x17` | 48 half-hour cells from `+0`; `+0x30 + 2h` hour max, `+0x31 + 2h` hour min; `+0x60`/`+0x61` day max/min, `+0x64` time, `+0x68` last value, `+0x6C` u16 half-hour cells so far |
| Sleep | `0x16` | `+0x5E` valid, `+0x64` start, `+0x68` end, stages of 8 B from `+0x6C`, count u16 `+0x1FC` |
| Activity | `0x15` | steps `+0`, exercise minutes `+0x198`, kcal `+0x1A4`, metres `+0x1A8`, u8 stand hours `+0x1B0`; 16 B an hour from `+0x18`: steps, kcal, metres (u32 each), u8 exercise minutes, u8 stand |
| Goals | `0x33` | steps `+0` (0 reads as 10,000), metres `+4`, kcal `+8`, exercise minutes `+0xC` (0 reads as 30), u8 stand hours `+0x18` |

The stock's activity screen (`0x79`, paint `0x10081AA4`) draws three rings from these two records, from the outside in:
calories, exercise, stand, each today over its goal and full at 100 %. The stand screen (`0x100827E4`) writes
`+0x1B0` over the goal and charts each hour's u8. All medium. How the motion library decides that an hour counts as
stood was not traced.

SpO2: the background callback `0x100E70F8` writes only the half-hour cell and the count; the hours, the day and
`+0x68` come from the on-demand one (`0x100E35BA`). So the newest value is the newest cell, not `+0x68`.

`+0x183` is written by both the live callback (`0x100E2EE8`) and the background one (`0x100E62F4`). The live reading
`0x3804B310` is not known to be written by a background measurement, so "last heart rate" must come from `+0x183`.
Medium; figOS reads the records this way in `boards/wp2/board.c`, `board_health`.

## Heart rate

The driver's step `0x101048A0` gives every sample to `0x1019F4A8` and takes the bpm from `0x101A0AC8` once a frame. Both
work by a **mode**, u8 `0x2FFAB1F3`, read at every frame (`0x101050DC`). Its only writer is `0x10105150`, called at a stock
sport's start and end (`0x100C9462`) with the mode from a table of 36 sports (`0x102209E5`, {type, mode}). Everything else
measures in mode 0, rest: an app, the stock Heart Rate, the background checks and the sports missing from the table.

What rest does (code, and `scripts/recon/bpm_check.py`: the step in Unicorn on a synthetic pulse, 25 samples a second):

- A reading of 160 to 169 loses 6 or more; from 170 it becomes `40 + bpm / 2` and a random part: a steady 160 shows 154,
  170 to 190 show 125 to 139.
- An arm that swings once a second and leaks into the pulse signal holds it at 86 with a true pulse of 150; mode 8 follows
  the pulse, on a clean signal's schedule.
- The first reading of a slow pulse takes over 10 s, in mode 8 from 5 to 10.
- `0x10104A74` drops a reading that is over 20 bpm off the last one, up to twice in a row, and 5 more follow it unseen.

The fix (stub 59, `heart.rs`: the driver's call at `0x101050E4`; `wp2_core::heart::mode`): while someone holds the
heart rate (`HR_OWNER` not 0), mode 0 becomes 8, what the stock gives its sport 4; without an owner it goes back. The
background checks and the sports with a mode of their own stay as they are. Mode 8 had the lowest error of the stock's
sport modes over 24 synthetic motions; it ends at about 178. Not yet on a watch. e2e: `tests/test_heart_mode_e2e.py`.

Not fixed by any mode: a rise of 60 bpm in 20 s is followed 10 to 20 s late, and an arm at 1.7 Hz (102 a minute) leaking as
strongly as the pulse itself is taken for the pulse as long as it moves. How strong the leak is on a wrist is not known.
(Steady 50 and 60 read double in every mode on the synthetic wave with its second hump; a real wave may differ.)

## Stress

**The score is not a pure heart-rate-variability measure.** It starts at 45 and adds six terms; three to five of them
describe yesterday's habits, not the body now. The formula is **high**: `scripts/recon/stress_check.py` runs the stock
routine `0x100ECE54` in Unicorn against a model of the table below (2,000 synthetic cases, 0 differ).

### Path

1. The VC9202 optical driver (near `0x101048C0`, algorithm `0x101A759C`) gives intervals between beats (RRI), in steps
   of 40 ms plus noise (see "Beat intervals"). It also computes an SDNN and a stress value of its own, but those only
   go to the log (`[HRV_RRI RRI-SDNN-STRESS=…]`).
2. `hr_hrv_handler` `0x101973B0` passes each RRI on while a test runs (`0x100ED61C`), into a ring of the last **16** at
   `0x3801D2F8` (`+0x20` write index, `+0x21` count).
3. The step `0x100ECE54` runs at most once a second. It takes the deviation of the acceleration's magnitude over the
   last 32 samples (at least 25); under 0.08 g the wrist is still. After 3 still steps each step gives one sample;
   movement multiplies that counter by 0.6.
4. **12 samples**: the lowest and highest are dropped, the other 10 averaged and kept within **20…85**. So a test takes
   about 14 s of a still wrist once beats arrive; 60 steps without a result end it.
5. Callback `0x100EDC8C`: type 1 = a value (stored by `0x100ED970`), 2 = timed out, 3 = not on the wrist.

### Formula

`45 + HRV + sleep + steps + pulse + sport + strength`, each term truncated to a whole number:

| Term | Input | Value |
|---|---|---|
| HRV | SDNN (ms) of the ring's RRI within 240…1500 ms | ≤ 60: `10 − SDNN/6`; ≤ 120: `6 − SDNN/10`; above: `2 − SDNN/15`; kept within −15…15; 0 with 3 beats or fewer |
| Sleep | whole hours | `(norm − h) × 4` within −6…10, by age below; under the least hours +10, more than 3 h over them −6 |
| Steps | day's steps | `8 − steps / (cap / 16)`, over the cap −8; cap 8000 to age 55, 6000 to 65, 4000 to 75, 2000 to 85 |
| Pulse | bpm, **source not found** (below) | ≤ 60: −10; 61…100: `bpm / 10 − 6`; above 100: +10; 0 when the wrist isn't still |
| Sport | minutes of sport time | `−(min / 20)`, over 120 min −6 |
| Strength | `strength_time` (unit not checked) | ≤ 30: +2, ≤ 45: +1, ≤ 60: 0, ≤ 75: −1, above: −2 |

| Age | 11–15 | 16–25 | 26–45 | 46–55 | 56–65 | 66–75 | 76–85 | 86+ |
|---|---|---|---|---|---|---|---|---|
| Sleep norm (h) | 8.5 | 8 | 7.5 | 8 | 8.5 | 9.5 | 10.5 | 11.5 |
| Least hours | 7 | 6 | 6 | 6 | 7 | 8 | 9 | 10 |

Age 10 or less: only `45 + HRV`. Age 86 or more: no sport or strength term.

Example, age 30, the same heart (SDNN 50 ms, pulse 65), no sport: 7 h of sleep and 8,000 steps give **42**; 5 h and
2,000 steps give **62**.

Levels (`0x100EDB1C`, medium): up to 29, 30–59, 60–79, 80 and more.

### Where the inputs come from

`0x100ED768` hands them over when the algorithm starts and at every test. The midnight rollover `0x100C84A0`
(`sensor_data_overday_deal`) fills them from the day that just ended, before clearing it. Medium.

| Input | Field in the user block | Filled from |
|---|---|---|
| Sleep | u8 `+0x47AC`, and `+0x47AD` (the day before) when it is 0 | `+0x36F8` / 3600 |
| Steps | u16 `+0x47AE` | `+0x34E4` |
| Pulse | u8 `+0x47B0` | **no writer found** |
| Sport | u8 `+0x47B1` | `+0x3684` (`motion_data.sport_time`) / 60 |
| Strength | u8 `+0x47B2` | `+0x367C` (`algo_set_activity_strengthtime`) |
| Age | u8 `+0x104` | the user's profile |

If the pulse field really is never written it stays 0 and the term is a constant −10 on a still wrist: the example
above becomes 32 and 52. A copy of the whole struct could still fill it; to settle it, read `+0x47B0` on a watch.

### Stock bugs

- A raw score of 0 counts as "no result"; a negative one wraps (u16, then u8) and comes out as a high score. It needs
  every term near its minimum, so it is rare.
- Age 86 and over: 1 to 1,000 steps always give +8 (a negative number divided as unsigned).

## Beat intervals

The stock's RRI cannot give heart rate variability. The detector `0x101A759C` counts whole samples at 25 a second (40 ms
each) from 11 to 33, so 440 to 1320 ms: below about 45 bpm it finds no beats. Then it adds `raw sample % 40` (constant at
`0x101A77F0`), which looks like precision and is noise. `scripts/recon/rri_check.py` runs that code in Unicorn on a
synthetic pulse; RMSSD in ms:

| bpm | true | stock | from the raw samples |
|---|---|---|---|
| 42 | 20.5 | none (no beats) | 21.4 |
| 50 | 20.6 | 39.0 | 21.8 |
| 60 | 20.5 | 40.8 | 21.4 |
| 75 | 20.5 | 37.4 | 21.6 |
| 60 | 0 | 40.4 | 6.6 |
| 60 | 54.8 | 68.2 | 55.2 |

So "Continuous tracking" (stub 62, header 29, field `ppg`; Ember and Cinder on the Watch Pro 2) keeps the raw samples and
the accelerometer, and the host finds the beats: the steepest rise of each pulse, placed between the samples by a parabola
(`src/wp2apps/rri.py`).

Path, all on `sensor_service` (stack 0x1B9C): message loop `0x10196A45` → `0x1004D4B8` → `0x101050DC` → `0x10104B8C` →
the driver's step `0x101048A0` (last bpm, frame with u32 samples from `+0x1C`, their count, accelerometer x, y, z from
`+4` and 0x140 apart, mode on the stack) → the detector → `0x101973B0`. The hook (`fw/wp2-stub/src/ppg.rs`) replaces both
`bl 0x101048A0` (`0x10104C2E`, `0x10104D96`), writes the frame down and calls the stock's step.

- The switch, off by default: a row in Settings (`settings.rs`) or a host's hold and release, kept in
  `/NAND:/wp2apps/track.cfg` (one byte, 1 = on). Off, nothing is recorded, workouts included, and there is no block in RAM.
- On, the sensor stays on: one more user of the heart rate, `0x101964C8(5, 0)`, and `0x10196510(5, 0)` to let go (counts: i8
  `0x38048D16 + algorithm`). `check_hb_is_exceptional` (`0x100CB470`, once a minute) drops every user when its counter
  `0x3801A5D4` gets to 5; each recorded frame puts it back to 0. Off the wrist (`0x3804B30C` = 0) no frame is recorded, so
  the stock turns the sensor off after 5 minutes. An entry in the period tasks (`docs/recon.md`) looks once a minute whether
  the watch is worn and nobody has the sensor, and asks again; after a reboot the sensor comes on the same way.
- With it, from stub 64, come the three checks of "Background measurements" (`ppg.rs`, `checks`): registered as the stock does it
  (`0x101B9F36(process, priv, ms)`) without touching the phone's settings, so off is as before; one that a phone has on is left
  alone. Stress and the heart rate measure beside the recorder. SpO2 waits, 2 minutes at most, while the heart rate is on (mode 0 in
  `0x38002364`): the look once a minute lets the sensor go for it and asks again after it, so up to about 3 minutes of every 30
  are missing in the recording. High in the emulator, not measured on a watch.
- The files, in `/NAND2:/wp2apps/` (`/NAND:` without the volume): `ppg.rec` grows, 8 KB at a time. At 6 MB (1.5 MB on
  `/NAND:`), or when a host cuts it, it becomes `ppg.out`, in place of an older one: so 12 MB at most, and the newest data
  always has room.
- The format (`wp2_core::ppg`): a session is `"PPG2", u32 ms, u32 UTC`, then its frames `u32 ms, u8 mode, u8 n, u8 the
  stock's bpm, u8 kind` and by the kind
  - 0, while a workout or an app has the sensor (`HR_OWNER`): `n × {u16 pulse, i16 x, y, z}`, 208 B a second, 750 KB an hour;
  - 1, at rest: `{u16 motion, i16 mean x, y, z}`, the first pulse u16, then `n − 1` steps i8. As exact for the pulse, 42 B a
    second, 3.6 MB a day, so the room is for three days. Motion: the accelerometer's way from sample to sample, summed;
  - 2, the same with `n × u16 pulse`, 66 B, where a step does not fit an i8.

  A pause of the sensor over 10 s starts a new session.
- Host: INFO with `[0xF9, op]`: 0 status, 1 hold (on), 2 release (off), 3 clear (deletes `ppg.out`), 4 cut (nothing while there is a
  `ppg.out`); the reply is status, flags (1 = on, 2 = the last write failed, the high half the op), u32 bytes of `ppg.out`, u32 bytes after
  it, u32 the watch's UTC now. That is the RTC less the zone at `0x2FFB449C` (i8 hours, minutes), which reads +24 hours when
  nobody set it, so a host takes the difference from its own clock off the times (`clock_error`; the app does it by itself). `[0xF9, offset u32]` reads `ppg.out`; the reply is status, the offset again and up to 124 B (`proto::PpgOp`).
  From stub 63 `[0xF9, offset u32, count u8]` gets up to `count` (32 at most) such replies to one request: they end early at a short
  one, the file's end, or where the link had no room for a second, and the host asks again from the first offset it lacks. Stub 62
  answers BadRequest. In the emulator 25 KB came at 5 KB/s by one a request and 26 KB/s by 32; not measured on a watch.
- The stock's records (stub 63): offsets from `0x80000000` on are not the file but the night (0x3C4 B) and then stress (0x80 B) of
  today, see "Sleep". `wp2apps ppg day` prints them. Stub 62 has nothing there. From stub 65 they go on with activity (0x1F4 B, brought
  up to date first by `0x100C7204`, which asks `sensor_service` for the steps), goals (0x1C B) and SpO2 (0x70 B), see "Day records".
- The goals (stub 65): `[0xF9, 5, steps u32, kcal u32, exercise minutes u8, stand hours u8]` sets them and answers like the ops above.
  Within the stock's own limits (the handler of a phone's goals, `0x100CE544`), else BadRequest: 2,000–30,000 steps, 100–5,000 kcal,
  30–90 minutes, 6–16 hours. The distance and the switches of the reminders stay. As there, `0x100C9B44` first lets a goal that went up
  be reached again today. The stock has no save of its own there; the user block came through a reboot in the emulator.

  `wp2apps ppg status | pull FILE | clear | hold | release | report FILE`; the Stoke app (iOS, Android) does the same. The recording is heart data: keep it out of commits, logs and issues.

Tests: `tests/test_rri.py`, `tests/test_ppg_e2e.py` (both firmwares' row in Settings, the host, a reboot; frames go in with gdb, the emulator has no model of the sensor; 116 of
116 beats, RMSSD 48.2 of 48.5, the stock's own 60.4). Only a night on a wrist can tell: whether the frames keep coming with
the panel off, whether the watch knows it is worn at once, the sensor's real rate and frame size, how clean the signal is, and what it costs the battery.

## SpO2

The value comes ready from the VC9202 driver (`VC9202-spo2_val`) through `spo2_callback`; the watch only keeps each
hour's max and min. Medium. The calculation in the driver was not traced.

## Measuring on demand

What the stock's own Stress and SpO2 screens do. Medium: read in the code, not tried on a watch yet.

| | Start | Stop | Answer |
|---|---|---|---|
| SpO2 | ux2sys `0x04` ("set bo measure", setter `0x100E2558`) = 1: clears the record's `+0x64` and `+0x68`, starts algorithm 100 | `0x04` = 0 | `+0x68` becomes non-zero |
| Stress | ux2sys `0x81` = 1 (one-time state, `0x3804C07C`), then `0x7F` = 1 ("change_press_mode", `algo_stress_enable` `0x100ED84C`) | `0x7F` = 0 (`0x100ED628`), `0x81` = 0 | result flag u32 `0x3801D32C`, running u8 `0x2FFB481C`, value at the record's `+0x68` |

Every outcome of a stress test (a value, timed out, not on the wrist) turns the test off by itself. `0x82` is the
periodic test's state (`0x3804C07D`). The stock's one-time stress view: `0x100ADBE4`.

## Steps, distance, calories, sleep

A CyweeMotion library (`CONFIG_SENSOR_ALGO_MOTION_CYWEE`, v1.1.9.14, 2024-11-04) does these. Its maths was **not
traced**; everything here is low, from its strings and configuration calls.

- **Steps**: a pedometer on the accelerometer (`AR_PEDO…`).
- **Distance**: from steps and cadence, with a correction (`algo_sport_distance_revise step:… step_fre:… dist:…
  r_dist:…`, `0x100C7868`).
- **Calories**: METs and/or heart rate (`LowActCalMets`, `hrCalMethod`, `HRpri`) with a profile that looks like age,
  gender, height and weight (`[Meta] set a:%d, g:%d, h':%d, w':%d`). Setup: `algo_activity_config_init` `0x100C78F0`,
  `algo_activity_config_kcalsport` `0x100C7940`.
- **Sleep**: movement plus heart rate (`HR STD`, `hr_invalid`, `reset hr feature`), with REM, deep and awake stages.
  Setup `0x100C7CC4`, enable `0x100CA858`.
- The same library has PAI, VO2max, resting heart rate, training load and recovery.

### Sleep

What the watch makes of it lies at `0x3800AED0` (user block `+0x36D8`), 0x3C4 B; property `0x16` converts it for the UI
(`0x100E278C`). Written by `0x100C9D40` ("sleep_total_update") through `0x100C9A2C`, after the library says the person is up. High:
read in the code and carried to a host in the emulator with a made-up night; no real night was read yet.

| Offset | What |
|---|---|
| `+0x04` u8 | score, 0–100 (`0x100C96E0`) |
| `+0x08`, `+0x09`, `+0x0A` u8 | times awake, sleeps of the night, naps (5 at most of each) |
| `+0x0C` u32 | all sleep, naps too, s |
| `+0x10`, `+0x14`, `+0x18`, `+0x1C` u32 | deep, light, REM, awake, s |
| `+0x20` u32 | the night's sleep without the time awake, s |
| `+0x24`, `+0x38`, `+0x4C` u32[5] | the night's sleeps: seconds asleep, start, end |
| `+0x60` u32; `+0x64`, `+0x78`, `+0x8C` u32[5] | the same of the naps: all of them, s; seconds, start, end |
| `+0xA0` u8, `+0xA4` | number of stages (100 at most), each `u32 start, u16 seconds, u8 type, u8` |

- Type: 0 between two sleeps, 1 deep, 2 light, 3 REM, 4 awake (the table from the library's events at `0x101E22C3`). Times are the watch's UTC.
- A sleep that starts within two hours of the last one's end goes on with it, as time awake. 10 minutes to 3 hours outside the
  night's hours are a nap.
- Only one day is kept: a night whose middle is before today is dropped when the next is written, and `0x100C94F8` clears all. What the
  stock keeps over a reboot was not traced, so a host reads it every day.
- Stress of today: `0x3800BC14`, in "Day records".

## How others score stress

Public information as of 2026-12-22. No vendor publishes its formula.

| Product | What is public |
|---|---|
| WHOOP Stress Monitor | 0–3 from heart rate and HRV against a personal baseline (HRV of the last 14 days, usual resting heart rate); motion is used to leave exercise out. Weights not published ([support page](https://support.whoop.com/APP_FEATURES__COACHING/Understanding_Your_WHOOP_Features/Get_to_Know_the_Stress_Monitor)) |
| Google / Fitbit, daily | Once a day after waking, from the last night, day and week: [responsiveness, exertion balance, sleep patterns](https://support.google.com/fitbit/answer/14237928), more than 10 factors. Now called Resilience (Optimal, Balanced, Low) in Google Health; Fitbit Air is on its device list |
| Google / Fitbit, Body Response | Sudden changes in skin conductance (cEDA), heart rate, HRV and skin temperature, found by a [trained model](https://blog.google/products/fitbit/how-we-trained-fitbits-body-response-feature-to-detect-stress/) against a baseline learnt over the first month; off during exercise. Pixel Watch 2 and later, Sense; not Fitbit Air |

Open reimplementations on a WHOOP strap's data (their own arithmetic, not WHOOP's):

- [openvitals-public](https://github.com/tohmsc/openvitals-public), `whoop-tools/stress.py`: 5-minute windows, still and
  awake only. `0.5 + (zHR + zHRV) / 4` within 0–3, where zHR is the heart rate above and zHRV the ln(RMSSD) below the
  wearer's own calm of the last 14 days.
- [openwhoop](https://github.com/kcelebi/openwhoop): the Baevsky index, `AMo / (2 · Mo · range)` on 50 ms bins, from at
  least 120 intervals.
- [viva-android](https://github.com/0badaE/viva-android): `3 / (1 + e^−raw)` by the hour. Its notes say daytime wrist
  RMSSD is mostly artefacts, so it scores on heart rate alone.

The first two repositories state no licence and the third a non-standard one: take the idea, not the code.

What they share and the stock lacks: a personal baseline, and no sleep or step counts in a momentary score. For a figOS
score of our own, openvitals' shape fits. It needs RRI: the stock keeps only 16, only while its own test runs, and they
are too coarse for RMSSD; ours come from the raw samples ("Beat intervals").
Whether figOS can read `0x3801D2F8` on a running watch is not checked.

## Not known

- Who writes the pulse input (`+0x47B0`), and the unit of strength time.
- The VC9202's SpO2 maths; all of CyweeMotion's.
- How often a background stress test succeeds on a real wrist.
