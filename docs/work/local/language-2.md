# the small changes of the language
Status: working
Updated: 2026-12-25 04:43 UTC
Paths: this report, `crates/mosaic_syntax`, `crates/mosaic_check`, the grammars in `editors/`, `language.md` and the chapters. Also `std/core/math.mos` with its copy `crates/mosaic_ir/src/math.rs`, tests of the interpreter, of both generators and of the shaders, `skills/`, and one file of `examples/ports/ray_weekend`

## Done
### The second part
- **A service that asks for values (109)**, `838ce3e2`. `state token: string?` and `computed signed_in: bool` without a value, beside a function without a body.
- **Texts in which nothing is special (77)**, `b3997847`. `#"\d+ "x""#`, with more `#` where needed, and over several lines with three quotes.
- **`private` (76)**, `4b7da4f9`. In front of a field, constant, `computed` or function of a type or an `extend`, and of the members of a service.
- **Operators for points and several numbers (110)**, `ff0520e9`. `(a + b) * 0.5` for `Point`, `float2`, `float3` and `float4`, which are new in `std/core/vectors.mos`. The checker writes them as arithmetic with the parts, so the IR and the generators are as they were.
- **Type parameters that follow (75)**, `cb699ebd`. `ending(net)` finds the `P` of `<P, S: Puzzle<P>>` if `Net` has one `Puzzle<…>` only. This also holds for structs, components, members of an `extend` and functions that are used as values, and before the lambdas of a call are looked at.
- **Private fields in values that are shown (76)**, `5043a124`. A failed `expect` and the states in the tools show `Token(id: 1, …)`. `mosaic_ir::Field` has `is_private` for that.

What was decided where the rule left something open:

- 109: an implementation leaves nothing open itself. A `state` of the service stays a `state`, because the service's functions change it; a `computed` can be either. An `intrinsic` function doesn't count as one that is left open.
- 77: three quotes behind a `#` always begin the form over several lines, so `#"""#` isn't the text `"`. `r"\d"` gets the certain fix `#"\d"#`.
- 76: `private` stands before all other words. Cases of enums, what belongs to a trait, and the members of components can't have it.
- 76: `==`, hashing and patterns don't change. Others make a struct without its private fields if each of these has a default, and `with` keeps their values.
- 76: `extend Token: Codable { }` is allowed only in the module of a struct with a private field, and counts everywhere.
- 76: an implementation in another module takes a private member over as it is. It can't use or replace it, nor implement a service that leaves one open.
- 76: the fix that takes `private` away is certain only where it changes nothing, as in a component. For a case or a trait it is likely.
- 110: the number may stand on the left of `*`, as with dimensions, and may be anything that becomes a `float` by itself, so an `int` and a `Ratio` too. Two points have no product, because the product of two lengths is no length.
- 110: `length` and `normalized` are `computed`, `mix` takes 0.5 if no amount is given, and `normalized` of zero is zero.
- 110: the names `float2`, `float3` and `float4` are kept for the library, like `float32`. `Point.plus` and `Point.minus` stay, because programs use them.
- 75: what follows wins over what an argument or the expected type says, because no other type has the trait. So `same(to: n, of: net)` converts an `int` where `P` is `float`, and a wrong argument is reported at the argument. Only a written type argument stays.
- 75: with several implementations nothing follows, and the message lists them. Without any, it says which trait is missing. A type that is written still lists all its arguments, `Game<int, Net>`.
- After taking in `messages-3`: `private` in a theme or an `extern` block gets a message of its own, since others do see what is there.

### The first part
Three of the eight changes.

- **`?.` in front of a change (108)**, `91ad6395`. `page?.count += 1`, `page?.lines.push(x)` and `pages[id]?.count += 1` change what is there and do nothing without a value. It becomes a test, a copy that is changed and an assignment, without a new part of the IR.
- **Any whole number as an index (111)**, `da7a0a54`. For lists, `Bytes` and `slice`, and also for `get`, `insert(at:)` and `remove(at:)`.
- **Angles (120)**, `e02f3347`. `atan2`, `atan`, `asin` and `acos` give a `deg`, `deg.radians(x)` makes one from a number of radians, and `angle.radians()` was there already. `ray_weekend` and the skills no longer go around the old rule.

What was decided where the rule left something open:

- 108: positions are worked out once, and the right side or the arguments only if there is a value. If they may have changed the place, the optionals are looked at again after them, and nothing changes if the value is gone by then. An entry of a map is changed and never added. `bind page?.title` is an error. Parentheses end the chain.
- 108: the new warning `async.old_value` also comes for `page?.count += await f()`, which loses changes the same way.
- 108: a change works on a copy, so a `push` behind `?.` may copy the list, as `var next = page` does when written by hand. That follows from how it is built. It wasn't measured.
- 111: an index that no `int` holds becomes the nearest `int`. It is outside of every list, so the program stops as it should, but the message may name that `int` in place of the real number.
- 111: an `if` directly between the brackets still wants an `int` in its branches.
- 120: `asin` and `acos` of 0.5 and -0.5 are exact by a case of their own, because turning radians into degrees gave 30.000000000000004deg.
- 120: where a number is wanted and an angle found, a note names `radians()`. The likely fix still divides by `1deg`.

## How it was tested
After taking in the shared branch at `9372352b`, and beside a copy of that commit built from nothing.

| Tests | Passed and failed here | At `9372352b` |
| --- | --- | --- |
| `mosaic_syntax`, `mosaic_check`, `mosaic_ir`, `mosaic_tools`, `mosaic_lsp` | 476 and 14 | 477 and 13 |
| `mosaic_interp` with `check` | 256 and 5 | 252 and 5 |
| `mosaic_shader` | 24 and 0 | 24 and 0 |
| `mosaic_fuzz` | 34 and 3 | 34 and 3 |
| `mosaic_js` | 60 and 13 | 60 and 10 |
| `mosaic_c` | 41 and 2 | 41 and 2 |

- **Four tests fail here and not there.** `repeated_pieces` measures time and passes alone. The others are the new `angles`, `optional` and `positions` of `mosaic_js`. They stop where `collections`, `json` and `text` do on the shared branch: the generator doesn't know the tokens `look.…` yet. With that check switched off for one run, in smaller groups, all values and stops of these three that could be compared were the same in Node and in the interpreter. 3 groups of 200 calls were left out in each run.
- The other failures are in both. Where one test checks many things, what it prints was compared too, so that nothing new hides in it. With `UPDATE=1`, only `members.txt` of the older cases comes out differently from the shared branch, and that is meant.
- **`golden` fails on the shared branch**, with about 40 cases whose results aren't written down yet, most of them in `apps.txt` and `kernels.txt`. I left them alone. The cases of these three changes have theirs.
- Each change has cases that pass and that fail, and runs in the interpreter, in JavaScript with Node and in C, with random values. 108 also runs in handlers of components, in the interpreter only.
- Clippy finds nothing in the files that are changed here. It does in others: 5 in `mosaic_check`, 3 in `mosaic_js/src` and 4 in its tests, 1 in `mosaic_c`.
- Grammars: all 84 texts parse, and one test fails, the one with Neovim, there as well. The three changes needed nothing in a grammar.
- The 23 examples in the skills have no problems. The checks of the specification find one: appendix B is out of date, there as well, because of `href`.
- Every program in `examples/` has as many errors as on the shared branch, where 12 of the 13 ports have some.

## Questions
None. The two of before are answered: `is_private` is in the IR, and a message about an index names the nearest `int`.

## For others
- **`core-2`**: `std/core/math.mos` and `mosaic_ir/src/math.rs` changed in `asin`, `acos`, `atan` and `atan2`, with new helpers `arc` and `direction` for the radians. `sin`, `cos` and `tan` are as they were.
- **Whoever has the library tests**: `numbers` and `views` in `crates/mosaic_interp/tests/library.rs` don't compile on the shared branch. The first has an `expect` inside of a `for` on one line, the second a size without `px`.
- **Whoever has the generator for JavaScript**: `look.tint`, `look.hue`, `look.vividness`, `look.accent_hue` and others have no value there, which stops nearly all tests of the library.
- **Whoever has `std/ui/dates.mos`**: it isn't formatted.
