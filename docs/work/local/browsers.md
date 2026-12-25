# Every example in Firefox and Safari
Status: handed over
Updated: 2026-12-25 21:36 UTC
Paths: this report and its folder; `crates/mosaic_js/tests` where they start a browser; small corrections in `crates/mosaic_js/src/css`, `crates/mosaic_js/src/code/view/plan.rs`, `element.rs` and `crates/mosaic_js/runtime`; `docs/design/css-mapping.md`

On [the fourth machine](machine-4.md), which hands over. This is the first half: the tests run in three engines, and what they and the comparison of all examples have found so far is corrected. It can be joined as it is. What still differs stands under *What still differs in Firefox and Safari*, with a small program for each, and the second half under *What is left*.

## Done

**Tests in three engines.** `MOSAIC_ENGINE=firefox`, `webkit` or `safari` runs `shows_the_same`, `every_example_is_a_page` and the `test` blocks there, with WebDriver in place of Playwright (`tests/browser/driver.mjs`). So real Safari can do the same steps, and each engine says itself which role and label something has. `MOSAIC_ALL=1` compares every example and a page with every component with the interpreter, at 1100 by 800 and at 390 by 844; `MOSAIC_ONLY=calendar` takes one of them. `every_example_is_a_page` opens each example in the usual run, in 12 s.

**The three engines see the same fonts**, otherwise every width differs. Firefox's processes for pages may only read some folders, so it took another font for `assets/fonts` without a word (the driver allows that folder now), and for a page in Arabic it took one for that also for Latin letters (`fonts.conf`, the alias for `sans-serif`). Several Firefoxes at the same time each take a port of their own. And the driver asks for roles in groups, because WebKitGTK's driver breaks connections off if there are thousands.

**Mistakes in pages**, each in a commit of its own:

| What was wrong | Now |
| --- | --- |
| A child of a `layout` had the width that the layout gave it also while it was asked how wide it wants to be | It is measured with its own width (`arrange.js`, `.rel > .w`) |
| A `layout` that leaves out a child was arranged again and again, so a test ended with `turn.endless` | The real size of each child is remembered |
| `animate` was `transition: all`. So it also moved what the script writes: whether a `layout` hides a view, places of layers, tracks. In `jetsnack`, the buttons of a hidden page could still be reached | `animate` names the properties that the view itself changes |
| **What is around a component whose root is under an `if` was as wide as the window.** `Segments` in `calendar` was 240px wide in place of 132px, and everything in a `Field` too, against chapter 11 | The plan knows when each root of a component is there, and rules with `:has` say it. Nothing to do at run time |
| A function that shows views and is given to a component stood in the script twice | Once |
| A `live` view that is there when the page opens was read twice | `announce` speaks only of what appears later |
| A canvas without a label is an image without a name for Chromium | `role=none`, as it is for the interpreter |
| Safari says nothing of a list whose `<ul>` has no bullets | `role=list` |

**Sizes of pages**, `mosaic build -t web`, raw and with `gzip -9`, before `animate` was changed and now:

| | before | now |
| --- | --- | --- |
| hello.mos | | 1297 / 742 |
| counter.mos | 13256 / 5966 | 12903 / 5944 |
| todo.mos | 64589 / 24747 | 64588 / 24753 |
| settings.mos | 91321 / 32547 | 91265 / 32601 |
| dashboard.mos | 98560 / 37431 | 98710 / 37461 |
| apps/notes | 160265 / 56985 | 160365 / 56986 |
| apps/calendar | 135221 / 47679 | 135547 / 47828 |
| apps/chat | 88525 / 33966 | 88625 / 33979 |
| ports/conduit | 259227 / 86473 | 259567 / 86589 |

The larger ones have a few rules more, because what is around a component that is sometimes empty has to be right.

## How it was tested

On the fourth machine (4 cores, Linux, other builds beside it), with the shared branch of 18:32 UTC and `attack-fix-layout` taken in:

- `cargo test -p mosaic_js --no-fail-fast` in Chromium: all green but `rules_between_the_parts`, whose page with pictures isn't ready after 30 s. It is red on the shared branch too (`Whole` 51827584302, job *Web*). `states_look_as_if_written_down` was red in that run and ran again after its correction: green.
- `cargo clippy` with `-D warnings` for `mosaic_js`, `mosaic_interp` and `mosaic_layout`, and `cargo fmt --check`: green.
- `cargo test -p mosaic_js --test views`: 10 of 10 green in Chromium, in Firefox 162 (174 s) and in WebKitGTK 2.52.6 (126 s). In WebKitGTK, places sideways may be 12px off in place of 6, see 3 below.
- `MOSAIC_ALL=1` with `shows_the_same`, so all examples and the page with every component against the interpreter: red, as before. In Chromium, 24 of the 76 pages differ from the interpreter, all for what is listed under *What is left*. In Firefox the same but for `sheet`. This test names only the first difference of a page, so what it has written for the red pages was also compared between Chromium and Firefox as a whole (`cross.py`, 6px): 4 and 5 of the table below, and three texts that were still on their way in one of the two. In WebKitGTK, at 1100 by 800, 1 to 3 of the table come on top, and the name in `mail`; there the red pages were not compared as a whole.
- **Not checked:** WebKitGTK at 390 by 844, because its window doesn't get narrower than 450px. And real Safari: everything here about Safari is from WebKitGTK, which has the same engine for pages but not the same fonts, files and window.

## What still differs in Firefox and Safari

All of it that these runs have found. The programs are in [`browsers/differs/`](browsers/differs), and each has been built and asked in all three engines.

| | Program | Chromium | Firefox | WebKitGTK |
| --- | --- | --- | --- | --- |
| 1 | [`save.mos`](browsers/differs/save.mos): a button that writes a file. `commander` opens with this message, and `syncups` with "An error occurred" | "saved" | "saved" | "undefined is not an object (evaluating 'navigator.storage.getDirectory')" |
| 2 | [`list.mos`](browsers/differs/list.mos): a `Column(role: .list)` with buttons in it, like the records in `player` | a list | a list | a group, because no list item is inside |
| 3 | [`labels.mos`](browsers/differs/labels.mos): "Delete account" on a button | 100.8px | 100.8px | 106.9px |
| 4 | [`picture.mos`](browsers/differs/picture.mos): an `Image` that can't be loaded | an image with its label | its label, but no role | an image with its label |
| 5 | [`narrow.mos`](browsers/differs/narrow.mos): a `Text` without any width, as in `orca` in a narrow window | 308px high | 356px | 356px |

1. **Files** are the only one that takes something away from people. `runtime/src/service.js` uses `navigator.storage.getDirectory()` (`withFile`) and `createWritable()` (`writeFile`). WebKitGTK 2.52 has no `navigator.storage` at all. Safari has it, but as far as I know `createWritable` only since version 26, so somebody with an older one can read files and not save them. What to do: keep files in IndexedDB where one of the two is missing, and in any case say `FileError` in words that a person understands.
2. **Lists without list items.** ARIA wants a `listitem` in every `list`, and WebKit takes it at its word: it says "list" when it is asked first, and "group" as soon as it has seen what is inside. So VoiceOver probably doesn't say how many there are. What to do: a warning of `mosaic check` for a child of a view with the role `.list` that has another role, and `role: .list_item` around the tiles in `player`.
3. **Widths of letters** are a matter of WebKitGTK, not of pages: it makes each letter a whole number of pixels wide. At 14px and medium weight, `e` is 9px in place of 8.2, and `l` 4 in place of 3.5. Hinting, `text-rendering` and the scale of the screen change nothing. Safari is said to have fractions there, which a run on a Mac will show. So the test allows more only for `webkit`, not for `safari`.
4. **A picture that isn't there** is read out as its text in Firefox. This is how Firefox treats every `<img>` without a picture, and nothing is lost. With `role=img` on it, it says "image". I would leave it.
5. **A text without any width** has each letter on a line of its own in all three, and Chromium puts a space beside the next letter. Nobody can read it either way, and the interpreter keeps it on one line. I would leave it.

In `mail`, WebKitGTK also reads the name of a message without a space between the checkbox and the sender ("…from the harborMina Okafor"). I have not found the small program for this: a plain row with a checkbox and two texts has its spaces in all three.

## What is left

In this order. The tools are in [`browsers/`](browsers): `engines.mjs` writes what each element of a page is in the engine of `MOSAIC_ENGINE`, and `differ.py` compares two of them; `lists.py` compares what `shows_the_same` has written with the interpreter; `cross.py` compares what it has written in two engines; `dom.mjs` and `ids.mjs` print boxes. All need `MOSAIC=<this repository>`, `NODE_PATH=$(npm root -g)`, and `xvfb-run` for Firefox and WebKitGTK.

1. **Make `MOSAIC_ALL=1 cargo test -p mosaic_js --test views -- shows_the_same` green in Chromium.** These still differ from the interpreter, for reasons that are mistakes of the comparison or of the interpreter, not of pages:
   - The page with every component: a `Text` with a link in it is several pieces for a browser. `look` in `shows.mjs` joins pieces of one `Text` only if nothing is between them.
   - `calendar`, `compass`, `conduit`: large headings are 6 to 10% wider in the browser. Through fontconfig it gets Inter in the shape for 14px at every size, whatever `font-optical-sizing` says, and the interpreter takes the shape for the size. An `@font-face` for tests would give both the same.
   - `glow`: a `Text` that the interpreter leaves out ("0 documents"). Look at `access/walk.rs` first.
   - `orca`, `piano_roll`: a `Text` with a `label`. The browser says the text, the interpreter both.
   - `sheet`: its sliders have no value, so Chromium says 50, and Firefox and WebKitGTK nothing. The example should give them one.
   - `drawing_board` at 390 by 844: the page has the hidden place from which `announce` speaks, and the interpreter has none. `look` should leave out what is in `.away`.
   - `sonner`: a message is still on its way in.
   - `stack` is random, `ray_weekend` and `seven_guis` show the time, and `sqlime` needs functions in C. They need a line in the list of what is left out.
2. **The table above**, files first. This is also the first thing for *older versions*, whose list so far is at the end of `css-mapping.md`.
3. **Real Safari** on GitHub's Macs: `sudo safaridriver --enable`, then `MOSAIC_ENGINE=safari cargo test -p mosaic_js --test views`. Never tried. The six points of [`safari.md`](safari.md) belong here.
4. **A job for each engine in `whole.yml`.** Firefox: the browser and `geckodriver` are on GitHub's Ubuntu. WebKitGTK: `apt-get install webkit2gtk-driver`, and `xvfb-run -a` in front.
5. **Phone and touch**, and the scripts that still know only Chromium: `behind.mjs`, `first.mjs`, `pixels.mjs`, `platform.mjs`, `tests/places/*.js`, `leaving.js`, `seams.js`, `css/*.js`.

## Questions

1. **What `Avatar` is called by those around it.** Chapter 19 says that a name from the content has "the texts and the labels of pictures inside". An `Avatar` without a picture is a `Box(role: .image, label: name)`, which `Known::texts` in `mosaic_scene/src/access/walk.rs` and `texts_inside` in `mosaic_interp/src/testing/tree.rs` don't count, and browsers do. I propose to count every view with the role `.image` and a label. Until then, `is_same` in `tests/views.rs` lets both pass.

## For others

- **`attack-fix-layout` is in this branch**, up to its last commit, because both change what `css-mapping.md` says about `self.width`. Whoever joins this one has that one too, and nothing is left to solve between them.
- **`race-web`** collides in `css/mod.rs` and `css/setting.rs`, and changes `plan.rs` beside `write_styles`. What to keep: `Setting::moves` is a list of names now (`would_move` is gone), and `write_styles` puts each view of a call into its parent with the count and the choices of `Plan::shown`.
