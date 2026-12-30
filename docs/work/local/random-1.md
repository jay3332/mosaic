# Random programs on the common state

Status: working
Updated: 2026-12-30 09:47 UTC
Paths: crates/mosaic_fuzz, crates/mosaic_js/runtime, and what a mistake that was found needs

## Done

- **The two failures of the last whole run.** `every_mistake_of_the_tables_is_found`: the checker broke off at a `layout` without `arrange` beside a test with a theme. `old_mistakes_stay_away`: `keys_in_a_table.mos` had two causes on pages, `focused` was only true for the view itself, and `focus.to` gave the keyboard to a box that isn't `focusable`. Others had repaired both at the same time, and their form is the one that stays. What was missing in it:
  - Chrome tells at once that a view without `tabindex` has lost the focus, in the middle of a turn. So `blur` ran although `focus.to` led on to what is inside. Now that waits for the end of the turn, and a view that isn't `focusable` any longer loses the focus there, as in the scene.
  - The stand-in for a browser didn't leave the room that long lists ask for, so Home in a table with 300 rows found no row.
- **Chromium.** The part `page-chromium` runs the page of a random program in a real browser.
- **New parts of random programs:** secrets, gamepads, speech, places, notifications, menu bars with settings and shortcuts, commands of windows, tables, row lists, trees, tooltips, and values that are put off.
- **Mistakes of random programs themselves:** an expression with a lambda in it counted as one that needs something around it, so a program could stop while it was checked. A program whose test shows another component than `App` was compared with a window that wasn't there.
- **Files on pages.** `files.remove` right after `files.append` to the same file could come first, and then the file was there again afterwards: the order was only kept once both had found the folder. Now it is that in which the program asks.
- **What a service moves in a test.** A test that changed a service itself, and then looked at a view, saw a page before its frame: `hover` for what had moved away from under the mouse came too late. Now the page comes to rest first, as in the interpreter.
- **Rows of lists in the pages of Node.** The stand-in for a browser didn't know the height that a `layout` gives itself, so all rows of a `RowList` lay on each other.
- **The interpreter in comparisons** had only `print` and `storage`, so each program stopped there that asks for the full screen or anything else of the system. Now it has what `mosaic test` has.
- **Page tests of the runtime.** `event`, `layer`, `extern`, `order` and `platform` failed before any of this. All were mistakes of the tests: expected answers from before a change, a stage that kept what a stopped program had put off, and a second program that ended the task of the first. `scenarios` lacked two scenarios of the specification, `secrets` wanted a warning that only programs in development give, and `event` forgot that Safari's gestures are left alone where fingers touch the screen.

## How it was tested

- All page tests of the runtime (`node tests/run.mjs`), each in both variants: right.
- Old open numbers. `ui` 300116, 80889 and 200163 are right now. `ui` 200722 differs in Chromium only by the width of a text, which comes from the font, and in Node by what the mouse is on, because the stand-in breaks lines elsewhere. `ui` 200565 was a mistake of the random programs. `pure` 971362 is below. `torture` 1440, 1560, 4639 and 5481 pass, but what these numbers make has changed since they were noted, so this doesn't say whether the old mistakes are gone.

## Questions

None.

## For others

- **Checker, `refine.unproved` for a right program.** The number of items is known, but isn't seen if an item is a call with a lambda that calls a function with `needs { }`. Without `needs { }` it is seen.

  ```mosaic
  type Three = int[3]
  func one() -> int needs { } = 1
  func a() { let a: Three = [[1].fold(0, (_, _) => one()), 9, 0] }
  ```
