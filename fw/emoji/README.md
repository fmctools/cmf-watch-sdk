# Built-in emoji

`twemoji.png` holds the emoji FMC and Cinder build into the firmware (`emoji` in their `firmware.toml`,
docs/emoji.md): 30 × 30 cells, 32 a row, one per character of `twemoji.txt`, in its order.

The 519 are the 400 most used emoji from U+1F300 up (the Unicode Emoji Frequency ranking,
https://www.unicode.org/emoji/frequency.html, single code points only) and every Emoji 13–16 one, which that ranking
predates. `scripts/emoji-sheet <twemoji>/assets/72x72` draws the sheet again from `twemoji.txt`.

## Licence

The graphics are Twemoji, https://github.com/jdecked/twemoji (v17.0.3), by Twitter, Inc and other contributors,
licensed under CC-BY 4.0, https://creativecommons.org/licenses/by/4.0/. Changed: scaled down to 30 × 30.
