# Texts that lie on others, emoji on painted pages, and two types with one name on the site

Status: ready
Updated: 2026-12-30 16:12 UTC
Paths: crates/mosaic_scene/src/dump, crates/mosaic_tools/src/audit, crates/mosaic_text/src/font, crates/mosaic_rt/web, crates/mosaic_play/src/wasm.rs, playground/compiler/module.js, site/lib, site/check.mjs

## Done

1. **`mosaic audit` says when a text sticks out of its box and lies on something else.** Two texts on top of each other were found before, without the reason. What lies on a button, or under a card or a picture that comes later, was not found at all.
   - `Problem::over` names what is already there: a text, something that can be pressed, or a card or a picture that is painted later and hides it. The message ends in "and lies on Text "…"", also in `mosaic render` and `mosaic test`.
   - At 200% it is a problem for 1.4.4, with more space between letters for 1.4.12, and at 320px for 1.4.10. In the usual size no criterion forbids it, so it is advice. If a place has both, it is said once, under 1.4.4.
   - What counts are the letters, and not the boxes of the lines. The example that this began with, two lines in a box 40px high with a text below, has letters close to each other that don't touch, so nothing is reported.
   - Letters without anything behind them on other letters are still a problem, also with an offset, as before: nobody can read both.
   - Not reported: layers, views with `z`, `sticky` or an offset, views that move or are turned, and what a `Custom` layout places.
   - A text that is too high for a box in a row got the advice to use `fill: true`, which doesn't help. That is only said now if it is too wide.
2. **The browser paints emoji for programs that paint themselves into a page**: with `.exact`, and in the playground. See below.
3. **The site has a page for each of two types with one name.** It couldn't be built since `markdown` and the services both have a `File`.
   - What is known without an import has the name as its address, and the other one its module in front, in the address and in the title: `reference/File` and `reference/markdown.File`, `reference/float3` and `reference/scene3d.float3`. All others keep their address, because there are no redirects. **One address means something else now:** the site that is public has the `File` of `markdown` at `reference/File`. That page says where the other one is.
   - A name in a program leads to the one that is meant: by the module in front of it, the import in the program, an import elsewhere on the page, or the module that the page is about. A type of the program's own has no link.
   - `site/check.mjs` finds this out by itself, from the finished pages, and reports a link that leads to the wrong one or that nothing decides.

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

`mosaic audit` ran over `std/ui`, the examples and the site. Only the start and the tests of a program are looked at, in light and dark, at 320px and 1280px, and at 200%.

Texts that lie on something:

| Where | |
|---|---|
| `examples/darkroom.mos`, `examples/apps/commander` | Were real, and somebody else has repaired them already |
| `examples/ports/compass/src/date_picker.mos:143` | Repaired: at 320px and 200% the number of a day broke into two lines, the second one on the next week |
| `site/previews/src/zoomable.mos:12` | Repaired: at 200% the numbers of the seats broke into two lines and lay on the next row. The picture in the usual size is the same to the last pixel |
| `examples/ports/kilo` | False alarm: a field that is meant to lie on the rows in one `Box`. What a `Box` lays on each other isn't reported any more |
| `examples/ports/piano_roll/src/lane_pane.mos:24` and `:73` | **Open.** At 320px and 200% the lane below the roll has no room for its tabs and the numbers at its side. It needs a smallest height and something that scrolls |
| `examples/ports/piano_roll/src/track_list.mos:190` | **Open.** "CH 1" is 9.8px too wide for its row at 320px and 200%, and its button lies on the roll. The rows have one height for dragging, so it can't just go below |

Other things that the audit found and that aren't part of this:

- `examples/apps/calendar/src/week.mos:71`: the last days are 54.1px beyond the edge at 320px and 200%.
- `examples/ports/compass/src/date_picker.mos`: "Mo" and "We" break at 200%, and "Next month" is 1.9px beyond its row.
- `examples/ports/sonner`: the samples reach 445px below the window at 320px, and 13 of its views get the focus where nobody sees it.
- `examples/ports/seven_guis/src/circle_drawer.mos:66` has the focus while a menu lies on it.
- `glow`, `jless`, `orca` and `drawing_board` had too little contrast in places. The branch chart-escape has repaired most of it since.
- `examples/ports/fluid/src/smoke.mos:139`: "Transparent" breaks at 200%.
- `site/previews`: `box` ("38 min" on the title at 320px and 200%), `grid` ("Sunrise" is 29.3px too wide), `avatar`, `command_palette`, `number_field` and `rating` (rows that are too wide at 320px and 200%), `selection_bar` (the outline of a checkbox in the dark has 2.9:1).
- `std/ui/dates.mos:1294` and `std/ui/pickers.mos:1613`, `:1661` are components for tests with a width of 360px.
- Files of `std/ui` that import others of the library (`basics`, `fields`, `lists`, `markdown*`, `scene3d`, `theme`, `views`) can't be audited alone. The examples show what is in them.

## How it was tested

- `mosaic_scene`, `mosaic_text`, and the new tests of `mosaic_tools`: run 52724471947, on 249f8e4fc. One test of `mosaic_tools` failed there that isn't from this branch and has been repaired since.
- Painted pages in a browser: run 52725208771, on 83d18a024. The native picture and the one of the page have no pixel that differs.
- The site here, without the specification: 1535 pages, `check.mjs` has no problems, and it found 12 links that were made wrong on purpose.
- Together with the other branches, in `local/all-next`: `mosaic_tools` passed in run 52762778840, on 5921da79d, and `mosaic_scene` in run 52765160229, but for two tests that aren't from this branch.
- All of Site passed in run 52785094387, on 13bcf41db: 1566 pages with the specification, `check.mjs`, the tests in three browsers, and the playground with "the browser paints emoji".

## For others

- Chinese, Japanese, Arabic and others are boxes on painted pages for the same reason. The browser could paint Chinese and Japanese the same way, one character at a time. Arabic needs whole words.
- `mosaic build` still refuses `.exact` for the web, so only the playground shows this to people for now.
