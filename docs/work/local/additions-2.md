# More of the additions: today, contexts, guards, times, storage

Status: working
Updated: 2026-12-28 16:00 UTC
Paths: `docs/design/additions.md`, `crates/mosaic_syntax`, `crates/mosaic_check`, `crates/mosaic_ir`, `crates/mosaic_interp`, `crates/mosaic_js`, `crates/mosaic_c`, `crates/mosaic_rt`, `crates/mosaic_preview`, `std/core`, `std/ui/dates.mos`, and the specification, guide, skill, examples and tests for these

## Done

- 5: `clock.today`, and the warning `clock.old_date`.
- 11: `context today: Date` without a value, `context.missing`, `provide.outer`, and `provide` of a context in an `app`.
- 1: `on key(k) if …`, several of them in one view, `event.guard`, and `k.shortcut("z", shift: true)`. `k.shortcut("z")` is now the one without Shift.
- 6: `mosaic fmt` writes `on open(e) => open(e)` as `on open`. The sources of the library, the examples and the site have this form now.
- 13: a time can be typed into a `TimeField`: "9", "930", "9:30", "9:30 pm". It is told on Enter and when the focus leaves.
- 2: `focus.to` with a computed `id` that finds nothing is said by `mosaic test` and in the console of the browser in development.
- 10: `storage.save(key, value)` and `storage.load(key)` for any plain value. `get` and `set` stay for texts.

**Left out**

- 1, the order of keys: it changes what existing pages do with Space and the arrows, and one property for the edge between a control and what is around it isn't enough. Section 1 of the design has the reasons.
- 4, `offset_x: 50%`: only the layout knows the length, so painting, hit testing, motion, the prover and the styles of JavaScript all have to learn it. Section 4 of the design has the list.

## How it was tested

TESTED

## Questions

- `storage`: `load` and `save` for values beside `get` and `set` for texts, or `get` and `set` for values and `read` and `write` for texts, as the design had it? Later the change would lose what people have stored.
- Typing into a `TimeField`: the design had both a list on Down and steps with Up and Down. Down opens the hours and minutes, and Up does nothing. Is that right?

## For others

- `editors/tree-sitter-mosaic/grammar.js` knows conditions of handlers, but its `src/` has to be made again with Node.
- `mosaic render`, `mosaic explore` and the previews can't give a value for a context that has none, and `mosaic docs` doesn't say which one a component needs.
- `effect.hidden` doesn't name the event that a property needs.
- `storage.load` in a test asks the storage of the test, also where a variable `storage` holds a `TestStorage`: functions beside a service can't be called on an implementation.
- `spec/check_grammar.py` finds one problem that was there before: `04-types.typ`, block at line 781.
