# Messages: what newcomers and random programs found

Status: working
Updated: 2026-12-25 16:52 UTC
Paths: `crates/mosaic_check`, `crates/mosaic_fuzz/corpus`, this report

On [the third machine](machine-3.md). From `next-3`, part 1. The branch has the shared branch as of 15:51 UTC (`f71a7a58f`).

## Done

The numbers are those of the list in `next-3`. Each point is a commit of its own, with cases in `crates/mosaic_check/tests/cases`.

1. **A trait that nobody here may give.** `a >= b` for two `Instant`s says that they have no order, with the fix `a.since(b) >= 0s`. The rule is general: a type without an order, with a function `since` or `…_since` that takes one more of the same type and gives a number or a duration. Where a type lacks a trait and neither of them is declared in this package, no message proposes an `extend` any more, because that is `trait.foreign`. Instead it names the parts that have the trait (`x` and `y` of a `Point`), what gives a text (`at.iso` and `at.text()`), and the function that works without the trait (`max_by(x => x.ms)` for `max()`). This is `src/lacking.rs`.
2. **`[none] + list`** says "`+` doesn't work on a `List<Status?>`", and no longer that the type of `none` is missing. The fix is `concat`, `push` or `append`, or leaves out an empty list. Where the first list has no type by itself, a note shows the two lines that work: `let first: List<Status?> = [none]`, and then `first.concat(…)`. What else is wrong in one of the lists is said instead. This is `src/body/sums.rs`.
3. **What says the same as a member that is missing** is found by the names of functions and of what they take, not by a list. `k.key == .enter` has the fix `k.is(.enter)`, because `is` takes a `key` and gives a `bool`. `date.plus(days: 3)` has the certain fix `date.plus_days(3)`. Otherwise a note names what there is: "a `Date` has `plus_days` and `plus_months`". This is `src/body/other_words.rs`.
4. **A function with the name of a group of tokens.** "`look` is a group of tokens here, not the function with this name", with the places where both are declared. The fix gives the function another name everywhere (`look_of`). There is none if it is exported, because other files would have the old name. The message stands at the first use in a component: the name is right in a module that doesn't use it there.
5. **`a ?? b > c`** gives one message. "`??` takes all of this as the other value, and not only `0`", with parentheses around each group as the fix, also for several `??` in one condition. If `a` is never `none`, only that is said, and the fix takes out ` ?? b` alone. This is `src/body/grouped.rs`.
6. **`type.unknown_implied`** lists the nearest names first. Before, a type with many names showed the first twelve of the alphabet. And where a struct is compared with a case, the note says which part can be it: "the `animal` of a `Seen` can be `.bear`".
7. **`.fade.with_parent()`** has the fix `.fade.with(with_parent: true)`, and `s.size(4)` has `s.with(size: 4)`. "Remove the parentheses" is only a certain fix where the value of the field fits. Otherwise a note says which type it has.
8. **A `Button` with only an icon** gets `access.no_label` already, and the case "labels" in `style.txt` has it. Nothing was changed.
9. **A theme for the dark that is light.** New warning `theme.not_dark` at the value of `dark_theme` or `terminal_dark_theme`: "nothing in `Night` says that it is dark, so it is a light theme". The fix writes `dark = true` into the `look` of the theme, or adds one. If `theme` and `dark_theme` are the same theme, this is meant, and nothing is said. The error about the contrast of such a theme has the same as a note, because it mostly follows from it.
10. **A window where nothing scrolls.** `layout.overflow`, which chapter 11 has already, is a warning of the checker too, for the one part that the code alone decides: "nothing scrolls here, and `todos.items` can get longer than the window is high", with the place where the list gets longer. The fix puts a `Scroll` around it. This is `src/problems/overflow.rs`, and it doesn't know `Page`. How it was measured is below.
11. **The programs in `corpus/open`.** `infer_in_wider`, `or_else_double` and `reserved_name_after` are corrected, and have moved to `corpus`. `load_default_input` and `or_else_maybe` had moved before.
    - `x in [-2, 5]` where `x` is a `uint8`: if the items don't fit the type of `x`, they are looked at by themselves.
    - `a ?? b` with branches, where `a` is a `float??`: the type of the first rule is tried first, and that of the second one after it. The same change corrects 4.31 of [the findings](../findings/chapter-4.md): `x ?? some(1)` for a `float?`.
    - After `let int = 1`, `int(2.5)` is still a conversion, so only the declaration is wrong.
12. **`int.parse("red")` after `let int = 1`**, which random programs found later. It means the type if only the type has the member, so only the declaration is wrong here too. `int.abs()` is still the member of the variable. The fix that gives the variable another name leaves `int.parse` alone.

## How point 10 was measured

A program that isn't part of the project went through the views of all 28 programs in `examples` that have an `app`, from each window and route on, into all components and through what they are given. For the third rule, it also went through the 12 files without an `app`, as if each exported component without properties was a window. The last rule was measured by the checker itself.

| Rule | Found in `examples` | Of these wrong |
| --- | --- | --- |
| Every `Page` outside of a `Scroll` | 4 of 9 | all 4: the pages of `mail` and `player` stand in a `Router`, which stands in a `SidebarLayout`, which scrolls |
| Every `for` over a list that isn't constant, outside of a `Scroll`, where views stand below each other | 6 in own code | all 6: `glow` and `jless` calculate which lines fit, `sonner` goes through a few corners of the window, and the songs of `player` are in a `Router` |
| The same from windows only, without lists in views that have a height, `max_height` or `clip`, but also in `Grid` and `Flow` | 1 | 1: the corners in `sonner`, whose views are layers |
| The same without layers, and only lists that the program itself makes longer (with `push`, `append`, `insert`) | 0 | |

The last one is what is built. `examples` has nothing that it finds, so it shows that there is no false alarm, and not how often it helps. The first four writers of `newcomer` all had a `Page` without a `Scroll`, and their programs aren't in the project. The cases in `apps.txt` are written like the one with the list that is saved.

A board of four rows in a state doesn't get longer, so small games stay without a warning. The rule doesn't see a page that is too high because of many fields, a list that comes from a file or a server and that nothing is added to, and pages in routes. For those somebody has to lay out the window: the prover, or `mosaic_scene`, whose problem `Outside` proposes a `Scroll` already.

`std` has no window, so its components only count where a program shows them. It costs a walk through the views of the windows, at most 10,000 of them, and stops at every `Scroll`.

## How it was tested

All of this ran on a machine with Linux and 4 cores. The first two points are of the last commit in `mosaic_check`, with the shared branch of 15:51 in it. The others are from before that.

- `cargo fmt -p mosaic_check -- --check` and `cargo clippy -p mosaic_check --all-targets --no-deps -- -D warnings`: nothing.
- `cargo test -p mosaic_check --no-fail-fast`: everything passes but `golden` and `large`. The same are red on `f71a7a58f` without this branch, which I ran for that:
    - `golden` in seven cases: `angles`, a number is wanted; `calls`, arguments in the order of another language; `effects`, errors that nobody looks at; `gestures`, keys; `specs`, statements do nothing; `tests`, services for a component; `types`, a value in a struct of its own.
    - `components_with_two_ways_to_the_next` in `large`: `layout.cyclic` for a program that was right before.
    - `certain` is red there, and green here: `certain.txt` missed "write `…`" for the name of a template among arguments (`use Sized`).
- `cargo test -p mosaic_fuzz --no-fail-fast`: all 46 pass, also the three programs that moved.
- `cargo test -p mosaic_interp --features check --no-fail-fast`: all 321 pass, with all examples.
- `mosaic check` for the 28 packages and 14 files in `examples` and `site`: no error and no warning, except three `name.unused` in `site/previews`, which were there before.
- New random programs, before point 12: 4,000 of `pure` and 2,500 of `mistakes` with nothing found, and 1,000 of `ui` with one finding, which isn't from this branch (see "For others").
- Speed: processor time of `mosaic check` before this branch and now, 60 times each in turn, the least and the middle in ms: `uptime` 205 and 238 before, 207 and 239 now; `board` 81 and 93, now 76 and 92; `site/previews` 100 and 120, now 101 and 120. So it is as fast as before.

## Questions

1. **`theme.not_dark` isn't in the specification.** Proposal for "Light and dark" in chapter 10: `#error-rule("theme.not_dark", severity: "warning")[The theme that `dark_theme` or `terminal_dark_theme` names is another one than the light theme, and neither it nor a theme that it extends says `look.dark`.]` Until then, the code is only in `src/codes/style.rs`.
2. **`layout.overflow` says "the message shows them"** about the values and the size of the window. The warning of point 10 names a list instead, without an example. Is that enough, or should the rule say "or names the list that can get too long"? Meanwhile the warning is as described above.
3. **May a list hold `void`?** Random programs found that `[1, 2].map(x => print("$x"))` and `[1, 2].map(x => if x > 1 { 3 })` are accepted and make a `List<void>`. The chapters allow it as they stand, so nothing was changed:
    - Chapter 4 lets a `void` expression be the body "of something whose result is `void`", and calls `Result<void, E>` "allowed, as for any type parameter". Chapter 5 gives an `if` without `else` the type `void`, and a lambda without a known result type that of its expression.
    - The checker is stricter where the type is written: `List<void>`, `(int, void)` and `void?` are `type.void`. `language.md` says that `void` has no value.
    - This is 4.63 of [the findings](../findings/chapter-4.md). The board accepts those as they stand, and gives them to `attack-fix`. That branch has nothing for 4.63 so far.

    Proposal, as in 4.63: "`void` has no value. It can only be the result of a function, and a type argument of an enum such as `Result`, where the part is left out. Anywhere else it is the error `type.void`." After the type arguments of a call are found, the checker asks whether its result has a list, set, map, tuple or optional of `void`. The message would stand at the body of the lambda: "this gives nothing, so `map` has nothing to put into its list", and for the first program name `for x in [1, 2] { … }`. No program in `examples` and `site` has such a type (42 were looked at), so none of them would be refused. `run(() => print("a"))` with a result `R` alone stays right. If the answer is yes, it is about 10 lines here, or in `attack-fix`.

## For others

- `crates/mosaic_fuzz/corpus`: three programs moved from `open`, in a commit of their own. Only `c_not_none` is left there, which is for whoever has `mosaic_c`.
- **Two that met in the join**: the shared branch says something of its own about `k.key`, `k.code` and `k == .enter` now (`body/keys.rs`). It had no fix for `k.key == .enter` and `match k.key`, and has both now.
- **`language.unused` in a package without an `app`**: a translation counted as used if only the tests of the library had its text, as "Save" in `std/ui/buttons.mos`. `check` and `diagnose` said different things about such a package, which random programs found (`language/reached.rs`, a commit of its own).
- **A finding of random programs that isn't from here**: `mosaic-fuzz run ui --from 3500497 --count 1` says that the interpreter prints `[0,8,4,7]` in line 38, where `is 0` is expected. The checker from before this branch makes the same JavaScript of this program. Nobody has looked yet who is right.

## To go on

- The list of `next-3`, part 1, is done as far as it is said above. The three questions are open.
- If the answer to question 3 is yes: the check after the type arguments of a call, and a case for each of the two programs.
- What point 10 leaves out (many fields, lists from files, pages in routes) needs a window that is laid out. The prover or `mosaic_scene` can say it, and the checker can't.
