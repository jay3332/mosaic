# Messages of the checker, fourth round

Status: working
Updated: 2026-12-25 04:48 UTC
Paths: in `crates/mosaic_check`: `src/suggest`, `src/body`, `src/codes`, `src/unused.rs`, `src/circles.rs`, `src/unheard.rs` (new), `src/problems` (new), `tests/cases` and `tests/certain.*`; `crates/mosaic_syntax/src/parser` and `src/format`; `crates/mosaic_tools/src/fix.rs` and `src/fix`; in `crates/mosaic_base` how messages are written for people; the lines about patterns in `language.md` and chapter 5

On [the third machine](machine-3.md), from the state of [`messages-3`](messages-3.md) that has the shared branch of 04:21 UTC in it. The numbers are those of [`site`](site.md) and [`ports-4`](ports-4.md).

## Done

Written, compiles, and tried with small programs. Most of it is in the new `crates/mosaic_check/src/body/meant.rs`.

| | What it says now | Where |
| --- | --- | --- |
| 48 | `names += ["Ana"]` gets the certain fix `names.push("Ana")`, and a list `names.append(more)` | `body/operands.rs` |
| 50 | A service in a `mutating` function: no fix, and the way out in words | `body/names.rs`, `not_consumed` |
| 51 | `TestRandom` has its members already | |
| 52 | `.wifi` without a type names the type that has it, as a proposal if there is one, or lists them | `with_type_before` |
| 53 | `Icon(.bike)` leads to `.person_cycling`, which was called so. For other words it names a few icons and `mosaic icons <word>` | `icon_with_old_name`, `icons_for` |
| 9 | `Progress(40%, label: "Bread")` is one message, with the certain fix `value: 40%` | `body/view/args.rs`, `for_another` |
| 155 | `[0].concat(bytes)` is one message at the list | `list_before_dot` |
| 157 | A call that doesn't fit a component of the library, but something with the same name that a module of the package exports: one message with the import as a proposal, and no fix inside of the call | `is_for_package` |
| 158 | `bind page.title` for a property `page` proposes `value: page.title, on change(v) => page_change(page.with(title: v))` | `body/view/bind.rs` |
| 159 | `text.chars.all(…)` says that `chars` is a function, with the certain fix `()` | `lacks_call` |
| 160 | `int.from(ms)` for an `int64` gets `ms.to_int()` | `from_whole` |
| 162 | `a ?? b > c` says that `>` is worked out first, with the parentheses as a certain fix | `coalesce` |
| 163 | `min(a, b, c, d)` gets `[a, b, c, d].min()`, and `width: min(560px, 90%)` gets `width: 90%, max_width: 560px` | `of_several`, `limit_of_size` |
| 164 | "here it is written as" only names what the component has, and `items` leads to `rows` for a `Table` | `body/view/args.rs`, `suggest` |
| 169 | A warning for an event in a `defer` of a `mount` or in `on disappear`, which nobody hears: `event.unheard` (new) | `src/unheard.rs` |

## To go on

**Half done:**

- None of the above has a case in `crates/mosaic_check/tests/cases` yet, and `golden` and `certain` haven't run since. They will want `UPDATE=1`, and each change of expected output has to be looked at. Expect changes in `calls`, `components`, `members`, `names`, `numbers`, `optional`, `state` and `views`
- `event.unheard` has no entry in `src/codes/components.rs`, no rule in `spec/src/chapters/08-components.typ` and no line in `crates/mosaic_fuzz/src/mistake/rules_views.txt`. Until then the tests about codes are red. After the rule, run `diagnostics.py`, `diagnostics.py --check`, `build.py --check` and `check_grammar.py` in `spec/`

**Not begun:**

- A template used as a value: `func a() -> int = Small` gives `name.not_a_value` today, so this only needs a case
- 55, explanations as wide as the terminal (`mosaic_base` and `mosaic_cli`)
- 56, `mosaic check 1.mos` for a file alone shouldn't ask for another name, `assert 1 == 1` in a test should say `expect` in one message, and what `layout.cyclic` proposes
- 49, what painting finds and the check could: warnings with the codes and words of `crates/mosaic_scene/src/access`, only where they are certain for every size of the window and both themes. The largest part. Planned as `crates/mosaic_check/src/problems`

**Tried:** the names of arguments decide in 157 whether the call fits what the package exports. Without this, every typo in a call of `Row` would have proposed an import in a package that has its own `Row`.

## How it was tested

## Questions

## For others
