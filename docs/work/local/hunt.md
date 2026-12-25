# Hunting with random tests

Status: working
Updated: 2026-12-25 12:20 UTC
Paths: this report, `crates/mosaic_fuzz`, `crates/mosaic_syntax`, `examples/apps` and `examples/ports` (the order in `render`, and what nothing used in `compass`, `uptime`, `drawing_board` and `piano_roll`), chapters 3, 5, 6, 7, 10, 15 and 20 (the answers to the questions), and single corrections in `mosaic_check`, `mosaic_ir`, `mosaic_interp`, `mosaic_scene`, `mosaic_c` and `std/core/numbers.mos`

On [the third machine](machine-3.md). It uses numbers from 1,000,000 on.

## Done

Eleven rounds took their numbers from between 1,000,000 and 2,140,000. Each used the shared branch of its hour with the corrections that were there. How many kinds of findings a round has shows how far this is. The last two rounds used the same numbers, before and after the corrections under *New*:

| | Before | After | What is left |
| --- | --- | --- | --- |
| `mistakes`, 5,000 programs | 46 kinds | 32 kinds | 30 were the minus of question 2, which is answered. One is an optional of an optional, one a second message about a missing `else` |
| `grammar`, 40,000 texts | 3 kinds | none | |
| `ui`, 8,000 programs | 5 kinds | 2 kinds | The same minus, and one because of a rule that the shared branch has taken back since |
| `pure`, 40,000 programs | 7 kinds | 6 kinds | The same minus. The other 5 kinds, 8 programs, are all about optionals of optionals |
| `changed`, 4,000 programs | 9 kinds | 7 kinds | Six are the same minus, one is an optional of an optional |

Round 9 still had 430 kinds in 10,000 programs of `mistakes`. After taking in `145ef2eb`: 400 programs of each kind with new numbers have two kinds of findings, one more optional of an optional (`pure` 2100047) and `mistakes` 2100028, where `type.missing_else` comes with a `type.mismatch`.

Round 12 took its numbers from 2,200,000 on, without optionals of optionals, which hid the rest:

| | Kinds | What they were |
| --- | --- | --- |
| `ui`, 6,000 programs | 5 | Corrected: `key()?:` in a map, a click under a scroll bar, `event.unhandled` for a `bind` |
| `mistakes`, 5,000 programs | 7 | Corrected: a second message behind `??`, `const.stops` with JSON in a constant. Four are mistakes of the rules themselves (*To go on*) |
| `grammar`, 20,000 texts | none | |
| `pure`, 15,000 programs | 4 | All about optionals |
| `changed`, 2,000 programs | 1 | The same as in `ui` |

The tables of mistakes hold 481 rules for the checker. It finds all of them as the chapters say, and none is `open` any more.

### The answers

- **Names in an `extend`** (147 in [additions 20](../../design/additions.md#20-what-four-more-programs-asked-for)). Without `self.`, a function of a type finds the members of the type itself, what the library adds, what its own module adds, and what an exported `extend` adds. Anything else is an error that says "it needs `self.`", with a certain fix. And what an `extend T: Trait` gives is known in its package and in those that use it, but not below: a trait with `times` on `float` made `3.0.pow(2.5)` 1, and it is 15.588457 again. In `mosaic_check` (`Extend::seen_alone` and `Written` in `members.rs`), with cases, a test with two packages, and chapter 7.
- **What the checker says and the chapters said otherwise** (question 3). Six chapters name the code that the checker has now. The checker learned the other three:
  - `let a = load()` in code that waits is `async.forgotten`, with the correction that fits what comes later: `spawn` if `a` is awaited further down, else `await`, and both if nothing uses it. A `let` with a pattern, with a type and in parentheses, too.
  - A constant that uses a token through a function is `token.no_theme`, at the call, with the way to the token. The nine engineers had built this for constants and services at the same time as I. Theirs is kept, and mine is gone.
  - `intrinsic` in a program is `syntax.reserved`, for functions, types, views, constants and computed properties.
- **`-x` for a `uint8`** stays an error. T-Neg in chapter 5 says so now. The random programs don't have it any more, and it is among the mistakes.

### New since `b34ff55`

- **The test that runs all examples in a terminal** called `compass`, `conduit` and `syncups` broken, every time. Its random keys have Ctrl+Z. Then the program is suspended for 250 ms, and the Ctrl+C at the end of the test came in this time. The system itself takes it then, and ends the program without its own way out. The test waits now until the program is back. In `mosaic_cli/tests/terminal/everything.rs`.
- **`type.mismatch` for a value of a wrong type in a template and in an `app`**, as chapters 10 and 20 say since `b34ff55`. The checker had begun at 09:42 to call it `template.property` and `app.setting`, after the older text of the chapters, and two tests of the fuzzer found it. `corpus/app_setting.mos` came with that change and says `type.mismatch` now. If you like the other codes better, take back this one commit and the two sentences in the chapters.
- **`ports/fluid` worked on one frame for more than ten seconds** in a window of 140 × 1 cells, because its grid is as much longer as the window. Then the program was stopped with `program.interrupted`, or it noticed Ctrl+C only after half a minute. A window that is more than four times as long as high has fewer cells now, and they are still square.

### New

- **Programs with a `PhotoViewer` stopped in `mosaic run` and `mosaic test`.** For running, only as much of the library is checked as the program uses, and a gesture that a view of the library uses didn't count. So the states of the gesture `Hand` had no values: "the checker has reported this as wrong". In `mosaic_check` (`body/view/gesture.rs`). The test `components_of_the_library_are_whole` of `mosaic_tools` had found it.
- **An example that can't be** in `refine.unproved`: "it is -100 when `p` is 100 and `by.sqrt` is -1". The solver takes what a function gives back for any number at all. An example now has numbers only for names, fields and items, and without them there is none. In `mosaic_check` (`Terms::is_given_back`).
- **What the shared branch of 09:04 left red**, all from the unfinished work that came in at 08:52: twelve golden cases without what the checker says (read and filled in), `` `let even = i * 2 … }` `` in the hint for `stride`, which nobody can write so (`hints_are_written_in_mosaic`), a finding of clippy in `finite.rs`, and `1’234.5` for Switzerland in a test of `mosaic_interp`: CLDR 48 has `1'234.5`, and so has Node with the same version.
- **A literal in `std/ui/overlays.mos`**: a warning about the library itself made all golden cases of `mosaic_check` fail on the shared branch of 08:19. The space is `raw` now.
- **Five tests that asked for what the language no longer says**: `Link(to: …)` is `href`, `x is .let_go(speed)` binds nothing, what a test has rendered goes when the test ends (so `moments` prints `gone` three times), `WORDS` of `mosaic docs` was not sorted, and nine codes of `language.…` have rules in the fuzzer now and need no reason. All five failed on the shared branch of 08:19 too.
- **`statement.lost_change` was silent in all values that aren't functions**: in a `computed`, a property of a view, a `provide` and a constant. `var a = [1]; a.push(2); 4` in there gave no warning. In `mosaic_check` (`lost.rs`). No library and no example has such a place.
- **A token whose value is wrong and that has no type of its own** gave a message about an unknown type instead of one about the value. In `mosaic_check` (`themes/values.rs`).
- **Many `_` in a row took time that grows with the square**: 213 ms for 16,000. Since the pattern of `reaches` can have a `_`, the parser went back through the whole file for each. The call tells it now. `repeated_pieces` in `mosaic_syntax` failed because of it when other programs ran.
- **A component with a theme of its own kept the old values.** With `Card(theme: if on { Wide } else { none })`, what `Card` reads from the theme directly in a view (`width: space.md`) stayed as it was when `on` changed, and what it showed only later had the theme of the window. A `computed` was right, and so were optimized programs. In `mosaic_interp` (`runtime/update.rs`: the place of an instance has the level of the instance), with `corpus/theme_of_a_call.mos`.
- **What needs a size inside a view that is a value** didn't wait for the size. The recorder in `mosaic_ir/src/text.rs` goes into such views now. Two tests of `mosaic_interp` (`tests/incremental`) failed because of it, also on the shared branch.
- **`hovered == true`** in a rule was read as `hovered or true`. In `mosaic_check` (`body/view/style.rs`).
- **Ports**: tests use `Online` in `compass` and `StoredArchive` in `uptime` now. `renumbered` in `piano_roll`, `text_up` in `uptime` and the property `size` of `Words` in `drawing_board` are gone, because nothing used them.
- **An invalid program**: `if let a = …, let b = none` as a condition of a view. The first pattern still sets its name, but the empty block that the optimizer makes didn't list it. In `mosaic_ir`.
- **C read a variable without a value**: `(void)x;`, which marks it as unread, is a read for the sanitizer. It is `(void)&x;` now. One of 4,000 programs showed it.
- **`p? .0`**: behind a `?` that touches its value, `.0` is a step also after a space or a new line, as the grammar has it. The formatter writes such lines, and the lexer refused them.
- **`provide` in an `app`** expects what it sets on its own line.
- **A function whose body calls something with braces was taken for a component** and got that message.
- **One message instead of two**: an `if` without `else` that has to have a value; `go`, `claim` and `break` where they can't stand.
- **"`Point` isn't `Point`"** isn't said any more when two types of a module have the same name, which is reported already.
- **`statement.lost_change`** also in code after a `defer`.
- **A note named the wrong word**: for `computed label: string` in a trait it proposed `func computed()`, and now `func label()`.
- **The fuzzer**: it doesn't take a function that assigns to a state for a constant, its tests show what fails also beside a test that tries panics, it knows that `watch.never_starts` can be right, writes `float32` with the even digit, looks only for numbers of the right type in a list, skips constants that print, and compares no click while a view is on its way to its place.

### Corrected before, and in the shared branch

Each has a test that fails without the correction, or a program in `crates/mosaic_fuzz/corpus`.

- **`render App() at (…) with { … }` was accepted**, in any order and more than once, but the grammar has `with` before `at`. The parser reports it now and can put the parts in order, and five programs in `examples/apps` are corrected.
- **`if var x = …` and `while var x = …`** gave a message about a missing expression. Now: "a condition gives names with `let`", with the correction.
- **The checker's stack overflowed** when it asked whether a type holds a view or an action and the type grew without end (`has_view_or_action` in `consts.rs`).
- **A `defer` in a function that a `mount` calls ran only when the component went away.** `mount { load() }` is written as the call alone, so after inlining the `defer` of `load` stood directly in the `mount`. `busy = false` at the end of a loading function then never came. In `mosaic_ir`.
- **A stop was lost.** `let text = "${sizes.far}"` was left out as unused, although the `computed` behind it stops with `int.shift`. The optimizer knew that for cells of the component itself, but not for its copies of a service's cells, nor for the default of a context. In `mosaic_ir`.
- **The interpreter panicked** with "an integer instead of int" at a view that goes through a range of `uint64`. In `mosaic_interp`.
- **"cell `first` isn't listed by its block"**: where nothing sets the names of a pattern, the optimizer empties the block of a view, but where unused functions are kept, a lambda of that block still names them. The view has a new empty block now, and the old one goes away with its functions. In `mosaic_ir`.
- **"none can't be written as JSON"** for a map of optionals that was read from JSON. `corrections-2` has the same line. In `mosaic_interp`.
- In `mosaic_check`, by the rules of the chapters:
  - **`service Test for store` can consume what `store` consumes, too.** Before, "`x` is consumed twice" refused a third of all random programs with components.
  - **A certain fix destroyed programs.** If `Test` doesn't use what `store` consumes, `needs.unused` pointed to the line in `store` and removed it there, although `store` uses it.
  - **The value of a block is proved where it stands.** `let small: Small = if … { print("x"); 5 } else { … }` was `refine.unproved` as soon as anything but `let x = …` stood before the value, also after `if n < 0 { return 0 }`. The message points to the value now and no longer to the block.
  - **`a ?? b` where `b` is an `if` or `match`**: if a branch is an optional, the result is one too (T-Or-Maybe). It was a mismatch.
  - **The left side of `a ?? b`** is found without what is expected (T-Or-Else). In `let x: int? = first().map(_ => optional) ?? 5` the expected type had given it a wrong one.
  - **`m[key] = none`** is allowed where the values of the map are optionals.
  - **A function that gives `T` where a `U??` is expected** loses one `?` and not both.
- **A dimension that is no number** (`0px / 0`) came first, not last, when a list was sorted. In `std/core/numbers.mos`.
- **Tests waited for a scroll bar to go away**, and some without end. It goes away at once now where motion takes no time. In `mosaic_scene`.
- **`x in list`**: `x` is checked against the type of the items.
- **`provide` and `let`** counted wrongly among the parts of a component, `syntax.set` came for right code, a function value lost its parentheses in the formatter, and a tree in an `import` wasn't read as one.
- **Mistakes of the random programs themselves**, which hid others or cost time:
  - The last digit of a `float` halfway between two numbers is the even one, and a heading says its level.
  - An implementation of a service assigned to a state where the function of the service has no effects (126 findings of `effect.not_pure` in 5,000 programs with components).
  - The changed forms renamed `children`, gave a task a type, printed in functions that constants use, and took the warning about their own dead code for a mistake.
  - `watch.stops_itself` is a warning that the maker of programs can't foresee.
  - 32 programs are checked at once, but `extend int: Trait` in one changes names in another (see *Questions*). Those with an `extend` are asked about alone now if something is wrong.
  - The productions allow `self.X { }`, which the parser rejects by a rule in words.
  - A program that doubles a text again and again took 13 GB, and Linux ended the whole round. `x += x` costs steps now, like `x + x`.
  - `name.unused` was judged by all words of the program, so a text with "ß" in it made a right warning about the name `ß` look wrong. `needs.unused` wasn't judged at all.

### Found, for others

| Where | What | How to see it |
| --- | --- | --- |
| Specification | Chapter 5 says that the text of a `float` has as few digits as possible, but not which digit is taken if two are equally near. JavaScript, the interpreter and both generators take the even one. Proposal: say so | 2^-25 is exactly 2.98023223876953125e-8, so 2.9802322387695312e-8 and 2.9802322387695313e-8 are equally near, and both read back as the same number |
| Specification | The text of `syntax.children` should name `self.X { }` too: the productions accept it, because `self` is a name there | `grammar` 1018498 |
| Specification | "Infer a call" takes away one `?` of the expected type. So `let x: Answer<int>?? = Answer.wrong("a")` for an enum with `right(T)` and `wrong(string)` is `type.unknown`, and right with one `?`. Proposal: take away all of them if the result isn't an optional | `pure` 2003403 |
| Checker | `a ?? (if … { none } else { b.map(_ => 0.5) })` where `a` is a `float??`: the branches are checked against `float??` first, and `map` makes one of its own. By T-Or-Else the result is a `float?`. It would have to try both types | `corpus/open/or_else_double.mos`, 5 of 40,000 programs |
| Painter | With `MOSAIC_RANDOM=20000`, 8 of the 14 tests in `exact` find a pixel that is off by more than they allow: a dashed border by 94 (one pixel), dashes along curves by 15 (237 pixels above 5), a conic gradient at its center by 20, strokes of curves by 13, paths by 5.2, turned shadows by 4.2, shadows by 3.1, rectangles by 2.6 | `MOSAIC_RANDOM=20000 cargo test --release -p mosaic_paint --test exact` |
| Optimizer | After four starts, the `Scale` of a `Column` is -1.0 instead of 0.0, with every level of `release` | `SEEDS=1 FIRST_SEED=1012762 cargo test --release -p mosaic_ir --test opt_random` |

What is in `crates/mosaic_fuzz/corpus/open/`: `load_default_input` loads twice, because the default of a property counts as an input although the call gives a value. `or_else_double` and `infer_in_wider` are right programs that are refused. In `reserved_name_after`, a name that is taken makes a second mistake further down. `upper_case_function` is a function that the parser takes for a component.

`local/corrections` has already corrected what rounds 1 to 4 found in these: invalid programs for a `for` over a range of another integer type (`ui` 1000048 and 1300357, `changed` 1000117), the panic at `opt/eval.rs:425` (`pure` 1108122 and 1213833), a block whose names nothing sets (`ui` 1304191 and 1202508), and programs that differ from the model because of sizes that are counted for each direction.

## How it was tested

Linux with x86-64, 4 cores, other work running at the same time.

- Each round: `mosaic-fuzz run <kind> --from N --count M` with the counts in the table, in 97 to 104 s for `mistakes`, 37 s for `grammar`, 246 to 282 s for `ui` and 860 s for `pure`.
- 10,000 random programs in JavaScript, built with `dev`: 140,077 lines, 298 programs that stop, 99 that it refuses, and none that does something else than the interpreter.
- 4,000 in C with the sanitizer: one finding, corrected. After it, 40 programs around that number pass. The 4,000 weren't run again.
- `ports/fluid`: its 57 tests pass, and so do 4 of 4 runs in the terminal, in 25 to 27 s each.

From 11:28 to 12:22 on a common state of the shared branch of 11:25 (`6cefacd06`), `hunt`, `editing`, `stops`, `messages-5` and `stacks`, on Linux with x86-64 and 4 cores, while others of these tests ran:

| Command | Result |
| --- | --- |
| `cargo test -p mosaic_check` | All pass except `every_name_is_there_once`, `certain_fixes_are_what_was_meant` and seven cases of `golden` |
| `cargo test -p mosaic_fuzz` | All pass |
| `cargo test -p mosaic_ir -p mosaic_syntax` | All pass |
| `cargo test -p mosaic_interp --features check` | All pass, with all examples |
| `cargo test -p mosaic_cli` | All pass except `the_table_is_complete`, `thousands_of_fixes`, `commands_that_are_not_there_say_what_is` and `gallery::choices`. `every_example_runs` passes |
| `cargo test -p mosaic_tools --lib` | All pass except `an_example_is_of_the_thing_itself`, `one_check_is_enough_for_many` and `what_nobody_gives_is_made_up` |
| `cargo test -p mosaic_scene -p mosaic_shell -p mosaic_play -p mosaic_tui` | All pass |
| `cargo clippy … --all-targets --no-deps -- -D warnings` | For `mosaic_syntax`, `mosaic_ir`, `mosaic_check`, `mosaic_fuzz`, `mosaic_tools`, `mosaic_interp`, `mosaic_scene`, `mosaic_rt`, `mosaic_play`, `mosaic_shell`, `mosaic_lsp` and `mosaic_cli`: only the closure in `mosaic_tools/src/bind.rs:121`, which another branch has corrected |

The same tests fail on the shared branch alone, in its own `Whole` of 11:25. `local/join` has corrected the first two of `mosaic_check` and `gallery::choices`.

## Questions

None. 1 to 3 are answered and built.

## For others

- **For whoever writes `mosaic_c`: a block that is not freed.** This gives "1 blocks were not freed". It is right without the `defer`, without `a = b`, with the assignment in place of the `defer`, and with lists in place of maps. I changed nothing there.

  ```mosaic
  func willow() {
    var a: Map<int, string> = [1: " x=1".trim()]
    var b: Map<int, string> = [2: "b".upper()]
    defer { b = [3: "c"] }
    b = a
    a = b
  }
  ```
- **`examples/ports/fluid`** has 11 kernels that nothing calls. Its README says why: a program that calls a kernel stops today. The rule for `name.unused` that `whole` builds doesn't cover them.
- **Commits outside of my paths**, one correction each, with tests:
  - `crates/mosaic_ir/src/opt`: *Keep the names in the empty block of a view that its condition still sets*, *End a function that a mount calls where it ends*, *Keep what could stop the program also when a service or the default of a context computes it*, *Give a view a new empty block where nothing sets the names of the old one*.
  - `crates/mosaic_interp`: *Update what a component with a theme shows with its own theme, not with the one around it*, *Go through a range of uint64 in a view*, *Read an entry of a map that is null in JSON as none*.
  - `crates/mosaic_cli/tests/terminal/everything.rs`: *Wait in the test of all examples until a program that Ctrl+Z has stopped is back*.
  - `examples/ports/fluid/src/field.mos`: *Give the smoke fewer cells in a very long window, …*.
  - `crates/mosaic_c`: *Don't read variables without a value in C code that marks them as unread* (`code/tidy.rs`).
  - `crates/mosaic_check`: *Find what an extend of another module gives only behind self., …* (`members.rs`, `signatures.rs`, `body/names.rs`), *Give optionals of optionals their types* (`infer.rs`, `place.rs`), *Give a ?? b the type of a and b themselves* (`optional.rs`), *Prove the value of a block where it stands* (`control.rs`), *Let an implementation consume what its service consumes* (`comps/signature.rs`, `comps/rules/mod.rs`).
- **For `corrections`: what [the other report](hunt-arm64.md) says about `mosaic_fuzz` is done here**, that is the functions of services with effects and the "dead" code in constants and behind code that always leaves. Maps with keys like `float` are not.
- **The command for the fuzzer on the board ends at the first panic**, because programs for release are built with `panic = "abort"`. Build it with `CARGO_PROFILE_RELEASE_PANIC=unwind`, then a panic is a finding like the others and the round goes on.

## To go on

Nothing is half done. Every commit compiles, and what it corrects has a test.

- **How to run it**: `CARGO_PROFILE_RELEASE_PANIC=unwind cargo build --release -p mosaic_fuzz`, then `mosaic-fuzz run <kind> --from N --count M`, with `ulimit -v 5000000` around it, because some programs grow without end. `mosaic-fuzz shrink <kind> <seed>` makes a finding small, `mosaic-fuzz try <file>` shows what all parts say about a file, and `mosaic-fuzz corpus crates/mosaic_fuzz/corpus` runs what was corrected once. Numbers from 2,310,000 on are free.
- **Next**, by what it brings:
  1. Optionals of optionals. All findings of `pure` that are left are about them. [Additions 20](../../design/additions.md#20-what-four-more-programs-asked-for) say that `map` with a function that gives an optional gives no `int??`, "there is no type `int??` that it could be". If that holds for the whole language, let the random programs make none (`nested_none` in `make::Features`, and `Type::Opt` in an `Opt` in `make`), and the findings are gone.
  2. Four rules of the fuzzer that expect too little: `link.nowhere` in a view that is a link already, `type.missing_else` inside `run(() => if …)`, which is `type.void` there, `gesture.go` as the last statement, which is `statement.unused` too, and `match.pattern_type` for an optional, where the checker says `type.optional`. Each showed once in 5,000 programs.
  3. `load_default_input` in `corpus/open`, because it changes what a program does.
  4. The scripts of `ui` programs also in JavaScript. `mosaic_js` has an entry for tests, and the fuzzer only compares what a program prints when it starts.
- **Tried, without success**: `or_else_double` can't be solved by finding the right side of `??` without what is expected, because then `.done` and `[]` on that side have no type. It needs a second try with the other type.
