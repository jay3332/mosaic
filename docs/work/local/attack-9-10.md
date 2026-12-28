# Does everything do what the specification says? Chapters 9 and 10
Status: ready
Updated: 2026-12-25 14:10 UTC
Paths: `docs/work/findings/chapter-9-10*`, and this report

This hand-in has only documents, no code. It goes on from [`attack-7-8.md`](attack-7-8.md) and [`attack-11.md`](attack-11.md).

## Done: chapter 9, views, and chapter 10, style
**[`docs/work/findings/chapter-9-10.md`](../findings/chapter-9-10.md) has 91 confirmed findings, 27 of them serious: 9 in `mosaic_check`, 9 in `mosaic_interp`, 6 in `mosaic_scene`, 2 in `mosaic_ir` and 1 in `mosaic_tools`. Please give the file to those who work on these crates.** 24 of the others are about sentences of the specification, and 10 are messages of the parser.

**What weighs most:**

| | |
| --- | --- |
| 9-10.2, 9-10.3 | Right programs stop. `when n != 0 { set width = 1px * (100 / n) }` divides by zero, because the value is worked out also while the condition doesn't hold. The code of `exit` runs again when the `if` around its view doesn't hold any more. `check` takes both conditions for proofs, so a refined type gets values that it forbids |
| 9-10.4 to 9-10.9 | Around a part with a theme of its own, six kinds of code have the wrong theme: tokens that a component is given, handlers and lambdas, a text with `dark` after a change, `let`, the items of a lazy column, and strings in braces |
| 9-10.10 to 9-10.13 | Four kinds of `for` get no `view.key`, and then a counter, a gesture or a service goes to another item, or the wrong item comes in |
| 9-10.14 to 9-10.16 | Lazy columns: if the items have different heights, who scrolls upward is thrown back to the end. An item that isn't exactly one view turns `lazy` off without a word. A `height` isn't kept |
| 9-10.1 | What comes back while it is leaving is there twice, and jumps |
| 9-10.17 to 9-10.20 | Calls and templates: the braces of a call lose against a template, and a `label` against `.decorative`. `self.title` in a template is its parameter. A rule that doesn't hold changes a default |
| 9-10.22 to 9-10.24 | The focus: a button "Edit" can't enable a field and go to it, `autofocus` in a rule has no effect, and a click on a `sticky` search field scrolls the list back to its start |
| 9-10.25, 9-10.26 | Tests: with a clock and motion, a test that scrolls stops with `turn.endless`. Pictures from files aren't loaded, so `matches_picture` approves screens without them |
| 9-10.21 | With more than 256 rules and values at one view, `check` has no problems, `tree` prints nothing and ends with exit code 0, and `render` dies |
| 9-10.27 | A button in a layer of something disabled looks as if it could be pressed, and can't |

**What is best corrected together:**

- 9-10.2 and 9-10.3: a condition counts as a proof for code that also runs while it doesn't hold.
- 9-10.10 to 9-10.13, 9-10.31, 9-10.32 and 9-10.66 are in `comps/rules/keys.rs` of the checker.
- 9-10.14, 9-10.16, 9-10.29 and 9-10.30 are in `lazy.rs` of the scene, with 11.15 to 11.17 and 11.30.
- 9-10.4 to 9-10.9 and 9-10.35 are about which theme code has. With the right values in them, their programs can be tests for the new meaning of themes too.

**The same thing is in two files:** 9-10.16 is 11.30, 9-10.19 is 7-8.12, 9-10.30 is 11.15, 9-10.40 is 7-8.17, and 9-10.45 is 11.46. 9-10.29 and 9-10.64 are the two that chapter 11 handed over.

The file begins with a table of the source files where three findings or more meet. At its end are 7 points that were refuted, because the program is right or because they were known, and 25 kinds of tests that are missing.

## How it was tested
Two readers who didn't know of each other, and a third one who tried to refute each finding with programs of their own. After that I read each finding completely, and ran the programs with the commands that GitHub built from `de9f80a0` and from `ab4539ea`: 144 runs of `check`, `tree`, `test`, `render` and `fix` with each of the two, all with a limit for memory and time. All 91 findings are there in `ab4539ea`. Three runs differ between the two, all in the last step of `mosaic fix --all` (9-10.51 and 9-10.54), and the file has the newer result.

Then the programs were unpacked from `chapter-9-10-programs.txt` as its second line says, and all 116 commands of the file ran with them. The 99 quotes and the line numbers were compared with the files of `ab4539ea`.

Not tried: any correction, a real window, a screen reader, and what the generators for JavaScript and C make of these programs.

## What comes next
- I have begun no correction. 20 of the findings name one of five files that no open branch changes at 14:10 UTC: `keys.rs`, `lazy.rs`, `runtime/items.rs`, `plan/views.rs` and `body/view/fit.rs`.
- The ten findings in `mosaic_syntax` (9-10.51, 9-10.53 to 9-10.57, 9-10.81, 9-10.83, 9-10.85, 9-10.91) are in files that `local/attack-fix-syntax` is changing now, and aren't among the 44 that it corrects.
- `restyle.rs`, where 9-10.23 and 9-10.27 are, is changed by `language-4`, `direction`, `moments-2`, `space` and `library-4`, and the files of 9-10.24 by `direction`. So these three are best corrected after them.
- 9-10.37 and 9-10.62 change the same places of chapters 10 and 8 as 7-8.18 and 7-8.76, which are on the list of `local/attack-7-8-fixes`.
- Nothing more goes onto this branch.

## Questions
1. **Does a handler have the theme of its view, or that of its component (9-10.5)?** Chapter 10 and `language.md` say that all arguments of a view have its theme. `themes.md`, line 356, wants the other one for later. I propose the theme of the view: otherwise `dark` means two things in one call. Then line 356 changes.
2. **In a function, does a group of tokens come before the names of the module (9-10.34)?** `language.md` and chapter 10 say yes. 7-8.33, which is accepted, says no, and so does the program. I propose to keep 7-8.33, because no program changes then. `language.md`, line 259, and chapter 10 get the exception.
3. **Should `lazy` also work for items that are several views, an `if` or a function (9-10.15)?** I propose yes, with 80 lines or more, and until then a warning at `lazy: true`, about 15 lines.
4. **May a view have more than 256 rules and values (9-10.21)?** I propose to keep the limit, to write it into chapter 10 and to let the checker report it, about 20 lines.

## For others
Nothing besides the findings.
