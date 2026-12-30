# Smaller pages with tooltips

Status: working
Updated: 2026-12-30 10:01 UTC
Paths: crates/mosaic_js/src/runtime.rs, crates/mosaic_js/src/explain.rs, crates/mosaic_js/src/code/view/, crates/mosaic_js/src/first/page.rs, crates/mosaic_js/runtime/, crates/mosaic_js/tests/left_out.rs

An `IconButton` has a tooltip, so nearly every page has the code for one. That code brought along much that only dialogs and popups need. The generator leaves it out now, and a few other things that usual pages don't use.

## Done

One commit for each. Each has tests in `left_out.rs` that the code is away where nobody needs it, and that it is there where somebody does.

- **Keys and presses for layers** (`141e9827d`): Escape, a press outside, keeping Tab inside, and places at the pointer. A tooltip has its own listener for Escape, and that stays.
- **The order of layers** (`2f766e610`), where there are only tooltips.
- **Looking at the places of siblings** (`2db408bc9`), where only layers go away. They have no siblings that move up.
- **Collapsing, and motions of their own for single properties** (`ff15fb5c5`).
- **A timer of the browser** for tooltips and long presses, in place of the list of all timers (`5e7713f3e`).
- **Templates with several nodes** in a first screen that is in the page (`882e79e28`).
- **The speed of springs** (`475c41430`), where no motion is a spring.
- **Fields of a pointer and facts about the window** that nobody reads (`7602d1e0a`): the position, the button, the held keys, the width, the height, and more.
- **Where a view is shown** (`b04d62c93`), if no view that is given to a component can change.

## Sizes

The script of a page in bytes, packed with gzip. "Before" is measured with the command that Tool 52723558208 built from `4b90c9a60`. **"After" is a simulation**: nothing has compiled this branch, so the same lines were taken out by hand in a copy of an older command. For `local/pinch` such a simulation was 23 and 48 bytes too low.

| Page | Before | After | Less |
| --- | --- | --- | --- |
| A counter with a `Button` | 1706 | 1515 | 11 % |
| A counter with an `IconButton` | 7092 | 4769 | 33 % |
| A form: two `TextField`, `Checkbox`, `Button`, an `if` | 9782 | 8698 | 11 % |
| A list with a search field, links and two routes | 9060 | 8823 | 3 % |

What the runtime does in them, as `mosaic build --explain-size` packs and names it. It packs each part after the others, so a part can change by some bytes although its code didn't:

| Part | `Button` | `IconButton` before | after |
| --- | --- | --- | --- |
| Tooltips | | 1.9 kB | 1.5 kB |
| Layers | | 1.5 kB | 739 B |
| Coming and going | | 838 B | 497 B |
| Focus and keys | | 577 B | 0 B |
| Clicks | 110 B | 39 B | 49 B |
| Numbers | 79 B | 55 B | 46 B |
| Colors and styles | | 41 B | 35 B |
| Views as values | 45 B | | |

| The five largest parts of the form | Before | After |
| --- | --- | --- |
| Presses and gestures | 843 B | 532 B |
| Moving siblings | 756 B | 191 B |
| Layouts | 698 B | 760 B |
| Focus and keys | 677 B | 679 B |
| Hovering | 521 B | 519 B |

| The five largest parts of the list | Before | After |
| --- | --- | --- |
| Focus and keys | 695 B | 671 B |
| Lists of views | 657 B | 649 B |
| Places | 619 B | 598 B |
| Presses and gestures | 505 B | 273 B |
| Texts | 264 B | 252 B |

The counter has only three parts: clicks (110 B, then 112 B), numbers (79 B, then 81 B), and views as values (45 B, then 29 B).

## What browsers do by themselves

Neither can be used yet. Mosaic supports the browsers of the last two years, now Chrome 131, Firefox 133 and Safari 18.2. The versions are from MDN's data:

| | Chrome | Firefox | Safari |
| --- | --- | --- | --- |
| `popover="hint"` | 151 | 153 | 27.3 |
| `position-anchor`, complete | 151 | 151 | 27 |
| `position-try-fallbacks` | 128 | 147 | 26 |

They would do two years after the last of these versions came out. `popover="hint"` would replace the listener for Escape and for other tooltips, and anchors the search for a side with room. The moment before a tooltip comes, and that it stays under the pointer, would still need code.

## How it was tested

- With the command of `4b90c9a60`, the programs of the new tests have no problems. That says nothing about the tests themselves.
- The four pages build with the simulated copies.
- `rustfmt`, and that the list of parts is the same in `runtime.rs` and `names.js`.

## Not confirmed

- **Nothing of this branch has been compiled, and no test has run**, neither in Rust nor in a browser. The sizes after the change have to be measured again with a built command.
- That a tooltip still does all of this in a browser: it comes after a moment, stays while the pointer is over it, closes with Escape, is there for the keyboard and for screen readers, finds a side with room, and works with text at 200 %. No code for these was taken out on purpose, but only reading says so.
- That a first screen in the page is taken over as before, with one node and with several.

## Questions

None.

## For others

- A page with a `Checkbox` never has its first screen in the HTML: `min_width: min(font.small.longest_word(label), 160px)` in `std/ui/fields.mos` measures text, which only a browser can. It also brings about 0.7 kB of packed code for layouts. CSS has `min-content` for the longest word. Whoever owns the library may want to decide that; it isn't changed here.
- Left for later, each small: the table of sides in `placeLayer`, listeners for a pointer that moves where nobody hears it, and `show` for a place whose view never changes.
