# Texts that lie on others, and emoji on painted pages

Status: working
Updated: 2026-12-30 09:48 UTC
Paths: crates/mosaic_scene/src/dump, crates/mosaic_tools/src/audit, crates/mosaic_text/src/font, crates/mosaic_rt/web, crates/mosaic_play/src/wasm.rs, playground/compiler/module.js

## Done

1. **`mosaic audit` says when a text sticks out of its box and lies on something else.** Two texts on top of each other were found before, without the reason. What lies on a button, or under a card or a picture that comes later, was not found at all.
   - `Problem::over` names what is already there: a text, something that can be pressed, or a card or a picture that is painted later and hides it. The message ends in "and lies on Text "…"", also in `mosaic render` and `mosaic test`.
   - At 200% it is a problem for 1.4.4, with more space between letters for 1.4.12, and at 320px for 1.4.10. In the usual size no criterion forbids it, so it is advice. If a place has both, it is said once, under 1.4.4.
   - What counts are the letters, and not the boxes of the lines. The example that this began with, two lines in a box 40px high with a text below, has letters close to each other that don't touch, so nothing is reported.
   - Letters without anything behind them on other letters are still a problem, also with an offset, as before: nobody can read both.
   - Not reported: layers, views with `z`, `sticky` or an offset, views that move or are turned, and what a `Custom` layout places.
   - A text that is too high for a box in a row got the advice to use `fill: true`, which doesn't help. That is only said now if it is too wide.
2. **The browser paints emoji for programs that paint themselves into a page**: with `.exact`, and in the playground. See below.

## Emoji on painted pages

**Why they were boxes:** there was no font with them. Such a program has Inter and JetBrains Mono, which have no emoji, and a page can't read the fonts of the system. The way to another font and the painting of colors were there and work: a font with emoji that the program brings is used.

| Way | Bytes for each page | |
|---|---|---|
| **The browser paints them** | about 2 kB of script, before compression | Built. Every emoji that the system has, in its own look. So it isn't the same to the last pixel everywhere |
| Only the emoji that are written in the program | 4,204 for five (Noto, WOFF2) | The same everywhere. What people type or a server sends stays a box, and the build needs the whole font to take them from |
| A part of the font when an emoji is needed | 10,124 to 708,608 for each of 11 parts, 2,084,740 for all (Noto of Google Fonts, WOFF2) | The first time there is a box until it is loaded. It needs a server, and WOFF2 would have to be unpacked |
| A whole font | 1,474,284 (Twemoji of Mozilla, COLR, not compressed) | As much as all other fonts of the program together |

- `FontDb::set_painter` takes two functions, one for the width of a sign and one for its picture. The picture is made once for each size, and stays as long as those of letters.
- **On a screen with 2x, and in large text, it is sharp**: the browser paints each picture at the size that the text has in pixels of the screen, and nothing makes it larger afterwards. A text of 16px at 200% on a screen with 2x gets a picture for 64px. Only what an animation makes larger is stretched, as with the emoji of fonts. Above 1024 pixels there is a box.
- **Joined emoji are one picture**: the browser gets everything that people see as one sign, so a family, a flag, the flag of Wales, a hand with its color, and `1️⃣`. `signs_that_something_else_paints` tests this. Whether the picture is one, too, is up to the font: Windows has no flags of countries, and shows two letters.
- A font of the program that has the emoji in color comes first.
- Where the browser doesn't let a page read a canvas, or has no font with emoji, there is a box as before.
- `show.wasm` imports three functions now, and `mosaic.wasm` still none. Who has an old `module.js` with a new `show.wasm` can't start it: both have to be from the same version, which the site and the extension of Visual Studio Code do.

## Looked at

## How it was tested

## For others

- Chinese, Japanese, Arabic and others are boxes on painted pages for the same reason. The browser could paint Chinese and Japanese the same way, one character at a time. Arabic needs whole words.
- `mosaic build` still refuses `.exact` for the web, so only the playground shows this to people for now.
