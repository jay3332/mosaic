# Hunting, second part: programs with views on the web

Status: working
Updated: NOW UTC
Paths: `crates/mosaic_fuzz`, this report

On [the third machine](machine-3.md), a container with Linux and 4 cores. The branch has the shared branch of 17:41 on 25 December (`603096592`).

## Done

### Scripts of `ui` programs in JavaScript

`page` and `page-dev` are two more parts of `mosaic-fuzz` with the feature `js`: random programs with views as pages, for release and for development. The generator makes a page of their own tests. Node plays them with the small stand-in for a browser that `mosaic_js/runtime/dom` has. What they print, and how they end, is compared with the model of turns and with the interpreter. About 27 programs in a second.

What it found is corrected, each in a commit of its own:

- A component on the web was made before the `let`s that its content reads.
- The default of a context was missing in a page in which nothing provides it.
- The theme that a component is given wasn't in force for its own code.
- `for n in from..to` over `int64` went wrong in views, because these numbers are of another kind in JavaScript.
- A service was left out if nothing but one of its states that can stop would be noticed.
- Tab didn't stop at views with a `tab_index` above 0 first.
- The number of presses (`clicks`) was that of the browser, which only counts clicks.
- A sign of several code points, such as 👍🏽, was no key for a character.
- **The mouse of a test** computed where a view is, and went there. If something else got smaller because the mouse left it, the view was somewhere else by then, and its neighbour heard the click. That was so in the interpreter and in native programs. The mouse goes after the view now, up to three times.

### Optionals of optionals

- `nested` is a kind of random programs of its own: they have `T??` and `T???` everywhere. The other kinds have none any more, so these don't hide the rest.
- What the kind found: `a ?? if c { b } else { none }` with an optional in an optional took the second rule of chapter 5 at once, and not the first one first. A right program was refused with "this is an `int???`, and an `int??` is expected". Corrected in `mosaic_check/src/body/optional.rs`.

### Mistakes

- A rule can name other messages that are right too: `=== match.pattern_type or=type.optional`.
- Four rules, and what the fuzzer expects of them: RULES
- `type.too_large` has a rule.
- An `if` without `else` that a lambda gives is no mistake for the fuzzer any more, until question 3 of [`messages-6`](messages-6.md) is answered: `[1].map(x => if x > 1 { 3 })` makes a list of `void` today.

### In the tests of the crate

`cargo test -p mosaic_fuzz --features js` runs the corpus as pages too, and some random programs of each kind.

## How it was tested

TESTS

## Questions

None.

## For others

**Changes outside of `mosaic_fuzz`**, which were the corrections of what was found. Each is a commit of its own with a program in `corpus` or in `crates/mosaic_js/tests/programs/views.mos`:

- `mosaic_js/src/code`: `calls.rs` (a service whose state can stop), `view/place.rs` (ranges of `int64`), `view/plan.rs` (imports that nothing used). The board says to leave `mosaic_js/src` alone, and these are small.
- `mosaic_js/runtime/src`: `hands.js`, `focus.js`, `event.js`.
- `mosaic_interp/src/testing/hands.rs`: the mouse that goes after a view. Native programs use the same file.
- `mosaic_check/src/body/optional.rs`: `??` with branches.

**A sentence for chapter 19**, "Searching", after "Before the mouse goes to a view, each `Scroll` around it moves as little as needed to show it.": "If the view is somewhere else when the mouse has come, because something that the mouse has left is smaller now, the mouse goes there too."

**Known, and for others:**

- `let` of a view that nobody reads and that stops: a page stops, the interpreter doesn't (`mosaic-fuzz run ui --from 2310949 --count 1`). `attack-14-15-fixes` decides that such a value only stops where it is read.
- Shift+Tab after a row that had the focus was replaced goes to another view in a page (`--from 2310017`).
- `views.mos`, "the content of a component reads a `let` that changes", stops with `list.index` in `mosaic test`, because `0..3` clicks a fourth button and there are only three by then. It was so before this branch.

## To go on

`CARGO_PROFILE_RELEASE_PANIC=unwind cargo build --release -p mosaic_fuzz --features js`, then `mosaic-fuzz run ui --from 2340000 --count 1000 --parts interp,page`. Make each finding small with `mosaic-fuzz shrink ui <seed> --parts interp,page`. Seeds up to 2,340,000 have been used.
