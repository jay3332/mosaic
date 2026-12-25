# Chapters 5 and 6, expressions and statements: where the program does something else

Two readers compared chapters 5 and 6 of the specification with the checker and the interpreter, one of them sentence by sentence, the other one with programs that try to break it. A third one tried to refute each finding, joined those that say the same, and refuted 3. **What stands here is what was left: 72 findings.** The programs ran with `dde63942`. On 25 December 2026 each program that stands by itself ran once more through `check`, `fix` and `tree` of `de9f80a0`, the shared branch of 13:27 UTC, and behaves as described. The first one needs its two files, and the one with the pigeons is shortened. In *Refuted*, the entry with six programs names what is corrected in the newest state.

*Serious* means that a program is accepted and computes something wrong, that the compiler dies, or that a right program is broken by its own fix. No correction was tried, so how many lines one takes is an estimate. Names such as `b/m2` are programs in [`chapter-5-6-programs.txt`](chapter-5-6-programs.txt). Line numbers are those of `dde639423`, unless a sentence says otherwise.

| | Serious | Normal | Small |
| --- | --- | --- | --- |
| `mosaic_check` | 8 | 13 | 24 |
| `spec` | 0 | 0 | 19 |
| `mosaic_ir` | 0 | 2 | 1 |
| `mosaic_syntax` | 0 | 2 | 1 |
| `mosaic_interp` | 1 | 0 | 1 |

## Serious

### 5-6.1 The certain fix behind `$` writes `$self.half`, which is `self` and then the text `.half`

`mosaic_check`. crates/mosaic_check/src/body/names.rs:891-916 (`needs_self`), :835-840 (constants, static functions and cases of the type), :382-396 (`group_alone`), crates/mosaic_check/src/body/meant.rs:44-47 (`width` and `height`)

05-expressions.typ:637, Interpolation: "Each `$name` and `${e}` is replaced by the text of its value." With 02-lexical.typ:259, "`$name` takes one name, as long as possible", and docs/design/additions.md:668, "a fix is certain only if whoever wrote the line would make it without thinking"

```mosaic
// mosaic.toml: name = "halves", version = "0.1.0", source = "src"

// src/halves.mos
trait Halved { func half() -> int }
extend int: Halved { func half() -> int = self / 2 }

// src/main.mos
extend int { func shown() -> string = "half: $half" }
export component App { Text(10.shown()) }
```

**Happens.** check: `name.unknown` at 1:47, "`half` comes from an `extend` of another module, so it needs `self.`", with the certain fix `self.half`. `mosaic fix` writes `"half: $self.half"`. After that, check: no problems. tree: `Text "half: 10.half"`. The same fix for a constant or a static function of the type gives `"$cents of $Money.least"`, and then `name.not_a_value` for `Money` (fin/a01.mos, mine/a01/static.mos). `$width` in a component gets `$self.width` as a likely fix (mine/a01/w.mos).

**Should.** The fix writes `"half: ${self.half}"`. The next message then says that a function has no text, which is the real mistake. And `"$cents of ${Money.least}"`. The code is wrong: directly behind a `$`, only one name counts.

**Correction.** One function for all fixes that put something in front of a name. Directly behind a `$`, it writes the whole in `{…}`. `wrap_in_string` (crates/mosaic_check/src/body/text.rs:183) does that already for fixes that add something behind a name. About 15 lines, with one case for each of the four places.

### 5-6.2 `x in a..b` compares a variable with the value that it gets while `a` or `b` is evaluated

`mosaic_check`. crates/mosaic_check/src/body/range.rs:137 (`in_range`), :156-162: a value that is a variable gets no name of its own (:159, `ExprKind::Local(_) => v`), so it is read when it is compared

05-expressions.typ:406 and :411, Membership and tests: "`x` is evaluated first", and "`a` and `b` are both evaluated". With :61, "The operands of an expression are evaluated completely, one after the other, in the order in which they are written, each in the state that the one before it left"

```mosaic
func f() -> bool {
  var n = 20
  return n in (if n > 0 { n = 5; 1 } else { 0 })..10
}
component App { Text("${f()}") }
```

**Happens.** check: no problems. tree: `Text "true"`. `n` is 20 when it is evaluated. Then the start of the range sets it to 5, and 5 is what the range is compared with. The start of a range is read too late as well, if its end changes the variable (mine/a03/all.mos, the line `low`). A list in place of the range, `+`, `<`, and a copy with `let` are right.

**Should.** `Text "false"`: 20 isn't in `1..10`. The code is wrong.

**Correction.** Give a `var` a name of its own too, unless nothing that is evaluated after it changes a variable. About 6 lines, and the lines of mine/a03/all.mos as a test.

### 5-6.3 A mutating function behind `?.` undoes what else changes while it runs

`mosaic_check`. crates/mosaic_check/src/body/behind.rs:245-307 (`change_copies` copies what each `?.` has found, and writes all copies back), called by `call_behind` at :180. `change_again` at :310 looks again only at what the arguments have changed, before the call

06-statements.typ:168, Functions that change their value: "When the body has ended, give the place the value that `self` has now, as in the last two steps of an assignment." With :123, "step 5 looks at the optionals again, and at a `none` the assignment ends there, without a change"

```mosaic
struct S {
  n: int
  mutating func add(k: () -> int) { n += k() }
}
export component App {
  state o: S? = S(n: 1)
  func drop() -> int { o = none; return 5 }
  mount { o?.add(() => drop()) }
  Text("${o == none}")
}
```

**Happens.** check: no problems. tree: `Text "false"`: `drop` has set `o` to `none` while `add` was running, and after it the old value is back. Other changes are lost in the same way, without a word: mine/a04/p30a.mos gives `6 0` and not `6 7`, mine/a04/p30c.mos `2 6` and not `1 -1`, mine/a04/p30d.mos `1 0` and not `1 3`. Without `?.` the same programs are right (mine/a04/plain.mos).

**Should.** `Text "true"`. Only the place that the function was called on gets its new value, and nothing gets one if the optional in front of it is `none` by then. The code is wrong.

**Correction.** After the body, follow the path once more, end at a `none` or at an entry that is gone, and write only the place itself. About 25 lines, with the four programs as cases.

### 5-6.4 `w?.xs[first()] += 1` reads the place before its index is evaluated

`mosaic_check`. crates/mosaic_check/src/body/optional.rs:76 (`assign_optional` takes out what stands in front of `?.` before the indexes behind it are evaluated), crates/mosaic_check/src/body/place.rs:83-86 (`name_positions`)

06-statements.typ:110-111, Assignment: evaluate the indexes and keys from left to right, once, and then, "If there is an operator, read the value v of the place now." With :122, "So step 1 goes along π and looks at the optional in front of each `?.`"

```mosaic
struct S { xs: List<int> }
component App {
  state w: S? = S(xs: [1])
  func first() -> int { w?.xs.insert(10, at: 0); return 0 }
  mount {
    w?.xs[first()] += 100
    print("${(w?.xs ?? []).map(x => "$x").join(" ")}")
  }
  Text("x")
}
```

**Happens.** check: no problems. tree: `printed: 101 1`. `first` puts a 10 in front of the 1, and this 10 is lost: what stood in `w` before `first` ran is changed and written back. The same statement without `?.` gives `110 1`. If the list is empty before, the program stops with `list.index` at a position that is there by then (mine/a04/index.mos).

**Should.** `110 1`. The indexes are evaluated first, and the place is read after that. The code is wrong, and the chapter could say it more clearly.

**Correction.** Take out what stands in front of `?.` once more after the indexes. About 20 lines, and two programs. Sentence behind 06-statements.typ:123: "If there is an operator, step 2 looks at them again too, because an index can change them."

### 5-6.5 `?` returns an error or `none` as a value of a refinement type that excludes it

`mosaic_check`. crates/mosaic_check/src/body/optional.rs:682 (`leave_with` looks only at the base of the result type, `underlying(ret)`), :317 (`passes_on`)

05-expressions.typ:383, Working with optionals: "returns `.error(x)` with the error `x`. R must be a `Result<S, F>`, where F is E." With 04-types.typ:704, "A value goes from the base to the refinement type without a word where the condition is proved"

```mosaic
type Fine = Result<int, string> where self is .ok
func g(n: int) -> Result<int, string> = if n > 0 { .ok(n) } else { .error("no") }
func f(n: int) -> Fine { return Fine.from(.ok(g(n)?)) ?? panic("never") }
component App { Text("${f(1) is ok} ${f(0) is ok}") }
```

**Happens.** check: no problems. tree: `Text "true false"`: `f(0)` is a `Fine`, and it is an error. With `type Present = int? where self != none`, `a?` returns `none` as a `Present` (a/a05.mos). `return a` in such a function is rightly `refine.unproved` (mine/a05/ret.mos).

**Should.** `refine.unproved` at `g(n)?`. The code is wrong, and the chapter doesn't say what counts if R is a refinement type.

**Correction.** Ask for the proof for `none` or `.error(x)`, as a `return` does. About 6 lines, and two cases in refine.txt. Sentence below the table: "If R is a refinement type, what is returned must be proved to fit, as at a `return`."

### 5-6.6 What a quantifier changes is forgotten: facts from before it come back

`mosaic_check`. crates/mosaic_check/src/body/expr.rs:698 and :705 (`quantifier` keeps the facts with `flow.fork()`, and brings all of them back with `flow.back(before)`)

05-expressions.typ:441, Quantifiers: "`forall x in xs where c { p }` is `true` if `p` is for every item of the list `xs` for which `c` is." With 04-types.typ:721, What is known: "A fact that mentions a variable ends where the variable is assigned, where a mutating function is called on it, and at the start of the body of a loop that does either"

```mosaic
type Pos = int where self > 0
func f() -> Pos {
  var k = 5
  let all = forall x in [1] { if x > 0 { k = 0; true } else { true } }
  if all { return k }
  return 1
}
component App { Text("${f()}") }
```

**Happens.** check: no problems. tree: `Text "0"`: a `Pos` is 0. The body of the quantifier sets `k` to 0, and after it `k = 5` counts again. The same happens with a change in the condition after `where` (mine/a11/local2.mos) and with a state that a called function changes (mine/a11/facts.mos).

**Should.** `refine.unproved` at `return k`. The code is wrong. It is the mistake of 4.2 at a place that isn't named there.

**Correction.** Do the same as for a loop: collect what the condition and the body change, and forget it before them with `forget_assigned` (crates/mosaic_check/src/body/proof.rs:358). About 8 lines, and the three programs in refine.txt.

### 5-6.7 The certain fix `_` for an unused name lets an arm match `none` too

`mosaic_check`. crates/mosaic_check/src/body/mod.rs:672-691 (`end_names`, which begins at :618; `FixStatus::Certain` at :682)

05-expressions.typ:531, Match: "`none` matches `none`, `_` matches everything, and every other pattern is for the value inside." With docs/design/additions.md:668, "a fix is certain only if whoever wrote the line would make it without thinking"

```mosaic
func f(o: int?, b: bool) -> int = match o { case x if b => 1  case none => 0  case _ => 2 }
component App { Text("${f(none, true)} ${f(5, true)} ${f(5, false)}") }
```

**Happens.** check: the warning `name.unused` for `x` at 1:50, with the certain fix `_`. tree: `Text "0 1 2"`. After `mosaic fix`, the arm is `case _ if b`, which matches `none` too. check: no problems. tree: `Text "1 1 2"`. Without a guard, `case x => 1  case none => 0` goes from `0 1` to `1 1`, and then there is at least the warning `match.unreachable` for the second arm (b/b08.mos). If `case none` stands before it, the fix is right (mine/b08/after.mos).

**Should.** No certain fix here: `x` says that there is a value, and `_` doesn't. The code is wrong.

**Correction.** If the name is the whole pattern of an arm, the value is an optional, and no arm before it is for `none`, then the fix isn't certain, and its title says that `_` is for `none` too. About 10 lines, and the two programs in certain.txt.

### 5-6.8 Shifts and `|` of literals are computed as an `int` where an `int64` is expected

`mosaic_check`. crates/mosaic_check/src/body/flexible.rs:14 (only `+ - * / %`), crates/mosaic_check/src/body/ops.rs:630-640 (`shift`), :121 (`!`)

04-types.typ:521, Finding type arguments: "integer literals and arithmetic made only of them" take on another type easily. With 05-expressions.typ:231, "An operand made only of integer literals … takes on a type", and :302, "`a << n` and `a >> n` take an `int` as n and give the type of `a`"

```mosaic
const mask: int64 = 1 << 31 | 1
component App { Text("$mask ${1 << 31}") }
```

**Happens.** check: no problems. tree: `Text "-2147483647 -2147483648"`. The right side is computed as an `int`, where bit 31 is the sign, and only its result becomes an `int64`. `(1 << 31) + 1` is wrong in the same way, and `1 << 20 << 20` is 0 (mine/b10/masks.mos). `const mask: int64 = 1 << 31` alone gives 2147483648. `(1 << 40) - 1` is `const.stops`. `const m: uint8 = !0` is refused, with the proposal `uint8.from(!0) ?? 0`, which is 0 where 255 is meant (mine/b10/others.mos).

**Should.** `Text "2147483649 -2147483648"`. `1 << 31 | 1` is made only of integer literals, so it takes on `int64`, as `2 * 3 + 1` does. The code is wrong: shifts, `&`, `|`, `^` and `!` don't count as arithmetic there. Masks are what people write with them, and those with more than 31 bits are wrong without a word.

**Correction.** Count these as flexible too: `<<` and `>>` with a flexible left side, `&`, `|` and `^` with two flexible sides, and `!` of something flexible. About 10 lines, with the lines of mine/b10/masks.mos as cases. Sentence at 05-expressions.typ:231: "`&`, `|`, `^` and `!` count as arithmetic here, and so do `<<` and `>>`, whose type is that of their left side."

### 5-6.9 A program that fills the memory aborts instead of stopping

`mosaic_interp`. crates/mosaic_interp/src/value/list.rs:12-31 (`MOST_BYTES` at :13, `room_for` at :16)

06-statements.typ:272, Functions, `program.out_of_memory`: "The memory that the program may use is full." With :274, by which an implementation chooses "the memory that a program may use"

```mosaic
component App {
  mount {
    var all: List<List<int>> = []
    for i in 1..40 {
      all.push(List.filled(4_000_000, i))
      if i % 10 == 0 { print("$i") }
    }
    print("${all.count}")
  }
  Text("x")
}
```

**Happens.** "memory allocation of 64000000 bytes failed", and the process aborts with the exit code 134. No place is named, and what the program has printed until then isn't shown. The limit of 900 MB came from outside: without one, the program would take what the computer has (not tried). Only a single collection or text has a limit, which is 2 GB.

**Should.** The program stops with `program.out_of_memory` and a place, and the window, the editor or the test around it goes on. The code is wrong. 4.17 is serious for the same reason.

**Correction.** Count the memory of all values that live, with a limit that can be set and that the documents name, and use `try_reserve` where collections grow. About 60 lines.

## Normal

### 5-6.10 The default of a parameter is evaluated before an argument that is written

`mosaic_check`. crates/mosaic_check/src/body/infer.rs:151 (`keep_order` doesn't know the defaults), :154-163 (they are put in after it)

05-expressions.typ:207, Calls and arguments: "Then the arguments, in the order in which they are written … Then the defaults that are needed"

```mosaic
func say(name: string) -> int { print(name); return 1 }
func f(a: int = say("default"), b: int) -> int = a + b
component App {
  mount { print("${f(b: say("argument"))}") }
  Text("x")
}
```

**Happens.** check: no problems. tree: `printed: default`, `printed: argument`, `printed: 2`. The default runs first if its parameter stands before that of a written argument. The same goes for structs, cases of enums, members and functions of a component (mine/a02/all.mos). It also decides which stop is reported: `int.divide_by_zero` of the default, and not the `list.index` of the argument (mine/a02/stop.mos).

**Should.** `argument`, `default`, `2`. The code is wrong.

**Correction.** Put the defaults into the order, behind the written arguments, before `keep_order` is called. About 10 lines.

### 5-6.11 A constant that needs itself through a default is found only when the program runs

`mosaic_check`. crates/mosaic_check/src/body/simple.rs:45-47 (`use_default`: a simple default is put in without a mention of the constants in it)

05-expressions.typ:20, Constant expressions, `const.cycle`: "A constant needs its own value: its expression, or a function that this calls, mentions it directly or through others."

```mosaic
func f(x: int = start) -> int = x + 1
const start: int = f()
component App { Text("$start") }
```

**Happens.** check: no problems. tree: `program.too_deep`, "a constant needs itself", at 2:20. The same if the default belongs to a field or to a case, or is a tuple (mine/a07/field.mos, mine/a07/case.mos, mine/a07/tuple.mos). With `x: int = start + 1` it is rightly `const.cycle` (mine/a07/notsimple.mos).

**Should.** `const.cycle` at `start`. The code is wrong. The rule doesn't name defaults, and should.

**Correction.** Mention its constants there. About 4 lines. The rule: "A constant needs its own value: its expression, a function that this calls, the default of a parameter that is left out, or the condition of a refinement type that is tested mentions it directly or through others."

### 5-6.12 A constant that needs itself through the condition of a refinement type is found only when the program runs

`mosaic_check`. crates/mosaic_check/src/body/type_call.rs:363-373 (`refined_from` doesn't mention the condition), crates/mosaic_check/src/consts.rs:240 (`circles`)

05-expressions.typ:20, Constant expressions, `const.cycle` (through the condition of a refinement type)

```mosaic
type Small = int where self < top
const top: int = if Small.from(3) is none { 1 } else { 2 }
component App { Text("$top") }
```

**Happens.** check: no problems. tree: `program.too_deep`, "a constant needs itself", at 1:31. With `json.decode<Small>` in the constant there is a value and no message at all: the stop inside of the condition becomes an error of `json.decode`, and `top` is 7 (mine/a08/json.mos, mine/a08/json2.mos).

**Should.** `const.cycle` at `top`. The code is wrong. The rule doesn't name conditions; the new rule in the entry before this one does.

**Correction.** Mention the condition there, about 5 lines, and for every refinement type that `json.decode` reads, about 15 more.

### 5-6.13 Constants of a type with type parameters aren't checked before they are used

`mosaic_check`. crates/mosaic_check/src/signatures.rs:684-702 (`MemberKind::GenericConst` becomes a function), crates/mosaic_check/src/consts.rs:92 (`constant_effects`), :240 (`circles`), :322 (`evaluate`), which don't look at these functions

05-expressions.typ:13, Constant expressions: "Constants are evaluated while compiling, also those that nothing uses, with two exceptions" (constants of a type with type parameters)

```mosaic
struct G<T> {
  x: T?
  const bad: int = 1 / 0
  const a: G<T> = .b
  const b: G<T> = .a
}
func f(g: G<int>) -> bool = g.x is none
component App { Text("${f(.a)}") }
```

**Happens.** check: no problems: not a word about `bad`, which divides by zero, or about `a` and `b`, which need each other. tree: `program.too_deep`, "too many calls inside each other", at 4:19. A constant like `bad` that is used stops the program with `int.divide_by_zero` (a/a09.mos), and one that prints does so when it is used (mine/a09/pure.mos). Without the type parameter, `check` finds the first two (mine/a09/plain.mos, mine/a09/plaincircle.mos).

**Should.** `const.stops` at `1 / 0`, and `const.cycle` at `a`. Neither needs to know what `T` is. The code is wrong, and the chapter should say when such a constant is evaluated.

**Correction.** Take them into the three checks, and evaluate those whose value doesn't depend on a type parameter. About 25 lines. Sentence behind 05-expressions.typ:16: "A constant of a type with type parameters is evaluated while compiling if its value doesn't depend on them, and otherwise at its first use."

### 5-6.14 `?` in a lambda without a result leaves it without a word

`mosaic_check`. crates/mosaic_check/src/body/optional.rs:655-658 (`Ret::Open`), crates/mosaic_check/src/body/lambda.rs:501-509 (`maybe_none`, which leaves `void` as it is at :505)

05-expressions.typ:382, Working with optionals: "returns `none`. R must be an optional", with `try.type` at :389

```mosaic
component App {
  mount {
    let show = (x: int?) => { print("got ${x?}") }
    show(none)
    print("end")
  }
  Text("x")
}
```

**Happens.** check: no problems. tree: `printed: end`. `show(none)` leaves the lambda without a word. In a function, and in a lambda whose type is known, there is rightly "`?` returns `none`, and this lambda has no result" (mine/a10/func.mos, mine/a10/known.mos).

**Should.** The same `try.type` at `x?`: the result of the lambda is `void`, which isn't an optional. The code is wrong.

**Correction.** Report `try.type` at the first `?` if the result that is found is `void`. About 10 lines.

### 5-6.15 The condition of a quantifier can change states and wait

`mosaic_check`. crates/mosaic_check/src/body/expr.rs:673-719 (`quantifier`)

05-expressions.typ:443, Quantifiers: "`c` and `p` are pure and have the type `bool`"

```mosaic
component App {
  state n = 0
  func bump() -> bool { n += 1; return true }
  mount { let _ = forall x in [1, 2] { bump() && x > 0 } }
  Text("$n")
}
```

**Happens.** check: no problems. tree: `Text "2"`: the quantifier has changed `n` for each item. The condition after `where` can do it too, and `await` is accepted (mine/a11/more.mos). In a view it is refused, with `state.in_view` (mine/a11/view.mos).

**Should.** `effect.not_pure` at `bump()`. The code is wrong. A quantifier ends as soon as its answer is clear, so nobody can see how often the effect happens.

**Correction.** Look at the effects of the condition and of the body, and report `effect.not_pure`. About 12 lines. Add "in quantifiers" to the list at 06-statements.typ:310.

### 5-6.16 `.from(5)` and `.clamp(500)` look for the function in the base type

`mosaic_check`. crates/mosaic_check/src/body/members.rs:851 (`implied`), :754-764

05-expressions.typ:162, Implied members: "If the type U has a case, constant or static function m, then `.m` is U`.m`. If it hasn't and U is a refinement type, use its base for U and repeat this step."

```mosaic
type Percent = int where self >= 0 && self <= 100
const a: Percent = .clamp(500)
const b: Percent? = .from(5)
const c: Percent = Percent.clamp(500)
const d: Percent? = Percent.from(5)
component App { Text("$a ${b ?? 0} $c ${d ?? 0}") }
```

**Happens.** check: `type.unknown_implied` at 2:21, "`int` has nothing named `.clamp`", and `type.optional` at 3:21, "this is an `int?`, which can be `none`, and a `Percent?` is expected". `Percent.clamp(500)` and `Percent.from(5)` are accepted. `.from("x")` for a refined `string` gets the proposal `"from"("x")` (a/a16.mos).

**Should.** No problems, and `Text "100 5 100 5"`. `Percent` has a `from` itself (04-types.typ:702), so its base isn't asked. The code is wrong.

**Correction.** Ask for `from` and `clamp` of the refinement type before its base. About 8 lines. The specification names `from`, but not `clamp` (see 4.11).

### 5-6.17 `p in 50..200` refuses what `p < 200` accepts

`mosaic_check`. crates/mosaic_check/src/body/range.rs:178-205 (`together`), :27 (`contained_in`). crates/mosaic_check/src/body/compare.rs:53-59 does it right

05-expressions.typ:411, Membership and tests: "The three have a common type that is `Comparable`." With :317, "The join lets an `int?` meet an `int`, and a refinement type its base. Also, a `Ratio` may meet a `float`"

```mosaic
type Percent = int where self >= 0 && self <= 100
func a(p: Percent) -> bool = p < 200
func b(p: Percent) -> bool = p in 50..200
func c(p: Percent) -> bool = p in [50, 200]
func d(p: Percent) -> int { var sum = 0; for i in p..200 { sum += i }; return sum }
func e(r: Ratio) -> bool = r == 1
func f(r: Ratio) -> bool = r in 0..1
```

**Happens.** check: `refine.unproved` at 3:39, 4:40 and 5:54, "`200` isn't a `Percent`", and `type.mismatch` at 7:33 and 7:36, "this is an `int`, and a `Ratio` is expected". `p < 200` and `r == 1` in the same file are accepted.

**Should.** No problems. The common type of `p` and `200` is `int`, and `r in 0..1` is `0 <= r && r <= 1`, which is accepted. The code is wrong.

**Correction.** Use the base of a refinement type in both, and a `float` beside a `Ratio`. About 6 lines. Sentence behind 05-expressions.typ:317: "A literal beside a refinement type is one of its base: `p == 200` is allowed for a `Percent`, and is `false`."

### 5-6.18 Constants that stop give a wrong reason

`mosaic_ir`. crates/mosaic_ir/src/opt/evaluate.rs:20-31 (`Why` has five reasons), :333 (what isn't known becomes `Why::Outside`), crates/mosaic_ir/src/opt/eval.rs:361-368 (`explain`), crates/mosaic_ir/src/opt/eval/ops.rs:74-83 (`unary`), crates/mosaic_check/src/consts.rs:415-421

05-expressions.typ:18, Constant expressions, `const.stops` (the reason that the message gives)

```mosaic
const least = -2147483648
const a = -least
const b = least.abs()
const c = 1 << 32
const d = 1.5.fixed(101)
const e = (0.0 / 0.0).round()
```

**Happens.** check: `const.stops` for all five, with reasons that aren't true. `-least` and `least.abs()`: "because an index isn't in its list". `1 << 32`, `1.5.fixed(101)` and `(0.0 / 0.0).round()`: "because a result doesn't fit in its type". The running program says it right (mine/a25/run.mos): "the result is too large for its type" twice, "shift by a negative amount or by more bits than there are", "a number can be written with 0 to 100 decimals, not with 101", "`round` of NaN isn't an `int`".

**Should.** The code and the text of the stop, as the running program gives them. The code is wrong.

**Correction.** Hand on the code and the text of the stop in place of `Why`. About 20 lines.

### 5-6.19 No `return` is proposed for an `if` or `match` at the end of a function

`mosaic_check`. crates/mosaic_check/src/body/mod.rs:918-974 (`missing_return`, which leaves out `if` and `match` at :950)

06-statements.typ:31, Blocks and scope, `function.missing_return`: "If the last statement is an expression that fits, the message suggests `return`." With :29, "an expression, which includes `if` and `match`"

```mosaic
func f(n: int) -> int { if n > 1 { 5 } else { 6 } }
func g(xs: List<int>) -> List<int> = xs.map(x => { if x > 1 { 1 } else { 2 } })
func h(n: int) -> int { n + 1 }
```

**Happens.** check: `h` gets the certain fix `return n + 1`. `f` (1:51) and the lambda (2:78) get no proposal, and each of the four values gets the warning `statement.unused` as well. The same with `match` (mine/a28/more.mos).

**Should.** The proposal `return if n > 1 { 5 } else { 6 }`, and no warnings for the values. In several languages the last `if` or `match` is the result, so people write this often. The code is wrong.

**Correction.** If each block of the `if` or `match` ends with an expression that fits, propose `return` in front of the whole, and leave out the warnings for these values. About 15 lines.

### 5-6.20 A wrong date in a constant is found only when the program runs

`mosaic_ir`. crates/mosaic_ir/src/opt/intrinsic.rs:245 (`_ => Err(Stop::Unknown)`), :14 (`LONGEST`, 10,000,000), crates/mosaic_ir/src/opt/eval.rs:259-263 (`json.encode` is known with two arguments, and has three)

05-expressions.typ:29, Constant expressions: "An implementation evaluates every constant expression that needs at most 10 million calls and rounds of loops while compiling, and reports it if it stops."

```mosaic
const start: Date = Date.parse("2026-02-30") ?? panic("no such day")
component App { Text("${start.year}") }
```

**Happens.** check: no problems. tree: `program.panic`, "no such day", at 1:49. The same with `int.parse("4x")` is `const.stops` (fin/b13.mos). The evaluator doesn't know the following, each tried in a constant that stops: `Date.parse`, `Time.parse`, `Instant.parse`, the text of a date and of a time, `to_bytes`, `string.from_bytes`, `graphemes`, `json.encode` with `pretty` or `names`, `json.decode` with `names`, and `Lanes`. Nothing is proved by them either: `const a: Some = "abc".to_bytes().count` is `refine.unproved`, and with `chars()` it is accepted (mine/b13/proof.mos). A text that is doubled 40 times isn't evaluated, although that is only 40 rounds (mine/b13/much.mos).

**Should.** `const.stops` for `start`. A wrong date in a constant is what this rule is good for. The code is wrong. A limit for the size of a text is good, but the chapter doesn't have it.

**Correction.** Add these functions; the interpreter has them in crates/mosaic_interp/src/intrinsics. About 80 lines. Behind the limit: "It may give up on an expression that makes a text or list with more than 10 million characters or items."

### 5-6.21 `0.1 == x` is refused for a `float32`, and `x == 0.1` is accepted

`mosaic_check`. crates/mosaic_check/src/body/compare.rs:40-46 (looks only at the right side). crates/mosaic_check/src/body/ops.rs:441-455 (`numbers`) looks at both

05-expressions.typ:231, Arithmetic: an operand made only "of a float literal next to a `float32`, takes on a type". With 04-types.typ:574, Joining types

```mosaic
func a(x: float32) -> bool = x == 0.1
func b(x: float32) -> bool = 0.1 == x
func c(x: float32) -> bool = 0.1 < x
func d(x: float32?) -> bool = x == 0.1
```

**Happens.** check: `type.operator` at 2:30, 3:30 and 4:31, for `0.1 == x`, `0.1 < x`, and `x == 0.1` where `x` is a `float32?`. `x == 0.1` for a `float32` is accepted, and so are `0.1 + x`, `max(0.1, x)` and `0.1 in [x]`. The likely fix `0.1 == float(x)` asks something else: it is `false` where `x == 0.1` is `true` (fin/b17fixed.mos).

**Should.** All four are accepted. The code is wrong: the side on which a literal stands shouldn't matter.

**Correction.** Look at both sides there too, and below the `?` of an optional. About 5 lines.

### 5-6.22 `x in 0.1..0.2` is refused for a `float32`

`mosaic_check`. crates/mosaic_check/src/body/range.rs:178-205 (`together`)

05-expressions.typ:411, Membership and tests: "The three have a common type that is `Comparable`." With 04-types.typ:574, Joining types, which sets float literals beside a `float32` aside

```mosaic
func a(x: float32) -> bool = x is 0.1..0.2
func b(x: float32) -> bool = x in 0.1..0.2
```

**Happens.** check: `type.no_join` at 2:35, "this is a `float`, and the values before it are a `float32`". The pattern `x is 0.1..0.2` is accepted.

**Should.** No problems. The code is wrong.

**Correction.** Set float literals aside there, as `joined` does. About 8 lines.

### 5-6.23 `() => save()` loses an error without a warning

`mosaic_check`. crates/mosaic_check/src/body/lambda.rs:459-462 and :493 (the value is dropped). `must_be_used` (crates/mosaic_check/src/body/unused.rs:31) is only asked for statements (crates/mosaic_check/src/body/stmt.rs:519)

06-statements.typ:27, Blocks and scope, `statement.lost_error`: "An expression whose value is dropped has effects, and is a `Result<T, E>` where `E` isn't `never`, so nothing looks at whether it has failed." With 05-expressions.typ:465, "the body can have any type, and its value is dropped"

```mosaic
component App {
  state n = 0
  func save() -> Result<int, string> { n += 1; return .error("full") }
  func twice(f: () -> void) { f(); f() }
  mount {
    twice(() => save())
    twice(() => { save() })
  }
  Text("$n")
}
```

**Happens.** check: the warning at 7:19 for `() => { save() }`, and none in line 6 for `() => save()`. The error "full" is lost in both. A handler without braces gets the warning (b/b24.mos). `() => n + 1` gets no `statement.unused` either.

**Should.** The warning for both. The short form is the one that people write. The code is wrong.

**Correction.** Ask it for such a body too. About 4 lines. The library may then get new warnings (not tried).

### 5-6.24 The certain fix for `for i: int in …` destroys the loop

`mosaic_syntax`. crates/mosaic_syntax/src/parser/stmt.rs:689-693 and :16, crates/mosaic_syntax/src/parser/foreign/block.rs:354 (`colon_block`)

03-grammar.typ:356, Statements: `For = "for" Pattern "in" <head> Expr`. With docs/design/additions.md:668, "a fix is certain only if whoever wrote the line would make it without thinking"

```mosaic
func f() { for i: int in [1, 2] { print("$i") } }
```

**Happens.** check: three errors. One of them, `syntax.colon_block` at 1:17, says "a body goes between `{` and `}`; indentation has no meaning", and has the certain fix `for i { int in [1, 2] } { print("$i") }`. After `mosaic fix`, there are two other errors, and the loop is destroyed.

**Should.** One error: a loop variable needs no type, with the likely fix `for i in [1, 2]`. The code is wrong. The place is that of 4.23, which is about `if let`.

**Correction.** Behind the pattern of a `for`, read a `:` and a type, and propose to take them out. About 10 lines.

### 5-6.25 The certain fix for `(x: int) -> int => …` makes it worse

`mosaic_syntax`. crates/mosaic_syntax/src/parser/lambda.rs:187-203 (`odd_lambda`, the certain fix at :202)

05-expressions.typ:466, Lambdas: "If no result type is known, it is that of the expression after `=>`" (a lambda whose result type is written). With docs/design/additions.md:668

```mosaic
const add = (x: int) -> int => x + 1
```

**Happens.** check: `syntax.unexpected` at 1:15, "`:` doesn't belong here", which isn't true, and `syntax.operator` at 1:22 with the certain fix `(x: int) => int => x + 1`. After `mosaic fix`: `name.reserved` and `type.unknown` for `int`. `(x: int): int => x + 1` gets "`:` doesn't belong here" twice (mine/b29/more.mos).

**Should.** One error at `-> int`: the result type of a lambda is found from its body. The likely fix takes `-> int` out. The code is wrong.

**Correction.** If a type and then `=>` or `{` follow the `->` or `:`, report this one error, and go on with the lambda. About 10 lines.

### 5-6.26 `case limit` isn't the constant `limit`, and nothing says so

`mosaic_check`. crates/mosaic_check/src/body/mod.rs:672-691 (`end_names`), crates/mosaic_check/src/body/pattern.rs:300-304 (`like_case`), crates/mosaic_syntax/src/parser/pattern.rs:377 (the end of a range)

05-expressions.typ:616, Patterns: "A new name never stands for a case, a constant or a variable with this name."

```mosaic
const limit = 5
func f(d: int) -> int = match d { case limit => 1  case _ => 3 }
component App { Text("${f(9)}") }
```

**Happens.** check: two warnings. tree: `Text "1"` for `f(9)`, because `case limit` matches everything. The warning `name.unused` at 2:40 has the certain fix `_`, which hides the mistake. `match.unreachable` is at 2:57. Nothing says that there is a constant with this name. The same goes for a parameter or a `let` (mine/b36/more.mos). `case 0..limit` only gets "expected the end of the range, but found `limit`" (mine/b36/range.mos).

**Should.** The rule is good, but whoever expects something else has to be told: "`limit` is a new name here, and not the constant", with the likely fix `case x if x == limit`, and no certain one. The code is wrong. For the cases of an enum, `match.new_name` does it already.

**Correction.** In `like_case`, ask for constants and variables with this name too. About 12 lines.

## Small

### 5-6.27 05-expressions.typ:19, Constant expressions, `const.not_pure`: "A constant expression … uses … `print`." With 06-statements.typ:290, "`print` isn't an effect, but it isn't allowed in constants, conditions of refinement types and specs"

`mosaic_check`. crates/mosaic_check/src/consts.rs:62-90 (`prints_or_reads` and `has_effect` don't follow functions that are given away as values)

```mosaic
func loud(n: int) -> int { print("loud"); return n }
const a: List<int> = [1].map(loud)
component App {
  mount { print("start"); print("${a.count} ${a.count}") }
  Text("x")
}
```

**Happens.** check: no problems. tree: `printed: start`, `printed: loud`, `printed: 1 1`: the constant prints, at its first use. The function that prints is given away by its name here. It can also be a constant itself (b/b12.mos), or a function of a trait (a/a12.mos). A lambda in the constant is rightly `const.not_pure` (mine/a12/values.mos). A condition, a token and an `assert` are accepted with such a function too (mine/a12/p51b.mos). Such a constant isn't evaluated, so a `1 / 0` in it shows only when the program runs (mine/a12/stops.mos).

**Should.** `const.not_pure` at `loud`. The code is wrong.

**Correction.** Let the evaluator report it when it gets to a `print`. About 12 lines. Conditions and tokens can be evaluated while the program runs, so chapter 6 needs a sentence on what happens there.

### 5-6.28 05-expressions.typ:215, Calls and arguments: "A function whose result is `never` doesn't return. What follows it in the same block is never reached."

`mosaic_check`. crates/mosaic_check/src/body/infer.rs:187 (`infer` takes `never` as the type of both arguments, and `max` needs `Comparable`)

```mosaic
component App {
  mount { let a = max(panic("b"), panic("c")); print("$a") }
  Text("x")
}
```

**Happens.** check: only the warning `statement.unreachable`. tree ends with the exit code 3 and "error: `never` doesn't implement `Comparable`.", without a code and without a place. Nothing of the program is shown.

**Should.** The program stops with `program.panic`, "b". The code is wrong.

**Correction.** If a type argument is `never`, keep the arguments up to the one that never ends, and leave out the call. About 10 lines.

### 5-6.29 04-types.typ:530-534, Finding type arguments, and :573, Joining types: "Leave out `never`, and set flexible expressions aside. If nothing is left, each flexible expression that has a type gives it."

`mosaic_check`. crates/mosaic_check/src/body/infer.rs:651 (`flexible_arguments`), crates/mosaic_check/src/body/control.rs:240 (`branch_values`, with `never` at :284)

```mosaic
func a() -> int { let x = max(1, panic("later")); return x }
func b(n: int) -> int { let x = max(n, panic("later")); return x }
func c(n: int) -> int { let x = if n > 1 { return 3; 5 } else { 2 }; return x }
```

**Happens.** check: `type.mismatch` at 1:31 and 3:65, "this is an `int`, and a `never` is expected". With a variable in place of the literal it is accepted (`b`). `1 in [later()]` is refused too, and `1..later()` is `type.range` (mine/a15/more.mos).

**Should.** No errors. If only `never` and a literal are there, the literal is an `int`. The code is wrong, and the steps for a call don't say it.

**Correction.** Don't take `never` for a type that is known, in both places. About 12 lines. 04-types.typ:532: "For each X with notes other than `never`, X is the join of the noted types."

### 5-6.30 06-statements.typ:258, Functions: by the table, `pure` in an `extern` block excludes `async` and `needs`, with `function.modifier` at :266, "A function has a modifier where it isn't allowed, or two that exclude each other"

`mosaic_check`. crates/mosaic_check/src/functions.rs:237-312 (`modifiers`, with `pure` at :306)

```mosaic
extern js "x" version "1" {
  pure async func a(n: int) -> int
  pure func b(n: int) -> int needs { }
}
```

**Happens.** check: no problems.

**Should.** `function.modifier` for both functions. The code is wrong: a pure function has nothing to wait for, and needs nothing.

**Correction.** Two more conditions there. About 8 lines.

### 5-6.31 06-statements.typ:301, Purity and needs: "A function of a trait without a body, called on a type parameter, counts as having all effects if it has `needs`, and as pure otherwise." With 05-expressions.typ:479-481, Lambdas, when nothing can hold a lambda after a call

`mosaic_check`. crates/mosaic_check/src/kept.rs:65-87 (`call` gives up for a function of a trait, `_ => return`)

```mosaic
trait Tr { func f(g: () -> int) -> int }
func t<T: Tr>(x: T) -> int {
  var n = 1
  let a = x.f(() => n)
  n = 2
  return a + n
}
```

**Happens.** check: the warning `lambda.stale` at 4:21, "this lambda keeps the value that `n` has now".

**Should.** No warning. `f` has no `needs`, so it counts as pure, and an `int` can't hold a lambda. The code is wrong.

**Correction.** Ask the declaration in the trait. About 12 lines.

### 5-6.32 05-expressions.typ:377, Working with optionals: "Let R be the result type of the innermost function or lambda around it", with `try.type` at :389

`mosaic_check`. crates/mosaic_check/src/body/optional.rs:670-677 (`Ret::Nothing`)

```mosaic
struct P {
  o: int?
  computed x: int? = o?
}
export component App {
  state o: int? = 1
  computed x: int? = o?
  Text("${x ?? 0} ${P(o: 3).x ?? 0}")
}
```

**Happens.** check: `try.type` at 7:23, "`?` returns from a function if there is no value, and this isn't in one". The same line in the struct is accepted. In a service it is refused (mine/a24/struct.mos).

**Should.** The same everywhere, and accepted: `computed sum: int? = a? + b?` says exactly what is meant (mine/a24/useful.mos). The code is wrong, and the chapter doesn't say whether a computed value counts.

**Correction.** Let R be the type of the `computed` in components and services too. About 15 lines. Sentence behind 05-expressions.typ:377: "A computed value counts as a function here, with its type as R."

### 5-6.33 05-expressions.typ:546, Match, `match.unreachable` (the message for an empty range)

`mosaic_check`. crates/mosaic_check/src/body/control.rs:724-741 (`never_reached`, with the text at :735)

```mosaic
func f(n: int) -> int = match n { case 5..3 => 1  case _ => 3 }
func g(n: float) -> int = match n { case 2.0..1.0 => 1  case _ => 3 }
```

**Happens.** check: "no value can match this, because a part of it has a type without values" at 1:40 and 2:42. But `int` and `float` have values. The same for `1..<1`, for `'z'..'a'`, and for a range in a tuple (mine/a26/more.mos).

**Should.** "this range is empty, because 5 is above 3". The code is wrong.

**Correction.** A text of its own if the pattern has an empty range. About 5 lines.

### 5-6.34 05-expressions.typ:621, Patterns, `match.pattern_type` (a number that doesn't fit)

`mosaic_check`. crates/mosaic_check/src/body/pattern_values.rs:283-290

```mosaic
func f(u: uint8) -> int = match u { case 300 => 1  case _ => 2 }
```

**Happens.** check: two errors at 1:42. `number.range`, "`300` doesn't fit in `uint8`", is right. `match.pattern_type`, "a pattern is made of literals, not of values that are computed", isn't: 300 is a literal. The same for `-1`, `5..400`, `3_000_000_000` and `is 300` (mine/a27/more.mos).

**Should.** Only `number.range`. The code is wrong.

**Correction.** Say nothing there if the expression has an error already. About 3 lines.

### 5-6.35 05-expressions.typ:18, Constant expressions, `const.stops`, with 04-types.typ:706, `refine.unproved` (a call that panics)

`mosaic_check`. crates/mosaic_check/src/consts.rs:322 (`evaluate`), crates/mosaic_check/src/body/proof.rs:406-437 (`prove`), :505 (the example)

```mosaic
type Percent = int where self >= 0 && self <= 100
func half(n: int) -> int { if n % 2 != 0 { panic("odd") }; return n / 2 }
func f() -> Percent = half(5)
const p: Percent = half(5)
```

**Happens.** check: `refine.unproved` at 3:23 with the note "for example, 101 doesn't fit" and the proposal `clamp(half(5), 0, 100)`, though `half(5)` always panics. For the constant, two errors at the same place, 4:20: `const.stops`, "it panics with "odd"", and `refine.unproved`.

**Should.** For `p` only `const.stops`. For `f`, that this call panics with "odd". The code is wrong.

**Correction.** If the evaluator finds that the value stops, say this in place of `refine.unproved`, and only once. About 10 lines.

### 5-6.36 05-expressions.typ:19, Constant expressions, `const.not_pure` (two errors for one mistake)

`mosaic_check`. crates/mosaic_check/src/consts.rs:92 (`constant_effects`)

```mosaic
const a = print("a")
```

**Happens.** check: two errors at 1:11: `const.not_pure`, "`print` prints, so a constant can't use it", and `type.void`, "`print` doesn't give a value".

**Should.** One of them. The code is wrong.

**Correction.** Leave out `const.not_pure` if the value has an error already. About 3 lines.

### 5-6.37 04-types.typ:609, Traits, `trait.missing_function` (the note for a trait without functions)

`mosaic_check`. crates/mosaic_check/src/declarations.rs:130-140 (the text at :138)

```mosaic
trait Marker { }
extend int: Marker { func half() -> int = self / 2 }
```

**Happens.** check: the right error at 2:27, with the note "it has ; other members go into an `extend int` without a trait".

**Should.** "it has no functions; …". The code is wrong.

**Correction.** Another text if the list is empty. About 2 lines.

### 5-6.38 06-statements.typ:33-39, Blocks and scope: "`return`, `break`, `continue`, `go` and an expression of type `never` always leave", and "Everything else doesn't, whatever the values are"

`mosaic_check`. crates/mosaic_check/src/body/stmt.rs:296-298 (asks for `never` after the value has got the written type)

```mosaic
func a() -> int { let y = panic("a") }
func b() -> int { let y: int = panic("a") }
```

**Happens.** check: `let y = panic("a")` counts as leaving, and `let y: int = panic("a")` doesn't: `function.missing_return` at 2:43. The list of the chapter has no `let` at all. `x = stop()`, `print(stop())` and `let (x, y) = (stop(), 1)` don't leave (mine/a41/more.mos), as the list says.

**Should.** Both leave, because a written type changes nothing about it. The code is wrong for the second one, and the specification lacks both.

**Correction.** Ask before that. About 4 lines. One more point for the list: "A `let` or `var` whose value has the type `never` always leaves."

### 5-6.39 06-statements.typ:306, Purity and needs, `needs.unused`: "A function names a service in `needs` that it doesn't use, directly or by a call."

`mosaic_check`. crates/mosaic_check/src/effects.rs:615-658 (`unused_needs`, only for functions), crates/mosaic_check/src/comps/rules/mod.rs:49-66 (`consume`)

```mosaic
service store { state n = 0 }
component A { consume store; Text("x") }
component B { mount needs { store } { print("a") }; Text("x") }
component App { Column { A(); B() } }
```

**Happens.** check: the warning for `consume store` at 2:23, and none for `mount needs { store }` in line 3, which doesn't use it either. None for `watch k needs { store }` (mine/a44/mount.mos).

**Should.** The warning for all of them. The code is wrong, and the rule names only functions.

**Correction.** Go through `mount` and `watch` too. About 10 lines. The rule: "A function, `mount`, `watch` or `consume` names a service that isn't used there, directly or by a call."

### 5-6.40 05-expressions.typ:138, Names and members: "A function that is named without being called is a function value. This works for functions of a module and functions of a component or service, for `value.function` … and for `Type.function`."

`mosaic_check`. crates/mosaic_check/src/body/target.rs:135-147 (`Target::With`, `Target::From` and `Target::Clamp`)

```mosaic
type Percent = int where self >= 0 && self <= 100
struct P { x: int }
func a(xs: List<string>) -> List<int?> = xs.map(int.parse)
func b(xs: List<int>) -> List<Percent?> = xs.map(Percent.from)
func c(p: P) -> P { let w = p.with; return w(x: 1) }
```

**Happens.** check: `name.not_a_value` at 4:50, "`Percent.from` can only be called", and at 5:29, "`p.with` can only be called". `int.parse` is accepted at the same place. `Percent.clamp` is refused too (mine/a49/more.mos). The note for `with`, "a lambda can call it: `x => p.with(x)`", can't work, because `with` needs the names of fields.

**Should.** `xs.map(Percent.from)` works like `xs.map(int.parse)`. The code is wrong. `with` can't be a value, so the sentence should name it as an exception.

**Correction.** Make a function value around `from` and `clamp`, about 15 lines, and no such note for `with`. 05-expressions.typ:138: "It doesn't work for `with`, for a generic function whose type arguments …"

### 5-6.41 05-expressions.typ:207, Calls and arguments: "Then the arguments, in the order in which they are written, whatever the order of the parameters."

`mosaic_check`. crates/mosaic_check/src/body/infer.rs:800-801 (`name_value` gives a value of the type `never` no name, so it stays where its parameter is)

```mosaic
func f<A, B>(a: A, b: B) -> A = a
func say(n: int) -> int { print("$n"); return n }
component App {
  mount { print("${f(b: panic("b"), a: say(1))}") }
  Text("x")
}
```

**Happens.** check: no problems. tree: `printed: 1`, and then the program stops with "b". So `a`, which is written second, is evaluated before `b`. Without type parameters it is right, and nothing is printed (mine/b15/state.mos). If both stop, the wrong stop is reported (b/b15.mos).

**Should.** The program stops with "b", and prints nothing. The code is wrong. It only concerns arguments of the type `never`.

**Correction.** Give it a name, or leave out what is written after it. About 5 lines.

### 5-6.42 05-expressions.typ:128, Literals and collections, `map.duplicate_key`: "A map has two literals as keys that are the same key. The later value counts."

`mosaic_check`. crates/mosaic_check/src/body/collections.rs:184-222 (`duplicate_keys` compares what is written)

```mosaic
const a = [1s: 1, 1000ms: 2]
const b = [50%: 1, 0.5x: 2]
const c = [0.0: 1, -0.0: 2]
const d = [(1): 1, 1: 2]
component App { Text("${a.count} ${b.count} ${c.count} ${d.count}") }
```

**Happens.** check: no problems. tree: `Text "1 1 1 1"`: each map has lost an entry. 4.60 has the same for `-1`, `none`, tuples and colors. Here the two keys are written in different ways: with units, as `0.5x`, as `-0.0`, and in parentheses.

**Should.** The warning for all four. The code is wrong.

**Correction.** Compare the values that the evaluator gives. About 5 lines more than for 4.60, and one correction for both.

### 5-6.43 06-statements.typ:107, Assignment: "The type of `t + e` must fit T." With docs/design/additions.md:668, "a fix is certain only if whoever wrote the line would make it without thinking"

`mosaic_check`. crates/mosaic_check/src/body/place.rs:148-185 (`start_as`, `FixStatus::Certain` at :170)

```mosaic
func half(n: int) -> int = n / 2
func f() -> int {
  var c = 1
  c += 1.5
  return half(c)
}
```

**Happens.** check: `type.operator` at 4:3 with the certain fix `var c = 1.0`. After `mosaic fix`: `type.mismatch` at 5:15, because `half` takes an `int`. If the variable is the end of a range, `type.range` comes (mine/b27/more.mos).

**Should.** Only a likely fix, if the variable is used where a `float` doesn't fit. The code is wrong.

**Correction.** Certain only if every other use of the variable takes a `float`. About 10 lines.

### 5-6.44 05-expressions.typ:441, Quantifiers, with `name.unused` (06-statements.typ:79)

`mosaic_check`. crates/mosaic_check/src/body/mod.rs:672-691 (`end_names`), crates/mosaic_syntax/src/parser/lambda.rs:251

```mosaic
func f(xs: List<int>) -> bool = exists x in xs { xs.count > 3 }
```

**Happens.** check: `name.unused` for `x` at 1:40 with the certain fix `_`, which the grammar refuses: "expected a name for each value, but found `_`" (mine/b30/used.mos). `mosaic fix` notices it, and leaves the file as it is.

**Should.** No such fix. It helps more to say that the condition is the same for every item, so `exists` isn't needed. The code is wrong.

**Correction.** This text and no fix for the names of a quantifier. About 3 lines.

### 5-6.45 06-statements.typ:107, Assignment: "`t += e` means `t = t + e`" (the proposal if the type doesn't fit)

`mosaic_check`. crates/mosaic_check/src/body/place.rs:119-122 (`convert` gets the whole statement at :121), crates/mosaic_check/src/body/mismatch.rs

```mosaic
func f() -> px { var d = 4px; d /= 1px; return d }
```

**Happens.** check: `type.mismatch` at 1:31 with the likely fix `px(d /= 1px)`. An assignment has no value, so this can't work. `c *= 2px` gets `((c *= 2px) / 1px).round()` (mine/b31/more.mos).

**Should.** `d = px(d / 1px)`. The code is wrong.

**Correction.** Write the target twice in the proposal, or make none. About 10 lines.

### 5-6.46 05-expressions.typ:302, Bits and shifts: "`a << n` and `a >> n` take an `int` as n and give the type of `a`."

`mosaic_check`. crates/mosaic_check/src/body/operands.rs:15 (`wrong_operands`), :127-147, :273 (`with_float`), called at crates/mosaic_check/src/body/ops.rs:650

```mosaic
func f(a: int64, m: int64) -> int64 = a << m
```

**Happens.** check: `type.operator` at 1:39, "`<<` doesn't work on an `int64`", which isn't true, with the likely fix `int64(a) << m`. With this fix, the same message comes again (mine/b32/fixed.mos). `x << 2` for a `float` gets `x << float(2)`, and `n | 1.5` gets `float(n) | 1.5`, which can't work either (mine/b32/more.mos).

**Should.** "the number of bits is an `int`, and this is an `int64`", at `m`. The code is wrong.

**Correction.** For shifts, say what the right side has to be. For operators on bits, never propose a `float`. About 12 lines.

### 5-6.47 05-expressions.typ:466, Lambdas: "the join of the types after `return` in the block, or `void` if it has none" (a block without `return`). With 06-statements.typ:31, `function.missing_return`

`mosaic_check`. crates/mosaic_check/src/body/lambda.rs:452 (`None => self.steps(block)`)

```mosaic
func f(xs: List<int>) -> int {
  let more = xs.map(x => { x + 1 })
  return more.sum()
}
```

**Happens.** check: the warning `statement.unused` at 2:28, and the error "`sum` needs the trait `Summable`, which `void` doesn't have" at 3:15, one line further down. If the type of the lambda is known, it gets the certain fix `return` (mine/b40/more.mos).

**Should.** At 2:28, "the result of a block is what stands after `return`", with the likely fix `return x + 1`. The code is wrong.

**Correction.** If the block has no `return`, and its last statement is an expression that does nothing else, say this. About 8 lines.

### 5-6.48 05-expressions.typ:618, Patterns, `match.missing_dot`: "A case stands without its dot outside of the case places, where nothing else can be meant"

`mosaic_check`. crates/mosaic_check/src/body/pattern.rs:404-407 (`as_binding`)

```mosaic
enum N { case a(int)  case b }
func f(n: N) -> int { if n is a(x) { return x }; return 0 }
```

**Happens.** check: `match.binds_nothing` at 2:33 with the likely fix `if let a(x) = n`. With this fix, `match.missing_dot` comes, and its fix is `.a(x)` (mine/b41/fixed.mos).

**Should.** `if let .a(x) = n` at once. The code is wrong.

**Correction.** Write the dot if the pattern is a case without one. About 3 lines.

### 5-6.49 06-statements.typ:69-77, Bindings: "`let p = e else { … }` allows a pattern that doesn't match every value. An optional is opened, as in `if let`" (with a written type)

`mosaic_check`. crates/mosaic_check/src/body/stmt.rs:335-339 (`Ty::Optional(_) => ty` at :337)

```mosaic
func f(x: int?) -> int { let y: int? = x else { return -1 }; return y }
func g(x: int??) -> int { let y: int? = x else { return -1 }; return y ?? -2 }
```

**Happens.** check: no error for `f`, where `let y: int? = x else` gives an `int`. `let y: int = x else` gives an `int` too (mine/b53/types.mos). So the written type is that of the value with `int?`, and that of the name with `int`. In `g`, which takes an `int??`, `int?` for the name is refused: `type.optional` at 2:41, and `type.not_optional` at 2:70.

**Should.** The written type is always that of the name. `g` is accepted, and `f` is told to leave out the `?`. The code is wrong, and the chapter doesn't say it.

**Correction.** Always expect an optional of the written type. About 5 lines. Sentence behind 06-statements.typ:77: "A type that is written is that of the name: `let y: int = x else { … }` opens an `int?`."

### 5-6.50 05-expressions.typ and 06-statements.typ, forms of other languages for which the checker has no hint, or a wrong one

`mosaic_check`. crates/mosaic_check/src/body/operands.rs:15, crates/mosaic_check/src/body/mismatch.rs, crates/mosaic_syntax/src/parser/foreign/loops.rs:253, crates/mosaic_check/src/suggest/types.rs:78-92, crates/mosaic_check/src/suggest/values.rs:435 and :467

```mosaic
func a(p: bool, q: bool) -> bool = p & q
func b(x: int) -> Result<int, string> { return x }
func c(xs: List<int>) { for (i, x) in xs { print("$i $x") } }
func d() -> None { }
func e() { var xs = [1, 2]; xs.set(0, 5); xs.delete(1) }
func f(s: string) -> int = s.to_int() ?? 0
func g() { x = 5; print("$x") }
```

**Happens.** check gives eight errors, one or two for each line, and none of them says how it is written:

- `p & q`: "`&` doesn't work on a `bool`". The same for `|` and `^`. `c &= b` first gets the certain fix `c = c & b`, and then this message (mine/b46/more.mos).
- `return x`: "this is an `int`, and a `Result<int, string>` is expected". If a use expects an `int`, the proposal is to change the result type to `int` (fin/b47.mos).
- `for (i, x) in xs`: "this pattern is for a tuple, and the value is an `int`". `for i, x in xs` comes there by a certain fix (fin/b49.mos).
- `-> None`: "there is no type `None` here", with the proposal `Tone`.
- `xs.set(0, 5)` for a list: the note for maps. `xs.delete(1)`: "in Mosaic, this is `remove(key)`".
- `s.to_int()`: "`string` has no member `to_int`".
- `x = 5`: "there is no name `x` here".

**Should.** `p && q`, `return .ok(x)`, `for (i, x) in xs.enumerated()`, a function without `->`, `xs[0] = 5` and `xs.remove(at: 1)`, `int.parse(s)`, `let x = 5`. The code is wrong.

**Correction.** A row in a table or one condition for each, 1 to 5 lines. They don't depend on each other.

### 5-6.51 03-grammar.typ, forms of other languages for which the parser has no hint, or a wrong one

`mosaic_syntax`. crates/mosaic_syntax/src/parser/expr.rs:356-381 (`chained`, with the fix at :372), crates/mosaic_syntax/src/lexer/mod.rs:627 (the note for `~`). The others belong into crates/mosaic_syntax/src/parser/foreign

```mosaic
func a(n: int) -> bool = n <> 6
func b(n: uint8) -> uint8 = ~n
func c() { for i in 0..10 step 2 { print("$i") } }
func d() { for i in 3 downTo 1 { print("$i") } }
func e(p: bool) -> int = if p then 1 else 2
func f(n: int) -> int { when n { 1 -> 2 }; return 3 }
func g(x: float) -> string = "${x:.2}"
func h(xs: List<int>) -> List<int> = xs.map({ x in x + 1 })
func i(n: int, xs: List<int>) -> bool = n !in xs
func j() { let a = 1,000; print("$a") }
func k(n: int) -> int = match n { case > 5 => 1  case _ => 2 }
```

**Happens.** check gives an error or two for each line, and none of them says how it is written:

- `n <> 6`: "comparisons can't be chained", with the likely fix `n < && > 6`.
- `~n`: "Flip every bit of `x` with `x ^ -1`". For a `uint8`, `-1` doesn't fit (mine/b45/note.mos).
- `step 2`, `downTo 1`, `then 1`: "expected `{`, but found `step`". The same for `until` (mine/b50/until.mos).
- `when n { 1 -> 2 }`: the certain fix `if n { 1 -> 2 }`, which is an error again.
- `${x:.2}`: the certain fix `${x:0.2}`, which is an error again.
- `{ x in x + 1 }`: the likely fix `x in x + 1`, which asks whether `x` is in something.
- `n !in xs`: "expected a new line after this declaration, but found `!`".
- `1,000`: "each `let` declares one name".
- `case > 5`: "expected a pattern after `case`, but found `>`".

`if (a) print("x")`, `init(…)` in a struct and `break outer` have no hint either (mine/b52/nobrace.mos, mine/b52/init.mos, mine/b52/outer.mos).

**Should.** `n != 6`, `!n`, `(0..5).map(i => i * 2)`, `(1..3).reversed()`, `if p { 1 } else { 2 }`, `match n { case 1 => 2 … }`, `${x.fixed(2)}`, `x => x + 1`, `!(n in xs)`, `1_000`, `case x if x > 5`. The code is wrong. Each of these forms was tried and is accepted.

**Correction.** About 5 lines for each, with a case in tests/golden. They don't depend on each other.

### 5-6.52 04-types.typ:704, Refinement types: "A constant expression proves it by its value."

`mosaic_ir`. crates/mosaic_ir/src/opt/eval.rs:233 (`implementation` finds only functions of a trait without type parameters)

```mosaic
type Yes = bool where self
const a: Yes = (1, 2) < (1, 3)
component App { Text("$a") }
```

**Happens.** check: `refine.unproved` at 2:16, though `(1, 2) < (1, 3)` is `true`. `[3, 1, 2].sorted()[1]` as a type that is only for 2 is refused too, with the proposal `clamp(…, 2, 2)`. `1 < 2` and `[3, 1, 2][2]` are proved (fin/b20more.mos).

**Should.** No errors. The code is wrong. 4.62 has another reason, the form of the expression.

**Correction.** Evaluate with the program in which all type parameters are filled in. About 15 lines.

### 5-6.53 04-types.typ:368, Collections and tuples, `list.too_long`: "An operation would make a collection or a text with more than 2^31 - 1 items or characters."

`mosaic_interp`. crates/mosaic_interp/src/value/list.rs:16-31 (`room_for`, which gets bytes as if they were items), crates/mosaic_interp/src/exec/parts.rs:37-46 (`concat`)

```mosaic
func many(s: string) -> string = "$s$s$s$s$s$s$s$s$s$s$s$s$s$s$s$s$s"
func twice(s: string, n: int) -> string = if n == 0 { s } else { twice(s + s, n - 1) }
component App { mount { print("${many(twice("é", 26)).count}") } Text("x") }
```

**Happens.** The program stops with `list.too_long`, "can't have more than 2147483647 items". The text would have 1,140,850,688 characters of two bytes each. `"é".repeated(1_073_741_824)`, which needs as much, stops with `program.out_of_memory` (mine/a31/repeated.mos).

**Should.** `program.out_of_memory` for both, because the number of characters is allowed. The code is wrong.

**Correction.** Count characters for `list.too_long`, and bytes for `program.out_of_memory`. About 8 lines.

### 5-6.54 05-expressions.typ:586, Which matches are complete: "An implementation may use any algorithm with the same answers." With :545, `match.missing`: "A value of the type of `e` exists that no arm without a guard matches"

`spec`. crates/mosaic_check/src/patterns/table.rs:18 (`STEPS`, 1,000,000), crates/mosaic_check/src/patterns/mod.rs:195-200 (gives up on purpose)

```mosaic
// fin/a17.mos, shortened: 7 pigeons in 6 holes, as a tuple of 42 `bool`s and 133 arms
func f(x: (bool, bool, bool, …)) -> int = match x {
  case (_, false, false, _, _, …) => 0
  case (_, _, _, _, _, false, …) => 0
  …
}
```

**Happens.** The whole program is fin/a17.mos. check: `match.missing` at 1:274, "no arm is for `_`", after 0.2 s. But a search through the values, with a program of its own, found none without an arm. With 6 pigeons and 5 holes it is accepted (mine/a17/pigeons6_1.mos).

**Should.** As it is: nobody writes such a `match`, and it can take as long as any riddle of this kind, so giving up is right. The specification is wrong, because it doesn't allow that.

**Correction.** One more sentence in the choice: "It may give up on a `match` that needs very much work. Then it asks for an arm `_`, and says why." The message needs about 5 lines.

### 5-6.55 05-expressions.typ:11 and :15, Constant expressions: "It can use other constants, pure functions, and pure foreign functions", and "A constant that needs a foreign function is evaluated at its first use while the program runs, and only once"

`spec`. crates/mosaic_check/src/consts.rs:114

```mosaic
extern js "x" version "1" { pure func b(n: int) -> int }
const k = b(1)
```

**Happens.** check: `const.not_pure` at 2:11, "`b` comes from a library, which is only there when the program runs, so a constant can't use it".

**Should.** As it is. docs/design/language.md:261 says "Constants … are evaluated at compile time and must be pure", and crates/mosaic_check/tests/cases/extern.txt:168-170 expects this error. The specification is wrong.

**Correction.** Line 11: "It can use other constants and pure functions, but no foreign ones." Line 15 goes, and line 13 says "with one exception".

### 5-6.56 06-statements.typ:305, Purity and needs, `needs.missing`: "A function, handler, `watch` or `mount` calls a function whose `needs` name a service or context that isn't in its own `needs`, and that the component or service around it doesn't consume."

`spec`. crates/mosaic_check/src/effects.rs:534-555 (`missing_needs`)

```mosaic
service store { state n = 0  func change() -> int { n += 1; return n } }
service top { func f() -> int needs { store } = store.change() }
func a() -> int needs { store } = store.change()
func g() -> int needs { top } = top.f()
component App {
  state k = 1
  func more() needs { top } { k = g() }
  mount needs { store } { let _ = a() }
  watch k { let _ = a() }
  Text("$k", on click { more() })
}
```

**Happens.** check: no problems, though the rule asks for two errors. `g` calls `top.f()`, which needs `store`, and names only `top`. The `watch` calls `a`, which needs `store`, and only the `mount` beside it names `store`. Without this `mount`, the error comes (mine/a22/without.mos).

**Should.** As it is. A service brings what it needs itself, and "a component or service has the needs of its members" (15-async.typ:354). The rule is wrong.

**Correction.** "A function, handler, `watch` or `mount` calls a function, other than one of a service, whose `needs` name a service or context that isn't in its own `needs`, and that the component or service around it neither consumes nor names in the `needs` of a member."

### 5-6.57 05-expressions.typ:23-24, Constant expressions, the example `const area = size * size           // error const.stops: overflow`

`spec`. crates/mosaic_check/tests/spec.rs, which doesn't run this block, because it is a `mosaic-part`

```mosaic
const size = 40_000
const area = size * size
component App { Text("$area") }
```

**Happens.** check: no problems. tree: `Text "1600000000"`, which an `int` can hold.

**Should.** An example that overflows. The specification is wrong.

**Correction.** `const size = 50_000`.

### 5-6.58 05-expressions.typ:19, Constant expressions, `const.not_pure`: it names "a token of a theme". Against 10-style.typ:19, Tokens, `token.no_theme`: "A token is used in a constant or a service, directly or through a function."

`spec`. crates/mosaic_check/src/consts.rs:157

```mosaic
const a = space.md
```

**Happens.** check: `token.no_theme` at 1:17, "`md` is a token, and a constant has its value before there is a theme".

**Should.** As it is. The specification has two codes for one mistake.

**Correction.** Take "a token of a theme" out of line 19.

### 5-6.59 05-expressions.typ:466, Lambdas: "If no result type is known, it is that of the expression after `=>`, or the join of the types after `return` in the block, or `void` if it has none."

`spec`. crates/mosaic_check/src/body/lambda.rs:501-509 (`maybe_none`)

```mosaic
func f(xs: List<int?>) -> List<int?> {
  let ys = xs.map(x => x? + 1)
  return ys
}
component App { Text("${f([1, none]).count} ${f([1, none])[1] == none}") }
```

**Happens.** check: no problems. tree: `Text "2 true"`. `x? + 1` is an `int`, and the result of the lambda is an `int?`, because `x?` can return `none`.

**Should.** As it is. The specification doesn't say it.

**Correction.** One more sentence: "If the body has a postfix `?` on an optional, outside of inner lambdas, and the type isn't an optional, it becomes one. For `void`, this `?` is the error `try.type`."

### 5-6.60 05-expressions.typ:483, Lambdas: "So the code of the function doesn't matter, only its head."

`spec`. crates/mosaic_check/src/kept.rs:89-98

```mosaic
component App {
  func calm(f: () -> int) -> int needs { } { return f() }
  func loud(f: () -> int, act: () -> void) -> int needs { } { act(); return f() }
  mount {
    var n = 1
    let a = calm(() => n)
    let b = loud(() => n, () => { })
    n = 2
    print("$a $b $n")
  }
  Text("x")
}
```

**Happens.** check: the warning `lambda.stale` for `loud` at 7:24, and none for `calm`, though both have `needs { }`.

**Should.** As it is, because `calm` does nothing and `loud` calls an action, so there is one warning less that means nothing. But then the code matters. The specification is wrong.

**Correction.** One more sentence: "Whether a function with `needs`, or one of a component or service, is pure is found by following its calls."

### 5-6.61 05-expressions.typ:433, Indexes, T-Index: "i : int"

`spec`. crates/mosaic_check/src/body/position.rs:128 (`position`)

```mosaic
func f(xs: List<int>, i: uint8, k: int64) -> int = xs[i] + xs[k]
component App { Text("${f([1, 2, 3], 1, 2)}") }
```

**Happens.** check: no problems for `xs[i]` with a `uint8` and `xs[k]` with an `int64`. tree: `Text "5"`.

**Should.** As it is. docs/design/language.md:219 says "`i` can have any whole number type, such as `uint32`". The specification is wrong.

**Correction.** In the rule, `i` has any type of whole numbers. One that no `int` holds is outside of every list.

### 5-6.62 05-expressions.typ:390, Working with optionals, `type.not_optional`: "`??` or `?.` is used on something that can't be `none`", and :317, Equality: "a `Ratio` may meet a `float`"

`spec`. crates/mosaic_check/src/body/compare.rs:187 (`== none`)

```mosaic
func a(i: int) -> bool = i == none
func b(r: Ratio) -> bool = r == 1
```

**Happens.** check: `type.not_optional` at 1:26 for `i == none`, which the rule doesn't name. `r == 1` is accepted, and no sentence says so for a whole number.

**Should.** As it is. The specification is wrong at both places.

**Correction.** Line 390: "`??`, `?.` or a comparison with `none` is used on something that can't be `none`." Line 317: "an integer literal beside a `Ratio` is a `float`".

### 5-6.63 05-expressions.typ:655, Interpolation: the digits of a `float` are the shortest "for which 0.d × 10^n is nearer to |x| than to any other `float`"

`spec`. crates/mosaic_ir/src/const_intrinsics/number.rs:51 (`shortest_digits`)

```mosaic
component App { Text("${64295608915343344.0}") }
```

**Happens.** tree: `Text "64295608915343340"`. This number lies exactly in the middle between two `float`s, so it isn't nearer to this one. Read as a literal it gives the right `float`, because the middle goes to the even one.

**Should.** As it is, and as in JavaScript. The specification is wrong.

**Correction.** "… for which 0.d × 10^n, read as a literal, is |x|".

### 5-6.64 05-expressions.typ:546, Match, `match.unreachable`: "Every value that an arm, or one alternative of it, matches is matched by an arm without a guard before it."

`spec`. crates/mosaic_check/src/body/control.rs:739

```mosaic
func f(n: int) -> int = match n { case 1 | 1 => 1  case _ => 2 }
```

**Happens.** check: the warning at 1:44, for the second `1` of `case 1 | 1`. There is no arm before this one.

**Should.** As it is. The specification is wrong.

**Correction.** "… by an arm without a guard before it, or by an alternative before it in the same arm."

### 5-6.65 06-statements.typ:290, Purity and needs: "`print` isn't an effect, but it isn't allowed in constants, conditions of refinement types and specs."

`spec`. crates/mosaic_check/src/consts.rs:92 (`constant_effects`)

```mosaic
func p() -> int { print("a"); return 1 }
export theme Dark { space { md = 1px * p() } }
```

**Happens.** check: `const.not_pure` at 2:40, "`p` prints, so a token can't use it".

**Should.** As it is. The specification is wrong.

**Correction.** "… in constants, tokens, conditions of refinement types and specs."

### 5-6.66 06-statements.typ:154, Assignment, `assign.target`: it names "a property". Against 08-components.typ:103, Properties and slots, `component.assign_property`: "A property is assigned to."

`spec`. crates/mosaic_check/src/body/place.rs:607

```mosaic
component P {
  property p: int
  mount { p = 2 }
  Text("$p")
}
component App { P(p: 1) }
```

**Happens.** check: `component.assign_property` at 3:11, "`p` is a property, which only the parent changes".

**Should.** As it is. The specification has two codes for one mistake.

**Correction.** Take "a property" out of line 154.

### 5-6.67 06-statements.typ:157, Assignment, `statement.lost_change`: "on no way from there is the variable read before it gets another value or its block ends. `t += e` doesn't count as reading `t`"

`spec`. crates/mosaic_check/src/lost.rs:142

```mosaic
func f() {
  var x = 1
  print("$x")
  x = 2
  x += 1
  print("$x")
}
component App { mount { f() } Text("x") }
```

**Happens.** check: no problems. tree: `printed: 1`, `printed: 3`. By the rule, `x = 2` would be lost, because only `x += 1` reads it.

**Should.** As it is: the 3 needs the 2. The specification is wrong.

**Correction.** "`t += e` counts as reading `t` only if its own change is read later."

### 5-6.68 06-statements.typ:156, Assignment, `assign.refined`: "A part of a value with a refinement type is assigned to."

`spec`. crates/mosaic_check/src/body/place.rs:476

```mosaic
struct P {
  x: int
  mutating func up() { x += 1 }
}
type R = P where self.x < 100
func f(p: R) -> int { var q = p; q.up(); return q.x }
```

**Happens.** check: `assign.refined` at 6:34, for the call `q.up()`.

**Should.** As it is. The specification doesn't name it.

**Correction.** "A part of a value with a refinement type is assigned to, or a mutating function is called on such a value."

### 5-6.69 05-expressions.typ:526, Match: "The first arm whose pattern matches and whose guard, if it has one, is `true`, is taken." With :604 and :624, Patterns, which don't say which alternative of `p | q` gives the names if both match

`spec`. crates/mosaic_check/src/body/pattern.rs:546 (`alternatives`)

```mosaic
func f(p: (int, int)) -> string = match p {
  case (n, _) | (_, n) if n == 2 => "two"
  case _ => "other"
}
component App { Text(f((1, 2))) }
```

**Happens.** check: no problems. tree: `Text "other"`. `(n, _)` matches with `n` = 1, the guard is `false`, and `(_, n)` with `n` = 2 isn't tried. For `(2, 1)` it is "two" (mine/a47/effect.mos).

**Should.** "two", for whoever reads it: one of the numbers is 2. The specification is wrong, because it leaves this open.

**Correction.** It is better to try the guard for each alternative that matches: one arm for each of them, if there are names and a guard, about 15 lines. At least a sentence for what is built: "The first alternative that matches gives the names, and the guard is tried once, with these."

### 5-6.70 06-statements.typ:227, Defer, `defer.leaves`: "The code after `defer` contains, outside of lambdas, `return`, postfix `?`, `await`, or a `break` or `continue` for a loop around the `defer`."

`spec`. crates/mosaic_check/src/body/gesture.rs:66

```mosaic
gesture Tap {
  event done()
  when idle { on pointer_down(p) { defer go pressed; print("${p.id}") } }
  when pressed { on pointer_up { done(); go idle } }
}
```

**Happens.** check: `defer.leaves` at 3:42, for `go pressed`.

**Should.** As it is, because `go` leaves too (line 35). The specification doesn't name it.

**Correction.** Add `go` to the list.

### 5-6.71 05-expressions.typ:35, Calls that are computed while compiling: "every argument … is made only of literals, constants, operators, lambdas and calls without effects"

`spec`. crates/mosaic_check/src/ahead.rs:400 (`as_constant`)

```mosaic
const func share(of: int) -> int = 100 / of
func a() -> int = if true { 1 } else { share(if true { 0 } else { 1 }) }
const func run(f: () -> void) -> int { f(); return 1 }
```

**Happens.** check: `const.stops` at 2:40 for `share(if true { 0 } else { 1 })`, though an `if` isn't in the list. Beside it, `f()` in a `const` function gets two errors at 3:40, `const.not_pure` and `effect.not_pure`, and the second one proposes `needs { }`, which a `const` function can't have.

**Should.** As it is for `share`, because the mistake shows earlier. The specification is wrong. For `f()`, only `const.not_pure`.

**Correction.** "every argument, also the value in front of the dot, could stand in a constant, and none of them needs something from around the call: a variable, …". For the second error about 3 lines.

### 5-6.72 04-types.typ:197-198 and :204, Dimensions, the table with `d / r` above `d / d'`, and "A row further up wins over one further down, so … `r / r'` is a `float`"

`spec`. crates/mosaic_check/src/body/ops.rs:554 (`dimensions`)

```mosaic
func f(r: Ratio, s: Ratio) -> float = r / s
component App { Text("${f(50%, 25%)}") }
```

**Happens.** check: no problems. tree: `Text "2"`: a `Ratio` divided by a `Ratio` is a `float`.

**Should.** As it is, and as the sentence says. But by the order of the rows it would be a `Ratio`. The specification is wrong.

**Correction.** Put the row `d / d'` above the one with `d / r`. 1 line.

## Refuted

So that nobody looks for them again:

- 16-specs.typ:20, Clauses: an `assert` that reads a service is accepted (A19): Line 23 allows it: "`assert` can use everything that code in the component can read", and docs/design/proving.md:63 and :134 count on it. But line 20 says that it can't use services, so one of the two has to change. That is for whoever reads chapter 16.
- 06-statements.typ, `function.duplicate_parameter`: its third case, "a parameter and a type parameter have the same name", can't happen (A50): It can, in scripts without capital letters: `func f<名>(名: int) -> int = 名` gets it at 1:11 (mine/a50/script.mos). With Latin letters, `naming.case` comes first.
- Six programs of the readers that were wrong with the state that they had, and are right with the newest one: A constant of another file without its import, behind `??`, is `name.unknown` with the import as its fix. `int.parse("4x") ?? panic("no number")` in a constant is `const.stops` (what is left of it is the entry about `Date.parse`). `a || 0` for an `int?` gives one error, with a note about `??`. `xs[0..1]` gives one error, with the fix `xs.slice(0, 2)`. Two parameters with one name are `function.duplicate_parameter`. And 1000 computed values, each of which needs the one before it, are checked in 0.3 s; the reader measured 16 s.

## Sentences that hold, but that no test would notice if they broke

- For this and the next nine, one of the readers changed a copy of the program so that the sentence no longer holds, and no test failed. What follows after them comes from reading and searching the tests. Operands that print, for the order at 05-expressions.typ:61: `say(0) in say(1)..say(2)` prints 0, 1, 2 and is `false`, and `say(1) in list(1)`, `scale(2) * size(3px)` and `[one(1), 1] == other()` print the left side first (mine/tests/ends.mos).
- `50% == 0.5`, `0.5 == 50%` and `50% < 0.6` are `true` (mine/tests/ends.mos).
- `Row(background: .white) { }` is `type.unknown_implied`.
- `func keep<T>(x: T) -> int` with `keep(() => n)` and then `n = 2`: the warning `lambda.stale`, because the parameter isn't declared with a function type.
- `try.type` for a postfix `?` in a function without a result.
- `return n` takes its value before the `defer`s run: `body`, `second`, `first`, 1, although one of them sets `n` (mine/tests/loops.mos). The same with a list and `defer xs.push(2)`.
- `function.modifier` for `mutating async func`, for `mutating func … needs { }`, and for `mutating` and `static` in a component or a service.
- A `computed` that calls a generic function, which calls a function of a trait with `needs`, is `effect.not_pure`.
- A dropped `Result<int, never>` gets no `statement.lost_error`.
- The limit "Work in a constant expression", 10 million (no test failed with 100,000): `1 / (sum(1_000_000) - sum(1_000_000))` in a constant is `const.stops` (mine/tests/work.mos).
- A variable that is read, and then changed by a later operand or argument: `three(n, (if n > 0 { n = 5; 2 } else { 0 }), n)` with `n` = 1 is `125`, and `xs.count * 100 + (xs.pop() ?? 0) * 10 + xs.count` for `[1, 2, 3]` is 332 (mine/tests/order.mos).
- Leaving in the middle of an expression: `return`, `break` and `continue` in an operand, with a `defer` around it: `say 1`, `deferred`, 7, and `0.|2.|` (mine/tests/order.mos).
- Defaults that print or stop beside a later argument. The fuzzer makes only defaults that can't be seen (`pure_value` in crates/mosaic_fuzz/src/make/items.rs).
- A lambda that runs after its variable has changed, for a number and for a list: `1 2` twice (mine/tests/copies.mos). The fuzzer takes only programs without warnings, so it never makes one with `lambda.stale`.
- Which alternative of `p | q` gives the names if both match, with a guard and without one.
- A default sees the names of its own module when the function is called from another file.
- Quantifiers: the order with two names (`11`, `12`, `13`, `false`), the condition after `where` (mine/tests/quantifiers.mos), that both parts are pure, and that a change in them ends what is known.
- Complete matches at the ends of `uint64` and `int64`, for `char` around the gap from U+D800 to U+DFFF, and for `-0.0` and NaN: `2 2 1 1 2` (mine/tests/complete.mos).
- Equality of pictures: `image.url` with one address, `image.values` with lists that were made apart, and `image.bytes` beside `image.pixels`. Only `image.pixels` is compared today.
- Constants of types with type parameters: one that stops, two that need each other, one that prints.
- `xs[first()] += …`, the same behind `?.`, a call behind `?.` whose argument changes the place, and `m["a"]?.n = drop("a")`, which adds no entry.
- "While the body runs, the place still has its old value": `xs.remove_where(x => x > 1 && xs.count == 4)` on the state `[1, 2, 3, 4]` leaves `1`, and what such a lambda writes to the place is replaced at the end (mine/tests/each.mos).
- A list that is changed in its own loop: the loop goes through `123`, and the list is then `1,2,0,10,20,30` (mine/tests/loops.mos).
- Whether `while true` always leaves: with a `break` that belongs to an inner loop, one in a lambda, and one of its own.
- The names of `let … else` aren't known in its block: `name.unknown` at 1:50 (mine/tests/else_names.mos).
- `effect.hidden` for a parameter of the type `() -> T` where `T` becomes `void`.
- 999 calls inside each other come to an end, through functions, lambdas and computed values. crates/mosaic_interp/tests/rules/deep.rs accepts `program.too_deep` at every depth. 499 calls with a lambda in each do (mine/tests/deep.mos).
- `program.out_of_memory` for a program that fills the memory with many small values.
- crates/mosaic_check/tests/spec.rs runs only the examples in ```` ```mosaic ```` blocks. Those in `mosaic-part` blocks aren't run, among them five with `// error …` in chapter 5 and one in chapter 6, and nothing compares what an example prints with its comment.
- crates/mosaic_check/tests/certain.rs looks only at the messages after `mosaic fix`. A program that has no error before should also print the same after it. Cases that are missing: `$name` where a name needs something in front, `case x if …` before `case none`, `for i: int in`, `(x: int) -> int =>`, and a counter that is also an index.
- Every pure function of the library once in a constant that stops. The list of those that the evaluator doesn't know is in the entry about `Date.parse`.
