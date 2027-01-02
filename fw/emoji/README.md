# Built-in emoji

`twemoji.png` holds the emoji FMC and Cinder build into the firmware (`emoji` in their `firmware.toml`,
docs/emoji.md): 30 × 30 cells, 32 a row, one per character of `twemoji.txt`, in its order.

The 519 are the 400 most used emoji from U+1F300 up (the Unicode Emoji Frequency ranking,
https://www.unicode.org/emoji/frequency.html, single code points only) and every Emoji 13–16 one, which that ranking
predates. `scripts/emoji-sheet <twemoji>/assets/72x72` draws the sheet again from `twemoji.txt`.

`twemoji-wp3.png` / `twemoji-wp3.txt` holds all 1,193 single-codepoint emoji from U+1F300 up in Twemoji v17.0.3
(excluding U+1F3FB..U+1F3FF skin-tone modifiers and U+1F53E, which `wp2apps.emoji.build` adds automatically) plus all
226 single-codepoint `< U+1F300` BMP emojis (`0x203C..=0x1F251`, excluding `0x2122` ™) mapped into `U+1FF00..=U+1FFE1`
for Watch 3 Pro `wp3plus`, packed with the `WP3E` adaptive 16/32-color palette+RLE ROM format. `wp2_core::emoji::sanitize_notification`
strips invisible selectors/joiners (`U+FE0F`, `U+200D`, etc.), normalizes iOS curly punctuation to ASCII, and remaps
those `< U+1F300` emojis into `U+1FF00+` so reactions like ❤️ and ‼️ render in full color.

## Licence

The graphics are Twemoji, https://github.com/jdecked/twemoji (v17.0.3), by Twitter, Inc and other contributors,
licensed under CC-BY 4.0, https://creativecommons.org/licenses/by/4.0/. Changed: scaled down to 30 × 30.
