# A button that stays pressed says so to screen readers

Status: ready
Updated: 2026-12-31 01:29 UTC

Paths: `crates/mosaic_js/src/code/view/{element,meaning,plan}.rs`, `crates/mosaic_js/src/css/finish.rs`, `crates/mosaic_js/runtime/src/env.js`, and tests of `mosaic_js`.

## Done

- **A `Button` with `active` had `aria-checked` on every page where other buttons are links, and in every development build.** That means nothing for a button, so screen readers didn't say that it is pressed. It has `aria-pressed` now.
- Where only the running program knows the role, two functions of the runtime choose the attribute by it: `setPressed` when `checked` changes, and `setRole` when the role does, which takes along what the view already says. The first page is made by the same functions.
- The same fault where the role is always `button`, but the element can't be a `<button>`, because it has another control in it: it is repaired in the HTML.
- `checked:` in a style asks for both attributes where the role can change.
- The rule for forced colors no longer asks for `[role=button][aria-checked=true]`.

## How it was tested

- `a_button_that_stays_pressed_says_so` in `pages.rs` reads the first page: a `Button` alone, one beside a link, and a row with a button in it.
- The part `pressed` of `rules_between_the_parts` opens one that stays a button, one that is a link, and one that turns from one into the other and back, in Chromium, in a development and a release build.
- Both have passed in run 52873614731, with everything else in `mosaic_js`. The first pages that the Tool 52867921009 makes say `aria-pressed` for each button and `aria-checked` only for the link.

## What it costs

In a release build, compared with the state before: nothing for a program with plain buttons, with a list to choose from, or with a row that has a button in it. A program with a link that is `active` and no plain button has 59 bytes more (33 with gzip), and one with both 90 (35 with gzip).

## Not confirmed

- A `Button` with `active` and `href` keeps `aria-checked` as before. ARIA has no such state for a link: `selected`, which is `aria-current`, would say more there.

## Questions

None.

## For others

None.
