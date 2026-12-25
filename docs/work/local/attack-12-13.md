# Does everything do what the specification says? Chapters 12 and 13
Status: ready
Updated: 2026-12-25 14:21 UTC
Paths: `docs/work/findings/chapter-12-13*`, and this report

This hand-in has only documents, no code. It goes on from [`attack-7-8.md`](attack-7-8.md), and from chapters 9 and 10 on `local/attack-9-10`, where the findings with numbers such as 9-10.43 are.

## Done: chapter 12, text, and chapter 13, input
**[`docs/work/findings/chapter-12-13.md`](../findings/chapter-12-13.md) has 89 confirmed findings, 9 of them serious: 4 in `mosaic_scene`, 3 in `mosaic_check`, 1 in `mosaic_text` and 1 in `mosaic_interp`. Please give the file to those who work on these crates.** 22 are normal and 58 small. In 36 of all the program is right and a sentence of the specification isn't, or is missing.

**What weighs most:**

| | |
| --- | --- |
| 12-13.1 | A key that a gesture answers with `go` isn't used up: the same Enter clicks the view too, and the same Escape closes the dialog around it |
| 12-13.2, 12-13.4 | Presses that never end, and one that is taken too late. If a press disables its own view, as a button does while it saves, a gesture there stays in its phase and the next press does nothing. A drag never ends either. `claim()` can take a press that is over, and then the next click is lost |
| 12-13.32 | `inert: true` on a modal dialog, the usual way to stop a second press, opens the page behind it to Tab, Enter and the mouse |
| 12-13.62 | `TextInput(input: .password)` shows the password, and tells it to assistive technology. The library says that it hides it |
| 12-13.3, 12-13.63 | `check` accepts programs that lose something: the answer of `k.is(.enter) && await ask()` in a handler for `key`, and the text "a" of `Text(color: color.accent, text: "a") { "b" }` |
| 12-13.57 | A link in a `Text` that has the keyboard focus shows no ring |
| 12-13.59, 12-13.60 | In a wrapped field with Hebrew and English, Left goes round and never reaches the start. In a narrow field, Right skips the start of the next line |
| 12-13.8, 12-13.81, 12-13.82 | Three certain fixes that do something else: `claim` becomes a function that nobody calls, a click on a text goes to the column around it, and the name of a field becomes its placeholder |

**What is small:** 12-13.4 is one line, 12-13.18, 12-13.61, 12-13.63 and 12-13.65 are three or four, 12-13.1, 12-13.6, 12-13.7 and 12-13.56 about five. These are estimates, because no correction was tried.

**What is best corrected together:**

- 12-13.51, 12-13.57 and 12-13.58: a `Span` has no box, and all three need the rectangles of its letters. `span_bounds` in `access/walk.rs` finds them already.
- 12-13.59 and 12-13.60: the caret at the ends of wrapped lines. One test with random texts, narrow boxes and both directions covers both.
- 12-13.33 and 12-13.56: what counts as the name of a control, in `labels.rs`.
- 12-13.82 to 12-13.84, 12-13.86 and 12-13.88: proposals for arguments of a text or a field, in `args.rs` and `body/view/text.rs`, with 9-10.49, 9-10.80, 9-10.84 and 9-10.86.
- The 36 for the specification, by whoever has chapters 12 and 13. Each one has its new sentence. 14 others need a sentence as well, and the file lists them.

**The same thing is in two files:** 12-13.55 is 11.46 and 9-10.45, and 12-13.64 is 9-10.43. Both are left out here, so these two numbers are missing. The `action` of 12-13.83 is 9-10.49 too.

The file begins with a table of the source files where three findings or more meet. At its end are 2 points that were refuted and 18 kinds of tests that are missing.

## How it was tested
Two readers who didn't know of each other, and a third one who tried to refute each finding with programs of their own. After that I read each finding completely, and ran the programs with the commands that GitHub built from `de9f80a0` and from `ab4539ea`: 150 runs of `check`, `test`, `tree`, `fix`, `render`, `docs` and `explain` with each of the two, all with a limit for memory and time. All 150 have the same result with both.

Then the programs were unpacked from `chapter-12-13-programs.txt` as its second line says, and all 120 commands of the file ran with them. The numbers that a finding gives for the two sides of an `expect` were compared with what came out by a script, and everything else that it quotes by reading. The 85 quotes from the chapters and the line numbers were compared with the files of `ab4539ea`.

**Ten findings only ran with an older state:** 12-13.7, 19, 37, 43, 46, 47, 50, 65, 69 and 73 need a finger, the clipboard or another system, which a test can't give. They ran in a small program that is in the programs file and was built from `dcc1c2a2`. The source files that they name are the same in `ab4539ea`, but for one line in `events.rs` that has nothing to do with them. 12-13.54 is by reading.

Not tried: any correction, that small program with `ab4539ea`, a real window, a real wheel, a browser, a screen reader, and what the generators for JavaScript and C make of these programs.

## What comes next
- I have begun no correction. What follows about other branches compares only the names of the files that they change, at 14:20 UTC.
- **No branch on GitHub changes the files of 12-13.1, 12-13.3, 12-13.8, 12-13.59, 12-13.60 and 12-13.65**, so these can begin at once. (`agents-2-saved` has no history in common with the shared branch and wasn't compared.)
- 14 of the 16 findings in `mosaic_scene` are in files that `local/direction` changes: 12-13.2, 13, 15, 32, 34, 35, 51, 57, 58, 61, 62, 66, 80 and 90. They are best corrected after it is joined.
- `local/space` changes files of 12-13.4 to 7, 9, 10, 30, 33, 56, 63 and 82 to 88, most of them by a few lines.
- `local/attack-fix-syntax` changes the function in which 12-13.81 is (`claim_strays`). By reading, the click still goes to the column there.
- `local/library-2-core` and the branches that go on from it add 17 lines to chapter 12, so line numbers in it move.
- Nothing more goes onto this branch.

## Questions
1. **Does a press end when its view is disabled (12-13.2)?** Chapter 13 says that nobody in the chain hears anything then, and also that a gesture never waits for a press that is gone. I propose that who heard the beginning gets `pointer_cancel`, and a drag `.cancelled`.
2. **Does `input: .password` hide the text by itself (12-13.62)?** I propose yes, for `.new_password` too, and `secure: false` shows it. Otherwise the sentence in the library has to go, and the checker should warn.
3. **In which coordinates does `offset` of a drag count (12-13.34)?** I propose those of the view around, in which `offset_x` counts. Then what follows the pointer stays under it with every transform.
4. **Do a long press and the secondary button close layers (12-13.35)?** I propose yes, before their handler runs. Otherwise two menus stand open side by side.
5. **How far does a line of a wheel scroll (12-13.54)?** Chapter 13 and the web have 20px, native programs 33.3px. I propose 100px for three lines everywhere, as the comment in the native code says of browsers.
6. **Where does the font of a package belong (12-13.67)?** Nothing loads one now, and the explanation of `asset.font` says to put it "into the package". I propose a folder `fonts`. Until it is loaded, the explanation should not send people there.

## For others
`mosaic test` prints U+FFFD where the message `test.not_found` has a line break: "On the screen are:" and then all names on one line. `crates/mosaic_interp/src/testing/tree.rs`, line 445, writes line breaks, and `printable` in `crates/mosaic_tools/src/style.rs` replaces them. `c/lazy_end.mos` from the programs file shows it with `ab4539ea`. `mosaic docs` had the same, and it was corrected there.
