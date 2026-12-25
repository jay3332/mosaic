# The site on a phone

Status: ready
Updated: 2026-12-25 09:55 UTC
Paths: `site/` without `site/previews` and `site/shots`; the table "Where things stand" in `README.md`; the box "What exists today" in `docs/guide/README.md`

The HTML and CSS are ready, for the first page and all others: **they can go to `main`**. Since the first part was joined (`300cefb4`), the points from the board are done, and programs fit on a phone (see [Second part](#second-part)). The version in Mosaic (`site/src`) still shows the old pages and comes next.

## Done

1. **One topic is one part.** On the first page, each topic has a ground of its own, and no two neighbors have the same one. On the other pages, everything from one heading to the next lies in one part, with its text, programs and tables. There are joints between topics, and nowhere else. This holds on large screens too, where equal tiles stood for unequal things.
2. **What can be pressed is round, and only that.** What leads to another page has an arrow; links in a text are underlined. Code in a text no longer has the color of links. Nothing that stands alone is lower than 44 px.
3. **The header is one line**: logo, search, menu. The menu needs no script. The heading begins within 130 px on every page.
4. **At the end** there are at most three doors, or the page before and the next one, then a small footer.
5. **The reference** begins with what is looked for most, and its groups open. Examples without a picture show how their program begins, in place of a piece of the logo that looked like a broken picture.
6. **Programs** have a dark ground everywhere. What goes on beyond the edge has a light there until one has moved to its end. On the first page, lines go on below each other.
7. **What works** is grouped by its state (works, done, being tested, being written). The table in the README says the state first, and the page is made of it. Three outdated sentences said that programs can't run yet.
8. `site/terminal.mjs` runs a program in a terminal and makes a picture of it, for "Written once."

Height in pixels, at a width of 390:

| Page | Before | Now |
| --- | --- | --- |
| First page | 9,094 | 4,703 |
| Reference | 31,272 | 3,267 |
| Examples | 16,118 | 4,328 |
| Example: chat | 4,582 | 3,957 |
| Guide | 3,271 | 2,971 |
| Guide: layout | 10,285 | 9,623 |
| `Button` | 3,097 | 2,886 |
| What works | 2,258 | 2,056 |

At 1,280 px the first page went from 6,114 to 3,506.

## Second part

- Options such as `--strict` stay together at the end of a line.
- The arrows beside the names of examples are gone.
- "The guide" has one box about what works, not two.
- **Programs in the guide, the tutorials and the reference fit on a phone.** 25 of the 30 programs in chapters 1 to 6 were wider than 390 px. `mosaic fmt` joins lines that were broken by hand, so shorter ones aren't possible without saying less. Instead, a line that is too long goes on below its own beginning, as on the first page. Only what a terminal shows can still be moved sideways, because its columns mean something, and the listings of whole examples.

## How it was tested

- `node site/check.mjs`: 1,222 pages, 292,000 links, no problems. The first page is 13.7 kB, the style 6.0 kB.
- `npm test` in `site`: 86 of 86 with Chromium: widths from 320 to 1,920 px, light and dark, axe, search, theme, Lighthouse (97 to 100 for speed, 100 for the rest). Six tests are new: the height of the heading and of what can be pressed, the menu without a script, a group that opens, programs that fit, how lines are cut, and that a heading begins a part. One test of `parts.test.mjs` expects the new frame around a topic.
- **WebKit and Firefox** haven't seen it yet: GitHub runs them with `local/join`.
- Two readers who only had the pictures at 390 px, light. Both are agents and not people. They told the topics of the first page apart by their color, and found: code in full width that looked like a part of its own, code in the color of links, states that all looked the same, headings below large code, and two "broken" pictures. All five are corrected, **but nobody has read the pictures again after that**.
- I looked at 360 and 768 px in the dark and at 390 and 1,280 px in the light, not at every kind of page in every width.
- What the pages say about the command was checked with the command: of the examples, `checkout`, `invite_row` and `kernels` don't run, because nothing gives their component a value or there is none, and `ports/sqlime` needs a library in C. That is why the page says "nearly all".

## Questions

None. Both are answered on the board.

## For others

- `library-3`: the picture of `Button` has about 60 px of empty space above and at the sides, which is much on a phone. `glass` and `kernels` have no picture.
- `library-2`: what was missing for the version in Mosaic will stand here when it is written.

## To go on

- `site/src/first/*`, `document.mos` and the header: the new structure, in Mosaic. `site/pages/pieces.json` has new names already, and `today.mos` still says "Programs can’t run yet."
- Let two new readers look at the pictures, with dark ones among them.
