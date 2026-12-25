# Chapters 7 and 8, declarations and components: where the program does something else

Two readers compared chapters 7 and 8 of the specification with the checker and the interpreter, one of them sentence by sentence, the other one with programs that try to break it. A third one tried to refute each finding, joined those that say the same, and refuted 6. **What stands here is what was left: 85 findings.** The programs ran with `dde63942`. On 25 December 2026 all 343 programs of the third reader ran once more with `de9f80a0`, the shared branch of 13:27 UTC, through `check`, `tree`, `test` and `fix`, as each one needs it: every finding here behaves as it did with `dde63942`. 7-8.38 is left out, because it is 5-6.1 in [`chapter-5-6.md`](chapter-5-6.md): the certain fix behind a `$` writes `$self.space`.

*Serious* means that a program is accepted and computes something wrong, that the compiler or `mosaic test` dies, or that a right program is broken by its own fix. 7-8.2 and 7-8.11 count as serious too: they are right programs of a common kind that don't run. No correction was tried, so how many lines one takes is an estimate.

Under each heading stand the crate and the place in the code, the sentences of the specification, a program, what happens, what should happen, and a correction. Names such as `c/s6b.mos` are programs in [`chapter-7-8-programs.txt`](chapter-7-8-programs.txt). Line numbers are those of `de9f80a0`. Numbers such as 4.23, 5-6.56 and 2-3.9 are findings in the files of those chapters. Files such as `15-async.typ` are in `spec/src/chapters`, `language.md`, `additions.md` and `languages.md` in `docs/design`, and `services.txt` and the other cases in `crates/mosaic_check/tests/cases`.

| | Serious | Normal | Small |
| --- | --- | --- | --- |
| `mosaic_check` | 15 | 16 | 21 |
| `spec` | 0 | 3 | 20 |
| `mosaic_syntax` | 0 | 1 | 3 |
| `mosaic_locale` | 0 | 0 | 2 |
| `mosaic_interp` | 1 | 0 | 0 |
| `mosaic_cli` | 1 | 0 | 0 |
| `mosaic_ir` | 0 | 1 | 0 |
| `mosaic_package` | 0 | 0 | 1 |

A finding counts once, where most of its correction belongs. 8 of those in `mosaic_check` also need a sentence in the specification: 7-8.3, 7-8.9, 7-8.15, 7-8.17, 7-8.33, 7-8.37, 7-8.43, 7-8.51.

Files with three findings or more that need other code, so that whoever changes one of them can take the others along:

| File | Findings |
| --- | --- |
| `crates/mosaic_check/src/body/names.rs` | 7-8.5, 7-8.6, 7-8.15, 7-8.33, 7-8.39, 7-8.41, 7-8.62, 7-8.78, 7-8.85 |
| `crates/mosaic_check/src/collect.rs` | 7-8.29, 7-8.51, 7-8.79, 7-8.80 |
| `crates/mosaic_check/src/comps/services.rs` | 7-8.16, 7-8.21, 7-8.22, 7-8.35 |
| `crates/mosaic_check/src/body/instance.rs` | 7-8.5, 7-8.39, 7-8.53 |
| `crates/mosaic_check/src/body/view/mod.rs` | 7-8.3, 7-8.24, 7-8.25 |
| `crates/mosaic_check/src/comps/signature.rs` | 7-8.27, 7-8.54, 7-8.59 |
| `crates/mosaic_check/src/services/mod.rs` | 7-8.19, 7-8.20, 7-8.23 |

## Serious

### 7-8.1 A function of a component that shows views and calls itself ends the compiler with a stack overflow

`mosaic_check`. crates/mosaic_check/src/comps/rules/labels.rs:166 (`Names::comp`), :272 (`shown`), :296 (`block`)

08-components.typ:33, “The root statement is … a call of a function that returns a `View`”, and 06-statements.typ:268, “Functions can call each other in any order, and themselves.”

```mosaic
component Branch {
  func rest(n: int) -> View { if n > 0 { rest(n - 1) } }
  Column { rest(1) }
}

component App { Branch() }
```

**Happens.** The compiler dies: `thread '<unknown>' has overflowed its stack`, `fatal runtime error: stack overflow, aborting` (signal 6). `mosaic tree` too. A tree of nodes whose function shows its children does it as well (c/p1-1b.mos), and so do two functions that show each other (c/p1-1g.mos). Another component has to show this one. With a `label` at its call nothing happens (c/p1-1i.mos).

**Should.** The code is wrong. The program is right and shows nothing, because `rest(0)` is empty.

**Correction.** `comp` notes which component it is reading, and `block` doesn't. Note the pair of component and block too, and let a block in itself add nothing, as `comp` does for a component in itself. About 8 lines. Case: `components.txt`, “recursion”. docs/work/local/look-syntax.md names another mistake in this file (`Name::add` doubles the time with each level). It is a different one.

### 7-8.2 A translation whose form depends on a `float` stops the program, and `check` finds nothing

`mosaic_check`. crates/mosaic_check/src/checker.rs:377 (`run`, the last `used_code()`), crates/mosaic_check/src/language/numbers.rs:281 (`call`)

07-declarations.typ:244, “A hole has a number if it is an `int`, or an `int` or `float` with `text()` or `compact()`.”

```mosaic
--- src/main.mos
export component App {
  property x: float = 1.0
  Text("${x.text(digits: 0)} stars")
}
--- languages/de.toml
"${x.text(digits: 0)} stars" = { one = "${x.text(digits: 0)} Stern", other = "${x.text(digits: 0)} Sterne" }
--- mosaic.toml
name = "stars"
version = "1.0.0"
```

**Happens.** `check` says `no problems`. In German the program stops at its first text: ``error[program.unsupported]: `float.rounded` has no behavior``. The same with `digits: 0` in fr, da, pl, es, ar and lv, with `digits: 1` and `fixed(2)` in fr, da, es, ar and lv, and with `float.compact()` in every language that was tried except ja (tried: ar, da, de, es, fr, ja, lv, pl). An `int` works in all of them.

**Should.** The code is wrong: `1 Stern`. Only people with such a language see it, so nobody who tests in English finds it.

**Correction.** The rules for forms are made after the last `used_code()`. They call functions of the library that the program may not use itself: `float.abs`, `float.rounded`, `float.floored`, `string.slice`. Note these as used before it if the program has a file for a language. About 10 lines. Test: `crates/mosaic_interp/tests/words.rs`, with a `float` in a text that has forms.

### 7-8.3 The view that a function of a service gives is shown as soon as the service is made, although nothing shows it

`mosaic_check`, `spec`. crates/mosaic_check/src/body/view/mod.rs:207 (`view_value`)

15-async.typ:335, “A service can have … functions. It has no views and no events.”, with 09-views.typ:33, “A pure function that returns `View` can be called as well.”

```mosaic
// p1-3.mos
service names {
  func shown(name: string) -> View = Text(name)
}

component App {
  consume names
  Text("nothing calls it")
}

// p1-4a.mos
component Part {
  Text("part")
  mount { print("a Part is mounted") }
}

service parts {
  state count = 1
  func view() -> View = Part()
}

component App {
  consume parts
  Text("${parts.count}")
}

test "nothing shows a Part" {
  let _ = render App()
  expect false
}
```

**Happens.** What a function of a service gives as a `View` becomes the root of the service and is shown when the service is made. p1-3: `check` has only a warning about the unused `consume`, and `tree` doesn't end (stopped after 20 s). p1-4a: prints `a Part is mounted`, though nothing shows a `Part`. If `Part` consumes the service, the start stops with ``error[service.cycle]: the implementation of `parts` needs itself to be made`` (c/p1-4b.mos).

**Should.** The code is wrong. p1-3 shows its text, and in p1-4a nothing is mounted.

**Correction.** `new_block(comp, Some(block))` makes the first block of the service there, and the block with the number 0 is the root. Give each service an empty root block when it is declared (`new_block(comp, None)`). About 5 lines. Test: `crates/mosaic_interp/tests/library/services.mos`. A sentence for 15-async.typ:335: “A function of a service can give a `View`. What it shows belongs to the place that shows it.”

### 7-8.4 A function that is kept in a state and reads another state leaves old values on the screen

`mosaic_interp`. crates/mosaic_interp/src/plan/reads.rs:76 (`cell`), :124 (`expr`, `ExprKind::Closure`); the rule is written in crates/mosaic_ir/src/effects.rs:10

14-execution.typ:127, “Code depends on the cells that it read when it ran last, directly, in functions that it called, or through computed values.”, with 08-components.typ:240, “Functions are allowed.”

```mosaic
component App {
  state n = 1
  state kept: () -> string = () => "$n"
  Column {
    Button("more", on click => n += 1)
    Text(kept())
  }
}

test "a kept function shows what is there now" {
  let view = render App()
  view.find(.button).click()
  expect view.text == "more\n2"
}
```

**Happens.** `left: "more\n1"`, `right: "more\n2"`. The text doesn't follow `n`, which the kept function reads. The same for a computed value (c/s5c.mos), a `watch` (c/s5d.mos), a child that gets the function (c/s5f.mos), a function of a service (c/s5g.mos), and a filter that a handler has chosen (c/s5h.mos).

**Should.** The code is wrong. A filter or an order that is kept in a state is common, and the screen shows old values without a word.

**Correction.** “Making a closure counts as calling it” covers the code that makes it, but not code that gets it out of a cell. Code that reads a state, property or context whose type can hold a function should count as out of date in every update, which 14-execution.typ:134 allows, and a property or context that gets such a value should count as changed. About 40 lines. The same rule belongs into `effects.rs`, because the generators need it too.

### 7-8.5 A helper in an implementation takes the place of the module's function in the code of the service itself

`mosaic_check`. crates/mosaic_check/src/body/names.rs:215 (`find`), crates/mosaic_check/src/body/instance.rs:251 (`instance_name`)

07-declarations.typ:183 to :189, “The first place that has it decides.”, with 15-async.typ:341, “What it has besides isn't visible to those who use s.”

```mosaic
func helper() -> string = "module"
service s { func hi() -> string = helper() }
service A for s { func helper() -> string = "A" }
component Show { consume s
  Text(s.hi()) }
export component App { Box { provide s = A() { Show() } } }
```

**Happens.** `Show "A"`. The code of the service calls the `helper` of the implementation, which the service doesn't know. Constants go the same way (c/s6c.mos shows `100 99` for `10 9`), and so does a `mount` (c/s6d). If the type is another one, `check` finds nothing and the program stops with `the checker has reported this as wrong` (c/s6b.mos).

**Should.** The code is wrong: `Show "module"`. A name in the text of a service means what it means there. Otherwise a new function in an implementation changes what the service of another module does.

**Correction.** Code that an implementation takes over from the service finds only the members that the service declares. `written` in crates/mosaic_check/src/comps/services.rs:131 (`implementation_for`) knows already which member comes from where. About 25 lines. Case: `services.txt`.

### 7-8.6 In a component or service, a generic function that calls another one mixes up the type parameters, and `mosaic fix` breaks a right program

`mosaic_check`. crates/mosaic_check/src/body/names.rs:458 (`instance_member`)

06-statements.typ:268, “Functions can call each other in any order, and themselves.”, for functions with type parameters in a component or service

```mosaic
// p1-17b.mos
component App {
  func show<A: Describable, B: Describable>(a: A, b: B) -> string = "$a $b"
  func swapped<A: Describable, B: Describable>(a: A, b: B) -> string = show(b, a)
  Text(swapped(1, "s"))
}

// p1-17a.mos
component App {
  func show<T: Describable>(x: T) -> string = "<$x>"
  func both<T: Describable>(x: T) -> string = show(x) + show("s")
  Text(both(1))
}
```

**Happens.** p1-17b is right and gets `` error[type.mismatch]: `show` takes `a` before `b` ``, with the certain fix “put them in this order”. `mosaic fix` turns `show(b, a)` into `show(a, b)`. After that there are no problems, and the text is another one. p1-17a: ``this is a `string`, and a `T` is expected``. The same happens in a service (c/s17b.mos) and with `self.` (c/s17c.mos). Functions of a struct are right (c/s17a.mos, c/s17d.mos).

**Should.** The code is wrong. The type parameters of the function that is called aren't those of the function around the call. Here a right program is changed by its own fix.

**Correction.** `known` is filled with all of `self.env.generics`, which has the type parameters of the function around the call too. Take only those of the component itself. About 3 lines. Case: `generics.txt`.

### 7-8.7 An implementation of a trait with other `needs` is accepted, and its function gives `void` or reads the wrong context

`mosaic_check`. crates/mosaic_check/src/declarations.rs:279 (`same_signature`)

06-statements.typ:301, “An implementation has the same `needs`.”

```mosaic
// p2-1a.mos
context c: string = "c"
trait A { func f() -> string needs { } }
extend int: A { func f() -> string needs { c } = c }
func g<X: A>(x: X) -> string needs { } = x.f()
test "x" { expect g(1) == "c" }

// p2-1b.mos
context c: int = 1
context d: int = 2
trait A { func f() -> int needs { c } }
extend int: A { func f() -> int needs { d } = d }
func g<X: A>(x: X) -> int needs { c } = x.f()
test "x" { expect g(1) == 2 }
```

**Happens.** `check` finds nothing. p2-1a: `left: void`, `right: "c"`, so a function with the result `string` gives `void`. p2-1b: `left: 1`, `right: 2`, so the function reads the context `c` as `d`.

**Should.** The code is wrong. Both `extend`s are `trait.missing_function`, because their `needs` aren't those of the trait.

**Correction.** It only compares whether both have `needs`. Compare the services and contexts in them, whatever their order, and say which one is missing or too much. About 10 lines. Case: `traits.txt`.

### 7-8.8 A function that needs a context counts as unused, and `mosaic fix --all` removes it

`mosaic_check`. crates/mosaic_check/src/functions.rs:88 (`function`), crates/mosaic_check/src/unused.rs:111 (`where_used`)

06-statements.typ:79, `name.unused`: “Nothing uses a name …”

```mosaic
context c: int = 3
func twice() -> int needs { c } = c * 2
export component App { consume c
  Text("${twice()}") }
```

**Happens.** `` warning[name.unused]: nothing in this module uses the function `twice` ``, though `App` calls it and shows 6. `fix --all` removes the function, and then there is ``error[name.unknown]: there is no name `twice` here``.

**Should.** The code is wrong: no warning. A right program is broken by its own fix.

**Correction.** A context in `needs` becomes a hidden parameter, which gets the place of the function's name (`span: ast.name.span`). Whoever looks up what is declared at this place finds the parameter, and nothing uses that. Give it an empty place, or leave it out of the index. 2 to 4 lines. Case: `names.txt`, “unused names”.

### 7-8.9 A component can make a service with a call and keep it: its `mount` never runs, and no change is seen

`mosaic_check`, `spec`. crates/mosaic_check/src/body/call.rs:248 (`call_other`), crates/mosaic_interp/src/runtime/services.rs:147 (`make_service_now`)

19-tests.typ:48, “A function of its own service is called on an instance: `let clock = TestClock()`”. For the rest of a program, chapter 15 only knows `app`, `with` and `provide`

```mosaic
// p2-4a.mos
service store { state n = 1
  mount { n = 2 } }
service Mine for store { }
export component App {
  state s = Mine()
  Text("${s.n}")
}

// p2-4b.mos
service store { state n = 1
  func up() { n += 1 } }
service Mine for store { }
component App {
  state s = Mine()
  state seen = 0
  Column { Button(on click => s.up()) { "${s.n}" }  Text("$seen") }
  watch s.n { seen += 1 }
}
test "x" { let v = render App()
  v.find(.button).click()
  v.find(.button).click()
  expect v.text == "3\n2" }
```

**Happens.** A component can make a service with a call and keep it in a state. `check` finds nothing. The `mount` of the service never runs: p2-4a shows 1 and not 2. What the service changes isn't seen: p2-4b gives `1\n0` and not `3\n2`, so neither the text nor the `watch` follows.

**Should.** The chapters don't allow it outside of tests and don't forbid it. The code should refuse it, because such an instance is no part of the program. `provide` gives a component a service of its own, and that works.

**Correction.** An error in the code of components and services: “a service is made for `provide`, `app` or `with`”, with the note `provide store = Mine() { … }`. Functions of a module can keep it, because tests call them (c/s24b.mos). About 8 lines, case in `services.txt`. A sentence for chapter 15, where services are provided: “The call of a service by itself, as in `let clock = TestClock()`, is for tests and the functions that they call.”

### 7-8.10 A panic of the interpreter in one test ends the command, and nothing is reported about any test

`mosaic_cli`. Cargo.toml:47 (`panic = "abort"` for release), crates/mosaic_interp/src/tools/test_run.rs:313 (`run_one`, where `catch_unwind` then has no effect), crates/mosaic_cli/src/main.rs:126 (`broken`, which says nothing on the threads of tests)

19-tests.typ:31, “A stop of the program fails the test too, with its own code. Tests can't influence each other”

```mosaic
context c: int = 1
trait A { func f() -> int needs { c } }
extend int: A { func f() -> int needs { } = 3 }
func g<X: A>(x: X) -> int needs { c } = x.f()
test "fine" { expect 1 + 1 == 2 }
test "x" { expect g(1) == 3 }
```

**Happens.** The command ends with signal 6 and prints nothing, not even that `fine` has passed. (The panic itself comes from 7-8.7.)

**Should.** The code is wrong. Every panic in the interpreter makes all tests of a package silent, and nobody learns which test it was. The others should be reported, and this one should fail with the words for a mistake of Mosaic.

**Correction.** At least: `broken` speaks on the threads of tests too if the command is built with `cfg!(panic = "abort")`, and names the test. About 5 lines. Better: run the tests again without that one, or build the command with unwinding. docs/work/local/hunt.md knows this for the fuzzer only.

### 7-8.11 The smallest app with a route is accepted and doesn't start

`mosaic_check`. crates/mosaic_check/src/apps/app.rs:122 to :134 (`this_app`), crates/mosaic_check/src/used.rs:104 (`uses_comp`)

20-apps.typ:104, “An app without a `window` has one with `Router()` as its content.”

```mosaic
app Demo { route "/" => Home() }
component Home { Text("a") }
```

**Happens.** `check`: `no problems`. The program doesn't start: `error[program.unsupported]: the checker has reported this as wrong --> std/core/services.mos:233:33`. It works with `window Main { Router() }` (c/s12d.mos) or a component that consumes `router` (c/s12e.mos), but not with a `Link` (c/s12f.mos).

**Should.** The code is wrong. This is the smallest app with a route.

**Correction.** The window that is added there doesn't say that it uses the component of the router, so its code is left out as unused. Call `self.uses_comp(comp)` there; `used_code()` follows. 1 or 2 lines. Test: `crates/mosaic_interp/tests/windows.rs`.

### 7-8.12 A parameter of a template takes the place of the property with its name, also in `self.name`

`mosaic_check`. crates/mosaic_check/src/templates.rs:142 (`declare_template`), :426 (`template_param`)

10-style.typ:162, “In a template for C, `self` and the names of properties are those of C.”, and 08-components.typ:25, “`self.name` always means the member.”

```mosaic
component Tag {
  property says: string = "own"
  property n: int = 1
  Text(says)
}

template Numbered(n: int) for Tag { set says = "parameter $n, property ${self.n}" }

component App { Tag(use Numbered(7), n: 2) }
```

**Happens.** `Tag "parameter 7, property 7"`. The condition `when self.n == 2` doesn't hold either (c/s7b.mos). It takes a parameter with the name of a property, so it is rare, but nothing tells it.

**Should.** The code is wrong: `property 2`.

**Correction.** The parameter takes the place of the property in one map of members. Keep the parameters in a map of their own. `find` (body/names.rs:206) asks `template_param` first anyway. About 6 lines. Case: `templates.txt`, “parameters”.

### 7-8.13 The arguments of a service run in the order of its properties, and not as they are written

`mosaic_check`. crates/mosaic_check/src/body/view/call.rs:790 (`service_arguments`), :414 (`props`)

08-components.typ:95, “Arguments are evaluated in the order in which they are written.”, and 05-expressions.typ:207

```mosaic
service counter {
  state n = 0
  func next() -> int {
    n += 1
    return n
  }
}

service pair {
  property a: int = 0
  property b: int = 0
  func show() -> string = "a $a, b $b"
}

test "arguments run as they are written" {
  let c = counter()
  let made = pair(b: c.next(), a: c.next())
  expect made.show() == "a 2, b 1"
}
```

**Happens.** `left: "a 1, b 2"`, `right: "a 2, b 1"`. The arguments of a service run in the order of its properties. In a call of a component this only shows when two arguments stop the program: the one that is written second does it (c/p1-18b.mos).

**Should.** The code is wrong. Calls of functions do it right.

**Correction.** Evaluate the arguments in the written order into locals, and take the values from there. About 10 lines. Test: `crates/mosaic_interp/tests/library/open_services.mos`.

### 7-8.14 A view gets into a state through a type parameter, and the state then changes by itself

`mosaic_check`. crates/mosaic_check/src/comps/members.rs:127 (`no_view_inside`), :143 (`holds_view`)

08-components.typ:240, “The type of a state can't contain `View`, because a view belongs to the place that shows it.”, and :243, `state.view`

```mosaic
component Keep<T> {
  property x: T
  property show: (T) -> View
  state kept = x
  Column {
    show(kept)
    show(x)
  }
}

component App {
  state k = 0
  Column {
    Button("more", on click => k += 1)
    Keep(x: Text("k is $k"), show: v => v)
  }
}

test "a state keeps its first value" {
  let view = render App()
  view.find(.button).click()
  expect view.text == "more\nk is 0\nk is 1"
}
```

**Happens.** `check` finds nothing. After the click the state shows `k is 1`, though nothing was assigned to it: `left: "more\nk is 1\nk is 1"`. `state kept: T = x` (c/s19a.mos) and `property x: List<T>` (c/s19b.mos) are accepted too.

**Should.** The code is wrong: `state.view` at the call of `Keep`, which puts a view into a state. The declaration by itself is right, because `T` can be something else.

**Correction.** Only the declared type is looked at. Note for each component which of its type parameters stand in the type of a state, and look at the type arguments of each call. About 20 lines. Case: `state.txt`, “states that hold views”.

### 7-8.15 In components, `dark`, `direction`, `window` and `reduced_motion` hide what the module declares or imports

`mosaic_check`, `spec`. crates/mosaic_check/src/body/names.rs:231 to :238 (`find`, in front of the names of the module at :239)

07-declarations.typ:189, :190 and :203, “An inner name may hide an outer one, and a name of the module one of the prelude.”

```mosaic
// p1-20.mos
const dark = 5

func f() -> string = "$dark"

export component App {
  Text("$dark ${f()}")
}

// p1-20b, a package
--- src/main.mos
import way.{direction}
export component App { Text(direction) }
--- src/way.mos
export const direction = "north"
```

**Happens.** p1-20 shows `false 5`: `dark` is the mode in a component and the constant in a function, and nothing tells it. p1-20b is right and gets ``error[type.mismatch]: this is a `TextDirection`, and a `string` is expected``, and `import.unused` with the certain fix “remove the import”. A constant `window` (c/s20a.mos) and a function `direction()` (c/s20e.mos, with the certain fix “remove the parentheses”) go the same way.

**Should.** The code is wrong: `5 5`. The names of the module come before the prelude. As it is, each new word of this kind breaks programs.

**Correction.** Ask for these words after the module's own names and imports, and before the prelude. About 4 lines. Case: `names.txt`. And 07-declarations.typ:190 gets: “*The prelude*, and in components `dark`, `reduced_motion`, `direction` and `window`.”

### 7-8.16 An implementation can change the default of a parameter without a word, and then one function has two defaults

`mosaic_check`. crates/mosaic_check/src/comps/services.rs:331 (`same_signatures`, compares only `has_default`)

15-async.typ:340, “A function must have the same parameters, with names and defaults”

```mosaic
service store {
  func more(by: int = 1) -> int = by
  func twice() -> int = more() * 2
}

service Ten for store {
  func more(by: int = 10) -> int = by
}

component Label {
  consume store
  Text("${store.more()} ${store.twice()}")
}

component App {
  provide store = Ten() { Label() }
}
```

**Happens.** `check` finds nothing, and the program shows `1 20`. For one function, whoever calls the service gets the default 1, and code inside of the implementation gets 10.

**Should.** The code is wrong: `service.signature`, because the defaults differ.

**Correction.** Compare the defaults too: their values if both are constant expressions, otherwise what is written. Say “the default of `by` is 1 in the service”. About 10 lines. Case: `services.txt`, “implementations that don't fit”.

### 7-8.17 An argument such as `disabled` or `width` goes past the component that declares it, to the view inside of it

`mosaic_check`, `spec`. crates/mosaic_check/src/body/view/root.rs:305 (`mark_root`, `usage.outer`), crates/mosaic_check/src/body/view/call.rs:168 (`use_component`)

09-views.typ:197, “If the root view is a call of another component D, the argument goes on as if it stood in that call: D can take it for itself”; language.md:412 says it too, 10-style.typ:191 says something else

```mosaic
component Switchy {
  property disabled: bool = false
  Text(if disabled { "off" } else { "on" })
}
component Whole { Switchy() }
component App { Column { Whole(disabled: true)  Switchy(disabled: true) } }
```

**Happens.** `Whole(disabled: true)` shows `on`, `Switchy(disabled: true)` shows `off`. The argument goes past `Switchy`, which declares `disabled`, to the text in it. A `width` goes the same way: 1px is shown for 100px (c/p1-40a.mos).

**Should.** The code is wrong. It follows 10-style.typ:191, which is wrong as well. Somebody who puts a component of their own around another one should be able to give it the same arguments.

**Correction.** If the root view is a call of a component that declares a property or event with this name, the value from outside becomes its argument. Which component is the root is known while the program is built. About 25 lines. Case: `views.txt`. 10-style.typ:191: “For each call from k_m down to k_1, except those whose component, or one further in, takes p for itself”.

## Normal

### 7-8.18 What a template sets isn't seen by its other lines, and chapter 10 doesn't say so

`spec`. crates/mosaic_check/src/body/view/call.rs:435 (`weaker_values`)

10-style.typ:129, “Its expressions see the parameters, the properties of the component by their names, tokens, and names of the module.”

```mosaic
component Pair {
  property a: int = 1
  property b: int = 0
  Text("$a $b")
}

template Big for Pair {
  set a = 5
  set b = a + 1
}

component App { Pair(use Big) }
```

**Happens.** `Pair "5 2"`. `b` is made from the `a` that the component has without the template, and not from the 5 that the template sets one line before. The code does this on purpose.

**Should.** The specification doesn't say it, and many people will expect 6. The code can stay: otherwise the order of the lines in a template would count.

**Correction.** After this sentence: “The name of a property has the value that it has without this template: that of an argument of the call, otherwise that of a template before it, otherwise the default. What the same template sets doesn't count.”

### 7-8.19 A service that is provided around `children` counts as missing if another slot stands outside of the `provide`

`mosaic_check`. crates/mosaic_check/src/services/mod.rs:205 (`around_slots`), :173 (`usage`)

15-async.typ:368, “So a component can provide a service for the children it is given.”, and :390; additions.md:383 gives the rule for each slot

```mosaic
service store { func get() -> int }
service Memory for store { func get() -> int = 2 }

component Panel {
  property header: View
  property children: View
  Column {
    header
    provide store = Memory() { Column { children } }
  }
}

component Child {
  consume store
  Button("go", on click => print("${store.get()}"))
}

component App { Panel(header: Text("Title")) { Child() } }

test "the child finds the store" { let view = render App(); view.find(.button).click() }
```

**Happens.** A right program is refused: ``error[service.missing]: `Child` needs the service `store`, and nothing provides it``, `give it one: with { store: Memory() }`. The rule takes what is provided around all slots together, and `header` stands outside. A view in a `let` or computed value that is shown inside of a `provide` is refused too (c/s9c.mos, c/s9d.mos and c/s9e.mos, which also have an `effect.not_pure` that is right). If the service has a default implementation, the same programs run and find the right one (c/s9a.mos, c/s9b.mos).

**Should.** The code is wrong.

**Correction.** Find the services around each slot by its property, and follow a view in a `let` or a computed value where it is shown. About 45 lines. Test: beside `slots_see_what_is_provided_around_them` in `services/tests.rs`.

### 7-8.20 A missing service isn't noticed if the view that needs it comes from a function in a state, a constant or a list

`mosaic_check`. crates/mosaic_check/src/services/mod.rs:63 (`instance`, follows only computed values), :155 (`value`)

15-async.typ:390, “the views that a component can show, the slots that it fills, and the `provide`s around them are followed through all branches”; additions.md:384, “Functions that return `View` can escape”

```mosaic
service store { func get() -> int }

component Child {
  consume store
  Button("go", on click => print("${store.get()}"))
}

component App {
  state row: () -> View = () => Child()
  Column { row() }
}

test "nothing provides the store" { let _ = render App() }
```

**Happens.** `check` finds nothing, and the program stops: `` error[program.unsupported]: nothing provides the service `store` ``. Also missed: `[1, 2].map(_ => Child())` (c/s10f.mos), a `const` list of functions that give views, which additions.md:721 recommends (c/s10g.mos), a state with such a list (c/s10h.mos), and a function of a trait (c/s10k.mos).

**Should.** The code is wrong: `service.missing`.

**Correction.** Look at the first values of states, at constants, and at lambdas in both and in the arguments of calls. About 15 lines. Test: `services/tests.rs`.

### 7-8.21 An implementation can put a state in the place of a function, or give a property another type, and the program stops

`mosaic_check`. crates/mosaic_check/src/comps/services.rs:236 (`implements_of`, `_ => *func`), :310 (`same_signatures`)

15-async.typ:340, “A `state` or computed value of the interface must keep its type.”, and :346, `service.signature`: “another type, other parameters or another kind”

```mosaic
// p1-11.mos
service prices {
  func today() -> int = 1
}

service Fixed for prices {
  state today = 5
}

component Label {
  consume prices
  Text("${prices.today()}")
}

component App {
  provide prices = Fixed() { Label() }
}

// p1-12.mos
service list {
  property step: int = 1
  func next() -> int = step + 1
}

service Named for list {
  property step: string = "one"
}

component Label {
  consume list
  Text("${list.next()}")
}

component App {
  provide list = Named() { Label() }
}
```

**Happens.** `check` finds nothing in either. p1-11, a state for a function: ``error[program.unsupported]: `prices.today` has no behavior``. p1-12, a property with another type: `the checker has reported this as wrong`.

**Should.** The code is wrong: `service.signature` for both.

**Correction.** `implements_of` takes the function of the service if the member is something else. Report it there, and compare the types of properties and private values as those of states. About 20 lines. Case: `services.txt`.

### 7-8.22 An implementation can leave a function without a body, and the program stops at the call

`mosaic_check`. crates/mosaic_check/src/comps/services.rs:158 (`implementation_for`)

15-async.typ:339, “It must have every function and value that s leaves open, and can't leave anything open itself.”

```mosaic
service store {
  func get() -> int
  func put(n: int)
}

service Memory for store {
  state kept = 0
  func get() -> int = kept
  func put(n: int)
}

component App {
  consume store
  Button("put", on click => store.put(5))
}

test "a put" {
  let view = render App() with { store: Memory() }
  view.find(.button).click()
}
```

**Happens.** `check` finds nothing. The click stops the program: ``error[program.unsupported]: `Memory.put` has no behavior``.

**Should.** The code is wrong: `service.incomplete`.

**Correction.** A member of the implementation counts as given even if it has no code. Put its name into `missing` if `has_code` says no. About 6 lines. Case: `services.txt`.

### 7-8.23 Services that need each other in a circle through `with` or `app` are found only when the program starts

`mosaic_check`. crates/mosaic_check/src/services/mod.rs:342 (`service_circles`, the only place that calls `circles_among`, :347)

15-async.typ:388, `service.cycle`: “Implementations on the same level, or default implementations, need each other in a circle to be made.”

```mosaic
// p1-14.mos
service a { func n() -> int }
service b { func n() -> int }
service A2 for a { consume b; func n() -> int = b.n() }
service B2 for b { consume a; func n() -> int = a.n() }

component App { consume a; Button("x", on click => print("${a.n()}")) }

test "t" { let _ = render App() with { a: A2(), b: B2() } }

// p2-8.mos
service a { func f() -> int = 1 }
service b { func g() -> int = 1 }
service A for a { consume b
  func f() -> int = b.g() }
service B for b { consume a
  func g() -> int = a.f() }
component Home { consume a
  Text("${a.f()}") }
app Demo { provide a = A()
  provide b = B()
  window Main { Home() } }
```

**Happens.** `check` finds nothing. Both stop at the start: ``error[service.cycle]: the implementation of `a` needs itself to be made, through the services that it uses``. The circle is in `with` in the first and in `app` in the second.

**Should.** The code is wrong: `check` should report `service.cycle`. This app can never start.

**Correction.** Call `circles_among` for the entries of `app` and of each `with` too, together with the default implementations that they don't replace. About 10 lines. Cases: `services.txt`, `apps.txt`.

### 7-8.24 A default of a trait that gives a view passes `check` and can't be run

`mosaic_check`. crates/mosaic_check/src/body/view/mod.rs:244 (`made_comp`), :269 (`make_view`); the message is in crates/mosaic_ir/src/mono/types.rs:58

04-types.typ:600, “A function with a body is a default, for types that don't write their own.”

```mosaic
trait Shown {
  func name() -> string
  func view() -> View = Text(name())
}

extend int: Shown {
  func name() -> string = "number $self"
}

component App {
  Column { 2.view() }
}
```

**Happens.** `check` finds nothing. `tree` ends with status 3 and ``error: `Self` has no meaning outside of a trait.``, without a place.

**Should.** The code is wrong. A default that gives a `View` is a default like others.

**Correction.** The views of the function become a component, which gets the type parameters of the function but not `Self`. Give it one more for `Self`. About 20 lines. Test: `crates/mosaic_interp/tests/library/views.mos`.

### 7-8.25 A function with type parameters that gives a view passes `check` in a component and can't be run

`mosaic_ir`. crates/mosaic_ir/src/mono.rs:769 (`copy_comp`), crates/mosaic_ir/src/mono/types.rs:47, crates/mosaic_check/src/body/view/mod.rs:207 (`view_value`)

09-views.typ:33, “A pure function that returns `View` can be called as well.”

```mosaic
component App {
  func row<T: Describable>(x: T) -> View { Text("$x") }
  Column { row(1) }
}
```

**Happens.** `check` finds nothing. `tree` ends with status 3 and ``error: Nothing says what `T` is here.``, without a place. The same function in the module works (c/s16a.mos, c/s16b.mos).

**Should.** The code is wrong.

**Correction.** In a component, the views of a function are a block, and the component is copied without the type arguments of the function. Copy the block for each set of type arguments, or make a component of its own for it, as for functions of a module. About 40 lines. Until then, an error with a place. docs/work/local/ports.md, number 3, knows the same for functions of services.

### 7-8.26 A template that is imported under another name isn't found

`mosaic_check`. crates/mosaic_check/src/templates.rs:358 (`templates_called`)

07-declarations.typ:103, “`import a.b.{X, y as z}` makes the items … known, `y` under the name `z`”

```mosaic
--- src/looks.mos
export template Quiet for Text { set opacity = 90% }
--- src/main.mos
import looks.{Quiet as Silent}

export component App { Text("a", use Silent) }
```

**Happens.** `` error[template.unknown]: there is no template `Silent` for `Text` ``, with the note `` there is only `Outline` ``.

**Should.** The code is wrong.

**Correction.** It looks for the name that is written at the call. Look for the name under which the template is declared. About 3 lines. Case: `files.txt`, beside “a template of another module”.

### 7-8.27 A `consume` and a state with one name are accepted in one order and refused in the other

`mosaic_check`. crates/mosaic_check/src/comps/signature.rs:449 (`add_member`), :542 (`consume`)

08-components.typ:24, “The members of a component share one set of names.”, :27, `component.duplicate_member`, and :300, “`consume name` is a member of a component.”

```mosaic
context title: string = "from the context"

component Inner {
  consume title
  state title = "the state"
  Text(title)
}

export component App { Inner() }
```

**Happens.** Only `` warning[needs.unused]: the component `Inner` doesn't use `title` ``, with the certain fix to remove the `consume`. The state wins. If the state stands first, it is `component.duplicate_member`.

**Should.** The code is wrong: `component.duplicate_member` in both orders, because members can be written in any order (08-components.typ:22).

**Correction.** `add_member` only looks at the members. Let it look at what is consumed as well (entries with `is_everywhere` and this name). About 8 lines. Case: `components.txt`, “duplicate members”.

### 7-8.28 `export.private_type` overlooks properties of services, constants of types, and types that aren't written

`mosaic_check`. crates/mosaic_check/src/exports.rs:66 (`exported_item`, the branch for services: `_ => {}` leaves out properties), :243 (`private_types_of_constants`, `Some(_) => false` leaves out constants of types)

07-declarations.typ:134, `export.private_type`: “the type of a field, a payload, a property, an event, a parameter, a result, a constant or a member”

```mosaic
// s28p.mos
struct Hidden { n: int }
export service area {
  property h: Hidden = Hidden(2)
}

// s28q.mos
struct Hidden { n: int }
export service area {
  state last = Hidden(2)
  computed twice = Hidden(4)
}

// s28d.mos
struct Hidden { n: int }
export struct Shape {
  n: int
  const start = Hidden(1)
}
```

**Happens.** `no problems` for a property of a service, for a state and a computed value whose type isn't written, and for a constant of a type. With a written type, and for components, the error comes.

**Should.** The code is wrong. Others get a value whose type they can't name.

**Correction.** Add properties to the branch, and look at the types that were found for states, computed values and constants, as for constants of a module. About 12 lines. Case: `names.txt`, “exported things name only exported types”. The list in 07-declarations.typ:134 doesn't name what stands after `for`, `:` or `extend` in an exported service, template, theme or `extend`, and the checker doesn't report it (c/s28f.mos to c/s28j.mos, c/s28m.mos). The sentence should say whether it counts.

### 7-8.29 A module with an upper-case letter in its name, such as `trackRow`, can't be imported

`mosaic_check`. crates/mosaic_check/src/collect.rs:157 (`module`, the key is in lower case), :566 (`find_module`, looks for the name as it is written), :593 (`unknown_module`)

07-declarations.typ:29, “Each part must be a name that starts with a lower-case letter.”, and :107, “it is the module there that has the name of the dependency”

```mosaic
--- p1-29: src/trackRow.mos
export const y = 1
--- p1-29: src/main.mos
import trackRow.{y}

export component App { Text("$y") }

--- p2-34: mosaic.toml
name = "p"
version = "1.0.0"
[dependencies]
charts = { path = "charts" }
--- p2-34: src/main.mos
import charts.{f}
export component App { Text("${f()}") }
--- p2-34: charts/mosaic.toml
name = "charts"
version = "1.0.0"
--- p2-34: charts/src/bars.mos
export func f() -> int = 1
```

**Happens.** p1-29: `` error[import.unknown_module]: there is no module `trackRow` ``, `` maybe: import `trackRow` ``. The module is there, and the proposal is what is written. p2-34: `` there is no module `charts` ``, `` maybe: import `charts` ``. That package only has a module `bars`.

**Should.** The code is wrong. `trackRow.mos` is allowed, so its import has to work. In p2-34 the refusal is right, and the message should name what the package has: `import charts.bars`.

**Correction.** Look for the name in lower case; `find` compares the path afterwards already. 2 lines. In `unknown_module`, leave out a proposal that is what is written, and name the modules of the package. About 8 lines. Case: `files.txt`.

### 7-8.30 `self.title` doesn't find the context that `consume title` brings

`mosaic_check`. crates/mosaic_check/src/body/members.rs:154 (`member`), :220 (`unknown_of_instance`)

08-components.typ:25, “`self.name` always means the member.”, and :300, “`consume name` is a member of a component.”

```mosaic
context title: string = "a"

component App {
  consume title
  Text(self.title)
}
```

**Happens.** `` error[type.unknown_member]: `App` has no member `title` ``, and `needs.unused` with the certain fix to remove `title`.

**Should.** The code is wrong. `self.title` is the context, as `title` is.

**Correction.** After `instance_name`, ask `consumed(name)`, as `find` does (body/names.rs:218). About 5 lines. Case: `components.txt`, “unknown members and names”.

### 7-8.31 A kept lambda sees the newest value of a `let` among views, and chapter 5 says the opposite

`spec`. spec/src/chapters/05-expressions.typ:471

05-expressions.typ:471, “it keeps the value that each `let`, `var`, parameter and `self` of a value type has at this moment”, against 14-execution.typ:31 and :111, “a `let` in a view block: What its expression gives now”

```mosaic
component App {
  state n = 1
  state kept: List<() -> void> = []
  Column {
    let shown = n * 100
    Button("keep", on click {
      kept.push(() => print("kept: $shown"))
      n += 1
    })
    Button("run", on click { for f in kept { f() } })
  }
}

test "a lambda keeps the value of a let" {
  let view = render App()
  view.find(.button, "keep").click()
  view.find(.button, "keep").click()
  view.find(.button, "run").click()
  expect false
}
```

**Happens.** Prints `kept: 300` twice. `shown` was 100 and 200 when the lambdas were made.

**Should.** The code is right and follows chapter 14: a `let` among views is a cell, which follows `n` like a computed value. So a lambda should see it like one. Chapter 5 says the opposite.

**Correction.** Add there: “A `let` among views is a cell like a computed value (#sec("execution-cells")), so it isn't kept: the body reads what it is when it runs.”

### 7-8.32 Names in the wrong case are accepted in patterns, in `for` and behind `as`

`mosaic_syntax`. crates/mosaic_syntax/src/parser/stmt.rs:600 (`let_rest`, only a pattern that is one name), crates/mosaic_syntax/src/parser/pattern.rs:187 (`name_pattern`), crates/mosaic_syntax/src/parser/items.rs:506 (`import_names`)

07-declarations.typ:273, `naming.case`, and :276, “Both are about the place where a name is given. An `as` in an import gives a name”

```mosaic
// p2-20.mos
export func f(xs: List<int>, m: int?) -> int {
  let (Big, small) = (1, 2)
  if let Item = m { return Item }
  for Each in xs { return Each }
  return Big + small
}

// p1-35, a package
--- src/b.mos
export const val = 1
export struct Typ { n: int }
--- src/main.mos
import b.{val as Val, Typ as typ}

export component App { Text("$Val ${typ(1).n}") }
```

**Happens.** `no problems` for both. `let Y = 1` and a parameter `X` are reported.

**Should.** The code is wrong: `naming.case` for `Big`, `Item`, `Each`, `Val` and `typ`.

**Correction.** Call `declare` for each name that a pattern binds in `let`, `if let`, `match` and `for`, but not where the name can be a type. After `as`, the new name has to have the form of the old one. About 12 lines. Case: `names.txt`, “names in the wrong case”.

### 7-8.33 In a service, a group of tokens such as `space` hides the constant of the module

`mosaic_check`, `spec`. crates/mosaic_check/src/body/names.rs:212 (`find`)

07-declarations.typ:187, “Groups of tokens, such as `color`, in components, templates, themes, and functions that take part in a theme”, with 10-style.typ:16, “There is no such place for a constant of a module, and none for a service.”

```mosaic
const space = 5
service store { func f() -> int = space }
component App { consume store
  Text("${store.f()}") }
```

**Happens.** ``error[name.not_a_value]: `space` is a group of tokens, not a value``, `` a token is written as `space.group` ``. A service can't use tokens at all. With `state space = 5` in the service, the certain fix writes `self.space` (c/s42i.mos).

**Should.** The code is wrong for services: 5. The sentence of chapter 7 lacks layouts, drawings and gestures, where the group comes first too (c/s42f.mos, c/s42g.mos, c/s42j.mos), and doesn't say what “take part in a theme” is. In a function of a module, the name of the module comes first (c/s42d.mos).

**Correction.** Not for `Sort::Service(_)` either, 1 line. The group stays the last thing that is asked for (body/names.rs:242), so `color.accent` in a service still gives `token.no_theme`. Case: `services.txt`. 07-declarations.typ:187: “*Groups of tokens*, such as `color`, in components, templates, themes, layouts, drawings and gestures. In a function outside of these, a group comes after the names of the module.”

### 7-8.34 Chapters 6 and 15 allow `needs` at a handler, language.md and the parser don't

`spec`. spec/src/chapters/15-async.typ:352, spec/src/chapters/06-statements.typ:305

15-async.typ:352, “or by `needs { payments }` at a function, `watch`, `mount` or handler, for this code only”; 06-statements.typ:305 names handlers too; 03-grammar.typ:554 and language.md:669 don't

```mosaic
service store {
  state n = 1
}

component App {
  Button("print", on click needs { store } => print("${store.n}"))
}
```

**Happens.** `` error[syntax.expected]: expected `=>` or `{` and what to do, but found `needs` ``.

**Should.** The specification is wrong, because language.md:669 decides: “one function, `watch` or `mount`”. A handler uses what its component consumes, and that reads better than a list in the middle of a call.

**Correction.** 15-async.typ:352: “or by `needs { payments }` at a function, `watch` or `mount`, for this code only. A handler uses what its component consumes.” 06-statements.typ:305: “A function, `watch` or `mount` calls a function whose `needs` name a service or context that isn't in its own `needs`, and that the component or service around it doesn't consume. Or a handler calls one whose `needs` its component doesn't consume.” 5-6.56 changes the same rule. Both together: “A function, `watch` or `mount` calls a function, other than one of a service, whose `needs` name a service or context that isn't in its own `needs`, and that the component or service around it neither consumes nor names in the `needs` of a member. Or a handler calls one, and its component neither consumes what this needs nor names it in the `needs` of a member.”

### 7-8.35 An implementation can ask for a bound that the trait doesn't have, and the program can't be run

`mosaic_check`. crates/mosaic_check/src/declarations.rs:291 (`same_signature`, compares only the number of type parameters); for services crates/mosaic_check/src/comps/services.rs:329 (`same_signatures`)

04-types.typ:601, “with the same parameters, labels and result”, and :609, `trait.missing_function`: “one with another signature”

```mosaic
trait Named { func name() -> string }
trait Shows { func show<T>(x: T) -> string }
extend int: Shows { func show<T: Named>(x: T) -> string = x.name() }
func through<A: Shows>(a: A) -> string = a.show("a")
export component App { Text(through(1)) }
```

**Happens.** `check` finds nothing. `tree` ends with status 3 and ``error: `string` doesn't implement `Named`.``, without a place.

**Should.** The code is wrong: `trait.missing_function`. `show<T: Named>` takes less than the trait promises.

**Correction.** Compare the bounds: an implementation can't have one that the trait or service doesn't have. About 10 lines for both. Cases: `traits.txt`, `services.txt`.

### 7-8.36 An app whose implementation uses the service that it replaces passes `check` and doesn't start

`mosaic_check`. crates/mosaic_check/src/comps/rules/missing.rs:32 (`missing_implementations`), :87 (`nobody_provides`)

15-async.typ:382, “An implementation of s that uses s gets the one outside of it.”, and :387, `service.missing`

```mosaic
// p2-9.mos
service pay { func f() -> int }
service Audit for pay { consume pay
  func f() -> int = pay.f() + 1 }
component Home { consume pay
  state n = 0
  mount { n = pay.f() }
  Text("$n") }
app Demo { provide pay = Audit()
  window Main { Home() } }

// p2-9b.mos
service pay { func f() -> int }
service Audit for pay { consume pay
  func f() -> int = pay.f() + 1 }
component Home { consume pay
  state n = 0
  mount { n = pay.f() }
  Text("$n") }
test "x" { let v = render Home() with { pay: Audit() }
  expect false }
```

**Happens.** p2-9, with `app`: `check` finds nothing, and the start stops with `` error[program.unsupported]: nothing provides the service `pay` ``. p2-9b, with a test: the error comes, but the advice is `with { pay: Audit() }`, which stands there already.

**Should.** The code is wrong: `service.missing` for the app too, and an advice that helps.

**Correction.** The implementations of an app are looked at with everything that the app provides. Look at each one without its own service, as `entry` does for tests (rules/missing.rs:222). About 6 lines. In `nobody_provides`, leave out implementations that consume the service themselves. About 3 lines. Cases: `apps.txt`, `services.txt`.

### 7-8.37 A function with `needs` that is named as a value keeps the old value of the context, and a lambda that calls it doesn't

`mosaic_check`, `spec`. crates/mosaic_check/src/body/func_value.rs:228 (`wrapper`), crates/mosaic_check/src/body/call.rs:289 (`add_contexts`)

05-expressions.typ:138, “A function that is named without being called is a function value”, and 14-execution.typ:113, `consume` of a context: “What the provider's expression gives now”

```mosaic
context c: int = 3
func f(n: int) -> int needs { c } = n * c
component Show { consume c
  state g: (int) -> int = f
  Text("${g(1)} ${f(1)} $c") }
component App { state v = 10
  Column { Button(on click => v = 20) { "b" }
    Box { provide c = v { Show() } } } }
test "x" { let v = render App()
  v.find(.button).click()
  expect v.text == "b\n20 20 20" }
```

**Happens.** `left: "b\n10 20 20"`, `right: "b\n20 20 20"`. The function value keeps the value that the context had when `f` was named. With `n => f(n)` in its place the test passes (c/s18b.mos).

**Should.** No sentence says it. The code should change: `f` and `n => f(n)` should be the same, because people replace one with the other.

**Correction.** In `wrapper`, put a context that is a cell of the component into the body, which reads it when it runs, and keep only the values of others. About 6 lines. Test: `crates/mosaic_interp/tests/programs.rs`, beside `a_context_reaches_what_is_inside`. 05-expressions.typ:138 gets: “A function with `needs` is the same as a lambda that calls it.”

### 7-8.39 A private member of a service hides a constant of the module that implements the service

`mosaic_check`. crates/mosaic_check/src/body/instance.rs:251 (`instance_name`), crates/mosaic_check/src/body/names.rs:215 (`find`)

07-declarations.typ:159, “An implementation of a service in another module has the private members of the service …. It can't use them or have its own instead”, with :188 and :189

```mosaic
--- src/main.mos
import a.{s}
const limit = 5
service A for s { func f() -> int = limit }
export component App { Text("a") }
--- src/a.mos
export service s { private state limit = 100
  func f() -> int = limit }
```

**Happens.** ``error[export.private_member]: `limit` of `s` is private, so only the module `a` knows it``. The module has a constant `limit` of its own.

**Should.** The code is wrong: `limit` is the constant. Nobody sees which private names a library has, and one that it adds later would break this program.

**Correction.** Code of an implementation in another module doesn't find private members of the service. About 4 lines, at the same place as 7-8.5. `self.limit` keeps the message. Case: `private.txt`, “private members of a service”. A sentence for 07-declarations.typ:159: “A name in it never means one of them.”

## Small

### 7-8.40 Chapter 15 lets all code read `dark`, and functions can't

`spec`. spec/src/chapters/15-async.typ:466; the message is in crates/mosaic_check/src/body/members.rs:349 (`fact_elsewhere`)

15-async.typ:466, “The size of the window, `dark`, `reduced_motion` and `direction` are cells, which all code may read.”, against 10-style.typ:160

```mosaic
func f() -> bool = dark

component App { Text("${f()}") }
```

**Happens.** ``error[name.unknown]: `dark` is only known in components``, `a function gets it as an argument, from the component that calls it`.

**Should.** The specification is wrong. 10-style.typ:160 and the cases in `state.txt` and `names.txt` want the error.

**Correction.** “…are cells, which all code of a component may read without `consume`. A function gets them as arguments.” The note for `dark` could add that `look.dark` works in a function (c/s21g.mos).

### 7-8.41 For a service with a property without a default, three messages give a wrong reason

`mosaic_check`. crates/mosaic_check/src/body/type_call.rs:145 (`not_callable`), crates/mosaic_check/src/body/names.rs:693 (`not_consumed`), crates/mosaic_check/src/comps/rules/missing.rs:111 (`nobody_provides`)

15-async.typ:338, “If nothing is left open and each of its properties has a default, it is also its own default implementation.”

```mosaic
// p1-26.mos
service store {
  property name: string
  func greeting() -> string = "Hello $name"
}

component App {
  consume store
  Text(store.greeting())
}

test "a greeting" {
  let view = render App() with { store: store("Ana") }
  expect view.text == "Hello Ana"
}

// p2-32.mos
service store { property base: int
  func name() -> string = "d$base" }
component Show { consume store
  Text(store.name()) }
export component App { Box { provide store = store(base: 1) { Show() } } }
```

**Happens.** p1-26: ``error[call.not_callable]: `store` is a service, so it can't be called``. p2-32: `error[context.not_consumed]` with the certain fix `consume store;`, and after it ``error[service.not_a_service]: `provide store = …` takes an implementation of the service``. No message says the reason: the property has no default. `service Mine for store { }` and `Mine("Ana")` work (c/s26a.mos).

**Should.** The refusals are right, the messages are wrong. `service.missing` says “it has functions without a body” for such a service too, and that isn't true.

**Correction.** In all three: “`name` has no default, so `store` needs an implementation: `service Mine for store { }`”. No fix with `consume` for a call after `provide x =` and in `with`. About 15 lines. Case: `services.txt`.

### 7-8.42 Two members with one name can clash although one is private, and chapter 7 says that they don't

`spec`. crates/mosaic_check/src/declarations.rs:677 (`can_meet`)

07-declarations.typ:157, “Two members with the same name don't clash if one is private and the other one is declared in another module”, against :176

```mosaic
--- src/a.mos
export struct Token { id: int; private secret: string }
export func make() -> Token = Token(id: 1, secret: "of a")
--- src/b.mos
import a.{Token}

export extend Token { computed secret: string = "of b" }
--- src/main.mos
import a.{make}

export component App { Text(make().secret) }
```

**Happens.** `` error[extend.clash]: `Token` already has a member with the name `secret` ``. From another package (c/s30a) or without `export` (c/s30b) there is no clash.

**Should.** The code is right: in the module `a` both could be seen, and `.secret` would mean two things there. The sentence promises too much.

**Correction.** 07-declarations.typ:157: “Two members with the same name don't clash if one is private and the other one can't be seen in its module.”

### 7-8.43 In which order an implementation gives first values is written nowhere, and the proposal is what stands there already

`mosaic_check`, `spec`. crates/mosaic_check/src/comps/rules/order.rs:315 (`report_order`), :289 (`state_order`)

08-components.typ:242, `state.order`: “uses a state that is declared later”. Chapter 15 doesn't say in which order an implementation gives first values

```mosaic
service store {
  state items = 0
  func count() -> int = items
}

service Loaded for store {
  state first = 3
  state items = first
}

test "the first values" {
  let s = Loaded()
  expect s.count() == 3
}
```

**Happens.** ``error[state.order]: `first` has no value yet when `items` gets its first one``, `` maybe: declare `items` after `first` ``. It is declared after it. The values are given in the order of the service first, and then of what the implementation adds (also c/s32c.mos).

**Should.** This order is fine, but it is written nowhere. The proposal is wrong.

**Correction.** No proposal to move what stands there already, and the note “the values of the service `store` come first”. About 10 lines. Case: `services.txt`. After 15-async.typ:339: “First values are given in the order of s, then in the order of what the implementation has besides.”

### 7-8.44 `consume Store` and `basket()` are accepted, and chapter 7 says that each needs the other case

`spec`. spec/src/chapters/07-declarations.typ:278

07-declarations.typ:278, “One without `for` may have either form: `consume` needs a lower-case name, and a call an upper-case one.”

```mosaic
service Store { state n = 1 }
service basket { state n = 2 }

component App {
  consume Store
  Text("${Store.n}")
}

test "calls" {
  let b = basket()
  expect b.n == 2
}
```

**Happens.** `consume Store` and `basket()` are accepted, and the test passes. Nothing needs the other form.

**Should.** The specification is wrong. An error here would help nobody.

**Correction.** “One without `for` may have either form, because it can be consumed and made with a call.”

### 7-8.45 Chapter 7 counts a `float` with `text()` as a number with forms, and the checker needs the number of digits

`spec`, `mosaic_check`. crates/mosaic_check/src/language/numbers.rs:34 (`number_in`), :53 (`digits`)

07-declarations.typ:244, “A hole has a number if it is an `int`, or an `int` or `float` with `text()` or `compact()`.”

```mosaic
--- src/main.mos
export component App {
  property x: float = 1.5
  Text("${x.text()} stars")
}
--- languages/de.toml
"${x.text()} stars" = { one = "${x.text()} Stern", other = "${x.text()} Sterne" }
--- mosaic.toml
name = "stars"
version = "1.0.0"
```

**Happens.** `error[language.form]: this text has no number that could have forms`. With `text(digits: 1)` it works (c/s37a), with `text(digits: d)` it doesn't (c/s37b).

**Should.** The specification is wrong. The form depends on the digits that are shown (07-declarations.typ:246), and they are only known if their number is written there. The message doesn't say this.

**Correction.** “A hole has a number if it is an `int`, an `int` with `text()`, a `float` with `text(digits: …)` or `fixed(…)` where the number of digits is written out, or either with `compact()`.” And a note in the message for a `float`: “write how many digits are shown, as in `x.text(digits: 1)`”. About 5 lines.

### 7-8.46 A constant in a type with type parameters needs its type, and only `Self.name` can read it

`spec`. crates/mosaic_check/src/signatures.rs:672 (`block_members`)

07-declarations.typ:223, “Without `: T` its type is that of `e`.”

```mosaic
struct G<T> {
  x: T
  const zero = 0
}
```

**Happens.** ``error[type.unknown]: `zero` needs a type, because the type it belongs to has type parameters``.

**Should.** The code can stay, and the sentence lacks this exception.

**Correction.** “In a type with type parameters, the type must be written.” With the type, `G.zero` outside of `G` gets the note “write the type where the value goes”, where it is written already (c/p1-38b.mos), and `G<int>.zero` is `syntax.type_args`. So the constant can only be used as `Self.zero`, and this message should say so.

### 7-8.47 Nine functions in a row for the root of a component are refused, with a reason that isn't true

`mosaic_check`. crates/mosaic_check/src/body/view/root.rs:41 (`DEEP = 8`), :305 (`mark_root`)

08-components.typ:33, “a call of a function that returns a `View` and whose own result fits this list”

```mosaic
component App {
  func f0() -> View = f1()
  func f1() -> View = f2()
  func f2() -> View = f3()
  func f3() -> View = f4()
  func f4() -> View = f5()
  func f5() -> View = f6()
  func f6() -> View = f7()
  func f7() -> View = f8()
  func f8() -> View = Text("the end")
  f0()
}
```

**Happens.** `error[component.root]: this function shows several views or none, and a component has one root view`. It shows exactly one. With one function less there are no problems (c/s39a.mos).

**Should.** The code is wrong, and the message isn't true.

**Correction.** `calls` finds circles already, so the number can be much larger, or the message says that the functions call each other too deeply. About 3 lines. Case: `components.txt`, “roots with a function”.

### 7-8.48 `service.missing` names exported components without an `app`, which get no error on purpose

`spec`. spec/src/chapters/15-async.typ:387

15-async.typ:387, `service.missing`: “can be reached from the app, an exported component without `app`, or a `render` of a test”, against :390 and additions.md:385

```mosaic
service pay { func go() -> int }

export component App { consume pay; Button("a", on click => print("${pay.go()}")) }
```

**Happens.** `check`: `no problems`. `tree`: `` nothing provides the service `pay` ``, with the good note `` nothing implements it yet, which takes a `service Fake for pay { … }` ``.

**Should.** The code is right. additions.md:385 says “A package without an `app` gets no error”, and 15-async.typ:390 says that the services of an exported component are part of its interface.

**Correction.** Leave out “an exported component without `app`,”.

### 7-8.49 A component that always shows itself through a `let`, a state or a function isn't noticed

`mosaic_check`. crates/mosaic_check/src/comps/rules/endless.rs:10 (`always`)

Appendix C, `component.endless`: “The component always shows itself, directly or through others” (spec/src/generated/codes.typ:37)

```mosaic
component App { Column { let x = App()
  x } }
```

**Happens.** `check` finds nothing, and the program stops with `error[program.too_deep]: too many calls inside each other`. The same for a computed value (c/s43h.mos), the default of a property (c/s43c.mos), a state (c/s43d.mos) and a function of the component (c/s43g.mos). `Box { App() }` and circles of components are found (c/s43a.mos, c/s43f.mos, c/s43i.mos).

**Should.** The code is wrong: `component.endless`.

**Correction.** Follow a `let`, a computed value and a function that are shown in every case. About 15 lines. Case: `components.txt`, “recursion”.

### 7-8.50 A folder with a `mosaic.toml` of its own isn't read, and chapter 7 doesn't say so

`spec`. crates/mosaic_check/src/package/files.rs:35, :41 (`collect`)

07-declarations.typ:10, “Each file whose name ends like this is a module”, and :33, “All modules in it are checked, whether something imports them or not.”

```mosaic
--- src/main.mos
export component App { Text("a") }
--- src/sub/mosaic.toml
name = "sub"
version = "1.0.0"
--- src/sub/x.mos
export const y: int = "wrong"
--- mosaic.toml
name = "app"
version = "1.0.0"
```

**Happens.** `no problems in app, 1 file`. `src/sub/x.mos` isn't read, because its folder has a `mosaic.toml`. Files and folders with a dot in front are left out too.

**Should.** The code is right, and the chapter doesn't say it.

**Correction.** After 07-declarations.typ:29: “Files and folders whose name starts with a dot, and folders with a `mosaic.toml` of their own, don't belong to the package.”

### 7-8.51 A file with a name that can't be imported gets two errors, with a reason that isn't true for `über`

`mosaic_check`, `spec`. crates/mosaic_check/src/package/files.rs:134 (`wrong_name`), crates/mosaic_check/src/collect.rs:138 (`module`), crates/mosaic_package/src/names.rs:7 (`is_module_name`)

07-declarations.typ:29, “Each part must be a name that starts with a lower-case letter.”, and :31, `module.name`

```mosaic
--- p1-45: src/über.mos
export const x = 1
--- p1-45: src/main.mos
import über.{x}

export component App { Text("$x") }

--- p1-55: src/Cards.mos
export const x = 1
--- p1-55: src/main.mos
import Cards.{x}

export component App { Text("$x") }
```

**Happens.** Two errors `module.name` for one file, at the same place and in other words. For `über.mos` they say that names start with a lower-case letter, which `ü` is. For `hélène.mos`: `` only letters, digits and `_` ``, which is all it has (c/s45a).

**Should.** One error, and one that is true. The rule itself is good, because the names of files should mean the same on every system.

**Correction.** Report it in one of the two places. The note: “names of modules start with one of the letters `a` to `z`, and have only `a` to `z`, `A` to `Z`, digits and `_`”. About 5 lines. The same words in 07-declarations.typ:29.

### 7-8.52 A context has the value from the last update of the views, and two chapters say “now”

`spec`. crates/mosaic_interp/src/runtime/update.rs:264 (`update_here`)

14-execution.typ:113, `consume` of a context: “What the provider's expression gives now”, and 08-components.typ:304, against 14-execution.typ:230

```mosaic
context c: int = 0

component Child {
  consume c
  event up()
  Button("up", on click { up(); print("$c") })
}

component App {
  state n = 1
  provide c = n { Child(on up => n += 1) }
}

test "the value is what the expression gives now" {
  let view = render App()
  view.find(.button).click()
  expect false
}
```

**Happens.** Prints 1. After `up()` the expression of the `provide` would give 2.

**Should.** The code is right. 14-execution.typ:230 counts the value of a `provide` among the view code, so a context acts like a property. The two sentences with “now” are wrong.

**Correction.** 14-execution.typ:113: “What the provider's expression gave last. It is set when the provider's views are updated”. 08-components.typ:304: “At the first `provide` for this context, the value is what its expression gave when these views were updated last.”

### 7-8.53 The default of a property can't use every pure function, as chapter 8 and the note say

`spec`, `mosaic_check`. crates/mosaic_check/src/body/instance.rs:289 (`not_in_default`)

08-components.typ:97, “A default may use constants, tokens, pure functions, other properties and consumed contexts”

```mosaic
component Pair {
  property a: int
  property b: int = twice(a)
  func twice(x: int) -> int = x * 2
  Text("$a $b")
}

component App { Pair(a: 1) }
```

**Happens.** `` error[component.default]: the default of a property can't use the function `twice` ``, and the note says that `pure functions` can be used. `twice` is pure.

**Should.** The code is right: `components.txt`, “what defaults can't use”, wants it, and a function of the component could read its states. The words are too wide in the chapter and in the note.

**Correction.** In both: “pure functions of modules and types”.

### 7-8.54 A `consume` counts as unused if it stands behind the function that needs it

`mosaic_check`. crates/mosaic_check/src/comps/signature.rs:542 (`consume`), :610 (`also_consume`)

08-components.typ:22, “Members can be written in any order”, and 06-statements.typ:306, `needs.unused`

```mosaic
component Editor {
  Button("save", on click => save())
  async func save() needs { clock } { await clock.sleep(1s) }
  consume clock
}

component App { Editor() }
```

**Happens.** `` warning[needs.unused]: the component `Editor` doesn't use `clock` ``, with the certain fix to remove `consume clock`. If the `consume` stands before the function, there is no warning (c/s49a.mos).

**Should.** The code is wrong: the same answer in both orders.

**Correction.** `consume` doesn't see that a function before it has asked for the service already. Take over this use. 2 lines. Case: `components.txt`, “what a service and its implementation consume”.

### 7-8.55 The message of `bind.property` blames `change` where `v_change` stands in the way

`mosaic_check`. crates/mosaic_check/src/body/view/bind.rs:263 (`not_bindable`)

08-components.typ:200, “`p_change` if the component has it, and otherwise `change`, if it has exactly one parameter and that has the name `p`”

```mosaic
component Field2 {
  property v: int
  event v_change()
  event change(v: int)
  Text("$v")
}

component App {
  state n = 1
  Field2(v: bind n, on v_change => print("a"), on change => print("b"))
}
```

**Happens.** ``error[bind.property]: `change` brings more than a new `v`, so nothing can be bound to it``. `change` brings exactly that. What stands in the way is `v_change`, which comes first and has no parameter.

**Should.** The refusal is right, the message isn't true.

**Correction.** If there is an event `v_change`, speak of that: “`v_change` doesn't bring the new `v`”. About 6 lines. Case: `events.txt`, “an event with more than the value can't be bound”.

### 7-8.56 The advice to write `export extend` stands there already, and can't help between packages

`mosaic_check`. crates/mosaic_check/src/members.rs:804 (`why_unfit`)

07-declarations.typ:169, “With `export`, wherever `T` is used, if `T` is declared in the same package. If it isn't, in every module of the package with the `extend`, and nowhere else.”

```mosaic
--- charts/src/charts.mos
export extend int { func thrice() -> int = self * 3 }
--- charts/mosaic.toml
name = "charts"
version = "1.0.0"
--- src/main.mos
export component App { Text("${3.thrice()}") }
--- mosaic.toml
name = "app"
version = "1.0.0"
[dependencies]
charts = { path = "charts" }
```

**Happens.** ``the module `charts` adds it, only for itself; `export extend` shares it``. `export extend` is written there, and nothing can share it between packages.

**Should.** The refusal is right, the advice can't help.

**Correction.** If the module is in another package: “the package `charts` adds it to `int`, which isn't its type, so only `charts` itself has it”. About 6 lines. Test: `random_packages.rs` has packages, or one in `services/tests.rs` style with two packages.

### 7-8.57 For a component whose type parameter is unknown, the message proposes a type for the result

`mosaic_check`. crates/mosaic_check/src/body/type_args.rs:104 (`unknown_type_arg`)

The message of `type.unknown` at a call of a component with type parameters

```mosaic
component Runs<T> {
  property f: () -> void = () => { }
  Text("a")
}

component App { Runs() }
```

**Happens.** `` write it in `< >`, or give the result a type: `let x: … = Runs(…)` ``. A component gives a `View`, so the second way can't say what `T` is.

**Should.** The refusal and the first half are right.

**Correction.** Leave out the second half for components. About 3 lines. Case: `components.txt`, “generic components that nothing decides”.

### 7-8.58 A note speaks of `lambda`, a name of the compiler

`mosaic_check`. crates/mosaic_check/src/body/lambda.rs:679 (`new_closure`), crates/mosaic_check/src/comps/rules/order.rs:315 (`report_order`)

08-components.typ:242, `state.order`

```mosaic
component App {
  state a = [1].map(x => x + z)[0]
  state z = 1
  Text("$a $z")
}
```

**Happens.** ``error[state.order]: `z` has no value yet when `a` gets its first one``, `` = `lambda` uses `z` ``. Nothing in the program is called `lambda`. That is a name of the compiler.

**Should.** The error and its proposal are right, the note isn't.

**Correction.** “the function in it uses `z`”. About 3 lines. Case: `state.txt`, “first values in order”.

### 7-8.59 Two members of a service with one name give two errors

`mosaic_check`. crates/mosaic_check/src/comps/signature.rs:457 (`add_member`), crates/mosaic_check/src/signatures.rs:272 (`duplicate_member`)

08-components.typ:27, `component.duplicate_member`

```mosaic
service store {
  state x = 1
  state x = 2
}
```

**Happens.** Two errors at one place: `component.duplicate_member` and `type.duplicate_member`.

**Should.** One error.

**Correction.** For a service, keep the first one only. About 3 lines. Case: `services.txt`.

### 7-8.60 A language tag with an extension gets a proposal that still has it

`mosaic_locale`. crates/mosaic_locale/src/files/compare.rs:292 (`tag_problem`)

07-declarations.typ:231, “`<tag>` is a language tag of BCP 47 without extensions.”

```mosaic
--- src/main.mos
export component App { Text("a") }
--- mosaic.toml
name = "app"
version = "1.0.0"
language = "de-u-nu-latn"
```

**Happens.** `` the tag of this language isn't written `de-u-nu-latn` ``, `` maybe: use `de-u-NU-Latn` ``. This proposal is then accepted (c/p1-56b), though it still has an extension. The name of a file goes the same way (c/s56c).

**Should.** The code is wrong: an error for both, with the proposal `de`.

**Correction.** A part of one letter begins an extension. Say that a language here has none, and propose what stands before it. About 6 lines. Case: `languages.txt`.

### 7-8.61 “`mt` isn't a language”, though Maltese is one

`mosaic_locale`, `spec`. crates/mosaic_locale/src/files/compare.rs:276 (`tag_problem`), crates/mosaic_locale/tools/cldr.py:538

07-declarations.typ:233, `language.unknown`: “CLDR has no data for the language of a file”

```mosaic
--- src/main.mos
export component App { Text("Hello") }
--- languages/mt.toml
"Hello" = "Bongu"
```

**Happens.** ``error[language.unknown]: `mt` isn't a language``. Maltese is one, and CLDR has data for it. For `la` the message speaks of Lao (c/p1-57b). Mosaic takes the languages that CLDR covers well (`modern` or `moderate`).

**Should.** The message isn't true, and the sentence isn't exact.

**Correction.** “Mosaic has no data for `mt`, because CLDR covers too little of it”. About 4 lines. 07-declarations.typ:233: “CLDR doesn't know the language of a file or the one that `language` names, or covers it less than moderately.”

### 7-8.62 A member that only lacks a bound is “unknown” without `self.`

`mosaic_check`. crates/mosaic_check/src/body/names.rs:792 (`unknown`)

07-declarations.typ:196, “members that need a bound are found only if the bounds of this `extend` give it”, and :198, “The message suggests a similar one, an import, or `self.`”

```mosaic
trait Marked { func mark() -> string }
extend<X: Marked> List<X> { func marks() -> int = self.count }
extend<X> List<X> { func other() -> int = marks() }
```

**Happens.** ``error[name.unknown]: there is no name `marks` here``, and nothing more. With `self.marks()` the message is `generic.missing` and proposes the bound.

**Should.** The refusal is right. The message should be as good as the one with `self.`.

**Correction.** If the type has a member with this name that only lacks a bound, report what `self.marks()` reports. About 8 lines. Case: `generics.txt`.

### 7-8.63 The list of the names of built-in types lacks `float2`, `float3` and `float4`

`spec`. crates/mosaic_check/src/collect.rs:932 (`is_reserved`)

07-declarations.typ:185, the list of built-in type names

```mosaic
func f() -> int {
  let float2 = 1
  return float2
}
```

**Happens.** ``error[name.reserved]: `float2` always means the built-in type, so nothing else can have this name``.

**Should.** The code is right, and the list lacks three names.

**Correction.** Add `float2` `float3` `float4` to the list.

### 7-8.64 Chapter 7 doesn't say whose translation counts for a text of a dependency

`spec`. crates/mosaic_check/src/language/speak.rs:117 (`plans`)

07-declarations.typ:239 to :241, “The translation is the first one that is found”; languages.md:99 decides more

```mosaic
--- src/main.mos
import dep.{Named}

func one() -> Words = "One"

export component App { Column { Text(one()); Named() } }

test "texts of a dependency" {
  for tag in ["de", "fr"] {
    let view = render App() with { locale: Locale.of(tag) }
    print("$tag: ${view.text}")
  }
  expect false
}
--- languages/de.toml
"One" = "Eins (app)"
--- mosaic.toml
name = "app"
version = "1.0.0"
[dependencies]
dep = { path = "dep" }
--- dep/src/dep.mos
export component Named { Column { Text("Name"); Text("One") } }
--- dep/languages/de.toml
"One" = "Eins (dep)"
"Name" = "Name (dep, de)"
--- dep/languages/fr.toml
"One" = "Un (dep)"
"Name" = "Nom (dep)"
--- dep/mosaic.toml
name = "dep"
version = "1.0.0"
```

**Happens.** In German the dependency's `One` is `Eins (app)`, though the dependency has a translation of its own. In French everything is English, because the program has no file for French.

**Should.** The code is right: “A program gets those of its languages, and may replace one”. The chapter doesn't say it.

**Correction.** After 07-declarations.typ:241: “For a text of a dependency, the files of the program are asked first, then those of the dependency. The languages are those of the program.”

### 7-8.65 The path of a dependency can lead out of its repository, and is looked at there

`mosaic_package`. crates/mosaic_package/src/graph.rs:621 (`asks_for`); :605 has the rule for links

07-declarations.typ:78, “A `path` in its `mosaic.toml` stays inside of the repository.”, and :81, `package.refused`

```mosaic
--- a repository `leaves` with the tag 1.0.0: mosaic.toml
name = "leaves"
version = "1.0.0"
[dependencies]
part = { path = "../charts" }
--- the same repository: src/leaves.mos
export const x = "a"
--- the program: mosaic.toml
name = "p"
version = "1.0.0"
[dependencies]
leaves = { git = "file://…/repos/out", version = "1.0" }
--- the program: src/main.mos
import leaves
export component App { Text(leaves.x) }
```

**Happens.** `` error[package.file]: `leaves 1.0.0` can't be used: there is no folder `../charts` ``. With `../../../../../..` as the path: ``has no `mosaic.toml`, so it isn't a package``. So it has looked outside of the repository.

**Should.** The code is wrong: `package.refused`, “its path `../charts` leads out of the repository”, before anything is looked for there.

**Correction.** Ask `stays_inside(path, depth)` for the paths of dependencies first, as for links. About 3 lines. Test: `crates/mosaic_package/src/tests`.

### 7-8.66 What the first value of a `context` can be is written nowhere, and the messages call the context a constant

`spec`. spec/src/chapters/08-components.typ:297

08-components.typ:297, “`context name: T = e` declares it in a module, with the value it has where nothing gives another one.”

```mosaic
// p1-62a.mos
context pad: px = space.md

component App {
  consume pad
  Text("$pad")
}

// p1-62b.mos
context a: int = 1
context b: int = a + 1

component App {
  consume b
  Text("$b")
}
```

**Happens.** ``error[token.no_theme]: `md` is a token, and a constant has its value before there is a theme``, and `` error[const.not_pure]: a constant can't use the context `a` ``. Both call the context a constant.

**Should.** The code is right to refuse both. The chapter doesn't say what `e` can be.

**Correction.** After this sentence: “`e` is a constant expression.” The messages should say “the value of a context where nothing provides one” in place of “a constant”. About 4 lines in `mosaic_check`.

### 7-8.67 Code of a removed instance can run in three cases, and chapter 8 counts two

`spec`. spec/src/chapters/08-components.typ:74

08-components.typ:74, “Code of a removed instance can still run in two cases”

```mosaic
component App {
  state open = true
  Column {
    Button("close", on click => open = false)
    if open { Part() }
  }
}

component Part {
  Text("part", on disappear => print("this runs in a removed instance"))
}

test "disappear" {
  let view = render App()
  view.find(.button).click()
  expect false
}
```

**Happens.** Prints `this runs in a removed instance`: the handler of `disappear`, which 08-components.typ:68 sends during the removal.

**Should.** The code is right. There are three cases and not two.

**Correction.** “Code of a removed instance can still run in three cases: the handler of `disappear` and a `defer` during the removal, and a function value that something else has kept, …”

### 7-8.68 `bind` to a computed value of a struct gets a message about an assignment

`mosaic_check`. crates/mosaic_check/src/body/place.rs:569 (`not_a_place`) and :529, :558; crates/mosaic_check/src/body/view/bind.rs:375 (`bind_target`)

08-components.typ:214, `bind.target`: “it is a `let`, the item of a `for`, a computed value, …”

```mosaic
struct Size2 {
  w: int
  computed double: int = w * 2
}

component App {
  state s = Size2(w: 1)
  NumberField(label: "Double", value: bind s.double)
}
```

**Happens.** `error[assign.target]: this is a computed value, so nothing can be assigned to it`. Nothing is assigned in the program. With a computed value of the component it is `bind.target` (c/p1-64b.mos). `bind xs.first` gives `assign.target` and `bind.type` together.

**Should.** The code is wrong: `bind.target`, once.

**Correction.** Let `bind` say how it uses the place, and take the code of the message from that. About 6 lines. Case: `events.txt`, “what can't be bound”.

### 7-8.69 By the sentence in chapter 7, `名` and `_Good` would be lower-case names

`spec`. crates/mosaic_syntax/src/parser/naming.rs:40 (`fits`)

07-declarations.typ:271, “A name counts as upper-case if its first character is, … and as lower-case otherwise.”, with :273

```mosaic
struct 名 { n: int }
struct _Good { n: int }
struct _good { n: int }
component 部品 { Text("a") }

export component App { Column { Text("${名(1).n} ${_Good(1).n} ${_good(1).n}"); 部品() } }
```

**Happens.** `名`, `部品` and `_Good` are accepted. `_good` is a warning with the proposal `Good`.

**Should.** The code is right. By the sentence, `名` and `_Good` would be lower-case and an error, and nobody could name a type in Chinese or Japanese.

**Correction.** After 07-declarations.typ:271: “`_` at the beginning doesn't count here. A name from a script without upper-case letters fits both rows.” 2-3.9 is about components with such names, which can't have children.

### 7-8.70 For a name that a pattern binds twice, chapters 5 and 7 have different codes

`spec`. crates/mosaic_check/src/body/pattern.rs:454 (`bind`)

07-declarations.typ:199, `name.duplicate`: “two names in the same block or pattern”, against 05-expressions.typ:627, `match.duplicate_name`

```mosaic
func f() -> int {
  let (a, a) = (1, 2)
  return a
}
```

**Happens.** ``error[match.duplicate_name]: this pattern binds `a` twice``.

**Should.** The code is right. Chapter 5 has a code of its own for patterns.

**Correction.** Leave out “or pattern” in 07-declarations.typ:199.

### 7-8.71 The empty key of a table in a language file counts everywhere, and chapter 7 says something else

`spec`. spec/src/chapters/07-declarations.typ:235

07-declarations.typ:235, “what stands in the table counts only for texts inside of its declaration. There, the empty key stands for the text that has the name of the table.”

```mosaic
--- src/main.mos
export component App {
  Column {
    Text("Save")
    Save()
  }
}

component Save { Text("Save") }
--- languages/de.toml
[Save]
"" = "Sichern"
```

**Happens.** Both texts are `Sichern`, also the one in `App`, which is outside of `Save`.

**Should.** The code is right: languages.md:97 says that the empty key stands for this text “wherever it is”.

**Correction.** The last sentence: “The empty key in it stands for the text that has the name of the table, wherever that text is.”

### 7-8.72 `needs.missing` calls a template a component, and its certain fix leads into the next error

`mosaic_check`. crates/mosaic_check/src/comps/rules/purity.rs:288 (`code_needs`)

06-statements.typ:305, `needs.missing`

```mosaic
// p1-69.mos
service s { state z = 0; func n() -> int { z += 1; return z } }
func go() -> int needs { s } = s.n()
template Short for Text { set max_lines = go() }
component App { Text("a", use Short) }

// p1-69b.mos
service s { state z = 0; func n() -> int { z += 1; return z } }
func go() -> int needs { s } = s.n()
component Tag { property t: int = go(); Text("$t") }
component App { Tag() }
```

**Happens.** p1-69: ``the component `Short` doesn't have it``, though `Short` is a template. p1-69b: after the certain fix `consume s;` there is ``error[effect.not_pure]: `go` has effects, so it can't be called in pure code``.

**Should.** The refusals are right, the word and the fix are wrong.

**Correction.** Say “template”, and where the code has to be pure, report `effect.not_pure` or leave out the fix. About 8 lines. Case: `effects.txt`.

### 7-8.73 How a text with `<1>` in it is translated is written nowhere

`spec`. crates/mosaic_locale/src/files/message.rs:53, :157 (what is read as a mark; the test at :403 has `\\<1>`)

07-declarations.typ:235, “marks are written `<1>…</1>`”

```mosaic
--- src/main.mos
export component App { Text("Press <1>x</1> now") }
--- languages/de.toml
"Press <1>x</1> now" = "Drücke <1>x</1> jetzt"
--- mosaic.toml
name = "app"
version = "1.0.0"
language = "en"
```

**Happens.** `language.unused` and `language.missing`: a text that has `<1>` in it can't be translated as it is written. With the key `"Press \\<1>x\\</1> now"` it works (c/s71a).

**Should.** The code is right, but the way is written nowhere.

**Correction.** In 07-declarations.typ:235: “A `<` of the text itself that would begin a mark is written `\<` in the key and in the translation.”

### 7-8.74 Chapter 7 promises `language.pieces` for every text in a hole, and only literals get it

`spec`. crates/mosaic_check/src/language/texts.rs:183 (`in_pieces`)

07-declarations.typ:255, `language.pieces`: “Several texts for people are put together: with `+`, in a hole, …”, and :256, `language.number`

```mosaic
--- src/main.mos
export component App {
  state name = "x"
  Column {
    Text("Delete ${kind()}")
    Text(name + " files")
  }
}
func kind() -> Words = "file"
--- mosaic.toml
name = "app"
version = "1.0.0"
language = "en"
```

**Happens.** One warning, for `name + " files"`. The text from `kind()` in a hole isn't reported; a literal in a hole is.

**Should.** The code is right: languages.md:277 says “or a literal in a hole”. The chapter says more than that.

**Correction.** 07-declarations.typ:255: “with `+`, with a literal in a hole, or as a `Text` whose parts depend on a condition”. In :256, leave out `Instant`: it has no text at all, so a hole with one is an error (c/s72c).

### 7-8.75 `provide size: 5 { … }` gets three errors, and the certain fix makes it worse

`mosaic_syntax`. crates/mosaic_syntax/src/parser/foreign/block.rs:354 (`colon_block`)

08-components.typ:299, “`provide name = e { … }` is a statement among views.”

```mosaic
context size: int = 1
component Show { consume size
  Text("$size") }
export component App {
  provide size: 5 { Show() }
}
```

**Happens.** Three errors for one `:`. The certain fix “add braces” writes `provide size { 5 } { Show() }`, and then there is `` error[syntax.expected]: expected `=`, but found `{` ``.

**Should.** The code is wrong: one error with `provide size = 5 { Show() }`.

**Correction.** After `provide` and a name, propose `=` for the `:`, and don't read a block there. About 5 lines, golden test beside the others for `:`. (4.23 is about the same function with another text.)

### 7-8.76 Chapters 8 and 14 disagree about the order of the `defer`s of several `mount`s

`spec`. spec/src/chapters/08-components.typ:69

08-components.typ:69, “Run the `defer`s of every `mount` that has ended, the last `mount` first”, against 14-execution.typ:212, “The `mount` that ended last comes first”

```mosaic
component App { state on = true
  Column { Button(on click => on = !on) { "b" }
    if on { C() } } }
component C { consume clock
  mount { defer print("m1"); await clock.sleep(2s) }
  mount { defer print("m2"); await clock.sleep(1s) }
  mount { defer print("m3") }
  Text("c") }
test "all have ended" { let clock = TestClock()
  let v = render App() with { clock }
  clock.advance(5s)
  v.find(.button).click()
  expect false }
```

**Happens.** Prints m1, m2, m3. The third `mount` ended first and the first one last.

**Should.** The code follows chapter 14. Chapter 8 reads as m3, m2, m1.

**Correction.** “Run the `defer`s of every `mount` that has ended, those of the one that ended last first, and in it the last `defer` first.”

### 7-8.77 400 components inside each other are too many, and no chapter has a limit for that

`spec`, `mosaic_interp`. crates/mosaic_interp/src/exec.rs:833 (`go_deeper`), crates/mosaic_interp/src/runtime.rs:223 (`stack_limit`)

06-statements.typ:270, the limit “Calls inside each other: at least 1000”, “functions, lambdas and computed values”

```mosaic
component Nest { property n: int
  Box { if n > 0 { Nest(n: n - 1) } else { "end" } } }
export component App { Nest(n: 400) }
```

**Happens.** `error[program.too_deep]: too many calls inside each other`. With 300 it works, with 400 it doesn't, in `tree` and in `test` (c/p30d.mos to c/p30i.mos). No function is called in the program.

**Should.** The code can stay, because 300 components inside each other are enough. The specification has no limit for them, so the program would have to run.

**Correction.** A second limit after 06-statements.typ:270: “Instances inside each other: at least 200”. In the message: “too many calls or components inside each other”. 1 line.

### 7-8.78 A context in the default of a parameter gets a note that isn't true

`mosaic_check`. crates/mosaic_check/src/body/names.rs:659 (`not_consumed`)

05-expressions.typ:209, “It is an expression of the module where it is written, and sees only names of that module”

```mosaic
context c: int = 5
func f(a: int = c) -> int needs { c } = a
export component App { consume c
  Text("${f()} ${f(1)}") }
```

**Happens.** ``error[context.not_consumed]: the context `c` is used, but nothing here says that it is needed``, ``only functions with `needs`, components and services can use it``. The function has `needs { c }`. And `needs.unused` has the certain fix to remove it.

**Should.** The refusal is right, the note isn't.

**Correction.** In a default: “the default of a parameter can't use a context; read it in the body”. About 4 lines. Case: `calls.txt`.

### 7-8.79 For a module called `string`, the proposal changes the import and not the file

`mosaic_check`. crates/mosaic_check/src/collect.rs:435 (`check_reserved`), called by `bind_import` (:783)

07-declarations.typ:200, `name.reserved`, at an import

```mosaic
--- src/main.mos
import string
export component App { Text("${string.f()}") }
--- src/string.mos
export func f() -> int = 1
```

**Happens.** The proposal is `import string_value`. After `fix --all` there is `` error[import.unknown_module]: there is no module `string_value` ``.

**Should.** The refusal is right. The file needs another name, and no change in this line helps.

**Correction.** For an import, no fix but a note: “rename the file, or import its items: `import string.{f}`”. About 4 lines. Case: `files.txt`.

### 7-8.80 For two imported modules with one name, the advice of one message is the mistake of the next

`mosaic_check`. crates/mosaic_check/src/collect.rs:783 (`bind_import`), crates/mosaic_syntax/src/parser/items.rs:495 (`import`)

07-declarations.typ:103 and :199, two imported modules with one name

```mosaic
--- p2-36: src/main.mos
import a.x
import b.x
export component App { Text("${x.f()}") }
--- src/a/x.mos
export func f() -> int = 1
--- src/b/x.mos
export func f() -> int = 2

--- p2-36b: src/main.mos, with the same modules
import a.x
import b.x as other
export component App { Text("${x.f()}") }
```

**Happens.** The note says `as` gives an imported item another name: `x as other`. Done so, it is `` error[syntax.import]: only names in braces can be renamed: `import a.b.{C as D}` ``.

**Should.** The advice of one message is the mistake of the other.

**Correction.** For modules, the first note should be “import what you need from one of them: `import b.x.{f}`”. About 4 lines. Case: `files.txt`, “the same name from two files”.

### 7-8.81 `consume a.size` gets the proposal `consume a;.size`

`mosaic_syntax`. crates/mosaic_syntax/src/parser/component.rs:483 (`consume` among the members)

08-components.typ:300, “`consume name` is a member of a component.”

```mosaic
--- src/main.mos
import a
export component App {
  consume a.size
  Text("$size")
}
--- src/a.mos
export context size: int = 3
```

**Happens.** `` error[syntax.same_line]: expected an operator or a new line, but found `.` ``, `maybe: consume a;.size`. The proposal is wrong as well.

**Should.** The refusal is right. What is meant is clear, and the message should say how it is written.

**Correction.** At a `.` after the name: “a context is consumed by its name: `import a.{size}`, then `consume size`”. About 10 lines. Golden test in `mosaic_syntax`.

### 7-8.82 The proposal for a struct in the wrong case renames a parameter with the same name too, back and forth

`mosaic_syntax`. crates/mosaic_syntax/src/parser/naming.rs:104 (`report_names`)

07-declarations.typ:273, the fix of `naming.case`

```mosaic
struct point { x: int }
export func f(point: point) -> int = point.x
```

**Happens.** The struct and the parameter are renamed together, then back, and so on. After four fixes the program has `func f(Point: Point)` and still an error.

**Should.** The code is wrong: `func f(point: Point) -> int = point.x`.

**Correction.** The fix changes every word in the file that is written like the name. If the word is also declared as something else in the file, leave the fix out. About 5 lines. Case: `names.txt`, “names in the wrong case”.

### 7-8.83 `"$items.count"` and `"$self.n"` get no proposal with braces

`mosaic_check`. crates/mosaic_check/src/body/text.rs:118 (`not_describable`), crates/mosaic_check/src/body/expr.rs:311 (`self_value`)

02-lexical.typ:259, “`"$track.title"` is the value of `track`, then `.title`”

```mosaic
// p2-39a.mos
export component App {
  let items = [1, 2]
  Text("$items.count")
}

// p2-39b.mos
component App { state n = 1
  Text("$self.n") }
```

**Happens.** p2-39a proposes `"${items.map(item => "$item").join(", ")}.count"`. p2-39b has only `component.self` and no proposal.

**Should.** The refusals are right. What is meant is `${items.count}` and `${self.n}`, and people who know other languages will write it without braces.

**Correction.** If a `.` and the name of a member follow in the text, propose the braces around both. About 12 lines. Case: `strings.txt`.

### 7-8.84 For the item of a `for` over `indices`, the advice can't work

`mosaic_check`. crates/mosaic_check/src/body/place.rs:902 (`copy_of_item`)

The advice of `assign.target` for the item of a `for`

```mosaic
export component App {
  state xs = [1, 2]
  Column { for i in xs.indices { Button(on click => i += 6) { "a" } } }
}
```

**Happens.** `` name the position as well, `for (i, i) in xs.indices.enumerated()`, and write `xs.indices[i] = …` ``. Two names are the same there, and `indices` can't be changed.

**Should.** The refusal is right, the advice can't work.

**Correction.** Leave the advice out for `indices` and ranges, and take another name than that of the item. About 3 lines. Case: `events.txt`, “items of a loop are copies”.

### 7-8.85 Nothing says that a group of tokens such as `font` hides a function of the module

`mosaic_check`. crates/mosaic_check/src/body/names.rs:381 (`group_alone`)

07-declarations.typ:187, a group of tokens that hides a name of the module in a component

```mosaic
func font() -> string = "f"
export component App { Text(font()) }
```

**Happens.** ``error[name.not_a_value]: `font` is a group of tokens, not a value``, `` a token is written as `font.body` ``. Nothing says that the function `font` of the module can't be reached here.

**Should.** The refusal follows from the rule. The message should name the function.

**Correction.** If the module has something with this name: “it hides the function `font` of this module in components, so give that another name”. About 4 lines. Case: `components.txt`, “members named like token groups”.

### 7-8.86 For a wrong `source`, the proposal is the folder of `mosaic.toml` where the modules are in `src`

`mosaic_check`. crates/mosaic_check/src/package/load.rs:326 (`modules`)

07-declarations.typ:19, `source`, “the folder with the modules, relative to the package”, with `"src"` as its default

```mosaic
--- mosaic.toml
name = "p"
version = "1.0.0"
source = "app"
--- src/main.mos
export component App { Text("a") }
```

**Happens.** ``there is no folder `app` with the modules of the package``, `` maybe: use the folder of `mosaic.toml` ``, `source = "."`. The modules are in `src`, and with this proposal they would be called `src.main`.

**Should.** The refusal is right. The proposal should be `src`.

**Correction.** If `src` has modules, propose to take the line out. About 3 lines. Test: beside those for `package.file`.

## Refuted

So that nobody looks for them again:

- 10-style.typ:74 and :97, a theme without `use` inside of one with `use` (c/p1-23.mos): The program does what the chapter says. At every place one theme is in force, and `use` counts “while the theme is in force”. The themes “further up” are those that a theme extends (crates/mosaic_check/src/themes/uses.rs:175), not those around the place. What themes will mean later is decided in docs/design/themes.md.
- The note about a default that isn't shown (c/p1-25.mos): Known: docs/work/local/messages-3.md names it among the points that were left as they are (number 87).
- 10-style.typ:134, a value of a wrong type in a template is `template.property` and not `type.mismatch` (c/p1-68a.mos): Known, and corrected in the shared branch since 25 December, 13:14 UTC (docs/work/local/hunt.md): with `de9f80a0` it is `type.mismatch`.
- 10-style.typ:97 and :98, “every use of the component” against “the nearest theme that has a `use`”: The two sentences belong together: the second says which `use` counts if several themes have one. The program follows both.
- 08-components.typ:172, `event.unheard` for a view inside of a `Box` (c/p2-31.mos): The exception is about “the children of another component”, which can leave them out. `Box` is a built-in view that always shows its children, so the view is there as long as the component, and the warning is right.
- `component.endless` for `Box { App() }`: It is found (c/s43a.mos), and so are circles of two components (c/s43f.mos, c/s43i.mos). Appendix C has the code. Only the second half, with a `let`, a computed value or a function between, is confirmed.

## Sentences that hold, but that no test would notice if they broke

Searched for with patterns in the tests of the repository and not found; not every test was read.

- The programs in crates/mosaic_interp/tests/programs.rs and tests/rules/ are translated by tests/common/lower.rs and not by the checker. Run the same programs through `mosaic_check` as well and compare what they print. Several findings here lie between the two (a function of a service that gives a view, an app without a window, a default of a trait that gives a view).
- Two `mount`s of one component with two `defer`s each, which have all ended: the order in which the `defer`s run when it is removed (14-execution.typ:212).
- `bind` and a handler for the same event at one call: the new value is stored first, then the handler runs, `F(on change => seen = n, value: bind n)`.
- The target of `bind` is found when the event comes: `bind list[at]` after `at` has changed, and `bind list[1]` after the list has become shorter, which stops with `list.index`.
- The arguments of an optional event that nobody handles are evaluated all the same.
- The name of an event as a function value that is passed on: `Inner(run: retry)`.
- A handler with `await` that goes on when its view is gone.
- A computed value with `panic` that nobody reads, with every level of the optimizer.
- `defer` in an inner block of a `mount` runs at the end of that block, not at the removal.
- `self.width` and `self.height` in the `mount` of a component that shows nothing.
- A component whose root is an `if` that shows nothing now keeps its states, and its `mount` and `watch` run.
- `property b: int = a * 2` follows `a` while no argument is given, and a state with such a first value doesn't.
- `Picker<int>` and `Picker<string>` in the two branches of an `if` are two instances with states of their own.
- `semantics` in the tree that the interpreter gives: values from `semantics`, values from outside, a root that is an `if`, a `value_text` that follows a state, and `find(.checkbox, "Sure").checked` for a component with `semantics` around a `Box`. Today only the checker has cases for it.
- The programs in spec/model/scenarios with the functions, properties and computed values of each component and the items of each module in another order: the results stay the same (08-components.typ:22).
- Where an import is looked for first, with one name in several places: a module or folder of the package, then a dependency, then the library (07-declarations.typ:105 to 108).
- An import isn't passed on: what `b` imports from `a` can't be imported from `b`.
- A dependency under another name, `charts = { path = "dep" }`, and `import charts` for the module in it with the name of the dependency.
- Groups of tokens of a program stay unknown in its dependency: a `const extra` in the dependency, and a theme with a group `extra` in the program.
- Over packages: `export extend int` in a dependency, `extend T: Trait` without `export`, and an `extend` in the program that doesn't change calls inside of the dependency.
- Templates with one name for several components in another module: one import brings all that are exported (10-style.typ:130).
- A component with both `open_change` and `change`: `bind open` takes `open_change` (08-components.typ:200).
- The `watch`es and `mount`s of a service run before those of its implementation (15-async.typ:341), and the order in which services are made for `consume three, one, two`.
- The arguments of the entries of `with` and `app` are evaluated once, those of `provide` again when they change (15-async.typ:385).
- Which `provide` counts for a view that is handed on: as a slot, in a `let`, a computed value, a list, a struct, an optional, and from a lambda (15-async.typ:368).
- A handler at the root view and one at the call for the same event both run, the inner one first.
