# Smaller pages with tooltips

Status: working
Updated: 2026-12-30 11:09 UTC
Paths: std/ui/basics.mos, std/ui/fields.mos, std/ui/navigation.mos, std/ui/overlays.mos, crates/mosaic_js/src/css/look.rs, crates/mosaic_js/src/first/visitor.rs, crates/mosaic_js/tests/controls.rs, crates/mosaic_js/src/runtime.rs, crates/mosaic_js/src/explain.rs, crates/mosaic_js/src/code/view/, crates/mosaic_js/src/first/page.rs, crates/mosaic_js/runtime/, crates/mosaic_js/tests/left_out.rs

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

## The first screen without the script

`Checkbox` measured its label so that, beside other things, it never gets narrower than its longest word, and breaks only a word longer than 160px. Only a browser can measure, so the whole page waited for the script. CSS has no way to say "as wide as the longest word, but at most 160px" that all supported browsers know. So on a page the new `WholeWords` adds the words a second time, 0px high and unseen, with that greatest width. Its place is then never narrower. Screen readers skip it, and it can't be selected. In other programs it measures as before.

One page for each component, without anything else on it. Bytes are packed with gzip, before with the command of `4b90c9a60`, after with the library of this branch in the same command, so without the nine changes above.

| Component | Why its page waited | Now | Script before | After |
| --- | --- | --- | --- | --- |
| `Checkbox` | measured text | there | 6224 | 5242 |
| `RadioGroup` | measured text | there | 7959 | 6804 |
| `Slider` | measured text | there | 7857 | 7069 |
| `Stat` | measured text | there | 2834 | 0 |
| `Section` | measured text | there | 3176 | 0 |
| `MenuButton` with words | measured text | there | 13844 | 12859 |
| `Submenu` | the `MenuButton` around it | there | 15929 | 14966 |
| `Page` | the page was there, but **without its title and buttons**: they waited for `self.width` | there | 6967 | 4856 |
| `Tree` | a color mixed from two of the theme, in any program | repaired in the compiler, not measured yet | 7699 | |
| `Donut` | measured text, in a `layout` of its own that needs the number | waits | 10110 | 10110 |
| `Calendar` | what day it is | waits | 18619 | 18619 |
| `Countdown` | the time | waits | 7950 | 7950 |
| a text of the program with `longest_word` | measured text | waits | 2615 | 2615 |

All others that were tried have it, 70 of them, among them `Switch`, `Select`, `TextField`, `Table`, `Tabs`, `ListRow`, `NumberField` and `DateField`. A `Chart` is there without what is painted in it.

**One thing looks different**, in `Stat` and `Section`: a word longer than 240px that stands beside something else in a `Row` breaks now, where it took its full width before and pushed the rest away or out of the window. With usual text such a number has about 17 digits. With text at 200 %, `$1,204,000.00` is one.

## What browsers do by themselves

Neither can be used yet. Mosaic supports the browsers of the last two years, now Chrome 131, Firefox 133 and Safari 18.2. The versions are from MDN's data:

| | Chrome | Firefox | Safari |
| --- | --- | --- | --- |
| `popover="hint"` | 151 | 153 | 27.3 |
| `position-anchor`, complete | 151 | 151 | 27 |
| `position-try-fallbacks` | 128 | 147 | 26 |

They would do two years after the last of these versions came out. `popover="hint"` would replace the listener for Escape and for other tooltips, and anchors the search for a side with room. The moment before a tooltip comes, and that it stays under the pointer, would still need code.

## How it was tested

- 11 controls beside a long sentence, in 7 widths, with usual and with twice as large text, natively: everything is at the same place as before, but for the words above. The same for 6 titles of a `Page`.
- With the command of `4b90c9a60`, the programs of the new tests have no problems. That says nothing about the tests themselves.
- The four pages build with the simulated copies.
- `rustfmt`, and that the list of parts is the same in `runtime.rs` and `names.js`.

## Not confirmed

- **Nothing of this branch has been compiled, and no test has run**, neither in Rust nor in a browser. The sizes after the change have to be measured again with a built command.
- What `tests/controls.rs` tries in a browser: `words.mjs` compares 100 pairs of a measured view and one that the browser sizes, and `tips.mjs` looks at tooltips.
- That a tooltip still does all of this in a browser: it comes after a moment, stays while the pointer is over it, closes with Escape, is there for the keyboard and for screen readers, finds a side with room, and works with text at 200 %. No code for these was taken out on purpose, but only reading says so.
- That a first screen in the page is taken over as before, with one node and with several.

## Questions

None.

## For others

- **The sidebar of a `SidebarLayout` isn't in the first screen**, as nothing is that a component shows or leaves out by `self.width`. It comes when the script knows the width. The rest of the page is there. This needs rule 3 of `docs/design/websites.md`, in the compiler.
- `WholeWords` is a new component of the library. Other crates may have texts of trees or lists of components that change with it; only `mosaic_js` is run for this branch.
- Left for later, each small: the table of sides in `placeLayer`, listeners for a pointer that moves where nobody hears it, and `show` for a place whose view never changes.
