# the small changes of the language
Status: ready
Updated: 2026-12-25 05:42 UTC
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
- 110: `Vec3`, `Vector4` and their like get `float3` and `float4` as a likely fix, no certain one, like `Vector2`: a type of one's own that isn't imported can have that name.
- 76, after taking in `messages-3`: `private` in a theme or an `extern` block gets a message of its own, since others do see what is there.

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
Tonight, after taking in the shared branch at `7b826a43`, and beside an unchanged copy of `cbee0959`. Between the two, only the board differs. `c9f0af13` came after the tests; it changes only two results and a test host of `mosaic_paint` and `mosaic_rt`.

| Tests | Passed and failed here | There |
| --- | --- | --- |
| `mosaic_syntax` | 58 and 2 | the same 2 fail |
| `mosaic_check` | 131 and 5 | the same 5 |
| `mosaic_ir` | 169 and 0 | |
| `mosaic_interp` with `check` | 287 and 8 | the same 8 |
| `mosaic_lsp` | 92 and 6 | the same 6 |
| `mosaic_tools` | 145 and 3 | the same 3 |
| `mosaic_shader` | 24 and 0 | |
| `mosaic_fuzz` | 39 and 5 | the same 5 |
| `mosaic_js` | 50 and 32 | not run |
| `mosaic_c` | only the part below | not run |

- **`golden` of `mosaic_check` fails there with two cases more**: the ones that my last commits correct. The other cases that fail are the same, and none is about these changes.
- **JavaScript**: all 15 tests of the library fail, only because of `zone_offset`, a function that they have in common. In New York nearly every call differs, because the test wants the zone to be UTC. With `TZ=UTC`, where I ran 13 of them, only moments that don't exist differ (`NaN`, `inf`, `1e21`), and the tests still fail. No call of `vectors`, `follow`, `private_members` or `optional` differs. Most of the others stop at a class in `layout.css` that `css/rules.rs` doesn't know. Before this merge, the tests of the library passed, all 15.
- **C**: `functions_of_the_library` doesn't compile on the shared branch, because `tests/std.mos` has two structs called `Named` since two branches were joined. `f57f27d9` on the branch of `core-2` corrects that. With one of them renamed here for a try, the two functions with vectors gave the same in 120 calls. **The whole suite of `mosaic_c` wasn't run**: it doesn't end before the quiet hour.
- 109, 77, 76, 110 and 75 each have cases that pass and that fail, and run in the interpreter and in JavaScript. 110 also runs in C and in a shader.
- Clippy finds nothing in the files that are changed here. It finds 17 places in others, 1 in `mosaic_syntax`, 1 in `mosaic_check`, 1 in `mosaic_interp` and the rest in `mosaic_js` and `mosaic_prove`. `mosaic_c` wasn't looked at after the merge.
- The specification has no problems, both appendices are up to date and the PDF can be built. The 34 examples of the skills have none either. Both grammars know the changes: 87 texts and 653 sources parse. One of these was `vectors.mos`, which the grammar for editors couldn't read, because its structs have small letters.

## Questions
None. The two of before are answered: `is_private` is in the IR, and a message about an index names the nearest `int`.

## For others
- **Whoever writes or changes a generator**: 109, 77, 76, 110 and 75 need nothing there. Points and vectors arrive as arithmetic with their parts, and a type that follows is a type argument like others. Whoever shows values reads `mosaic_ir::Field::is_private`.
- **Whoever writes messages**: `Hiding::Public` in the parser is for places where a member can't be `private` because everybody sees it.
- **`core-2`**: `f57f27d9` is needed on the shared branch, see above. The angles of the first part changed `std/core/math.mos` and `mosaic_ir/src/math.rs` in `asin`, `acos`, `atan` and `atan2`, with new helpers `arc` and `direction`. `sin`, `cos` and `tan` are as they were.

## To go on
`language-3` in the same worktree, on a new branch from the shared one. Nothing of it is begun.
