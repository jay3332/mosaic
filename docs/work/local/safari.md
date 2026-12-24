# Layout in Safari
Status: ready
Updated: 2026-12-24 20:55 UTC
Paths: tests/css/, docs/design/css-mapping.md. Also crates/mosaic_layout/examples/css_pages.rs, see "For others"

## Done

`tests/css` runs in the WebKit of macOS (`--browser wkwebview`) and in Safari of the iOS simulator (`--browser ios`). There is `--browser safari` for `safaridriver` too, which I couldn't try. Safari differs in a third of the trees that it differed in before, and the other browsers don't differ in more:

| Trees that differ | Trees | Before | After |
| --- | --- | --- | --- |
| Chromium 161 | 48,000 | 4 | 3 |
| Firefox 162 | 3,000 | 24 | 21 |
| Firefox 152 | 3,000 | 28 | 25, not run again after the last small corrections |
| WebKit of macOS 26.3.1, the build of Safari 26.3.1 (21623.2.7.11.7) | 3,000 | 266 | 82 |
| Safari 26.5 in the simulator, iOS 26.5 | 3,000 | 142 of the first 1,500, as on macOS | 83 |
| WebKit 27.2 of Playwright, for what comes next | 3,000 | 88 | 37, also before the last ones |

"Before" is with correct pictures. The first run gave 381 of 1,500 in Safari, but most of that was the test: its pictures were a GIF with one pixel in the first corner, and Apple's decoder takes the pixels that are there for the size. The pixel is in the last corner now.

Causes, by how often they came up, and what I did:

| In Safari | Trees of 1,500 | Now |
| --- | --- | --- |
| An `svg` whose height is filled, in `%`, or follows from a width that is filled or in `%`: padding and border are left out of the ratio, and the height is 0 while the parent hugs | about 60 | Two elements, as for a `Canvas` with `aspect`. Icons with an own size or one in px stay one |
| A canvas or a covering picture in a `Grid` whose rows hug: `height: 100%` is that of the whole grid. Programs with pictures in a grid would show this | 27 | One rule with `align-self: stretch`. Two elements with `%` or `max_height` |
| A `Row` with too little room and a view with `max_width` shrinks from the limited width, a few pixels wrong | 9 | Nothing. `width: max-content` corrects it, but makes the least width of everything around it wrong |
| A height in `%` in a view with `aspect` that has a frame or `max_height` | 9 | Nothing. It would take another element |
| Pictures and `aspect` in a `Scroll` that scrolls both ways and has several children: squashed | 9 | A container around such a child |
| An `Image` with `aspect` and an own width | 7 | `width: fit-content` |
| An `Image` with a height in px that isn't more than its frame | 3 | `min-height` |
| An `Image` with a height in px and `min_width` in a cell | 3 | Nothing. `width: auto` is right in Safari, but gives another least width than the engine |
| A view with a ratio and a width in `%`, narrower than the padding of its `Column` | 3 | Nothing. None of 11 ways to write it helps |

What stays is in the document under "Where a browser differs". Also corrected there: a `Column` can't be the content of a `Scroll` when one of its children needs the content to scroll itself (seed 25170, wrong in Chromium too).

Pages: the style sheet has 5 more rules, and a program only gets those for classes that it has. Pages with ordinary icons, and pictures outside of grids, stay as they are. Chromium isn't slower: `speed.js` gives the same before and after, within what two runs of the same differ (1,000 rows: 0.35 and 0.33 ms with two elements, 3.0 and 3.1 ms where the content scrolls itself). Many other things were running.

## How it was tested

On the Mac of `machine.md`, with a load of 20 to 150 from other work, which doesn't matter for boxes:

```sh
node tests/css/compare.js --trees 48000
node tests/css/compare.js --trees 3000 --jobs 1 --browser firefox      # wkwebview, ios
node tests/css/other-views.js                                          # and with each of these browsers: all 43 are right
node tests/css/speed.js --rows 100,1000
cargo fmt -p mosaic_layout --check
cargo clippy -p mosaic_layout --all-targets --no-deps -- -D warnings
cargo test -p mosaic_layout
```

All seeds begin at 0. The state before is commit `2eea9db`, run with the same seeds.

Not tested:

- Safari itself on macOS with its WebDriver. It needs "Allow remote automation", which asks for a password: `sudo safaridriver --enable`, then `node tests/css/compare.js --browser safari`. The WebKit that I tested has the same build number as Safari.
- A real iPhone or iPad, iOS 26.3, and Safari before 26.
- WebKitGTK, which isn't there for a Mac. The number 156 of 1,500 should go down as well.
- `speed.js` in Safari, and generated programs.

Open: in Chromium seeds 15096, 35071 and 46975 differ. They did before too, and I haven't looked for the reason. On iOS one scroll in seed 1570 ends 12px earlier than on macOS.

## Questions

None.

## For others

**`crates/mosaic_layout/examples/css_pages.rs`** writes the pages of the comparison, so it changed with the document. Nobody works there now.

**`crates/mosaic_js/src/css`** should follow. Nothing breaks until it does, and the parts don't depend on each other. In `layout.css`, copy the sheet from the document. In `layout.rs`:

1. An `Icon` whose height isn't a length: `fill` is set, or the height is `.fill` or `%`, or it is own while the width is `.fill` or `%`. `Icon(size: 24px, width: .fill, padding: 4px)` in a `Column`:

   ```html
   before  <svg class="m fx hy ratio pic icon" style="--ratio: 1; --icon: 24px; padding: 4px" viewBox="0 0 24 24">…</svg>
   after   <div class="m fx hy by pic icon rel" style="--by: calc((100% + 8px) / 1 - 8px); --icon: 24px; padding: 4px"><svg class="over" viewBox="0 0 24 24">…</svg></div>
   ```

   With `.fill` or `%` as the height, or filled down, it is without `by`: `<div class="m w fy pic icon rel" style="width: 32px; --icon: 24px"><svg class="over" …>`. The values of `--icon` with `by`, and `--least`, are under "Pictures of two elements". What a program paints on an icon belongs to the `<div>`, and the color is inherited.
2. A `Canvas`, and an `Image` that covers or is filled, in a `Grid`, with a height in `%` that isn't filled, or filling with `max_height`:

   ```html
   before  <img class="m fx h p pic cover" style="height: 50%" src="…">
   after   <div class="m fx h p pic cover rel" style="height: 50%"><img class="over" src="…"></div>
   ```

   `object-fit` goes to the `<img>`, and rounded corners to both. Without `%` and `max_height` nothing changes but the sheet:

   ```css
   .grid > :is(img, canvas):is(.fy, .fl) { height: auto !important; align-self: stretch !important }
   ```
3. An `Image` with `aspect`, `align_self: .stretch`, width `.auto` and an own height also gets `width: auto`.
4. An `Image` without `aspect` whose height in px and `min_height` aren't more than its frame gets `min-height:` the frame. `height: 7px; padding-block: 9px 0` becomes `height: 7px; min-height: 9px; padding-block: 9px 0`.
5. In a `Scroll` with `.both` whose content scrolls itself, an `Image` or a view with `aspect`, with the conditions in the document: `<img class="m hy pic">` becomes `<div class="C Z"><img class="m hy pic"></div>`.
6. `is_plain_column` is only right if no child of the `Column` needs the content to scroll itself.

**`docs/work/board.md`**: "about 10% of random layouts differ in WebKitGTK" is now 2.7% in Safari.
