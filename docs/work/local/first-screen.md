# First screens with places left out

Status: working
Updated: 2026-12-30 18:33 UTC
Paths: crates/mosaic_js/src/first/, crates/mosaic_js/src/site/pages.rs, crates/mosaic_js/src/code/view/surroundings.rs, crates/mosaic_js/src/code/view/plan/sizes.rs, crates/mosaic_js/src/runtime.rs, crates/mosaic_js/src/explain.rs, crates/mosaic_js/runtime/src/block.js, crates/mosaic_js/runtime/names.js, crates/mosaic_js/runtime/README.md, crates/mosaic_js/tests/

The page of a program has its first screen as HTML, if that can be known when it is built. Two things kept too much out of it.

## Done

- **As wide as the window is enough** (`a2b406c32`). A component that asks for `self.width` had to be the whole window to know its width before the script runs. Now it is enough that it is as wide as the window: it and all that is around it are columns or boxes that fill the width, without padding, borders or limits at the sides. So a `SidebarLayout` with a bar above or below it has its sidebar in the page, as in `examples/apps/player`, and so has a footer that asks for its own width. The page then has a condition about `innerWidth`, as a `SidebarLayout` alone had before: who has a narrow window gets an empty page until the script runs, and not one with parts missing.

## The plan for the day and for measured texts

Today one text that needs the day leaves the whole page empty: in `board`, `calendar` and `mail`. The same goes for one measured text, in `dashboard` and `jetsnack`. After this, only its own place is empty.

1. **Not known, and going on.** The generated script is run at build time to make the HTML. Where it asks for the time, the run ends now. Instead, an expression that only gives a value and changes nothing gets the value "not known", and the run goes on. Whether it changes something is looked up in the script itself: assignments to variables of others, changed lists, calls that aren't clear. What isn't certain counts as a change, and then the next larger part is left out.
2. **Holes.** A text, attribute or style that isn't known leaves its node as the template has it. If it isn't known which branch of an `if` or how many items of a `for` there are, there is nothing but the comment `<!--?-->` in that place. The script makes these blocks anew instead of looking for them in the page.
3. **Room.** Around each hole, the smallest element is looked for whose size doesn't depend on what is in it: a fixed size, a part that scrolls, or a text of one line. It gets `visibility:hidden` until the script has filled it in the same turn. So nothing wrong is seen or read out, and no button or heading without a text. In a column that begins at the top, what is above the hole stays too, because only what is below it can move. A `Scroll` that takes what is left can stand between them, if what is in it begins at its top: then only its height changes, and a bar can appear in a very low window. What a component only shows when it knows its own size, or places itself, counts as a hole on such a page. If nothing is left to be seen, the page is empty as before.
4. **The script.** Only a program with such a hole has the few lines for it. The program is generated without them first, and once more only if the time was the reason for an empty page. All others stay as they are, byte by byte.
5. **Without a script.** A page with a hole always keeps its script, so pages without one don't change.

The texts that need the day come first, then the measured ones, each as a commit of its own.

## How it was tested

- `a2b406c32`: `what_is_as_wide_as_the_window_needs_no_script` in `tests/pages.rs` has programs that gain and programs that must not, and `tests/programs/pages.mos` has such a component for the comparison in a browser. The programs of the tests pass `mosaic check`.

## Not confirmed

- Nothing of this branch has been compiled, and no test of it has run. That goes for the texts that need the day and for the measured ones, with their tests in `tests/pages.rs`, `tests/views.rs` (`first_screens_with_places_left_out`, in a browser) and `src/first/room.rs`.
- The sizes of `board`, `mail`, `dashboard` and `jetsnack` before and after have to be written down here when there is a command with it.

## Questions

None.

## For others

Nothing.
