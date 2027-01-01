# Ember's icons

In place of the stock's: `apps`, the app list and the Grid (96 px), one per app Ember keeps, in figOS's look, a dark disc
and a bold light glyph; and `settings`, the rows of Settings (40 px), a plain glyph the watch draws in the stock's white.
In the order of `ICONS` (`fw/wp2-stub/src/stock.rs`).
`scripts/icon-bake` turns them into `fw/wp2-stub/src/icons/`; the picture hook (`accent.rs`) puts them over the stock's.

The last three of `settings` are our own rows', which have no picture of the stock's to go over (`settings.rs`); the
fourth, `icon-type`, is the Icon type row's, the fifth, `continuous-tracking`, that row's.

- `apps`: draw on 96 x 96. The first element is a full `<rect>` in the disc's color; the watch cuts the circle.
- Their fills and strokes: flat `#RRGGBB` only, up to three besides the disc (16 colors an icon, with the soft edges).
- `settings`: draw on 40 x 40, up to the edges, without a background. Only the shape counts, not its color.

Glyphs: Material Symbols Rounded, Google LLC, Apache-2.0. The discs of Heart Rate, Blood Oxygen, Activity, Stress,
Timers and the Settings app, and Activity's ring, are figOS's (Apache-2.0).

## `mine`: Hugeicons tinted by the accent

Same order and size as `apps`, drawn in the Hugeicons Stroke Rounded cut (24 px grid, stroke 1.5, round caps and
joins): each glyph fitted, aspect kept and centred, into a 56 px box inside the 96 px disc (the FMC set's median
glyph box is 52x56), the stock grey disc (`#292C31`, RGB565 `0x2966`, the stock circle's grey) as the rect the bake
measures from, and the glyph stroked in white at that scale (about 4 px strokes). The bake packs them like `apps`
(`icons2.rle`); at runtime `accent::paint_accent` re-blends each step's share of ink between the accent's disc
and stroke (`icon_disc`/`icon_stroke`: one hue, the disc desaturated and dark, the stroke saturated and light),
so disc and glyph follow the accent the watch is drawn in. Settings > Icon type picks between this set (Accent),
`apps` above (FMC, the default, no file) and the stock's own pictures (Stock, the repaint still recolors them).
In the order of `ICONS`: WorkoutRun=Exercise, TransactionHistory=Exercise Records, HeartPulse=Heart Rate,
BloodPressure=Blood Oxygen, Flash=Active Score, SportShoe=Activity, Moon02=Sleep, Grimacing=Stress,
Call02=Phone Call, Cd=Music, StopWatch=Stopwatch, Timer01=Timers, AlarmClock=Alarms, PhoneShake=Find My Phone,
Settings01=Settings.

Glyphs: Hugeicons Stroke Rounded, Halal Lab LTD, MIT (free icons). Source paths: `@hugeicons/core-free-icons`.
