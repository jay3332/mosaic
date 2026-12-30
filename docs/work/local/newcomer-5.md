# Five programs of a newcomer, with everything of both machines

Status: ready, and tested since with all others: [all-next.md](all-next.md)
Updated: 2026-12-30 08:10 UTC
Paths: crates/mosaic_{base,check,cli,lsp,tools}, crates/mosaic_interp/tests/library, std/{core,ui}, docs/{guide,design}, spec

Five programs, written only from the guide, `mosaic docs`, `mosaic new` and what the command says: with the command of `six-4`, and without a look at the source or the tests. The source was only read afterwards, for the repairs. **Nothing in Rust has been compiled or run yet**, and the expected texts of new cases are written by hand.

## The programs

| Program | Tests | `audit` | Web | `prove` |
| --- | --- | --- | --- | --- |
| Notes, with commands, menus, shortcuts, settings and export | 4 of 5 pass. The fifth needs the repaired `TestFiles` | nothing failed | 115.3 kB | A line: 2 proved. The whole window: unknown |
| A walking diary, with places, and the last entry read aloud | 4 | nothing failed | 75.9 kB | The part with the voice: 2 proved |
| A client for a service, with a token in `secrets`, a stream and errors | 4 | nothing failed | 61.3 kB | An answer: 1 proved. The form for the key: unknown after 43 s |
| 2000 orders in a table, with a sum and an undo | 5 | nothing failed. Two tests stop at 320 px, where the table is a list without fields | 181 kB | The line with the sum: 1 proved, 1 unknown |
| A game for a gamepad and the keyboard | 4 | nothing failed | 49.1 kB | The menu: 1 proved, after a repair that `prove` had asked for |

The sizes are those of `app.js` as it is printed, not compressed. No program was opened in a real browser, with a real gamepad, voice or place.

## Done

| What was in the way | How it is now |
| --- | --- |
| "`--limit all` shows them" at the end of a long report, in commands that don't have `--limit` | `mosaic fmt` has it. All others say "`mosaic check --limit all` shows them". A test goes through all commands of `mosaic help --json`, so a new one has to be added to it |
| The fix for `deg` where a `float` is wanted always gave degrees. In a formula for distances, the result was 57 times too large | Two fixes, degrees and radians. Radians come first after `asin`, `acos`, `atan` and `atan2`. The same for `float(angle)` |
| "this is a `Date`, and a `Date` is expected" | A note says where each of the two is from: the library, or which module |
| `TestFiles` had no `save_as`: it gave `false`, and nothing said why | It writes where `choose_place` would |
| One `History` for several fields: a word could go on in the next field, and one undo took back both | `step` and `step_text` take a `field`. Guide 10 |
| `http.download`, `http.upload` and `http.subscribe` weren't found by `mosaic docs` | They stand on the page of `http` |
| Nothing in the library for the distance of two places | `place.distance(other)`, in meters. Guide 11, specification 15 |
| `needs.unused` for `window`, though `window.active` is used | A note says what is known without the service |
| `align` of a `Text`, `.spin_button`, `.start` and other names of gamepad buttons, `x.format(…)` | Hints for what is meant |
| A shown change that removes a line pushed the next one to another column | The line stays where it is. The editor uses the same code |
| `SelectionBar` in a `Row` reached 6.8 px out at 320 px with text at 200%, and `fill` alone didn't help | It can get narrower than its content |
| "format number" didn't find `float.text` | It does |

`audit` said that a test stops, but not at which size. The joined state has repaired this already, so only a test for it is new here.

**Breaking changes: none.**

## Where I had to guess

Most guesses were put right by the first message: a block as a value, `sorted_by`, `ago(value, now)`, `clock.now()` in a view, `lead` instead of `icon` in a `ListRow`, a comma before `let`, `refuse(401)` instead of a status in `finish`. The warning that browsers keep Ctrl+N for themselves was good, too.

Not repaired:

- `mosaic docs settings` doesn't lead to `MenuBar(settings: …)`, and `mosaic docs tray` doesn't say that there is no icon in the bar of the system. "launch at login" and "message box" find things that aren't meant.
- A `Found` in a test doesn't say that a button is `busy`. I looked for the hint "Loading".
- The guide advises against a list of places, which is right. A diary of walks needs one, and nothing says how to keep it well.
- The hint for `--limit all` names no path. After `mosaic test garden` from outside, it has to be `mosaic check garden --limit all`.

## How it was tested

- With the command of `six-4`: the new `History` with all 42 tests of `editing.mos`, on a copy, and `Place.distance` on a copy, with five distances that were calculated in Python.
- The places and messages in the new cases of the checker come from the old command, as far as it says the same. The new notes and fixes are written by hand. Both fixes for angles were put in and check without problems.
- Every command that prints a report was tried with 60 problems, except `run --target web`, `diff` and `fix`.
- `docs/guide/check.py` for chapters 10 and 11: 18 programs, no problems.
- `rustfmt --check` for all changed files, `dup-methods.py` (33, as before), and `mosaic fmt --check` for the library.

## Not confirmed

- Everything in `crates/`, also that it compiles.
- `TestFiles.save_as`, the narrower `SelectionBar` in the library itself (it was tried with `min_width: 0px` where it is used), and the sentences in the specification.
- `mosaic run --target web` showed nothing for a program with errors within 20 s. That can be how I read its output.

## Questions

- One example, if you want one: **the orders**. No other example has a table that people edit with the keyboard, one history for everything, and a sum that follows. About 250 lines, one file. Before that, the price should start at the same side as its title. It isn't in this branch.

## For others

**The prover refutes something that is right.** Here it says that "Play" is 242 px wide:

```mosaic
component Given {
  property action: string
  Column(align: .center, pad: 24px) { Button(on click {}) { action } }
  spec {
    given self.width in 320px..1200px
    given action == "Play"
    assert fits(self)
  }
}
```

With `Button(on click {}) { "Play" }` and without the property, the same is proved. From reading, not from a test: `text/letters.rs` limits how wide the letters of a constant are, and a property that a `given` makes equal to one doesn't get this limit. The guide says of refuted promises that they were really laid out, and this one can't have been with a usual font.

- `prove` takes long for ordinary parts, and then doesn't know: 182 s for a dialog with `Segments`, a `Slider` and a `Switch`, 43 s for a `Page` with one field and a button. "takes too long to decide" came after 7 s for a whole window. It would help to hear before how large a component may be.
- There is no icon in the bar of the system (tray) for programs that stay in the background, as many small notes apps do.
