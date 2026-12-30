# Ember's icons

In place of the stock's: `apps`, the app list and the Grid (96 px), one per app Ember keeps, in figOS's look, a dark disc
and a bold light glyph; and `settings`, the rows of Settings (40 px), a plain glyph the watch draws in the stock's white.
In the order of `ICONS` (`fw/wp2-stub/src/stock.rs`).
`scripts/icon-bake` turns them into `fw/wp2-stub/src/icons/`; the picture hook (`accent.rs`) puts them over the stock's.

The last three of `settings` are our own rows', which have no picture of the stock's to go over (`settings.rs`).

- `apps`: draw on 96 x 96. The first element is a full `<rect>` in the disc's color; the watch cuts the circle.
- Their fills and strokes: flat `#RRGGBB` only, up to three besides the disc (16 colors an icon, with the soft edges).
- `settings`: draw on 40 x 40, up to the edges, without a background. Only the shape counts, not its color.

Glyphs: Material Symbols Rounded, Google LLC, Apache-2.0. The discs of Heart Rate, Blood Oxygen, Activity, Stress,
Timers and the Settings app, and Activity's ring, are figOS's (Apache-2.0).
