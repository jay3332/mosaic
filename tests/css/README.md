# Does CSS give the same boxes?

`compare.js` checks that [`docs/design/css-mapping.md`](../../docs/design/css-mapping.md) describes the layout model of Mosaic correctly:

1. The example `css_pages` of `mosaic_layout` makes random trees of views: all kinds, sizes, limits and alignments, six levels deep, a quarter of them right-to-left. Text is made of words that are boxes of a known size, so fonts don't matter.
2. It computes the box of every view with `mosaic_layout` in windows of three sizes, one after the other, so that the second and third go through incremental layout. It also scrolls the scrolls, and makes some views stick.
3. It writes the trees as HTML with the classes and values of the document, and the style sheet that it reads out of the document.
4. Chromium lays out the pages, and every box must be within 0.6px of the computed one.

## Running it

It needs Rust, Node and [Playwright](https://playwright.dev) with Chromium.

```sh
node tests/css/compare.js                  # 400 trees, a few seconds
node tests/css/compare.js --trees 24000    # after changing the layout engine or the document
node tests/css/other-views.js              # the parts of the document that the trees don't contain, a second
```

If `require('playwright')` doesn't find a global installation, set `NODE_PATH="$(npm root -g)"`.

| Option | Meaning |
|---|---|
| `--trees 400` | How many trees |
| `--seed 0` | Number of the first tree. The same number always gives the same tree |
| `--jobs 2` | Pages open at the same time |
| `--show 5` | How many differing trees to print, smallest first |
| `--list 1` | Also prints the numbers of all differing trees |
| `--workspace <directory>` | Where the Cargo workspace is |

It exits with 1 if a tree differs.

## Reading a difference

```
seed 512, window 150x200 rtl: 1 of 3 views differ
  <m h C>  height:158px;gap:8px;
        0 0 150 158
!   <m w>  width:164px; words 40 30 high 20
        browser 7 0 131 20   engine -26 0 164 20
```

Each view has its classes, its values, and its box: x, y, width, height. Lines with `!` differ. Look at `--seed 512 --trees 1` in a browser by keeping the page: `cargo run --release -p mosaic_layout --example css_pages -- <directory> 512 1`.

Then find out which of the three is wrong: the rule in section 10 of `docs/design/language.md`, the engine, or the CSS. The example writes the classes out on its own, without using code of the engine, so a mistake in one of them shows.

## What isn't a difference

- *Lines that exactly fit wrapped because the browser rounds.* Browsers lay out in steps of 1/64 px, so a line that exactly fits a third of 100px may wrap. The script recognizes this, lists those trees and doesn't count them. About 1 tree in 20,000.
- Trees with sticky views and a scroll whose content sticks out of the views in it, or that is smaller than its padding, are left out for that window size. A browser scrolls such a scroll differently; the document says how.
