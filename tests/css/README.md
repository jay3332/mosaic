# Does CSS give the same boxes?

`compare.js` checks that [`docs/design/css-mapping.md`](../../docs/design/css-mapping.md) describes the layout model of Mosaic correctly:

1. The example `css_pages` of `mosaic_layout` makes random trees of views: all kinds, sizes, limits and alignments, six levels deep, a quarter of them right-to-left. Text is made of words that are boxes of a known size, so fonts don't matter.
2. It computes the box of every view with `mosaic_layout` in windows of three sizes, one after the other, so that the second and third go through incremental layout. It also scrolls the scrolls, and makes some views stick.
3. It writes the trees as HTML with the classes and values of the document, and the style sheet that it reads out of the document.
4. A browser lays out the pages, and every box must be within 0.6px of the computed one.

Trees that have shown a mistake once are in a list in `compare.js` and always compared too, except with `--trees 1`. Add those that you correct.

`other-views.js` checks what the trees don't contain: text that is cut after several lines, text areas, where a click on a field gets to, layers as popovers and dialogs. `browser.js` starts the browsers.

`speed.js` measures how long a browser takes for the layout after something has changed in a long list, with each of the forms that the document allows for a `Scroll`.

## Running it

It needs Rust, Node and [Playwright](https://playwright.dev) with Chromium.

```sh
node tests/css/compare.js                  # 400 trees, a few seconds
node tests/css/compare.js --trees 24000    # after changing the layout engine or the document
node tests/css/compare.js --trees 12000 --grids 1    # and after changing what a `Grid` does
node tests/css/other-views.js              # the parts of the document that the trees don't contain, a second
node tests/css/speed.js --rows 100,1000    # a minute
```

If `require('playwright')` doesn't find a global installation, set `NODE_PATH="$(npm root -g)"`.

All three take `--browser` with one of these, which don't need Playwright's own builds:

| Browser | Needs | Found with |
|---|---|---|
| `firefox` | Firefox and [geckodriver](https://github.com/mozilla/geckodriver) | `FIREFOX`, `GECKODRIVER`, or the names `firefox` and `geckodriver` |
| `webkit` | `WebKitWebDriver` and `MiniBrowser` of WebKitGTK (on Debian and Ubuntu `webkit2gtk-driver`), and a display: `xvfb-run -a node tests/css/compare.js --browser webkit` | `WEBKIT_DRIVER`, `MINIBROWSER`, or their usual places |

| `wkwebview` | macOS. The WebKit of the system, which is the one of Safari, without a window | |
| `ios` | Xcode and a simulator that is running. Opens a tab in its Safari | `SIMULATOR`, the identifier, or else the one that is running |
| `safari` | macOS, and once `sudo safaridriver --enable`. Opens a window. Nobody has tried this one yet | |

A simulator without a window, and how it goes away again:

```sh
xcrun simctl create layout "iPhone 17" && xcrun simctl boot layout && xcrun simctl bootstatus layout
node tests/css/compare.js --browser ios
xcrun simctl shutdown layout && xcrun simctl delete layout
```

`wkwebview` and `ios` have no driver: the page asks a server in `browser.js` for scripts and sends back what they give.

Only Chromium has to agree in every tree. In version 159 it does in all from 100000 to 147999 but three: 123178 (a stretched image with `aspect` and `max_width`), 123673 (a `Flow` that fits exactly) and 145027 (a text with `max_width` that is wider than its place). The document gives the reasons under "Where a browser differs", also for those in which the others differ. After a change they shouldn't differ in more. Before the trees had `clip`, fields with several lines and the new sizes of icons, these were, of the first 3,000 trees, 21 in Firefox 162, 82 in Safari 26.3 on macOS and 83 in 26.5 on iOS.

| Option | Meaning |
|---|---|
| `--trees 400` | How many trees |
| `--seed 0` | Number of the first tree. The same number always gives the same tree |
| `--jobs 2` | Pages open at the same time. `ios` and `safari` only have one |
| `--show 5` | How many differing trees to print, smallest first |
| `--browser chromium` | Or `firefox`, `webkit`, `wkwebview`, `ios`, `safari` |
| `--grids 1` | Half of the containers are a `Grid`. Otherwise it is one of ten |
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

Each view has its classes, its values, and its box: x, y, width, height. Elements of a view that has several are in brackets behind it. Lines with `!` differ. Look at `--seed 512 --trees 1` in a browser by keeping the page: `cargo run --release -p mosaic_layout --example css_pages -- <directory> 512 1`.

Then find out which of the three is wrong: the rule in section 10 of `docs/design/language.md`, the engine, or the CSS. The example writes the classes out on its own, without using code of the engine, so a mistake in one of them shows.

## What isn't a difference

- *Lines that exactly fit wrapped because the browser rounds.* Browsers lay out in steps of 1/64 px, so a line that exactly fits a third of 100px may wrap. The script recognizes this, lists those trees and doesn't count them. About 1 tree in 20,000.
- Trees with sticky views and a scroll whose content sticks out of the views in it, or that is smaller than its padding, are left out for that window size. A browser scrolls such a scroll differently; the document says how. The same goes for a scroll that is lower than its padding inside of something with `.baseline`.
