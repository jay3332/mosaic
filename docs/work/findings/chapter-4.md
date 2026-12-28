# Chapter 4, types: where the program does something else

Two readers compared chapter 4 of the specification with the checker and the interpreter, one of them sentence by sentence, the other one with programs that try to break it. A third one tried to refute each finding, joined those that say the same, and refuted 7. **What stands here is what was left: 94 findings.** On 25 December 2026 each program ran once more through `check` and `tree` of `dcc1c2a2`. Of the 95, 91 behave exactly as before. One is corrected since then and left out here (`xs[0..1]` now gets the fix with `slice`). 4.30 now has a proposal, `pair<int?>(…)`, but is refused as before, 4.37 has one message instead of two, and in 4.47 only a line number is another one. What only another command shows, such as `fix` or `fmt`, wasn't tried again.

*Serious* means that a program is accepted and computes something wrong, that the compiler dies, or that a right program is broken by its own fix. No correction was tried, so how many lines one takes is an estimate. Names such as `b/m2` are programs in [`chapter-4-programs.txt`](chapter-4-programs.txt). Line numbers are those of `a68541f7`, unless a sentence says otherwise.

| | Serious | Normal | Small |
| --- | --- | --- | --- |
| `mosaic_check` | 16 | 22 | 23 |
| `spec` | 0 | 3 | 12 |
| `std` | 1 | 1 | 4 |
| `mosaic_interp` | 1 | 3 | 1 |
| `mosaic_syntax` | 0 | 4 | 1 |
| `docs` | 0 | 0 | 1 |
| `mosaic_ir` | 0 | 0 | 1 |

## Serious

### 4.1 A condition that changes something still counts as true after it

`mosaic_check`. crates/mosaic_check/src/body/proof.rs:176 (`assume`), :165 (`has_value`), :204 (`matched`): all read the finished expression as if all of it was evaluated at its end

04-types.typ:711 and :718, What is known: "Inside the first block of `if c` …, and to the right of `c &&`: `c`" and "A fact that mentions a variable ends … where a mutating function is called on it"

```mosaic
type Small = int where self < 10
struct Stock {
  left: int
  mutating func refill() -> bool { left = 100; return true }
}
func f(s: Stock) -> Small {
  var t = s
  if t.left < 10 && t.refill() { return t.left }
  return 1
}
component App { Text("${f(Stock(5))}") }
```

**Happens.** check: `no problems in p01, 1 file`. tree: `Text "100"`: a `Small` is 100. mine/c1b.mos shows 100 for nine forms: `&&`, `||` with a block that leaves, `while`, `let ok = a && b; if ok`, `let a = t.left + t.set() * 0`, `let (a, _) = (t.left, t.set())`, `max(t.left, t.set())`, and `match` and `is` on `(t.left, t.refill())`. The same with a state and a function that sets it, and with `await` (mine/c2.mos). Refused rightly: `if a, b` and a guard after `match t.left`.

**Should.** `refine.unproved` at `t.left`: `t.left < 10` was true before `refill()`, not after it. The code is wrong. The chapter means the right thing, but doesn't say it for the parts of one expression.

**Correction.** A helper that says whether an expression changes something (a mutating call, a call with effects, `await`). `assume` leaves out the facts of a part if a later part changes something, and `has_value` and `matched` take nothing from such a value. About 40 lines, with the nine forms in refine.txt. Sentence after line 718: "A fact from one part of an expression ends too if a later part of it changes something in the fact."

### 4.2 What was known before a condition comes back after it, although the condition changed it

`mosaic_check`. crates/mosaic_check/src/body/control.rs:476-491 (`if_head` goes back to `before`), :618-650 (`heads`), crates/mosaic_check/src/body/ops.rs:338-343 (`logic`)

04-types.typ:718, What is known: "A fact that mentions a variable ends … where a mutating function is called on it" (the facts from before a condition)

```mosaic
type Small = int where self < 10
struct Stock {
  left: int
  mutating func refill() -> bool { left = 100; return true }
}
func f(s: Stock) -> Small {
  var t = s
  if t.left >= 10 { return 1 }
  if !t.refill() { return 1 }
  return t.left
}
component App { Text("${f(Stock(5))}") }
```

**Happens.** check: no problems. tree: `Text "100"`. Also 100 with a state (fin/p02b.mos), in the `else` of `if let x = t.more()`, after `let _ = a && t.refill()`, after `a || t.refill()`, and in the arms after a guard that failed (mine/c3b.mos).

**Should.** `refine.unproved` at `return t.left`. The condition has changed `t`, but what was known before the condition comes back after it. The code is wrong.

**Correction.** Go on with the join of `before` and the facts after the condition, `before.join(&[after])`, instead of `before` alone. About 10 lines, and five cases in refine.txt.

### 4.3 Loops and `defer` forget what a lambda or a called member changes in a state

`mosaic_check`. crates/mosaic_check/src/body/assigned.rs:98-173 (`Lambda(_) => {}` at :108-111, calls at :150-173), crates/mosaic_check/src/body/proof.rs:358-401 (`forget_assigned`, `calls_may_change`)

04-types.typ:718: "… at the start of the body of a loop that does either. If the variable is a state, it also ends at every call that has effects"

```mosaic
type Pos = int where self > 0

export component App {
  state n: int = 5
  mount {
    if n > 0 {
      for _ in 0..1 {
        let p: Pos = n
        print("$p")
        run(() => { n = -1 })
      }
    }
  }
  Text("$n")
}
```

**Happens.** check: no problems. tree prints 5 and then -1 as a `Pos`. A function of a service that gets the lambda does the same (a/f36b.mos: 100), and so does a `defer` with a lambda (a/f36c.mos: 100).

**Should.** `refine.unproved` at `let p: Pos = n`: the second round comes after a change. What a loop or a `defer` changes is collected from the text, and this skips lambdas and follows only calls of a plain name. The code is wrong.

**Correction.** In a component or a service, assignments inside of lambdas count, and every call in the loop or the `defer` ends the facts about states unless it is a plain name of a function without effects: calls of members, of function values, and calls that get a lambda. About 20 lines.

### 4.4 Calling a function value twice counts as the same value, although it reads a state

`mosaic_check`. crates/mosaic_check/src/body/terms.rs:259-264 (the arm for `CallValue` has no `states()`, as :160 has it for a service), :321-351

04-types.typ:728: "The same expression with the same operands, where no variable in it has been assigned in between, is the same unknown." (calls of function values)

```mosaic
type Small = int where self < 10
component App {
  state n = 5
  state seen = 0
  mount {
    let read = () => n
    if read() < 10 {
      n = 100
      let s: Small = read()
      seen = s
    }
  }
  Text("$seen")
}
```

**Happens.** check: no problems. tree: `Text "100"`. With function values as parameters, `if get() < 10 { set(); return get() }` gives 100 as well (a/f35b.mos).

**Should.** `refine.unproved` at `read()`. The chapter and the code are both wrong: no variable of `read()` itself is assigned, but it reads a state, so its value changes.

**Correction.** Give a call of a function value the counter of the states (`states()`) as one more operand, which is a new one after every assignment of a state and every call with effects. About 5 lines. Line 728: "… where no variable in it has been assigned, and nothing with effects has been called in between, …"

### 4.5 Two different functions with one name count as the same call

`mosaic_check`. crates/mosaic_check/src/body/terms.rs:321-351 (`call`: `format!(".{last}")`), :142-158 (constants by name), :265 (refinement types by name), :354 (`pattern`)

04-types.typ:728: "The same expression with the same operands … is the same unknown." (what counts as the same)

```mosaic
type Small = int where self < 10
extend Duration { func size() -> int = 1 }
extend px { func size() -> int = 100 }
func f(x: float) -> Small = if (x * 1ms).size() < 10 { (x * 1px).size() } else { 1 }
component App { Text("${f(1.0)}") }
```

**Happens.** check: no problems. tree: `Text "100"`. Also wrong: two added functions with other labels (a/f19b.mos, 100), a function value `f(x)` beside a function `call(f, x)` (a/f19c.mos, 105), the texts of a `Ratio` and of its `float` (a/f19d.mos, `100%` as a text with fewer than 4 characters), `s.of<A>()` and `s.of<B>()` (b/f5a.mos, b/f5b.mos, -5), and functions with one name in two modules (b/f4, -3).

**Should.** `refine.unproved`: these are two different functions. The checker keeps a call by the last part of the function's name as text. The code is wrong.

**Correction.** Make the key from the id of the function, constant or refinement type, its type arguments, and the type of the value before the dot. The text stays only for messages. About 15 lines.

### 4.6 The bounds of a `for` are taken from each round, and not from before the loop

`mosaic_check`. crates/mosaic_check/src/body/proof.rs:240-289 (`going_through`), called at crates/mosaic_check/src/body/stmt.rs:812 after the facts were ended at :785-789

04-types.typ:714: "In `for i in a..b`: `i >= a` and `i <= b` … In `for (i, x) in xs.enumerated()`: `i >= 0` and `i < xs.count`."

```mosaic
type NonNeg = int where self >= 0

func f(m: int) -> List<NonNeg> {
  var n = m
  var out: List<NonNeg> = []
  for i in 1..n { out.push(n - i); n = 0 }
  return out
}

export component App {
  Text("${f(3).map(p => "$p").join(", ")}")
}
```

**Happens.** check: no problems. tree: `Text "2, -2, -3"` as `NonNeg`s. `for i in 0..<xs.count` with `xs.pop()` in the body gives -2 (b/f2a.mos), `for (i, _) in l.enumerated()` with `l = [1]` in the body gives 11 as a `Small` (fin/p06e.mos), and `for i in n..change()` gives -99 (b/m5.mos).

**Should.** `refine.unproved` at `n - i`. The bounds are found once, before the loop. The checker says `i <= n` with the `n` of each round. The code is wrong, and the chapter doesn't say which value is meant.

**Correction.** Read the bounds (or the count of the list) before the facts are ended, each at its place in the order of evaluation, and keep them as names that nobody can change. About 15 lines. Line 714 gets: "`a`, `b` and `xs` are the values from before the loop."

### 4.7 An assignment to `t[t[0]]` leaves a fact about a place that has moved

`mosaic_check`. crates/mosaic_check/src/refine/facts.rs:64 (`set`), crates/mosaic_check/src/body/proof.rs:337-348 (`assigned_part`)

04-types.typ:712: "After `let x = e`: `x == e` … For a `var` or a state, the same after an assignment."

```mosaic
type One = int where self == 1
func f() -> One {
  var t = [0, 700]
  t[t[0]] = 1
  return t[t[0]]
}
component App { Text("${f()}") }
```

**Happens.** check: no problems. tree: `Text "700"` as a `One`.

**Should.** `refine.unproved`. After the assignment `t[0]` is 1, so `t[t[0]]` is another place. The code is wrong.

**Correction.** Keep no fact about the assigned part if one of its indexes or keys mentions the variable that is assigned. About 5 lines.

### 4.8 Arguments that are checked later see facts from before an earlier one changed something

`mosaic_check`. crates/mosaic_check/src/body/infer.rs:207-220, body/expr.rs:540-621 (`joined`), body/collections.rs:154-157 (keys before values), body/ops.rs:374-378 and :614-620, body/range.rs:35

05-expressions.typ:39 (parts are evaluated from left to right) together with 04-types.typ:718

```mosaic
type Pos = int where self > 0
enum Way { case left  case right(int) }
func go(way: Way, p: Pos) -> Pos = p
func f(m: int) -> Pos {
  var xs = [m]
  if xs.count > 0 { return go(.right(xs.pop() ?? 0), xs.count) }
  return 1
}
component App { Text("${f(9)}") }
```

**Happens.** check: no problems. tree: `Text "0"` as a `Pos`. The same with a state in `(if change() == 0 { 1 } else { 2 }) + seen(n)`, `change() in seen(n)` and `["a": change(), seen(n): 1]` (b/m2.mos, b/m3.mos, b/m4.mos: each prints -1 as a `Pos`).

**Should.** `refine.unproved` at `xs.count`. The checker looks at parts without a type of their own after all others, so the later argument is checked with the facts from before `pop()`. The code is wrong.

**Correction.** Where parts aren't checked in the order of the text, first end the facts about everything that the parts before the present one change (collected as body/assigned.rs does it for loops). One helper for the five places, about 30 lines. The breaker's order*.py has 138 such places as a test.

### 4.9 Functions of traits give a refined type back that nobody checked: `sum` of percents is 130 as a `Percent`

`mosaic_check`. crates/mosaic_check/src/members.rs:119-137, crates/mosaic_check/src/traits.rs:67-70 (the refinement type asks its base), crates/mosaic_ir/src/mono/rewrite.rs:150-198, std/ui/fields.mos:697-725 (`Steppable`, `Slider`)

04-types.typ:597 "`Self` is the type that has the trait" and :632 "A refinement type has every trait of its base" against :698 "the result has the type that it has for the base: `p + 1` is an `int`"

```mosaic
type Percent = int where self >= 0 && self <= 100
func total(xs: List<Percent>) -> Percent = xs.sum()
component App { Text("${total([60, 70])}") }
```

**Happens.** check: no problems. tree: `Text "130"` as a `Percent`. An own `trait Grow { func grown() -> Self }` for `int` gives 150 (fin/p09.mos). In a real control: `type Volume = int where self >= 0 && self <= 10` with `Slider(label: "Volume", value: bind volume)` shows `App.volume: 5 -> 100` after the key End. With a `mutating` function of a trait (b/f10.mos) check says nothing, and tree ends with exit 3 and without a place: "error: `Reset.reset` of `int` could make a value that isn't a `Pos`."

**Should.** An `int`, so `refine.unproved`, and for the mutating function an error of `check`. The two sentences contradict each other. Line 698 is the better one: it is simple and never lets a wrong value in. (That a mutating function gives `generic.missing` when the program is run is known, corrections-2.md 83. That `check` accepts it isn't.)

**Correction.** A trait's function that comes from the base is called on the base, so `p.grown()` is an `int`. Where a bound asks for a trait with `Self` in a result or with a mutating function, a refinement type doesn't have it by its base: a type parameter that is found is the base, and `List<Percent>` counts there as a `List<int>`. About 40 lines. A first step of about 10 lines: say `generic.missing` there. Sentence at line 632: "… except traits whose functions give or change `Self`; for these its values count as values of the base."

### 4.11 `clamp` gives values that aren't in the type

`mosaic_check`. crates/mosaic_check/src/body/convert.rs:249-294 (`clamp_into`: the greater one with the lower end first, then the lesser one with the upper end), crates/mosaic_check/src/body/proof.rs:604-650 (the ends of a condition)

04-types.typ:696 ("whose values are those of the base type for which the condition holds") and :703, :748, which mention `clamp`, although no sentence says that a refinement type has it

```mosaic
type NonNeg = float where self >= 0.0
component App {
  let nan = 0.0 / 0.0
  let a = NonNeg.clamp(nan)
  Text("$a ${a >= 0.0}")
}
```

**Happens.** check: no problems. tree: `Text "NaN false"`: a `NonNeg` for which `>= 0.0` doesn't hold. With an upper end, NaN becomes that end. Further wrong values: `type Large = int where self > 2147483647` with `Large.clamp(5)` gives 2147483648 as an `int` (b/h33a.mos), `type N = int where self >= 5 && self <= 3` gives 3 (b/h33b.mos), and `type C = char where self > '\u{D7FF}'` with `C.clamp('a')` gives `a`, for which `C.from` is `none` (b/h33c.mos).

**Should.** Always a value of the type. A type without any, or whose nearest value can't be named, has no `clamp`. The code is wrong, and the chapter lacks the definition.

**Correction.** With only a lower end, NaN gives that end. If an end lies outside of the base, the ends cross, or an end is no character, say "has no `clamp`" as for `self % 2 == 1`. About 15 lines. Sentence beside the one for `from`: "If the condition is a range with constant ends, and some value fits, `Percent.clamp(e)` has the type `Percent` and is the nearest value of it. NaN gives the upper end if there is one, and otherwise the lower one."

### 4.13 `from` stops when the condition itself stops, instead of giving `none`

`mosaic_interp`. crates/mosaic_interp/src/compile/expr.rs:287-308 (`CheckRefined`); right in crates/mosaic_interp/src/json/read.rs:245-253 (`holds`)

04-types.typ:696 "If it stops, the value isn't in the type" and :699 "the result is `none` if the condition doesn't hold"

```mosaic
type Far = int where 10 / self > 1
component App { Text("${Far.from(0) == none}") }
```

**Happens.** check: no problems. tree, exit 1: "error[int.divide_by_zero]: division by zero", `a/f31.mos:1:22`. With `type First = List<int> where self[0] > 0` and `First.from([])` it is "error[list.index]" (b/g20b.mos).

**Should.** `true`. `json.decode` does it right. The code is wrong: `from` is what somebody calls because the value may be bad.

**Correction.** Run the condition of `CheckRefined` as `holds` does it, so that a stop counts as "doesn't hold". About 15 lines.

### 4.14 Two `extend`s whose types would contain themselves end the compiler with a stack overflow

`mosaic_check`. crates/mosaic_check/src/declarations.rs:465-516 (`unify_both` doesn't ask whether a parameter stands in the type that it is set to)

04-types.typ:608, `trait.overlap`: "Two `extend`s give the same trait to the same type, or could for some type arguments." (types that would contain themselves)

```mosaic
trait M { func m() -> int = 1 }
struct Q<A, B, C, D, E> { a: A, b: B, c: C, d: D, e: E }
extend<A, B> Q<A, B, B, A, A>: M { }
extend<C, D> Q<List<C>, List<D>, C, D, List<D>>: M { }

export component App {
  Text("a")
}
```

**Happens.** The compiler dies: "thread '<unknown>' has overflowed its stack", "fatal runtime error: stack overflow, aborting". A smaller one gives a false error: `extend<A> P<A, A>: M { }` and `extend<C> P<C, List<C>>: M { }` are "error[trait.overlap]: `P<C, List<C>>` gets the trait `M` twice" (b/g13a.mos).

**Should.** Both accepted: `A = C = List<C>` has no solution, so no type gets the trait twice. The code is wrong, and it would take the editor down as well.

**Correction.** Before a parameter is set to a type: if it stands inside of that type, with what is known put in, the two can't be the same. About 8 lines.

### 4.16 Of two functions that differ only in a label, the first one wins without a word, also across files

`mosaic_check`. crates/mosaic_check/src/body/call.rs:572-611 (`choose`: an argument without a label fits any parameter, and the first of the list wins)

04-types.typ:613: "… or a parameter without a default in one has a label that the other doesn't have. Such a function is always called with that label."

```mosaic
struct P { x: int }
extend P { func to(x: int) -> int = 1 }
extend P { func to(y: int) -> int = 2 }

export component App {
  Text("${P(1).to(5)}")
}
```

**Happens.** check: no problems. tree: `Text "1"`: the first one wins without a word. It crosses files: b/g21b has a file a.mos that nobody imports, and it changes the result of `1.to(5)` in main.mos from 2 to 1. The same file with the name z.mos leaves it at 2 (b/g21c).

**Should.** An error that says that the label is missing, with `to(x: 5)` and `to(y: 5)` as fixes. The code is wrong. Chapter 7 promises that no other file changes what a name means.

**Correction.** If more than one function fits, or the one that fits is only told apart by a label that isn't written, report `call.arguments` and name the forms. About 15 lines.

### 4.17 `chunked(0)` never ends and fills the memory

`std`. std/core/collections.mos:181-189 (`i += size`)

04-types.typ, table of lists: nothing says what `xs.chunked(n)` does with a size below 1

```mosaic
export component App {
  Text("${[1].chunked(0).count}")
}
```

**Happens.** check: no problems. tree never ends and fills the memory: "memory allocation of 1073741824 bytes failed".

**Should.** The program stops with a message. The code is wrong, and the chapter needs the rule.

**Correction.** First line of `chunked`: `if size < 1 { panic("chunked($size)") }`. In the table: "stops for a size below 1".

### 4.18 `none` without a type is accepted, and the program doesn't run

`mosaic_check`. crates/mosaic_check/src/body/expr.rs:398-427 (:404 says nothing if the wanted type is open), body/collections.rs:224-247 (`tuple` gives an open type on and returns an error silently), body/infer.rs:531 (`plain_arguments` gives the open type to the value)

04-types.typ, `type.unknown`: "The type of an expression can't be found: `[]`, `[:]`, `none` … stands where no type is expected …, or a type parameter can't be inferred."

```mosaic
func swap<A, B>(x: (A, B)) -> (B, A) = (x.1, x.0)
component App {
  Text(if swap((1.5, none)).1 > 1 { "large" } else { "small" })
}
```

**Happens.** check: `no problems in f45, 1 file`. tree: "error[program.unsupported]: the checker has reported this as wrong". It has reported nothing. The same for `xs.flat_map(x => none)` where a `string` is expected (a/f45e.mos). A sibling: `let v = wrap(none ?? o)` is accepted and has the type `List<?0>` (a/f42.mos).

**Should.** `type.unknown` at `none`, as for `[]` in the same place. The code is wrong.

**Correction.** Where the wanted type is still open when the call is finished, report `type.unknown` for the `none`. And give an open type to a value only if something in it is known. About 10 lines.

### 4.19 An alias with its type parameters in another order gets a fix that breaks a right program

`mosaic_check`. crates/mosaic_check/src/body/type_call.rs:17-39 (:24-34: an alias of a struct loses its own type parameters)

04-types.typ, Type aliases: "Both are the same type everywhere. An alias can have type parameters"

```mosaic
struct Pair<A, B> { a: A, b: B }
type Swap<A, B> = Pair<B, A>
const right = Swap<string, float>(1, "a")
```

**Happens.** "error[type.mismatch]: `Pair` takes `a` before `b`" with the certain fix `Swap<string, float>("a", 1)`, so `mosaic fix` breaks a right program. With `type Both<T> = Pair<T, T>`, `Both<float>(1, 2.5)` is "`Pair` has 2 type parameters, and is given 1", and the wrong `Both(1, "a")` is accepted (a/f1b.mos).

**Should.** `Swap<string, float>` is `Pair<float, string>`, so the first is right. The code is wrong.

**Correction.** Put the written arguments into the alias and take the struct with the arguments that come out. Without written ones, infer the parameters of the alias, not those of the struct. About 10 lines.

### 4.24 Keys of a type parameter lose data in JSON

`mosaic_check`. crates/mosaic_check/src/traits.rs:165-171 (`is_json_key`: `Ty::Param(..) => true`)

04-types.typ:624, `Codable`: "maps with such values whose keys are strings, integers, or enums without payloads"

```mosaic
enum E { case a(int)  case b }
func enc<K: Hashable + Codable, V: Codable>(m: Map<K, V>) -> string = json.encode(m)
component App { Text(enc([E.a(1): 1, E.a(2): 2])) }
```

**Happens.** check: no problems. tree: `{"a":1,"a":2}`: two entries with one key, and the values of the keys are lost. `enc([1.5: 1])` stops: "error[program.unsupported]: a float can't be a key in JSON" (a/f11b.mos).

**Should.** `generic.missing` in `enc`: `Map<K, V>` isn't `Codable` for every `K` that is. The code is wrong: data is lost without a word.

**Correction.** Answer no for a type parameter (1 line), with the note that a function for one kind of key, such as `Map<string, V>`, works.

### 4.26 `2 / 3` is 0 where a `float` is expected, without a word

`mosaic_check`. crates/mosaic_check/src/body/mismatch.rs:63-131 (only asked where the types don't fit), crates/mosaic_check/src/body/ops.rs:690 (`not_alike` doesn't ask `lost_fraction`, as body/operands.rs:22-28 does)

04-types.typ:213, `type.whole_division`, and questions.md 5: "`int / int` isn't converted to `float` silently: it is an error that says what to write" (also additions.md 3)

```mosaic
func share(done: int, all: int) -> float = done / all
component App {
  state done = 2
  state all = 3
  let part: float = done / all
  Text("${share(2, 3)} $part")
}
```

**Happens.** check: no problems. tree: `Text "0 0"` for 2 of 3. A `float32` from `uint8`, `int8`, `int16` or `uint16` is the same (b/h35a.mos: `Text "0"`), although the rule names `float32`. A comparison, `done / all > 0.5`, gets `type.operator` with the fix `float(done / all) > 0.5`, which is accepted and says `false` for 2 of 3 (b/h35b.mos, b/h35c.mos).

**Should.** `type.whole_division` in all three, with `float(done) / float(all)`. The design has decided it, and messages-2.md says that it is there for a `float`; it isn't. The code is wrong, and the rule in the chapter leaves out `float`.

**Correction.** In `convert`: where a quotient of integers becomes a `float` or `float32` without a word, report it unless `float(…)` is written. In `not_alike`: ask `lost_fraction` first. About 15 lines, and the places in the library that rely on it. Line 213: "… or stands where a `float`, a `float32` or a `Ratio` is expected."

## Normal

### 4.10 04-types.typ:102-103: "The two zeros of `float` are different values that are equal", and :701 "where the condition is _proved_"

`mosaic_check`. crates/mosaic_check/src/refine/term.rs:290 (`real`), crates/mosaic_check/src/refine/constant.rs:46 (`fold`)

```mosaic
type Up = float where 1.0 / self > 0.0
func f() -> Up {
  let z = -0.0
  return z
}
component App { Text("${1.0 / f()} ${Up.from(f()) == none}") }
```

**Happens.** check: no problems. tree: `Text "-Infinity true"`: the value is taken as an `Up`, and `Up.from` of the same value is `none`.

**Should.** `refine.unproved`. The proof makes `0.0` of `-0.0` and then divides by it. The code is wrong. Rare, but a proof must never be wrong.

**Correction.** In `fold`, a division of a `float` by a constant zero gives an unknown value. About 3 lines.

### 4.12 04-types.typ:629 "`Comparable` and `Describable` can, for structs and enums" and :632 "A refinement type has every trait of its base, and may have its own `Describable`"

`mosaic_check`. crates/mosaic_check/src/declarations.rs:86-131 (`implementation` doesn't ask about refinement types)

```mosaic
type Pos = int where self >= 0
extend Pos: Comparable { func compare(other: Pos) -> Order = int(other).compare(int(self)) }
func less<T: Comparable>(a: T, b: T) -> bool = a < b
func here(a: Pos, b: Pos) -> bool = a < b
component App { Text("${here(1, 2)} ${less<Pos>(1, 2)}") }
```

**Happens.** check: no problems. tree: `Text "true false"`: `a < b` has two results for the same values. With an own order, `clamp` gives a value outside of the type too (b/g22a.mos).

**Should.** `trait.overlap` at `Comparable`: `Pos` has it from its base. Only `Describable` may be its own. The code is wrong.

**Correction.** After "Who may": if the type is a refinement type, the trait isn't `Describable`, and the base has the trait, report `trait.overlap` with "`Pos` has `Comparable` from `int`". About 8 lines.

### 4.15 04-types.typ:608, `trait.overlap` (a trait with type parameters)

`mosaic_check`. crates/mosaic_check/src/declarations.rs:417-430 (the types and the arguments of the trait are asked in two separate questions)

```mosaic
trait Mark<T> { func mark(x: T) -> int }
extend<T> List<T>: Mark<T> { func mark(x: T) -> int = 1 }
extend List<int>: Mark<string> { func mark(x: string) -> int = 2 }

export component App {
  Text("a")
}
```

**Happens.** "error[trait.overlap]: `List<int>` gets the trait `Mark` twice"

**Should.** Accepted. `T` would have to be `int` for the type and `string` for the trait. The code is wrong.

**Correction.** Ask one question: unify the type and the arguments of the trait together, with the same solutions. About 12 lines.

### 4.20 02 Lexical structure:83-98 (every word that isn't one of the 28 keywords is a name), language.md:39-46; found while testing chapter 4

`mosaic_syntax`. crates/mosaic_syntax/src/parser/foreign/stmt.rs:47, :97-102, crates/mosaic_syntax/src/parser/foreign/expr.rs:246-271, crates/mosaic_syntax/src/parser/expr.rs:228

```mosaic
func f(switch: int) -> int = switch * 2
```

**Happens.** "error[syntax.keyword]: `switch` is written `match`" with the certain fix `match * 2`. `let null = 3; return null + 1` gets the certain fix `none + 1` (a/w_null.mos), an own `foreach(7)` gets `for(7)` (a/w_foreach.mos), `g is and || g is not` for an enum with the cases `and` and `not` gets `!(g is )` (a/w_not.mos). Refused without such a fix: `raise(7)`, `throw(7)`, `guard(7)`, `guard[0] = 2`, `elif = 7`, `try`.

**Should.** Accepted: the declaration itself is taken, so the use has to be as well. The code is wrong. `mosaic fix` writes these certain fixes without asking and destroys right programs.

**Correction.** Before the help for words of other languages: does this file declare or import the word (one pass over the tokens: the word after `let`, `var`, `func`, `case`, in parameters and imports)? Then it is a name. About 25 lines. The other way, to reserve all these words, takes more away than it gives.

### 4.21 04-types.typ, Optionals (`T??`): the certain fix of `match.pattern_type`

`mosaic_check`. crates/mosaic_check/src/body/pattern.rs:690-694

```mosaic
func a(x: int??) -> string = match x {
  case some(none) => "a none that is there"
  case _ => "something else"
}
```

**Happens.** "error[match.pattern_type]: `some` is a case of an enum, and the value is an `int`" with "fix: leave out the case" → `case none => …`, "mosaic fix repairs 1". That program is accepted and means the outer `none`, the other one.

**Should.** No certain fix for `some(none)`, and the message names the real type, `int??`. The code is wrong.

**Correction.** If the inner pattern is `none`, no fix and a note how a present `none` is matched. For all others the fix stays. Show the type that the value has. About 5 lines.

### 4.22 04-types.typ, Enums: "Parts of a payload may have names" (a pattern takes them in order)

`mosaic_syntax`. crates/mosaic_syntax/src/parser/pattern.rs:10 (`LABELED`), :123, :141

```mosaic
enum F { case one(a: int, b: int) }

func f(x: F) -> int = match x { case .one(b: 1) => 1  case _ => 2 }

export component App {
  Text("${f(.one(1, 5))} ${f(.one(5, 1))}")
}
```

**Happens.** "error[syntax.pattern]: the parts of a case are matched in order, without their names" with the certain fix "remove the name": `case .one(1)`. `mosaic fix` writes it by itself.

**Should.** `b` is the second part, so `.one(_, 1)` is meant, and `.one(1)` tests the first. The parser doesn't know the enum, so it can't be certain. The code is wrong.

**Correction.** Make the fix likely instead of certain (1 word). Better: let the checker give it, which knows the place of `b`, about 20 lines.

### 4.23 05-expressions.typ, `if let`: the certain fix of `syntax.colon_block`

`mosaic_syntax`. crates/mosaic_syntax/src/parser/foreign/block.rs:354-431 (`colon_block`)

```mosaic
func f(a: int?) -> int {
  if let b := a { return b }
  return 0
}

export component App {
  Text("${f(1)}")
}
```

**Happens.** Three errors for `:=`. The first, "a body goes between `{` and `}`; indentation has no meaning", has the certain fix `if let b {= a { return b } }`, which `mosaic fix` writes into the file.

**Should.** One error at `:=` with the fix `=`. The code is wrong.

**Correction.** A `:` that `=` follows without a space doesn't begin a body. Report it once as "written `=`". About 6 lines.

### 4.25 04-types.typ:419-421: "A part of a payload whose type is `void` is left out: `.ok` is the whole case", with the table of JSON at :638-652

`mosaic_interp`. crates/mosaic_check/src/traits.rs:150 (`void` counts as fine), crates/mosaic_interp/src/json/write.rs:118-152, crates/mosaic_interp/src/json/read.rs:413-457 (`variant` asks `payload.is_empty()`)

```mosaic
func text(x: Result<void, string>) -> string = json.encode(x)
component App { Text(text(.ok)) }
```

**Happens.** check: no problems. tree: "error[program.unsupported]: void can't be written as JSON". Decoding `"ok"` is an error (`"ok" needs values`, mine/j1.mos), and decoding `{"ok": null}` stops the program: "a type that can't be read from JSON" (mine/j2.mos).

**Should.** `"ok"` in both directions, as for every case without a payload. The code is wrong.

**Correction.** In both files, leave out the parts whose type is `void` before asking whether a case has a payload. About 10 lines.

### 4.27 04-types.typ:568-574, Join: flexible expressions are set aside, and the order of the branches doesn't matter

`mosaic_check`. crates/mosaic_check/src/body/control.rs:240-306 (`branch_values`: the first flexible branch that isn't `can_be_none` gives the type); right in body/expr.rs:589-598 with `is_only_none`

```mosaic
func size(n: int) -> string {
  let v = if n < 0 { none } else if n == 0 { none } else { 1 }
  return if v == none { "none" } else { "some" }
}
func size2(n: int) -> string {
  let v = if n > 0 { 1 } else if n == 0 { none } else { none }
  return if v == none { "none" } else { "some" }
}
```

**Happens.** "error[type.unknown]: nothing here says which type `none` has" for `size` only. `if b { [] } else { [1] }` is refused and `if b { [1] } else { [] }` accepted (a/f14.mos). `if b { [1] } else { [none, 1] }` is refused and the other order accepted (a/s19.mos).

**Should.** Both orders accepted. The items of a list do it right. The code is wrong.

**Correction.** Do it as `joined` does: set all flexible branches aside, join the others, then check each flexible one against the result. About 15 lines. Step 7 of Join should say that a branch with a `none` in it counts like `none`.

### 4.28 04-types.typ:531, Infer a call, step 6: "Go through the flexible arguments in the same way as in step 3. An unknown X gets the type that the argument has by itself"

`mosaic_check`. crates/mosaic_check/src/body/infer.rs:615-663 (`flexible_arguments`: arguments for a bare unknown are put off to the end, :640-643)

```mosaic
func pre<T>(x: T, xs: List<T>) -> List<T> = [x].concat(xs)
const a: List<int> = pre(2, [])
const b = pre(2, [])
const c = pre(2, [3])
```

**Happens.** For `b`: "error[type.unknown]: nothing here says which type the items of `[]` have". With an `int` variable in place of 2 it works.

**Should.** `b` is a `List<int>`: from first to last, 2 gives `T` = `int`, and then `[]` fits. The code is wrong. `pre(2, [])` is what people try first.

**Correction.** Take the arguments for a bare unknown first, all of one unknown together, and the others after them. About 10 lines.

### 4.30 04-types.typ:565 ("arguments for the same type parameter" are joined) and :574 (`none` gives a `?`) against :531, step 6

`mosaic_check`. crates/mosaic_check/src/body/infer.rs:478-555 (`plain_arguments`, the notes), :615-663 (`flexible_arguments`)

```mosaic
func pair<T>(a: T, b: T) -> List<T> = [a, b]
func a() -> int { let v = pair(1, none); return v.count }
func b(n: int) -> int { let v = pair(n, none); return v.count }
```

**Happens.** `pair(1, none)` is accepted. `pair(n, none)` is "error[type.mismatch]: an `int` is always there, so it can't be `none`".

**Should.** One answer. By lines 565 and 574 both are a `List<int?>`, by step 6 both are errors. I would accept both, because `[n, none]` is a `List<int?>` too. The chapter contradicts itself, and the code follows neither.

**Correction.** Step 6: "If an argument for a noted unknown is `none`, the note gets a `?`." In the code, join the flexible arguments with the notes, as `joined` does for lists. About 10 lines.

### 4.33 04-types.typ:571-572, Join, steps 4 and 5 (a `P?` and an `int?`)

`mosaic_check`. crates/mosaic_check/src/body/infer.rs:268, crates/mosaic_check/src/body/lambda.rs:452-500 (`result_of`); right in body/expr.rs:614 (`below_optional`)

```mosaic
type P = int where self >= 0
func pair<T>(a: T, b: T) -> List<T> = [a, b]
func a(b: bool, o: P?, n: int) -> List<int?> { let v = [o, n]; return v }
func c(b: bool, o: P?, n: int) -> int { let v = pair(o, n); return v.count }
```

**Happens.** "error[type.optional]: this is a `P?`, which can be `none`, and an `int?` is expected" at `pair(o, n)`, with a note that doesn't help. `[o, n]` is accepted.

**Should.** The same in both: the join is an `int?`. Lists and branches convert below the `?`, calls and the `return`s of a lambda don't. The code is wrong.

**Correction.** Use `below_optional` in both places. About 5 lines.

### 4.36 04-types.typ:698 "Everything that works on the base works on the refinement type" against Infer a call (:531) and Join (:574)

`mosaic_check`. crates/mosaic_check/src/body/infer.rs:615-663, crates/mosaic_check/src/body/expr.rs:540-621, crates/mosaic_check/src/body/optional.rs:453-549

```mosaic
type Percent = int where self >= 0 && self <= 100
func f(p: Percent) -> int = max(p, 500)
func g(p: Percent) -> int = max(500, p)
func h(p: Percent, n: int) -> int = max(p, n)
```

**Happens.** "error[refine.unproved]: `500` isn't a `Percent`, which is only for `self >= 0 && self <= 100`" for `f` and `g`, also where an `int` is expected. `h` is accepted. The same for `[p, 500]`, `if big { 500 } else { p }`, `o ?? 500` with an `o: Percent?` and the result `int`, and `xs.contains(500)` (mine/u1.mos).

**Should.** Accepted: `max(p, 500)` is an `int`, as `max(p, n)` is. The code follows the algorithms, so the chapter contradicts itself. For who writes programs, `max(p, 500)` has to work, and the message doesn't say where the `Percent` comes from.

**Correction.** Step 6 of Infer a call and step 7 of Join: "If the type is a refinement type and a number literal isn't in it, its base takes its place." For `??`, take the base if the place expects it. About 15 lines.

### 4.38 04-types.typ:597, :602 (`T.zero()` for a `static` function) and 07-declarations.typ:193 "`Self` is the type in a trait or an `extend`"

`mosaic_check`. crates/mosaic_check/src/names.rs:58-66 (`Self` as a value is always this error), crates/mosaic_check/src/types.rs:341-350

```mosaic
trait Zero {
  static func zero() -> Self
  func start() -> Self = Self.zero()
}
```

**Happens.** "error[name.self]: `Self` is only known in a trait and in an `extend`", at a `Self` inside of a trait. The same for `Self(0)` in an `extend` (a/f16b.mos). In the other direction, `func next() -> Self` in a plain struct is accepted (a/s5.mos), though the chapter and the message exclude it.

**Should.** `Self.zero()` and `Self(0)` work wherever the type `Self` is known. Otherwise a default can't call a static function of its own trait. The code is wrong, and the message isn't true.

**Correction.** Before a `.` or `(`, take `Self` for the type that `types.rs` gives it: a type parameter in a trait, the type itself elsewhere. About 15 lines. 07-declarations.typ:193: "`Self` is the type itself in a struct, an enum, a trait or an `extend`."

### 4.39 04-types.typ:697 "The base may be any type", :698 "Everything that works on the base works on the refinement type", and Convert, steps 3 and 5 (:760-767)

`mosaic_check`. crates/mosaic_check/src/body/ops.rs:741-753, body/optional.rs, body/control.rs, body/stmt.rs, body/pattern.rs:823-860; the declaration is read at crates/mosaic_check/src/types.rs:248-290 (`alias`)

```mosaic
type Opt = int? where self == none || self == 5
func a() -> Opt = none
func b(x: Opt) -> bool = x == none
func c(x: Opt) -> int? = x
func d(x: Opt) -> int { if let y = x { return y }; return 0 }
```

**Happens.** Five errors: "an `Opt` is always there, so it can't be `none`", "this is an `Opt`, which is never `none`", "this is an `Opt`, and an `int?` is expected", "this matches every `Opt`", "this is an `Opt`, and an `int` is expected". For `type R = (int) -> int where true`, `r(1)` is "`r` is a `R`, not a function" (b/g23d.mos), and `let r: R = x => x + 1` is a mismatch (b/g23e.mos).

**Should.** Either all of it works, or the declaration is the error. I would forbid it: "`int?` can't be the base". `Small?` does what people want, and every place with an optional would need a special case. Now such a type can be declared and hardly used, with untrue messages.

**Correction.** Specification, line 697: "The base may be any type except an optional, a function type and `View`; for an optional, write `Percent?`." An error at the declaration, about 10 lines.

### 4.40 04-types.typ:728: "Any other pure expression is an unknown value of its type. The same expression with the same operands … is the same unknown."

`mosaic_check`. crates/mosaic_check/src/body/terms.rs:280 (the last arm, `_ => self.fresh(ty)`)

```mosaic
type Small = int where self < 10
func f(o: int?) -> Small = if (o ?? 3) < 10 { o ?? 3 } else { 1 }
```

**Happens.** "error[refine.unproved]: nothing here shows that this is a `Small`" at the second `o ?? 3`. The same for `m["a"] ?? 0` (b/g19.mos) and for a context: `consume depth`, `if depth < 10 { depth } else { 1 }` (a/f28b.mos). The note there says that "an `if` with the condition shows it too", which isn't true.

**Should.** Accepted: it is the same pure expression twice. The code is wrong.

**Correction.** Name `??`, a member behind `?.`, `if` and `match` as values, and the reading of a context by their parts, as calls are named. For what stays without a name (calls with a lambda), a sentence in line 728 and a note in the message: "give it a name with `let` first". About 30 lines.

### 4.44 04-types.typ, Enums: "Parts of a payload may have names. They are the names of the parameters."

`mosaic_check`. crates/mosaic_check/src/signatures.rs:192-203 (the names are taken without a look); the message exists at crates/mosaic_check/src/functions.rs:172

```mosaic
enum Dup { case a(x: int, x: int)  case b }
component App { Text(json.encode(Dup.a(1, 2))) }
```

**Happens.** check: no problems. tree: `{"a":{"x":1,"x":2}}`, which can't be read back, because only the last of two equal keys counts.

**Should.** `function.duplicate_parameter`, as for a function. The code is wrong.

**Correction.** Report two parts of one case with the same name. About 10 lines.

### 4.45 04-types.typ:205-208 "A `ByteSize` counts whole bytes" and 05-expressions.typ:626 ("the number of bytes, then `b`")

`mosaic_interp`. crates/mosaic_interp/src/exec/parts.rs:86, crates/mosaic_interp/src/value/show.rs:46-48, crates/mosaic_ir/src/opt/eval/ops.rs:118, crates/mosaic_ir/src/const_intrinsics/number.rs:106-121

```mosaic
component App { Text("${9007199254740993b}") }
```

**Happens.** `Text "9007199254740992b"`. `json.encode` gives 9007199254740993 for the same value.

**Should.** `9007199254740993b`. The count is an `int64`, and the text goes through a `float`. The code is wrong.

**Correction.** Write the integer and `b` at these three places, and take `Dim::Bytes` out of `dimension_to_string`. About 8 lines.

### 4.49 04-types.typ, Calls of number types: "It takes no `int64` and no `uint64`: `n.to_float()` says that digits can get lost"

`std`. std/core/numbers.mos:196-211 (`extend uint64` has no `to_float`), crates/mosaic_check/src/body/mismatch.rs:320 (proposes it)

```mosaic
func a(n: uint64) -> float = n.to_float()
```

**Happens.** "error[type.unknown_member]: `uint64` has no member `to_float`" with the note "in Mosaic, this is `float(x)`", which isn't allowed for a `uint64`. For `-> float = n` the checker proposes `n.to_float()` itself (a/f3b.mos). So nothing turns a `uint64` into a `float`.

**Should.** Accepted, as for an `int64`. The library is wrong.

**Correction.** `func to_float() -> float`, from two halves of 32 bits, whose sum is rounded once. About 3 lines. The table of the chapter: "for an `int64` or a `uint64`".

### 4.53 04-types.typ:620-625, built-in traits: "Types with parts have it if all parts do" (the time that the answer takes)

`mosaic_check`. crates/mosaic_check/src/traits.rs:87-162 (`has_all_parts`; :158 stores an answer only for the outermost type)

```mosaic
type A = (int, int, int, int, int, int, int, int, int, int)
type B = (A, A, A, A, A, A, A, A, A, A)
type C = (B, B, B, B, B, B, B, B, B, B)
type D = (C, C, C, C, C, C, C, C, C, C)
type E = (D, D, D, D, D, D, D, D, D, D)
type F = (E, E, E, E, E, E, E, E, E, E)
type G = (F, F, F, F, F, F, F, F, F, F)
type H = (G, G, G, G, G, G, G, G, G, G)
func f(x: H, y: H) -> bool = x == y
```

**Happens.** `no problems in f38, 1 file` after 2.8 s here. The reader measured 42.57 s with one more line, and 14.10 s for 28 structs of which each holds the one before it twice (these two weren't run again).

**Should.** Milliseconds: there are eight types. The time grows with every use of a part, so the editor would hang too. The code is wrong.

**Correction.** Store a "no" always, and a "yes" too if it didn't rest on a type that is still open above it. About 15 lines.

### 4.54 04-types.typ:508-509, limit "Nesting of type arguments", 40, and `generic.infinite`

`mosaic_check`. crates/mosaic_ir/src/mono/types.rs:9 (`MOST_NESTED`), :11 (`LARGEST`), :240-262 (`reasonable`); crates/mosaic_check/src/expansion.rs:41-133 looks only for circles

```mosaic
struct Box<T> { item: T? = none }
type Ten<T> = Box<Box<Box<Box<Box<Box<Box<Box<Box<Box<T>>>>>>>>>>

func f() -> bool {
  let a: Ten<Ten<Ten<Ten<int>>>> = Box()
  return a.item == none
}

export component App {
  Text("${f()}")
}
```

**Happens.** check: no problems. tree, exit 3, without a code and a place: "error: `Box` needs itself with ever larger types, so it can't be specialized." 39 `Box` work. For `id<T>` with lists, 38 levels work and 39 fail (mine/deep_call_38.mos, mine/deep_call_39.mos). A second limit of 2,000 types, which no chapter has, gives the same message (attack-1-breaker-4/final/size10.mos).

**Should.** 40 levels work. Beyond that, `check` gives an error with a place that names the limit. Nothing here needs itself. The code is wrong, and the chapter lacks the second limit.

**Correction.** Count in the checker, where type arguments are found, and report there: "`Box` is needed with types that are nested 41 deep, and 40 is the limit". Correct the count by one. About 25 lines. A `#limit` for the 2,000 types.

### 4.57 04-types.typ:597 "A function with a body is a default, for types that don't write their own" and 07-declarations.typ:178, `extend.clash`

`mosaic_check`. crates/mosaic_check/src/declarations.rs:86-131 (`implementation`: defaults aren't compared with the members of the type)

```mosaic
trait A { func one() -> int = 1 }
struct S {
  x: int
  func one() -> int = x
}
extend S: A { }
func through<T: A>(s: T) -> int = s.one()

export component App {
  Text("${S(x: 7).one()} ${through(S(x: 7))}")
}
```

**Happens.** check: no problems. tree: `Text "7 1"`. If the `extend` writes `one` itself, it is `extend.clash`. If the trait has no default, it is "`R` lacks `two` for the trait `B`" with a fix that writes a second `two`, which is then `extend.clash` (mine/t1.mos). So a struct can't give its own function to a trait at all.

**Should.** One result. Best for who writes programs: a function of the type itself, with the same signature, is the one of the trait. At least `extend.clash` for the default. The code is wrong.

**Correction.** In `implementation`: for each function of the trait that the `extend` doesn't write, take the type's own one if the signature is the same, and report `extend.clash` if it is another. About 20 lines. One sentence at :598.

### 4.59 04-types.typ:703, `refine.unproved` (errors that hide each other)

`mosaic_check`. crates/mosaic_check/src/refine/answer.rs:157-173, crates/mosaic_check/src/body/proof.rs:165 (`has_value` keeps the value of a wrong conversion)

```mosaic
type Percent = int where self >= 0 && self <= 100

export component App {
  mount {
    let c: Percent = 101
    let d: Percent = 102
    print("$c $d")
  }
  Text("a")
}
```

**Happens.** Only one error, for 101. The one for 102 comes after the first is corrected.

**Should.** Both. After the error, `c` is 101 and also at most 100, and from this contradiction everything follows, so every later mistake in the block is hidden. The code is wrong.

**Correction.** After `refine.unproved`, keep only that the name has its type, not its value. About 3 lines.

### 4.61 04-types.typ:598: "with the same parameters, labels and result, and nothing else" (defaults)

`mosaic_check`. crates/mosaic_check/src/declarations.rs:86-131 (the signature is compared without the defaults), spec/src/chapters/04-types.typ:598

```mosaic
trait A { func one(n: int = 5) -> int }
struct S { x: int }
struct R { x: int }
extend S: A { func one(n: int) -> int = n * x }
extend R: A { func one(n: int = 7) -> int = n * x }
func through<T: A>(x: T) -> int = x.one()

export component App {
  Text("${through(S(2))} ${R(2).one()} ${through(R(2))}")
}
```

**Happens.** check: no problems. tree: `Text "10 14 10"`: `one()` on the same value is 14 directly and 10 through the trait. `S(2).one()` is "error[call.arguments]: `one` also needs `n: int`", though the trait has a default (b/h30b.mos).

**Should.** One result. The specification says nothing. The simplest rule: the default stands in the trait and holds for every call, and a default in the `extend` is an error.

**Correction.** Sentence: "A default of a parameter stands only in the trait and holds for every call." Check it in `implementation` and take the trait's default for a direct call. About 20 lines.

### 4.62 04-types.typ:701 "A constant expression proves it by its value" and 05-expressions.typ:10: "A constant expression is what stands after `=` in a `const`, or anything else that [Refinement types] evaluates while compiling"

`mosaic_check`. crates/mosaic_check/src/body/proof.rs:667-690 (`is_constant`), spec/src/chapters/05-expressions.typ:10

```mosaic
type Few = List<int> where self.count <= 3
const a: Few = [1, 2, 3, 4].filter(x => x > 1)
```

**Happens.** "error[refine.unproved]: nothing here shows that this is a `Few`", though the value is `[2, 3, 4]`. A lambda, a `match` that binds names, and `?` don't count as constant.

**Should.** Accepted. Each chapter also explains the word by the other, so nobody can tell for an expression inside of a function whether it is constant. Both are wrong. `local/constants` (a308c725) has a good list for calls of a `const` function ("literals, constants, operators, lambdas and calls without effects"), but its chapter 5 still has the circle.

**Correction.** What stands after `=` in a `const` is constant in any form: about 5 lines. 05-expressions.typ:10: "… or an expression that is made only of literals, constants, operators, lambdas and calls of functions without effects, and needs nothing from around it."

### 4.63 04-types.typ:415-421, void: "`void` has a single value" and "`Result<void, E>` is allowed, as for any type parameter"; language.md:95 "no value"

`spec`. spec/src/chapters/04-types.typ:415-421, crates/mosaic_check/src/types.rs:104 (`void_part`), :140-147; nothing asks after inference

```mosaic
func f(xs: List<void>) -> int = xs.count
func g(x: (int, void)) -> int = x.0
func h(x: void?) -> int = 1
func i(x: Result<void, string>) -> int = 1
```

**Happens.** "error[type.void]: `void` has no values, so it can't be part of a collection", and the same "of a tuple" and "of an optional". `let l = xs.map(_ => v())` makes a `List<void>` all the same, with a count of 2 (a/s4.mos).

**Should.** One answer. language.md is right: no value. The chapter's sentence allows more than the checker, and the `map` with a function that gives nothing should be an error too: nobody wants that list, and `for` is meant.

**Correction.** Specification: "`void` has no value. It can only be the result of a function, and a type argument of an enum such as `Result`, where the part is left out. Anywhere else it is the error `type.void`." After a call, ask whether a `List`, `Set`, `Map`, tuple or optional got `void`: about 10 lines.

### 4.65 04-types.typ:718 ("If the variable is a state, it also ends …") and :13, Values: "Everything else that has a name keeps the value it got"

`spec`. spec/src/chapters/04-types.typ:718, :13

```mosaic
type Small = int where self < 10
component Child {
  property x: int
  event x_change(x: int)
  func up() -> Small {
    if x < 10 {
      x_change(100)
      return x
    }
    return 1
  }
  mount { let y = up() }
  Text("$x")
}
```

**Happens.** "error[refine.unproved]" at `return x`.

**Should.** The checker is right. By the text it would be accepted, because a property isn't a state, and for computed values the text would let wrong values in.

**Correction.** "If the variable is a state, a property, a computed value or a name that a view gives from one of them, it also ends …", and the same names in the sentence at line 13.

### 4.66 04-types.typ:711: "Inside the first block of `if c` …: `c`" (lambdas and handlers in that block)

`spec`. spec/src/chapters/04-types.typ:718; crates/mosaic_check/src/body/lambda.rs:354-383

```mosaic
type Small = int where self < 10
func take(x: Small) -> int = x
func a(n: int, xs: List<int>) -> List<int> = if n < 10 { xs.map(x => take(n)) } else { [] }
component Child {
  state n = 5
  func b(xs: List<int>) -> List<int> = if n < 10 { xs.map(x => take(n)) } else { [] }
  Text("$n")
}
```

**Happens.** `a` is accepted. For the state in `b`: "error[refine.unproved]".

**Should.** The checker is right: the lambda can run later. The specification says nothing about it, and read literally it allows `b`.

**Correction.** "In a lambda, a handler and a `watch`, only the facts hold whose names can't change any more: parameters, and what `let` binds."

### 4.71 04-types.typ:638-688, JSON: "an object with the keys as strings", "Otherwise an object with one entry", "tuples, lists, sets: an array", numbers

`mosaic_interp`. crates/mosaic_interp/src/json/read.rs:413-457 (`variant`: the first entry decides), :274-293 (tuple), :336-364 (key), :197-207 (float)

```mosaic
enum E { case one(int)  case two }
func read(text: string) -> string = match json.decode<E>(text) { case .ok(e) => json.encode(e)  case .error(e) => "error: ${e.message}" }

export component App {
  Column {
    Text(read("{\"one\": 2, \"other\": 1}"))
    Text(read("{\"other\": 1, \"one\": 2}"))
  }
}
```

**Happens.** The first text is `one(2)`, the second an error ("there is no case "other""): the order of two entries decides. For a tuple of two, `[1, 2, 3]` is read and the 3 is dropped, while `[1]` is an error (b/h28b.mos). As keys for `int`, "007", "+5" and "-0" are 7, 5 and 0, but "5.0" and "1e3" are errors (b/h28c.mos). `1e400` as a `float` is `Infinity`, which `encode` writes as `null` (mine/j3.mos).

**Should.** The specification leaves four points open, and other implementations will differ. The order of entries must never matter, and data must not get lost silently.

**Correction.** Four sentences: "An object for an enum must have exactly one key; more are an error." "An array for a tuple must have as many items as the tuple has parts." "A key for an integer is read as `int.parse` does." "A number too large for a `float` gives an infinity." The first two need about 8 lines in read.rs.

### 4.79 04-types.typ:703, `refine.unproved`: the place and the proposals for a value behind the name of a service, a type or a group of tokens

`mosaic_check`. crates/mosaic_check/src/body/members.rs:289 (`Expr::new(kind, ty, name.span)`), crates/mosaic_check/src/body/names.rs:416 (tokens), :524 (constants)

```mosaic
type Nine = int where self <= 9
service store { state xs: List<int> = []  func size() -> Nine = store.xs.count }
```

**Happens.** The proposal "use at most 9" writes `store.min(xs.count, 9)`, which doesn't exist, and the note names `Nine.from(xs.count)`. For `func f() -> Wide = space.md` it is `Wide.from(md)`, with the mark under `md` alone (b/k4.mos).

**Should.** `min(store.xs.count, 9)` and `Wide.from(space.md)`. The proposal has to compile.

**Correction.** In `member` (members.rs:95), let a value that comes out begin where the object begins: `object.span.to(name.span)`. About 5 lines.

### 4.82 04-types.typ:703, `refine.unproved`: the example in the message

`mosaic_check`. crates/mosaic_check/src/refine/answer.rs (`explain`), crates/mosaic_check/src/body/proof.rs:497-513

```mosaic
type Prime = int where is_prime(self)
func is_prime(n: int) -> bool {
  if n < 2 { return false }
  for d in 2..<n { if n % d == 0 { return false } }
  return true
}
func f(n: int) -> Prime {
  if n == 3 || n == 5 { return n }
  return 2
}

export component App {
  Text("a")
}
```

**Happens.** "for example, 3 doesn't fit". 3 is a prime number, and `Prime.from(3)` gives it.

**Should.** An example only if the condition was computed for it and is false. The message is untrue, and it leads people to look for a mistake in `is_prime`. The shared branch (refine/example.rs) checks examples now, but only if the value itself is a computed one, not if the condition is. By reading, this case stays; it wasn't run there.

**Correction.** On the shared branch, call `example::confirm` also if the condition has a part whose result the solver doesn't know, and show no example if it can't be computed. About 5 lines.

### 4.85 04-types.typ, Collections (a set is written `[1, 2]`): the message for `{1, 2}`

`mosaic_syntax`. crates/mosaic_syntax/src/parser/primary.rs:537-546

```mosaic
func f() -> Set<int> {
  let m: Set<int> = {1, 2}
  return m
}

export component App {
  Text("a")
}
```

**Happens.** Two errors. The first proposes "write the value without braces": `let m: Set<int> = 1`. The 2 is lost.

**Should.** One error with the fix `[1, 2]`. Python, Swift-like and mathematical notation make this a mistake that many people make.

**Correction.** If a `,` follows the first expression in the braces, read items up to `}` and propose brackets, and with `a: b` the form of a map. About 20 lines.

### 4.88 04-types.typ, Maps and sets: the message for `m.get`, `m.set`, `m.insert`, `m.put` and `s.add`

`mosaic_check`. crates/mosaic_check/src/members.rs:791-800 (`has_what_is_written`), crates/mosaic_check/src/suggest/values.rs:357-361, :372

```mosaic
func a(m: Map<string, int>) -> int = m.get("a") ?? 0
func b() -> int { var m = ["a": 1]; m.set("b", 1); m.insert("b", 1); m.put("b", 1); return m.count }
func c() -> int { var s: Set<int> = [1]; s.add(1); return s.count }
func d() -> int { var s = [1]; s.add(1); return s.count }
func e(m: Map<string, int>) -> int = m.getOrDefault("a", 0)
```

**Happens.** "`Map<string, int>` has no member `get`", and nothing else. Only `d` gets a note. The help for all of these is written in the table, but it is never shown: a filter takes the word `map` of `map[key]` for a member that a `Map` would have to have.

**Should.** The note that is written there: `map[key]`, `map[key] = value`, and `insert` for a set.

**Correction.** Let the word `map` through if the type is a `Map`, and give `add` a second row for sets. About 6 lines, with a test that every row of the table can be seen on some type.

## Small

### 4.29 04-types.typ:520, What follows from a trait: "… and the arguments for it are checked against the new type"

`mosaic_check`. crates/mosaic_check/src/body/infer.rs:285-303 (`follow_in`), :268 (`convert` of the finished value)

```mosaic
trait Scale<K> { func one() -> K }
struct Dial { at: int }
extend Dial: Scale<float32> { func one() -> float32 = 1 }
func set<K, W: Scale<K>>(on: W, to: K) -> K = to
func a(dial: Dial) -> float32 = set(dial, 0.5)
func b(dial: Dial) -> float32 = set(dial, 1)
```

**Happens.** "error[type.mismatch]: this is a `float`, and a `float32` is expected" at 0.5, with `(0.5).to_float32()` as the proposal. The line with `1` is accepted.

**Should.** Accepted: `Dial` gives `K` = `float32`, and the literal fits it. The code converts the finished value instead of checking the expression again.

**Correction.** Where the trait gives another type than the argument had, check the argument's expression once more with the new type, at least for flexible ones and literals. The shared branch has `first_right` in body/attempt.rs for such a second try. About 15 lines.

### 4.31 05-expressions.typ:343-347, `a ?? b`: "The first rule is tried first. The second one is for a `b` that is an optional itself."

`mosaic_check`. crates/mosaic_check/src/body/optional.rs:453-549 (`or_else`)

```mosaic
func some<T>(x: T?) -> T? = x
func a(x: float?) -> float? = x ?? some(1)
func b(x: float?) -> float? = some(1)
```

**Happens.** "error[type.optional]: this is an `int?`, which can be `none`, and a `float` is expected" for `a`. `b` is accepted.

**Should.** Accepted by the second rule: `some(1)` fits `float?`, as `b` shows. The code is wrong. Its known siblings are `or_else_maybe` and `or_else_double` in hunt.md. The shared branch (c5450fdd) tries several ways now, but the first try gives an `int?` without an error, so by reading this one stays. Not run there.

**Correction.** In the first way, convert the value to the inner type inside of the try, so that it counts as wrong and the second way gets its turn. About 3 lines on the shared branch.

### 4.32 04-types.typ:527, step 3: "If P is an unknown X … Float literals wait until all others are noted"

`mosaic_check`. crates/mosaic_check/src/body/infer.rs:487-490 (all float literals are sorted to the end)

```mosaic
func either<T>(x: T?, y: T) -> T = x ?? y
func a(b: bool, n: int, f: float) -> float = either(0.5, if b { f } else { n })
func c(b: bool, n: int, f: float, o: float?) -> float = either(o, if b { f } else { n })
```

**Happens.** "error[type.no_join]: this is an `int`, and the values before it are a `float`" for `a`. `c` is accepted.

**Should.** Accepted. Waiting is only said for a parameter that is an unknown itself, and here it is `T?`. The code is wrong.

**Correction.** Sort only the float literals whose parameter is a bare unknown. About 2 lines.

### 4.34 04-types.typ:528, step 3 (a list literal for a `Set<T>`)

`mosaic_check`. crates/mosaic_check/src/body/infer.rs:644 (`self.value(value, None)`: the flexible argument doesn't learn that a set is expected)

```mosaic
func f<T>(s: Set<T>, x: T) -> int = s.count
func a(n: int) -> int = f([n, n], 2)
func b(n: int) -> int = f([1, 1], n)
func c() -> int = f([1, 1], 2)
```

**Happens.** Only `c` is refused, and twice at the same place: "`s` must be a `Set<T>`, and this is a `List<int>`" and "this is a `List<int>`, and a `Set<int>` is expected".

**Should.** Accepted like `a` and `b`: a set is written `[1, 1]`. The code is wrong.

**Correction.** Give it the type of the parameter, as :531 does for the others. 1 line. Step 3 should say that a list literal is a set where the parameter is one.

### 4.35 04-types.typ:532, step 7: "Every type of a parameter must be known by now, or written in the lambda. If the result type in P is known, check the body against it."

`mosaic_check`. crates/mosaic_check/src/body/infer.rs:665-700 (`lambda_arguments`: :682 unifies only after the body)

```mosaic
func keep<T>(f: (T) -> T) -> (T) -> T = f

export component App {
  Text("${keep((x: float) => 7)(1.5)}")
}
```

**Happens.** "error[type.mismatch]: this lambda is a `(float) -> int`, which doesn't fit here"

**Should.** Accepted. The written type makes `T` = `float`, and then the body `7` is checked against `float`. The chapter leaves the order open, and this one is what a reader expects.

**Correction.** Unify the written types of the parameters before looking at the body. About 6 lines. Step 7: "A type that is written in the lambda is unified with the parameter's first."

### 4.37 04-types.typ, Generic types: "`Map<T, …>` and `Set<T>` in the signature of a declaration imply the bound `T: Hashable`", with Type aliases: "Both are the same type everywhere"

`mosaic_check`. crates/mosaic_check/src/types.rs:165-176 (only a written `Set` or `Map` gives the duty `Item` or `Key`; an alias gives `Applied`)

```mosaic
type Al<T> = Set<T>
func f<T>(x: Al<T>, y: T) -> bool = x.contains(y)
```

**Happens.** "error[generic.bound]: `T` must have the trait `Hashable`, and `T` doesn't" and "error[generic.missing]: `contains` needs the trait `Hashable`, which `T` doesn't have". With `Set<T>` written out it is accepted. The first message calls two parameters `T`.

**Should.** Accepted. The code is wrong.

**Correction.** For an alias, pass on the duties of what it stands for with its arguments put in, so that a bare parameter gets the bound. About 10 lines.

### 4.41 04-types.typ:718 "it also ends at every call that has effects" with 06-statements.typ:296-297 "Whether a function that may have effects has any is found by following its calls"

`spec`. crates/mosaic_check/src/effects.rs:118-121 (`may_change_state`), crates/mosaic_check/src/body/mod.rs:426-443

```mosaic
type Small = int where self < 10
component App {
  state n = 5
  func three() -> int = 3
  func f() -> Small {
    if n < 10 {
      let x = three()
      return n
    }
    return 1
  }
  Text("${f()}")
}
```

**Happens.** "error[refine.unproved]" at `return n`, although `three` does nothing. The same function outside of the component keeps the fact (mine/e2.mos). `pure func three()` isn't possible: "every other function without `needs` is pure anyway", which isn't true for functions of a component either.

**Should.** By the text it is accepted. I would change the text: what is known should depend on the kind of a function and not on the body of another one, so that a change there doesn't break a proof here.

**Correction.** Line 718: "… at every call of a function of a component or a service, of an event or an action, …". A note in `refine.unproved` when a fact has ended this way: "`three()` could have changed `n`". About 10 lines.

### 4.42 04-types.typ:730 "This question can always be decided, so all implementations accept the same programs" and language.md:161

`spec`. crates/mosaic_check/src/refine/answer.rs:17 (`STEPS`), crates/mosaic_check/src/refine/question.rs:14 (`NESTING`), :16

```mosaic
type Yes = bool where self
func f(x: int) -> Yes {
  if x % 2 != 1 { return true }
  if x % 3 != 2 { return true }
  if x % 5 != 4 { return true }
  if x % 7 != 6 { return true }
  if x % 11 != 10 { return true }
  if x % 13 != 12 { return true }
  if x % 17 != 16 { return true }
  return x >= 510509 || x < 0
}
```

**Happens.** "error[refine.unproved]: nothing here shows that this is a `Yes`", though it follows. The solver gives up after 300,000 steps. Conditions of parts inside of parts are followed only 8 deep: b/n1.mos is refused, and b/n2.mos with one level less is accepted.

**Should.** The limits are reasonable, and nobody writes such programs. The sentence is wrong: another implementation gives up at another place.

**Correction.** Line 730: "This question can always be decided. An implementation may give up on one that needs very much work, and then the condition isn't proved; it says so in the message. Conditions of parts count up to 8 levels deep." The message for the verdict `Undecided` should say it too, about 5 lines.

### 4.43 04-types.typ:465, `type.duplicate_member` ("a member is called `with`, `all` or `name` where the type already has that built in"), :494 (`cases`), :699 (`from`)

`mosaic_check`. crates/mosaic_check/src/declarations.rs:818-860 (`built_in_names` knows `with`, `name` and `cases`), crates/mosaic_check/src/body/type_call.rs:343-371

```mosaic
type Percent = int where self >= 0 && self <= 100
extend Percent { static func from(x: int) -> Percent = 5 }
component App { Text("${Percent.from(500) == none}") }
```

**Happens.** check: no problems. tree: `Text "true"`: the built-in `from` runs, and the own one can never be called. The same for `clamp`. No type has an `all` built in, and `case all` is accepted (mine/e1.mos); the rule means `cases`. `computed cases` on the values of an enum is accepted (a/s2.mos), which is right by "Each group has names of its own" and wrong by line 494.

**Should.** `type.duplicate_member` for an own `from` or `clamp` of a refinement type: the code is wrong. Lines 465 and 494 are out of date.

**Correction.** Add `from` and `clamp` for refinement types, about 8 lines. Line 465: "… is called `with`, `name` or `cases`, or `from` or `clamp` of a refinement type, …". Line 494: "… can't have a case, a constant or a static function with the name `cases`."

### 4.46 04-types.typ, table of texts: `s.has(p, at: i)`, with "The empty text stands at every position from 0 to the count"

`std`. std/core/text.mos:50

```mosaic
component App { Text("${"abc".has("", at: 4)}") }
```

**Happens.** `Text "true"`

**Should.** `false`: the count is 3. `index_of("", from: 4)` rightly gives `none`. The code is wrong.

**Correction.** `at >= 0 && at <= count && slice(…) == part`. 1 line.

### 4.47 04-types.typ:390 (`insert_all`: "i may be the count"), `list.index`, and :153-155 ("the base b from 2 to 36")

`std`. std/core/collections.mos:212, std/core/numbers.mos:55, :80

```mosaic
export component App {
  Text("a")
  mount {
    var xs = [1]
    xs.insert_all([5], at: 2)
    print("${xs.count}")
  }
}
```

**Happens.** "error[program.panic]: insert_all(at: 2) in a list of 1", at std/core/collections.mos:212 and not at the call. `xs.insert(5, at: 2)` stops with `list.index` at the call. `int.parse("5", base: 1)` and `5.text(base: 1)` stop with `program.panic` at std/core/numbers.mos:55 and :80, and the chapter doesn't say that they stop.

**Should.** `list.index` at the call for `insert_all`, and a sentence for the base.

**Correction.** The report of a `panic` in the library shows the place of the call in the program first (about 10 lines in mosaic_interp; it helps every function of the library). `insert_all` calls `insert` for a position outside, so that the code is the same (2 lines). Table: "another base stops the program".

### 4.48 04-types.typ, Calls of number types: "`px(e)`, `fr(e)` and `deg(e)` make a dimension of a value that fits `float`"

`spec`. crates/mosaic_check/src/body/type_call.rs:205-211

```mosaic
func a(n: uint32) -> px = px(n)
```

**Happens.** `no problems in f2, 1 file`

**Should.** A `uint32` doesn't fit `float` by itself; only `float(e)` "also takes a `uint32`". The specification is wrong: nothing gets lost, so the code does what is better.

**Correction.** Specification: "… of a value that fits `float`, or of a `uint32`."

### 4.50 language.md:101 (operations of a dimension: "`min`, `max`, `abs`, `clamp`") and 04-types.typ:216

`std`. std/core/numbers.mos:262-264 (`abs` only in `extend px`)

```mosaic
func a(x: Duration) -> Duration = x.abs()
```

**Happens.** "error[type.unknown_member]: `Duration` has no member `abs`", and the proposal `(x / 1ms).abs()` is a `float`. `deg`, `fr` and `ByteSize` lack it too; only `px` has it. (That `Duration`, `deg` and `Ratio` have no `clamp` is known, apps.md 8.)

**Should.** Accepted. The library is wrong.

**Correction.** `abs` for `fr`, `deg`, `Duration` and `ByteSize`, and for `Ratio` one that gives a `Ratio`. About 3 lines each.

### 4.51 04-types.typ:195-206, table of operations on dimensions: "Every other combination is an error"

`spec`. spec/src/chapters/04-types.typ:205; crates/mosaic_check/src/body/ops.rs:648-656 does it

```mosaic
func a(r: Ratio, f: float) -> bool = r < f
func b(r: Ratio) -> bool = r == 0.5
```

**Happens.** `no problems in f4, 1 file`

**Should.** The table has no row for this, so by it these are errors. 05-expressions.typ:295 allows it. The specification is wrong.

**Correction.** A row: `r == n`, `r < n`, … | `bool` | the comparison of the numbers.

### 4.52 04-types.typ:630: "a second one for the same type is the error `trait.overlap` in either case"

`spec`. spec/src/chapters/04-types.typ:630

```mosaic
extend int: Comparable { func compare(other: int) -> Order = .equal }
```

**Happens.** "error[trait.foreign]: neither `int` nor `Comparable` is declared in this package, …". For `(int, int)` it is `extend.type`.

**Should.** The specification names the wrong error. The code follows "Who may" (:604).

**Correction.** "That can't be observed: a second one is an error in either case, in a program `trait.foreign`."

### 4.55 04-types.typ:620-625 and `generic.bound` at :510 (types that are nested more than 60 deep)

`mosaic_check`. crates/mosaic_check/src/traits.rs:10 (`DEEP`), :19-21, :97-100

```mosaic
type Ten<T> = List<List<List<List<List<List<List<List<List<List<T>>>>>>>>>>
type Sixty = Ten<Ten<Ten<Ten<Ten<Ten<() -> int>>>>>>

func f(a: List<Sixty>) -> bool = a == a

export component App {
  Text("${f([])}")
}
```

**Happens.** check: no problems. tree: `Text "true"`: functions are compared. With one list less it is rightly `type.not_equatable` (b/p2.mos). In the same way `json.encode` of a function 61 optionals deep is accepted and stops (a/f39.mos), and a trait that a type doesn't have counts as there behind 61 refinement types (a/f40.mos: "error: `int` doesn't implement `Tr`.").

**Should.** The error at every depth. When the search gives up, the answer has to be no. The code is wrong, though no usual program gets there.

**Correction.** With the stored answers of the finding on time, `DEEP` can go away for types that end. Otherwise report a limit instead of saying yes. About 10 lines.

### 4.56 04-types.typ:686, limit "Arrays and objects inside each other in JSON", 1000

`mosaic_interp`. crates/mosaic_interp/src/json/tape.rs:181-188 (an empty array or object ends before it is counted)

```mosaic
func nested(n: int) -> string = "[".repeated(n) + "]".repeated(n)
func read(n: int) -> bool = json.decode<json.Json>(nested(n)) is .ok(_)

export component App {
  Text("${read(1000)} ${read(1001)} ${read(1002)}")
}
```

**Happens.** `Text "true true false"`: 1001 are read. `json.encode` of that value then stops the program with `program.too_deep` (b/j3b.mos).

**Should.** `true false false`. The code is wrong.

**Correction.** Compare with `DEEPEST` also for an array or object that ends at once. About 3 lines.

### 4.58 04-types.typ:283, `language.by`: "`by` stands after something else than a string in quotes", and languages.md:279 "directly after a text in quotes"

`mosaic_check`. crates/mosaic_check/src/language/by.rs:37-48 (`is_written` takes every `Concat`, and `a + b` is one as well as `"$a b"`)

```mosaic
func f(name: string, on: bool) -> string = (name + " is here").by(on)

export component App {
  Text("${f("Ana", true)}")
}
```

**Happens.** check: no problems. tree: `Text "Ana is here"`.

**Should.** `language.by`: nobody can translate a sum of texts. The code is wrong.

**Correction.** Ask the syntax tree whether a string literal stands before the dot. About 5 lines.

### 4.60 05-expressions.typ:106, `map.duplicate_key`: "two literals as keys that are the same key"

`mosaic_check`. crates/mosaic_check/src/body/collections.rs:183-222 (:203 `_ => continue`)

```mosaic
export component App {
  let m = [none: 1, none: 2, 5: 3]
  let n = [-1: 1, -1: 2]
  let o = [(1, 2): 1, (1, 2): 2]
  Text("${m.count} ${n.count} ${o.count}")
}
```

**Happens.** check: no problems. tree: `Text "2 1 1"`: one entry of each is lost. Two equal colors get no warning either (b/k9.mos).

**Should.** The warning for these too. The code is wrong. (That the search was slow is corrected on the shared branch.)

**Correction.** Take a text also for `none`, `-` before a number, colors, and tuples of such keys. About 10 lines.

### 4.64 std/core/collections.mos:241-248, the documentation of `index_of_min`: "Stops when the list is empty" (found on the way)

`std`. std/core/collections.mos:241-248

```mosaic
component App {
  let none_at_all: List<int> = []
  Text("${none_at_all.index_of_min()}")
}
```

**Happens.** check: no problems. tree: `Text "0"`, a position that the list doesn't have.

**Should.** The program stops, as `min()` and `max()` beside it do. The code is wrong.

**Correction.** `if is_empty { panic("index_of_min() of an empty list") }`. 1 line.

### 4.67 04-types.typ:724: "`&&`, `||`, `!`, comparisons, `==` on `bool` … have their meaning"

`spec`. spec/src/chapters/04-types.typ:724; crates/mosaic_check/src/body/terms.rs:354 (`pattern`)

```mosaic
type A = string where self == "a"
type NotA = string where self != "a"
enum Way { case up  case down }
type Up = Way where self == .up
func f(s: string) -> A { if "a" == s { return s }; return "a" }
func g(s: string) -> NotA = if s == "b" { s } else { "b" }
func h(d: Way) -> Up = if d == .up { d } else { .up }
func i(d: Way) -> Up = if d is .up { d } else { .up }
```

**Happens.** `refine.unproved` for `f`, `g` and `i`. `h` is accepted: only the very same expression counts.

**Should.** By the text all four follow. For texts and enums the solver knows no equality. `f` and `i` are small to add and useful. For the rest the text has to say less.

**Correction.** "… comparisons of numbers, `==` on `bool` …", and "`a == b` of any other type is an unknown `bool`, the same as `b == a`; `x is .up` is the same as `x == .up`". About 10 lines for the last two.

### 4.68 04-types.typ:709-716: "The facts at a place are these" and "so all implementations accept the same programs"

`spec`. spec/src/chapters/04-types.typ:709-716

```mosaic
type Small = int where self < 10
func a(x: int) -> Small = match x { case 10..2147483647 => 1  case _ => x }
func take(x: Small) -> bool = x < 5
test "facts" {
  let n = 3 * 3
  expect n < 10
  expect take(n) == false
  expect forall x in [1, 20] where x < 10 { take(x) }
}
```

**Happens.** `no problems in s16, 1 file`

**Should.** The checker is right and knows more than the list: that an earlier arm didn't fit, what `expect` has tested, the condition of `forall … where`, and that the value is there after `let … else`. Whoever follows the list refuses this program.

**Correction.** Four more points: "In an arm of a `match`: that the arms before it without a guard didn't fit", "After `expect c`: `c`", "In a `forall x in xs where c`: `c`", "After `let p = e else { … }`: that `e` fits `p`".

### 4.69 04-types.typ:713 ("For a name whose type is a refinement type: its condition") and :722 ("proved if it follows from the facts")

`spec`. crates/mosaic_check/src/refine/question.rs:120 (`is_possible`), spec/src/chapters/04-types.typ:722

```mosaic
type Percent = int where self >= 0 && self <= 100
type Never = int where false
func f(x: Never) -> Percent = 500
```

**Happens.** "error[refine.unproved]: `500` isn't a `Percent`, which is only for `self >= 0 && self <= 100`"

**Should.** By the text it is proved, because everything follows from `false`. The checker does what is better.

**Correction.** "A refinement type without values gives no facts, and a constant is only proved by its own value."

### 4.70 04-types.typ:102-126, Numbers: integer literals and the two zeros

`spec`. crates/mosaic_check/src/body/expr.rs:684, spec/src/chapters/04-types.typ:112

```mosaic
const d: float = -0
const e: float = -0.0
const f: float = 0
component App { Text("${1.0 / d} ${1.0 / e} ${1.0 / f}") }
```

**Happens.** `Text "-Infinity -Infinity Infinity"`: `-0` is the negative zero where a `float` is expected.

**Should.** The specification doesn't say it, and as an integer `-0` is 0, whose `float` is `0.0`. What the code does is what JavaScript and C do for `-0.0`, and it is fine.

**Correction.** "`-0` is `-0.0` where a `float` or a `float32` is expected."

### 4.72 04-types.typ:688: "An error gives the first problem in the order of the text. `path` leads there"

`spec`. spec/src/chapters/04-types.typ:688

```mosaic
struct Lim { p: int }
func f(s: string) -> string = match json.decode<List<Lim>>(s) { case .ok(l) => "ok"  case .error(e) => "path '${e.path}': ${e.message}" }
component App { Column { Text(f("[{\"p\":\"x\"}, 1]")); Text(f("[{\"p\":\"x\"}, x]")) } }
```

**Happens.** `path '0.p': expected a number but found a text`, and for the second text `path '': unexpected 'x' in line 1, column 13`, though the wrong text at `0.p` comes first there too.

**Should.** The code is reasonable: whether it is JSON at all comes first. The specification has to say it.

**Correction.** "If the text isn't JSON, that is the problem that is given, with an empty `path`."

### 4.73 language.md:156-157: "`Comparable` is automatic for numbers, dimensions, strings, chars and tuples" against 04-types.typ:625, which has `bool` too

`docs`. docs/design/language.md:156-157

```mosaic
func f(a: bool, b: bool) -> bool = a > b
func g(xs: List<bool>) -> List<bool> = xs.sorted()

export component App {
  Text("${f(true, false)} ${g([true, false])[0]}")
}
```

**Happens.** check: no problems. tree: `Text "true false"`.

**Should.** language.md has forgotten `bool`. The chapter ("`false` is less than `true`"), the library and the checker agree, and sorting by a `bool` is useful.

**Correction.** "… numbers, dimensions, strings, chars, `bool` and tuples".

### 4.74 04-types.typ:571 "If they are the same after replacing refinement types by their bases" and :527-529 (notes and unifying)

`spec`. spec/src/chapters/04-types.typ:571, :527-529; crates/mosaic_check/src/body/expr.rs:518 (`join_two`)

```mosaic
type Percent = int where self >= 0 && self <= 100

func f(p: Percent, n: int) -> int {
  let xs = [(p, 1), (n, 2)]
  return xs.count
}

export component App {
  Text("${f(1, 2)}")
}
```

**Happens.** "error[type.no_join]: this is a `(int, int)`, and the values before it are a `(Percent, int)`". And `first_or<T>(y: T, o: T?)` with an `int8` and an `int?` is accepted with `T` = `int` (b/h27b.mos), which the steps don't say.

**Should.** The checker is right in both. The text can be read otherwise: after replacing all of them, both are `(int, int)`.

**Correction.** Step 4 of Join: "… after replacing each type that is itself a refinement type by its base; what stands inside of a type stays". Step 3 of Infer a call: "An unknown that has notes and gets a type by unifying has that type, and the noted arguments are checked against it."

### 4.75 05-expressions.typ, example `share`: `n / all * 1.5 // error type.operator` (found on the way); spec/README.md:34 (`mosaic-part` isn't checked)

`spec`. spec/src/chapters/05-expressions.typ (the block with `func share`), crates/mosaic_check/tests/spec.rs:52

```mosaic
func share(n: int, all: int) -> float = n / all * 1.5
```

**Happens.** "error[type.whole_division]: `n / all` has no fraction: between `int`s, 2 / 3 is 0". The example says `type.operator`. crates/mosaic_check/tests/spec.rs reads only blocks marked `mosaic`.

**Should.** The specification is out of date, and nobody notices, because blocks marked `mosaic-part` are never run.

**Correction.** Write `// error type.whole_division`. In spec.rs, also check blocks marked `mosaic-part` that have a line with `// error code`: that this line has this code, and nothing about the others. About 10 lines.

### 4.76 04-types.typ, `type.conversion`: the message

`mosaic_check`. crates/mosaic_check/src/body/type_call.rs:331-337

```mosaic
func a(n: int64) -> px = px(n)
func b(w: px) -> px = px(w)
```

**Happens.** "an `int64` isn't a number, so it can't become a `px`" and "a `px` isn't a number, so it can't become a `px`".

**Should.** For an `int64`: "digits can get lost" with `px(n.to_float())`. For a `px`: it is one already, with the fix to remove the call. (ports.md 14 has the same for `float` to `float32`.)

**Correction.** Two arms before the last one. About 10 lines.

### 4.77 04-types.typ, `int.overflow`: the message

`mosaic_ir`. crates/mosaic_ir/src/const_intrinsics/arithmetic.rs:22

```mosaic
func a(n: uint8) -> uint8 = n - 1
component App { Text("${a(0)}") }
```

**Happens.** "error[int.overflow]: the result is too large for its type", for 0 - 1.

**Should.** Something true: "the result doesn't fit its type".

**Correction.** 1 line: "the result is outside of what its type can hold". Better with the type and its range, about 10 lines.

### 4.78 04-types.typ:754, `type.alias_cycle`: a second, untrue error

`mosaic_check`. crates/mosaic_check/src/types.rs:248-268 (`alias`: while it is open, it is stored without its parameters), :183-186 (`wrong_args`)

```mosaic
type Al<T> = List<Al<T>>
```

**Happens.** "error[type.alias_cycle]: `Al` stands for itself" and then "error[type.arguments]: `Al` has no type parameters" with the proposal to remove them.

**Should.** Only the first.

**Correction.** Say nothing about the arguments of an alias that is an error. About 3 lines.

### 4.80 04-types.typ:762-767, Convert: the message for an `int?` where a `float?` is expected

`mosaic_check`. crates/mosaic_check/src/body/mismatch.rs:26-40, :212-219 (`optional_mismatch`)

```mosaic
func a(x: int?) -> float? = x
```

**Happens.** "error[type.optional]: this is an `int?`, which can be `none`, and a `float?` is expected" with "`??` gives another value in that case".

**Should.** `type.mismatch`: a `float?` can be `none` as well, so that isn't the problem, and `??` doesn't help. The fix is `x.map(n => float(n))`.

**Correction.** Take this way only if the wanted type isn't an optional itself. Otherwise "what is inside has another type" with the fix. About 8 lines.

### 4.81 04-types.typ:696 (conditions use functions of the library): the message for `clamp(self, 0, 5)`

`mosaic_check`. crates/mosaic_check/src/body/hidden.rs:80-90

```mosaic
type A = int where clamp(self, 0, 5) == self
const a: A = 3
```

**Happens.** "error[call.arguments]: `clamp` takes 2 arguments, and is given 3" with "here, `clamp` is the function of `int`, which hides the function that every module knows, so it needs another name".

**Should.** Nobody can rename either of the two. Say `self.clamp(0, 5)`.

**Correction.** If both belong to the library, propose the call on the value in place of another name. About 8 lines.

### 4.83 04-types.typ:604, Who may: the note of `type.not_describable`

`mosaic_check`. crates/mosaic_check/src/bounds.rs:36-40

```mosaic
func f() -> Result<int, string> = .ok(5)

export component App {
  Text("${f()}")
}
```

**Happens.** "a `Result<int, string>` has no text" with "`extend Result<int, string>: Describable { … }` gives it". Whoever writes that gets `trait.foreign` (b/g17b.mos).

**Should.** That note only for types of this package. For a `Result`: `match` it, or `f() ?? 0`.

**Correction.** Ask `package_of(ty)` first, and give an own note for `Result`. About 6 lines.

### 4.84 05-expressions.typ, `a?.m`: the fix for a `string??`

`mosaic_check`. crates/mosaic_check/src/members.rs:420-466 (:456)

```mosaic
func f(x: string??) -> int? = x?.count

export component App {
  Text("a")
}
```

**Happens.** "maybe: use `?.count`" gives `x??.count`, which is read as `x ?? .count` and is two new errors.

**Should.** `(x ?? none)?.count`, or no fix.

**Correction.** If a `?` stands before the dot already, write the form with `??`. About 5 lines.

### 4.86 04-types.typ:703: the note proposes a `clamp` that doesn't exist

`mosaic_check`. crates/mosaic_check/src/body/type_call.rs:73-81

```mosaic
type Small = List<int> where self.count < 3
func f() -> Small = Small(1, 2)

export component App {
  Text("a")
}
```

**Happens.** "`Small.from(…)` gives `none` then, and `Small.clamp(…)` the nearest value that is". `Small` has no `clamp`.

**Should.** Name `clamp` only where the type has one. For a value that can be proved, say that `[1, 2]` alone is enough.

**Correction.** Ask whether the condition is a range, as the message for `Odd.clamp` does. About 4 lines.

### 4.87 04-types.typ, Generic types: the fix of `name.reserved` for a type parameter

`mosaic_check`. crates/mosaic_check/src/collect.rs:437 (`{}_value` for every kind of name)

```mosaic
struct Box<float4> { item: float4 }

export component App {
  Text("a")
}
```

**Happens.** The proposal is `struct Box<float4_value> { item: float4_value }`. Names of types begin with an upper-case letter, so the next error is `naming.case`.

**Should.** `Float4`.

**Correction.** For a type or a type parameter, write the name with an upper-case letter. About 5 lines.

### 4.89 05-expressions.typ, Maps: "`[:]` is the empty map": the message for `[]`, `List<int>()` and `Map<string, int>()`

`mosaic_check`. crates/mosaic_check/src/body/collections.rs:49, crates/mosaic_check/src/body/type_call.rs:109-116

```mosaic
func f() -> Map<string, int> {
  let m: Map<string, int> = []
  return m
}

export component App {
  Text("${f().count}")
}
```

**Happens.** "this is an empty list, and a `Map<string, int>` is expected" without a fix. `List<int>()` gets "a list is written `[a, b]`", which doesn't say how an empty one is written (b/n7.mos).

**Should.** The fixes `[:]` and `[]`.

**Correction.** A certain fix at both places. About 8 lines.

### 4.91 04-types.typ, Enums: "`steps.map(Step.payment)` is an error, and `steps.map(s => .payment(s))` is right": the message

`mosaic_check`. crates/mosaic_check/src/body/target.rs:226-247

```mosaic
enum E { case one(int)  case two }
func f() -> List<E> = [1].map(E.one)

export component App {
  Text("${f().count}")
}
```

**Happens.** "error[name.not_a_value]: the case `one` of `E` has a payload, so it needs one here", "it takes `int`".

**Should.** Where a function is expected, the fix `x => .one(x)`, which the chapter shows itself.

**Correction.** If the wanted type is a function type, add the fix with as many names as the case has parts. About 10 lines.

### 4.92 04-types.typ:602 (a trait stands only after `:`): the message for `a: impl A`

`mosaic_syntax`. crates/mosaic_syntax/src/parser/recover.rs:739 (`syntax.missing_comma`), crates/mosaic_syntax/src/parser/foreign/func.rs:326

```mosaic
trait A { func one() -> int }
extend int: A { func one() -> int = 1 }
func f(a: impl A) -> int = a.one()

export component App {
  Text("${f(1)}")
}
```

**Happens.** "a comma is missing before `A`" with `a: impl, A`, and "this parameter needs a name: `a: A`" with `a: impl a: A`.

**Should.** One error with the fix `func f<T: A>(a: T)`. `impl`, `some`, `any` and `dyn` are how Rust and Swift write it.

**Correction.** In a type, one of these four words followed by a name is this mistake: report it once and read the name as the type. About 20 lines.

### 4.93 04-types.typ:216, Dimensions (`length / 1min`): the message for `n * ms`

`mosaic_check`. crates/mosaic_check/src/body/meant.rs:30

```mosaic
func f(n: int) -> Duration = n * ms

export component App {
  Text("${f(5)}")
}
```

**Happens.** "error[name.unknown]: there is no name `ms` here", without help.

**Should.** The fix `n * 1ms`, for every unit.

**Correction.** If the unknown name is a unit and stands beside `*` or `/`, propose it with a 1. About 8 lines.

### 4.94 05-expressions.typ, `a?.m`: the message for a part of an optional tuple

`mosaic_check`. crates/mosaic_check/src/body/members.rs:513-526 (`tuple_part`)

```mosaic
func f(t: (int, int)?) -> int = t.1

export component App {
  Text("a")
}
```

**Happens.** "`.1` is a part of a tuple, and this is a `(int, int)?`", without help.

**Should.** The same as for a field of an optional struct: "can be `none`", with `?.1`, `??` and `if let`.

**Correction.** Look below the `?` before this message and use the one from members.rs:420-466. About 6 lines.

### 4.95 04-types.typ, Infer a call: a name from inside of the compiler in a message

`mosaic_check`. crates/mosaic_check/src/body/lambda.rs:206

```mosaic
const a = Set.from(x => 1)
```

**Happens.** "error[type.mismatch]: this is a function, and a `List<?0>` is expected"

**Should.** "… and a `List<T>` is expected", as the signature has it.

**Correction.** Show the type of the parameter as it is declared if an unknown is left in it. About 3 lines.

## Refuted

So that nobody looks for them again:

- B49, 08-components `bind.type`: the proposal `bind min(x, 4)` for `Step(value: bind x)`: Known: docs/work/local/hunt.md, with the open program bind_type.mos. On the shared branch (c5450fdd) that program has moved out of crates/mosaic_fuzz/corpus/open.
- B71, 04-types.typ:657: "The keys of maps are values and stay as they are" (keys that are cases of an enum are written with `names`): Decided and corrected in the text: 01f050c0, and the chapter on the shared branch says "except the cases of an enum, which are names there too".
- B46, the message of `refine.unproved`: "it is 2 when `d` is 0" for `d / 2.0`: Corrected on the shared branch: crates/mosaic_check/src/refine/example.rs (fb4efa76) computes the value for the example and leaves the example out if none fits. I read this and didn't run it. The other case, B47 with a condition that calls a function, isn't reached by it and is confirmed.
- B62, second half: a map literal with 70,000 keys takes 7.5 s to check: Corrected on the shared branch: `duplicate_keys` uses a hash map in place of a list. That some keys get no warning stays and is confirmed.
- A49 as reported: an own `computed cases` on the values of an enum without payloads is accepted: Another sentence allows it: "Each group has names of its own; within a group, a type has each name once". `Way.cases` belongs to the type and `way.cases` to a value. Only lines 465 and 494 say it badly, which is confirmed together with `from` and `clamp`.
- A62 and B70, the part about two keys with the same value, such as "7" and "07", and about the same entry twice in an object for an enum: The chapter says both: "Of several entries with the same key only the last one counts" and "The keys of a map are the same if the values read from them are". It is built like that (mine/j4.mos: the last one counts in both). Only entries with different names, longer arrays, the form of a key and 1e400 are open.
- B76, the part that no error exists for a mutating function of a trait on a refinement type: Known: corrections-2.md 83 has `generic.missing` for it. What isn't known is that only running or building shows it and `check` says nothing. That is confirmed with the finding on `Self`.

## Sentences that hold, but that no test would notice if they broke

- (Searched with grep in the tests, not proved with changed code.) The most important one: in the interpreter's tests, evaluate the condition at every conversion into a refinement type (`Conversion::Refine`) and fail if it doesn't hold. And let the fuzzer (crates/mosaic_fuzz/src/make/named.rs:110, which makes only values that are easy to prove) put `if`, loops, mutating functions, `defer` and effects around such returns. That finds the first nine findings by itself.
- crates/mosaic_check/tests/cases/refine.txt, refused cases for facts that end: a mutating function (`if xs.count > 0 { let _ = xs.pop(); return xs.count }` as a `Pos`), the start of a loop, a state after a call with effects, after `await`, after `spawn`, after an event, and the same for a property. Only a plain assignment is there today.
- refine.txt, accepted cases that nothing covers: `let x = n; if n < 10 { return x }`, `for (i, x) in xs.enumerated() { if xs.count <= 10 { return i } }`, `match n { case 1..9 => n  case _ if n > 20 => n  case _ => 1 }`. Refused: `case 0..9 => n` as a `Pos`.
- The order of checking against the order of evaluation: a table of expressions with two holes, where the first changes a state or a list and the second needs a proof about it. All must be refused. The breaker's order.py to order5.py have 138 such places.
- "The same unknown" with programs and not only with terms: `if g(n) > 0 { return g(n) }` is accepted; functions with one name in two modules, on two types, with other type arguments or other labels are refused.
- The parts of a refined value: `struct Both { start: int, end: int }`, `type Ordered = Both where self.start <= self.end`, and `r.end - r.start` as a value that is at least 0.
- `clamp` of a refinement type: NaN with one end and with both, a type without values, an end outside of the base, `char` at the gap from U+D800 to U+DFFF. Today only an `int` with two ends is tested (refine.txt:24, behavior.txt:195).
- An own `Describable` of a refinement type: `extend Pos: Describable { func describe() -> string = "positive" }`, and `"$a $b"` for `a: Pos` and `let b: int = a` is `positive 5`.
- `json.decode` with refinement types in the interpreter's own tests (now only compared with C): `List<Percent>` from `[1, 101]` is an error with the path `1`; a condition that stops is an error and doesn't stop the program. The same for a foreign function that gives 101 for a `Percent` (crates/mosaic_interp/src/foreign.rs:302-311).
- `tree --props '{"n": 101}'` for a property of the type `Percent` is refused.
- A `Slider` that is bound to a state of a refinement type and moved to its end with the key End.
- `decode` of a string with an unpaired surrogate is an error (crates/mosaic_interp/src/json/tape.rs:104 has no test), and 1000 against 1001 empty arrays inside each other.
- Integer and float literals for a `float32`: `const x: float32 = 16777217` is 16777216, and `1.00000005960464477539` and its neighbours against a table of bits, because rounding twice differs from rounding once there.
- The order of sets: `1.0 / Set.from([-0.0, 0.0]).to_list()[0]` is `-Infinity` (the first of two equal keys stays), and an item that is taken out and put in again stands at the end.
- NaN in generic functions: `less(1.0, nan)` is true while `1.0 < nan` is false; `max(0.0, nan)` is NaN; `clamp(nan, 0.0, 1.0)` is 1, as chapter 5 says.
- The order of the sum in `dot`: `float3(1e16, 1, -1e16).dot(float3(1, 1, 1)) == 0`.
- `ByteSize`: `%`, unary `-`, a quotient of two sizes, the stops outside of `int64`, a text above 2^53, and rounding: `5b / 2`, `-5b / 2`, `1b * 0.4`, `3b * 0.5`, `-3b * 0.5`, `7b / 3` are `3b -3b 0b 2b -2b 2b`. The fuzzer has no `ByteSize`.
- `floored()` of NaN, both infinities and `-0.0` (only 2.25 is tested, tests/library/numbers.mos:49).
- All pairs of dimensions and numbers with all operators, made from the table of the chapter (1008 combinations in the reader's script).
- A table of a few hundred colors as bits from an independent port of the formulas, in place of comparisons with a tolerance.
- An alias as a constructor, in a pattern and in an `extend`, one with its own order of type parameters, and an alias of `Set<T>` in a signature. types.txt:389-394 only declares some.
- The limits: 40 generic types inside each other work and 41 are an error of `check` with a place; `==` on a function that stands 61 types deep is refused.
- Two added functions with the same number of arguments and different labels: a call without a label is an error, a call with one takes the right one, and a file that nobody imports changes nothing. members.txt has only functions with different numbers of arguments.
- Overlapping `extend`s: the stack overflow (`Q<A, B, B, A, A>` with `Q<List<C>, List<D>, C, D, List<D>>`), `P<A, A>` with `P<C, List<C>>`, and `List<T>: Mark<T>` with `List<int>: Mark<string>`. traits.txt has two simple cases.
- A model of "Infer a call", "Join" and "Convert" in spec/model that makes random calls and compares the types, as layout.py and turns.py do it for their chapters. The breaker's infer.py and convert.py and the reader's model found eleven of the findings on inference.
- One line each in crates/mosaic_interp/tests/library: `chunked(0)` stops, `"abc".has("", at: 4)` is false, `index_of_min()` of an empty list stops, `insert_all` behind the end stops with `list.index`.
- Equality of `image.url`: `image.url(a) == image.url(a)`, also as items of a set and as a part of a key. Only `pixels` is tested.
- Every certain fix: a test that applies it and checks that the program then has no error at this place. And every row of the tables in crates/mosaic_check/src/suggest: that some type shows it.
- Words of other languages as declared names (`switch`, `null`, `foreach`, `raise`, `throw`, `guard`, `elif`, `try`, `not`): declared as a parameter, a variable, a function and a case, and used without an error.
