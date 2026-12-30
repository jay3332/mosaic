# First screens with places left out

Status: working
Updated: 2026-12-30 22:20 UTC
Paths: crates/mosaic_js/src/first/, crates/mosaic_js/src/site/pages.rs, crates/mosaic_js/src/code/view/surroundings.rs, crates/mosaic_js/src/code/view/plan/sizes.rs, crates/mosaic_js/src/runtime.rs, crates/mosaic_js/src/explain.rs, crates/mosaic_js/runtime/src/block.js, crates/mosaic_js/runtime/names.js, crates/mosaic_js/runtime/README.md, crates/mosaic_js/tests/

The page of a program has its first screen as HTML, if that can be known when it is built. Two things kept too much out of it.

## Done

- **As wide as the window is enough** (`a2b406c32`). A component that asks for `self.width` had to be the whole window to know its width before the script runs. Now it is enough that it is as wide as the window: it and all that is around it are columns or boxes that fill the width, without padding, borders or limits at the sides. So a `SidebarLayout` with a bar above or below it has its sidebar in the page, as in `examples/apps/player`, and so has a footer that asks for its own width. The page then has a condition about `innerWidth`, as a `SidebarLayout` alone had before: who has a narrow window gets an empty page until the script runs, and not one with parts missing.

- **A text that needs the day, or a measured one, leaves out only its own place** (`6e94e3b45`, `10b645037`, and what came after them). One such text left the whole page empty before. How it works:

  1. **Not known, and going on.** The generated script is run at build time to make the HTML. Where it asks for the time or measures a text, an expression that only gives a value and changes nothing gets the value "not known", and the run goes on. Whether it changes something is looked up in the script itself: assignments to variables of others, changed lists, calls that aren't clear. What isn't certain counts as a change, and then the next larger part is left out.
  2. **Holes.** A text, attribute or style that isn't known leaves its node as the template has it. If it isn't known which branch of an `if` or how many items of a `for` there are, there is nothing but the comment `<!--?-->` in that place. The script makes these blocks anew instead of looking for them in the page.
  3. **Room.** Around each hole, the smallest element is looked for whose size doesn't depend on what is in it: a fixed size, a part that scrolls, or a text of one line. It gets `visibility:hidden` until the script has filled it in the same turn. So nothing wrong is seen or read out, and no button or heading without a text. In a column that begins at the top, what is above the hole stays too, because only what is below it can move. A `Scroll` that takes what is left can stand between them, if what is in it begins at its top: then only its height changes, and a bar can appear in a very low window. What a component only shows when it knows its own size, or places itself, counts as a hole on such a page. If nothing is left to be seen, the page is empty as before.
  4. **The script.** Only a program with such a hole has the few lines for it. The program is generated without them first, and once more only if the time or a measured text was the reason for an empty page. All others stay as they are, byte by byte.
  5. **Without a script.** A page with a hole always keeps its script, so pages without one don't change.

What this does for four programs, in bytes with gzip. Before is `0ed2f06da`, after is the same with this branch.

| Program | Page | Script | What is there before the script |
|---|---|---|---|
| `board` | 182 → 2023 | 54955 → 55622 | the heading and its button |
| `mail` | 245 → 2280 | 42227 → 42909 | the sidebar |
| `dashboard` | 191 → 3579 | 42082 → 42767 | the sidebar without its footer |
| `jetsnack` | 192 → 192 | 55063 → 55063 | nothing, as before |
| a small page with one date | 714 → 850 | 4515 → 4843 | all but the date |

The script of the small page grows by about 700 bytes before compression. About 560 of them are the code that takes over a page that is there, which every page with a first screen and a script has. About 140 are for the places left out. A small page without a script, one with a button, `counter` and `todo` have no such place, and stay the same byte by byte.

## How it was tested

- `9eb35a2e0` was compiled (Tool 52849934757), and the sizes above and what the pages show come from it.
- `a2b406c32`: `what_is_as_wide_as_the_window_needs_no_script` in `tests/pages.rs` has programs that gain and programs that must not, and `tests/programs/pages.mos` has such a component for the comparison in a browser.
- The texts that need the day and the measured ones have tests in `tests/pages.rs`, `src/first/room.rs` and, in a browser with a wide and a narrow window, `first_screens_with_places_left_out` in `tests/views.rs`. The programs of the tests pass `mosaic check`.

## Not confirmed

- No test of this branch has run. So it isn't confirmed that nothing moves when the script comes.

## Questions

None.

## For others

Nothing.
