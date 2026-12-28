# Attack: commas and the formatter

Status: ready
Updated: 2026-12-28 09:38 UTC
Paths: crates/mosaic_syntax

Odd programs in the old form (two spaces), with commas, with semicolons and mixed, through `mosaic fmt` and the certain fixes. The base is `local/joins-syntax`.

## Done

| | Smallest program | What was wrong | Now |
|---|---|---|---|
| 1 | `case a`, next line `, /// c`, next line `case b` | `///` behind a `,` or `;` documents nothing, but after `fmt` it documented `b`. Also between statements, members, items and tokens | Stays behind the line above, or keeps a `;` in front |
| 2 | `struct S { a: int, b: List<int> /* c */  d: int }` | The comment went to `d` | Stays at `b` |
| 3 | `/* a */ // c`, next line `func f() {}` | What follows was indented by one step too many | Stays where it is |
| 4 | `import b; // x`, next line `import a` | The comment went below all imports | Stays at `b` |
| 5 | `case a // x`, next line `,`, next line `case b` | The line with only the `,` became an empty line | No empty line |
| 6 | `when a { use Card  set d = b?.c? }` | Refused: "`use` names one template, and has no condition" | Two rules |
| 7 | `a(),`, next line `.b()`; the same after `let x = 1,` | The certain fix removed the comma, which makes `a().b()` | It writes `;` |
| 8 | `state a = 1, /// x`, next line `state b = 2` | The certain fix, "write `;`" or "remove the commas", could make `/// x` the documentation of what follows | It writes `;` where that is so |
| 9 | `case 1 => a = 1, b = 2, case 3 => c` | The certain fix wrote `case b => 2` | An error without a fix |
| 10 | `theme T { color: { a = 1, b = 2 } }` | The certain fixes led to another error | The fix removes the `:` or `=` |
| 11 | `for (a,) \|\|=` | The tree had a body outside of its loop. Found by `mistakes_together` | The body is where the code before it ends |

Each has a case in `tests/golden`. `tests/format/random.rs` writes `///` behind signs too, and the new test `signs_are_alike` replaces each comma of 1,500 random programs by two spaces and by `;`: where the tree stays the same, the text after `fmt` does too.

## How it was tested

- Run 52264984589 of *Try* passes for 69e5176cd, the newest commit with code: tests, format and clippy of `mosaic_syntax` on Linux. No other crate was tested with these changes.
- With the command that run 52265312248 of *Tool* made of the same commit, on the ninth machine:
  - 26,000 random programs, each with commas, in the old form, with semicolons and mixed: 98,545 of 104,000 texts have no error. Two thirds of the programs have comments in any place, a third have imports, `extern`, `app`, `service` and the like. CRLF, tabs, no last line break, words of other languages and non-ASCII names are among them. Compared were the tokens, the comments with their neighbours, documentation, empty lines, and a second `fmt`.
  - The `.mos` files of the repository without errors that are formatted. In the old form: 65 files with 172 places give the file again. On single lines: 366 files with 2,983 places give the same text in all three forms. Lines joined by `;`: 934 files with 73,268 places, of which 19 files were refused because of how the script joins. CRLF: 956 files. Comments in random places: 10 rounds of 953 files.
  - Certain fixes, on 9,200 random programs with commas and semicolons that are wrong, missing or doubled: none gives another program.
- Before the corrections, with the command of 97dc7c126: about 60,000 such programs, nesting up to 240 levels, and about 15,000 programs against the formatter of 25 December. That one only differed in separators, in lines of exactly 110 columns, and in rows with a comment in front of a part, which may now stay on one line.

Differences that are left, and mean nothing: a comment inside of `import a` goes above it, `///` in parentheses and brackets, where it documents nothing, can get a line of its own, and strings of several lines move with the line they start on.

Not tried: formatting only a part of a file, but for its own tests, and the editors.

## Left

- **Old form only.** Where a value is a name such as `raw`, `bind`, `try`, `new`, `not`, `exists`, `forall`, `given` or `where`, or ends with `?`, two spaces don't say where it ends: `color { a = raw  b = 1 }` is an error, and `struct S { a: int = b?  c: int }` gets a certain fix that makes a choice of it. With a comma all of them are right.
- A string whose `${…}` doesn't fit on its line or has a comment stays as written, so the old separators stay in it: `"${match n { case 0 => { a(); b() }  case _ => 1 }}"`.

## For others

- `docs/work/next.md` says that nobody has tried this yet. It can say so of the smaller script only.
