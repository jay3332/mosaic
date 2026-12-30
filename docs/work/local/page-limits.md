# Limits of sizes on pages

Status: ready
Updated: 2026-12-30 03:10 UTC
Paths: `crates/mosaic_js/src/css/{hug,layout,cascade,length,look,slot,web}.rs`, `crates/mosaic_js/tests/css/{boxes,style,sheet}.rs`, `crates/mosaic_js/tests/css/boxes.js`, `crates/mosaic_js/tests/looks/marks.mos`, `crates/mosaic_layout/src/heights.rs`, `spec/model/layout.py`, chapter 11, `docs/design/css-mapping.md`

The two findings that were left in `four-together`: 77 of 3,000 random trees had other boxes in Chromium than in `mosaic_layout`, and `marks` had other pixels.

## Done

**`marks`: the interpreter was right.** Chapter 12 leaves the spaces that hang past the end of a line out of the background, and a browser paints them. A `Span` with a `background` now has `white-space-collapse: preserve-breaks`, which leaves them out in Chromium, Firefox and WebKit. With it, WebKit measures a text too narrow that is all in such a part, unless it also has `box-decoration-break: clone`. The rest of the difference was the test: it used Inter, which a browser in tests has in one shape for all sizes. It uses the font for code now.

**The random trees: nine kinds of mistakes.**

| What was wrong on pages | Now |
| --- | --- |
| `min_width: 0%` was written as `0`, which is a length and counts where a percentage doesn't | `0%` |
| The content of a `Scroll` was in a block of its own though a limit in percent asks for the height of the scroll | It scrolls itself, as for a height in percent |
| `max_height: .hug` did nothing for grids in Chromium, and in Firefox neither `.hug` as a `max_height` nor as a `min_height` did anything for any view | The height is that of the content and what was asked for is its limit, which means the same and works everywhere |
| `.hug` limits of pictures counted the picture as their least width | They get narrower, as in a window |
| A width with `min_width: .hug` in a `Row` that hugs: Chromium doesn't count the limit for the width of the row, so the content stuck out | The width and the limit change places |
| `max_width: .hug` of a view that fills a `Box` did nothing | It limits |
| `.hug` limits of a `Layer` went by the room beside it | By the window |
| A view with `clip` and a `.hug` width had the least width 0 | That of its content |
| `max_height: 50%` of a field with several lines made its least height 0 | Only lengths count for that |

**The engine was wrong once.** In a `Flow` whose height is given, `min_height: 50%` counted for the height of a line only if the view doesn't stand on the baseline. "When the height of the flow is given, a percentage $p$ counts as $p S$ there" makes no such difference. The model of the chapter had the same mistake. Both are corrected, with a test in `rules.rs`.

**Two sentences of chapter 11** say what the engine and the model do: an `Image` gives way unless its `max_width` is a *length*, and in a line of a `Flow` a percentage counts also as a limit.

**What CSS can't say.** The random trees leave it out, `css-mapping.md` lists it under "Where a browser differs", and the guide names the first two. Of the 32 trees that differed before the trees left these out, they were the reason for about 20.

| What | What a person sees | How rare |
| --- | --- | --- |
| A limit of the height in percent and a ratio, when the width isn't in px | `Image(max_height: 50%)` gets narrower and is seen whole; a window cuts it | The one that people will meet |
| A child whose height is a part of one that goes by `.hug` | It is as high as its own content | A height that depends on itself; rare |
| `max_width` or `max_height: .hug` of what fills a `Box` | The box makes room for it if it is the largest | Rare |
| A width in px or `%` and `min_width: .hug` in a `Row` that goes by its content, and then gets less room than that | The view is as wide as its content on one line and sticks out, where the engine breaks its text | 2 of 3,000 trees |
| `min_width` or `min_height` above 100% of what fills a `Box` | It counts as 100% | Hardly ever |
| An `Image` with a height in px, a limit of its width and a `.hug` limit of its height | The last one goes by the picture without the limit of the width | Hardly ever |

## How it was tested

- `Try` 52658305242, a job of its own for this branch: all unit and CSS tests of `mosaic_js` with all 3,000 random trees in Chromium, `marks`, all tests of `mosaic_layout`, and the model of chapter 11 against the engine on three times 6,000 trees. The trees went from 77 to 54, 32, 7, 2 and 0 that differ.
- Clippy refused two lines of `hug.rs` in that run, and so didn't look at the tests. The two are written in another way since, which no run has seen yet.
- The whole of `mosaic_js` didn't run on this branch. It runs on the joint one.
- New tests: `a_height_is_the_limit_of_the_content` looks at the written rules, because Chromium alone doesn't show what Firefox ignores; `a_limit_in_percent_makes_a_line_of_a_flow_higher` is for the engine.
- A tree that differs now says what each of its views asks for.
- **Together with the other branches** (`local/four-together`, which is in `local/both-next`): *Try* 52651994405 (native programs), 52661025780 (checker, interpreter, scene, prover, tools), 52636806158 (command line), 52665472331 (all Rust tests of pages) and 52663698040 (random programs) passed for this part.

## Questions

None.

## For others

- **Firefox and Safari** weren't compared with the random trees since `.hug` can be a limit. What the pages use for it was tried in all three browsers on a page of its own.
- **A `Span` with a `background`** whose text begins or ends with a space, or has several in a row or a tab, still has the space at the end of a line behind it on pages. A browser has to keep all spaces then.
