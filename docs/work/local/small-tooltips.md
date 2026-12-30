# Smaller pages with tooltips

Status: working
Updated: 2026-12-30 15:37 UTC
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

The script of a page in bytes, packed with gzip. "Before" is the command built from `5921da79d`, which has nothing of this branch. "After" is the one that Tool 52740920107 built from `a90922527`, which has an older state of everything else.

| Page | Before | After | Less |
| --- | --- | --- | --- |
| A counter with a `Button` | 1706 | 1522 | 11 % |
| A counter with an `IconButton` | 7092 | 4780 | 33 % |
| A form: two `TextField`, `Checkbox`, `Button`, an `if` | 9826 | 7770 | 21 % |
| A list with a search field, links and two routes | 9083 | 9063 | 0.2 % |
| Something to zoom | 10626 | 8678 | 18 % |
| Something that hears the wheel | 1595 | 1434 | 10 % |

The simulation that stood here before said 3 % for the list. It was wrong.

## The first screen without the script

`Checkbox` measured its label so that, beside other things, it never gets narrower than its longest word, and breaks only a word longer than 160px. Only a browser can measure, so the whole page waited for the script. CSS has no way to say "as wide as the longest word, but at most 160px" that all supported browsers know. So on a page the new `WholeWords` adds the words a second time, 0px high and unseen, with that greatest width. Its place is then never narrower. Screen readers skip it, and it can't be selected. In other programs it measures as before.

- **Numbers, amounts, dates and codes** have no greatest width: a text with a digit in it stays whole as long as there is room, and breaks only where it would stick out otherwise.
- **A `Stat` looks as before**, but for one that is wider than all the room it has: its value breaks there instead of sticking out.
- **A word of more than 240px in the title of a `Section`** can break now if something stands beside it. The docs of `Section` say so.
- `mosaic tree` and the screen that a failed test prints leave the second copy out: a text that is hidden from screen readers, 0px high and has an opacity of 0. Any other hidden or faint view has its line as before.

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
| `Tree` | a color mixed from two of the theme, in any program | there, repaired in the compiler | 7699 | 7551 |
| `Donut` | measured text, in a `layout` of its own that needs the number | waits | 10110 | 10110 |
| `Calendar` | what day it is | waits | 18619 | 18619 |
| `Countdown` | the time | waits | 7950 | 7950 |
| a text of the program with `longest_word` | measured text | waits | 2615 | 2615 |

All others that were tried have it, 82 of them, among them `Switch`, `Select`, `TextField`, `Table`, `Tabs`, `ListRow`, `NumberField` and `DateField`. A `Chart` is there without what is painted in it.

## What browsers do by themselves

Neither can be used yet. Mosaic supports the browsers of the last two years, now Chrome 131, Firefox 133 and Safari 18.2. The versions are from MDN's data:

| | Chrome | Firefox | Safari |
| --- | --- | --- | --- |
| `popover="hint"` | 151 | 153 | 27.3 |
| `position-anchor`, complete | 151 | 151 | 27 |
| `position-try-fallbacks` | 128 | 147 | 26 |

They would do two years after the last of these versions came out. `popover="hint"` would replace the listener for Escape and for other tooltips, and anchors the search for a side with room. The moment before a tooltip comes, and that it stays under the pointer, would still need code.

## How it was tested

- Try 52776722784 on `8457c4b92`: everything in `mosaic_interp` and `mosaic_check` passed, with the new test for numbers of ten digits. One test of `mosaic_tools` failed because of this branch, `settings_are_the_same_on_a_device`. It is repaired in `406f67063`, and hasn't run again.
- 11 controls beside a long sentence, in 7 widths, with usual and with twice as large text: everything is at the same place as before, but for numbers, a `Stat` wider than its row, and titles of a `Section` over 240px. The same for 84 titles of a `Page`.
- `mosaic test`, `mosaic tree` and the stage say that they are a page, so they never take the branch for other programs. That one was compared with a copy of the library whose condition is turned round.
- The first screens of the table, with the command of Tool 52740920107.

## Not confirmed

- What `tests/controls.rs` tries in a browser: `words.mjs` compares measured views with those that the browser sizes, and `tips.mjs` looks at tooltips. The first run with them is Try 52776543406.
- That a first screen in the page is taken over as before, with one node and with several.
- That the text of a scene leaves out what only measures (`c657eab1f`), and the repair in `406f67063`: no run has compiled them.

## Questions

None.

## For others

- **The sidebar of a `SidebarLayout` isn't in the first screen**, as nothing is that a component shows or leaves out by `self.width`. It comes when the script knows the width. The rest of the page is there. This needs rule 3 of `docs/design/websites.md`, in the compiler.
- Left for later, each small: the table of sides in `placeLayer`, listeners for a pointer that moves where nobody hears it, and `show` for a place whose view never changes.
