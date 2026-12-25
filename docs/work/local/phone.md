# The site on a phone

Status: ready
Updated: 2026-12-25 15:30 UTC
Paths: `site/` without `site/previews` and `site/shots`; the table "Where things stand" in `README.md`; the box "What exists today" in `docs/guide/README.md`

The HTML and CSS are ready, for the first page and all others: **they can go to `main`**. Since the first part was joined (`300cefb4`), the points from the board are done, and programs fit on a phone (see [Second part](#second-part)). The version in Mosaic (`site/src`) still shows the old pages and comes next.

## The version in Mosaic

`site/src` shows the same pages as the HTML now: the first page, all documents, the reference, the examples, on phones and in the dark. **It can't go live yet, because a program can't bring its own fonts** (question below).

- I compared pictures of whole pages, HTML and Mosaic beside each other: `/`, `/guide/state`, `/reference`, `/reference/Button`, `/examples`, `/examples/todo`, `/tutorials` and `/agents`, at 390 and 1,280 px, two of them at 700 px or in the dark too. With the fonts put in by hand, what differs is small: 390 px wide, the first page is 4,890 px high in Mosaic and 4,728 in HTML; tutorials are 1,311 in both.
- In Chromium at both sizes, I clicked the menu, "All pages", Escape, the search with Enter, and back. The focus is where it should be, and there are no errors.
- `mosaic check site`: no problems. `mosaic test site`: 13 tests. `npm test` in `site` without Lighthouse: 82 of 82.
- Different on purpose: programs on the first page run there, where HTML has pictures of them.

**What was missing for it**, for `library-2`, the language and the generators:

1. **Fonts of the program.** The board has decided on a folder `fonts`. Nothing in the language, the generators or the windows can take a file yet. Without it, every site and app has Inter.
2. **Lines of a program that go on deeper** when they don't fit (`text-indent` below 0 in CSS). Mosaic begins them at the left edge.
3. **The color and distance of an underline.** Links in a text have a quieter line in HTML.
4. **A round link with an arrow at its end**, as wide as its place. I built it from a `Row`. `Button(href:)` nearly does it.
5. **A header that becomes a menu on phones.** `NavigationBar` and `Sheet` exist, but nothing that is one line with links on a large screen and a button on a small one.
6. **Two mistakes of the web generator**, 4 and 5 in [`whole.md`](whole.md#found-and-not-corrected). The site goes around both.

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

1. The board has decided on a folder `fonts` beside `mosaic.toml` (`attack-12-13`, 6). Who does it? It touches `mosaic build`, both generators, the windows, and measuring in the interpreter and the prover. I can begin with it at once. Until then the site in Mosaic can be looked at, and the one in HTML stays online.

## For others

- `library-3`: the picture of `Button` has about 60 px of empty space above and at the sides, which is much on a phone. `glass` and `kernels` have no picture.
- `library-2`: the list in [the version in Mosaic](#the-version-in-mosaic).

## To go on

- When programs have fonts: `Familjen Grotesk` and `Reddit Mono` into `site/`, then `npm test` against the pages in Mosaic.
- Let two new readers look at the pictures, with dark ones among them.
