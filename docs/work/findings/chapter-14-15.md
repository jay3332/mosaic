# Chapters 14 and 15, execution and async: where the program does something else

Two readers compared chapters 14 and 15 of the specification with the checker and the interpreter, one of them sentence by sentence, the other one with programs that try to break it. A third one tried to refute each finding, joined those that say the same, refuted 2, and took out 11 that were known already. **What stands here is what was left: 36 findings.** On 25 December 2026 all of them ran once more with `dd972407`, and what stands below is what came out.

*Serious* means that an ordinary program is accepted, and then stops, never ends or does something wrong, that a right one is refused, or that a certain fix breaks one. It is *normal* if only rarer programs get there, if little is wrong, or if a right program has no way out. *Small* are messages, rare cases, and sentences of the specification where the program is right and the sentence isn't. No correction of the compiler was tried, so how many lines one takes is an estimate.

Under each heading stand the crate and the place in the code, the sentence of the specification, a program with its commands, what happens, what should happen, and a correction. **Where the crate is `spec` or `docs`, the program is right and the text has to change.** Only 14-15.11 needs both. Many tests end with `expect false`, so that `mosaic test` fails and shows what they printed.

Names such as `c/s1f.mos` are programs in [`chapter-14-15-programs.txt`](chapter-14-15-programs.txt), whose first lines say how to unpack it. The commands run in the folder where it was unpacked, with `mosaic` in the path. Those with `python3 c/model/…` run the second implementation of the rules, and want `PYTHONPATH` to be the folder `spec/model` of the repository. **The program of 14-15.6 fills the memory, so run it only with the limit that stands in its command.**

Line numbers are those of `dd972407` too. `15:253` is line 253 of `15-async.typ` in `spec/src/chapters`, and 06, 14 and 19 are the files with these numbers. Numbers such as 7-8.4 are findings in the files of those chapters.

| | Serious | Normal | Small |
| --- | --- | --- | --- |
| `mosaic_check` | **3**: 5 to 7 | **4**: 12, 15 to 17 | **6**: 20, 30 to 34 |
| `spec` |  | **1**: 11 | **8**: 18, 19, 21 to 24, 27, 28 |
| `mosaic_interp` | **2**: 1, 4 | **2**: 8, 13 | **2**: 26, 36 |
| `mosaic_ir` | **2**: 2, 3 | **2**: 9, 10 |  |
| `std` |  | **1**: 14 |  |
| `docs` |  |  | **1**: 25 |
| `mosaic_tools` |  |  | **1**: 29 |
| `mosaic_syntax` |  |  | **1**: 35 |

In this table and the next one, 9 is 14-15.9. A finding stands once, where most of its correction belongs. These need a sentence in the specification as well: 1, 3, 4, 6, 8 to 10, 12, 14, 15, 17 (12 only if the checker stays as it is).

Files that three findings or more want to change, so that whoever works on one of them can take the others along:

| File | Here | In other chapters |
| --- | --- | --- |
| `spec/model/turns.py` | 1, 3, 8, 9, 11, 18, 19 |  |
| `crates/mosaic_check/src/body/instance.rs` | 12, 17, 30, 34 | 7-8.5, 7-8.39, 7-8.53 |
| `crates/mosaic_ir/src/text.rs` | 2, 3, 9, 10 |  |
| `crates/mosaic_check/src/body/async_.rs` | 6, 31, 32 |  |
| `crates/mosaic_check/src/comps/services.rs` | 5, 15, 20 | 7-8.16, 7-8.21, 7-8.22, 7-8.35 |
| `crates/mosaic_interp/src/runtime/tasks.rs` | 1, 8, 11 |  |

## Serious

### 14-15.1 A value that nobody needs any more stops the program: `let person = people[i]` in a list that gets shorter

`mosaic_interp`, `spec`. crates/mosaic_interp/src/runtime/changes.rs:270 (`has_changed`, called at runtime/update.rs:118 for view code and at runtime/tasks.rs:291 for watches), spec/model/turns.py:402 (`stale`), crates/mosaic_fuzz/src/machine/cells.rs:128 (`is_stale`)

14-execution.typ:128 “It is out of date if one of these cells has another version now.” and :236 “Note which of its pieces are out of date now.”

```mosaic
component App {
  state people = ["Ana", "Ben"]
  Column {
    Button(on click => people.pop()) { "less" }
    for i in 0..<people.count {
      let person = people[i]
      Text("${i + 1}. $person")
    }
  }
}
```

`mosaic check c/s1f.mos; mosaic try c/s1f.mos 'click button "less"'`

**Happens.** `check` finds nothing. The click stops the program at `people[i]`: `list.index: position 1 is outside of a list with 1 item`. The item goes away in this same pass, and nothing reads `person` any more. Without the `let` it works (c/s1g.mos). A computed value behind an `if` does the same: with `computed average = marks.sum() / marks.count` and `if !marks.is_empty { Text("$average on average") }` the program stops with `int.divide_by_zero` when `marks` gets empty (c/s1a.mos). Also `panic` in a computed value (c/s1d.mos), and `let current = items[sel]` above `if sel < items.count { Text(current) }` (c/s1e.mos). Whether it stops can depend on the order of the declarations: c/s1b.mos stops, and c/s1c.mos, with the `state` in front of the computed values, doesn't. The model stops too (`python3 c/model/stops.py`).

**Should.** The program goes on, because the value that stops isn't needed any more. Such lists are everyday code, and nothing warns. The chapter doesn't say what happens if a computed value stops only because somebody asks whether it is another one now. The model and the interpreter stop the program. Both are wrong, and the chapter has to say it.

**Correction.** In `has_changed`: if working out a computed value, `let` or default stops, answer that the code is out of date, and drop the stop. 2 or 3 lines. The piece then runs when the walk comes to it, if it is still there, and stops if it really reads the value. What is out of date is still decided at the start of the pass, as docs/work/local/hunt-arm64.md wants it. The same in both models, about 5 lines each. Sentence for 14:128: “If a computed value, a `let` or a default that code read would stop the program now, this code is out of date. The program stops only where such a value is read again.” Not built, so the change itself is not tried.

### 14-15.2 An `async computed` doesn't load again when a state of a service changes that a function of the module reads

`mosaic_ir`. crates/mosaic_ir/src/text.rs:222 (`Names::expr` ends with `_ => {}`, so `ExprKind::ServiceCell` in a function that isn't of the component is lost)

15-async.typ:253 “the cells that are named in the function, if it belongs to the same component or service, or in a function of a module or type that is called”

```mosaic
component App {
  consume session
  async computed mail = load_mail()
  Column {
    Button(on click => session.sign_in("Ana")) { "sign in" }
    Text(mail.value ?? "…")
  }
}
async func load_mail() -> string needs { session } {
  if let name = session.name { return "mail of $name" }
  return "nobody is signed in"
}
service session {
  state name: string? = none
  func sign_in(who: string) { name = who }
}
```

`mosaic check c/s8a.mos; mosaic try c/s8a.mos 'click button'`

**Happens.** The text stays `nobody is signed in` after `sign_in`, and no message comes. `load_mail` is a function of the module and reads `session.name`, but this doesn't count as an input. It is the same if a function of the component calls the one of the module (c/s8e.mos), and if a view shows `session.name` besides (c/s8d.mos). If `load_mail` stands in the component, the mail is loaded again (c/s8b.mos). A plain `computed` that calls such a function follows (c/s8c.mos), and so does a context in place of the service (c/s8g.mos).

**Should.** The mail is loaded again, as the sentence says. The code is wrong. Old data on the screen without any message is hard to find for somebody who writes programs.

**Correction.** Note the value of the service as an input of the component. The component needs a cell for it, as the checker makes one where the component names the value itself. About 20 lines. What functions of the service name stays out, as 15:254 says (c/s8f.mos). A case in crates/mosaic_ir/tests/text.rs.

### 14-15.3 An `async computed` whose call writes a state starts again without an end, if the call reads a computed value that is made from that state

`mosaic_ir`, `spec`. crates/mosaic_ir/src/text.rs:30 (`load`), :180 (`Names::named` follows computed values)

15-async.typ:255 “and not a cell that the call can write, in the same sense”

```mosaic
component App {
  state tries = 0
  computed next = tries + 1
  async computed data = load()
  Text("${data.value ?? 0}")
  async func load() -> int {
    tries = next
    return tries
  }
}
test "x" {
  let view = render App()
  expect view.text == "1"
}
```

`mosaic check c/s3a.mos; mosaic tree c/s3a.mos`

**Happens.** `check` finds nothing. The start stops with ``turn.endless: this `async computed` starts again and again, because what it leads to changes what it uses``. `tries` is no input, because the call writes it. But `next`, which is made from `tries`, is one, and it changes with it. With `func next() -> int = tries + 1` the program works (c/s3b.mos). In c/s3c.mos, a list that is loaded page by page with `computed page = items.count / 2`, nothing says so: its test wants `2 items` after 5 seconds and finds `10 items`, because one page after the other is loaded.

**Should.** One run, as with the function. The rule exists so that a call can write what it reads. A computed value is only a name for what it is made from. The code follows the words of the rule, so the rule is wrong.

**Correction.** A computed value is an input itself and is compared by its value. What it is made from isn't an input, unless the call can write something of it. Then the cells that it names count in its place, without those that the call writes. About 20 lines in `load`, which also correct 14-15.9. The same in spec/model/turns.py and crates/mosaic_fuzz/src/machine/inputs.rs:63, and in 15:253 and :255.

### 14-15.4 `window.close()` in the second window closes the first one, and with it the whole program

`mosaic_interp`, `spec`. crates/mosaic_interp/src/intrinsics/services.rs:95 (`close_window(0)`) and :99 (`set_title(0, …)`)

15-async.typ:437 (`window`: `set_title`, `close`, `open_url`) with 20-apps.typ:111 “Each window has its own scene, focus, size” and :112 “When the last one is closed, or the first one, the program ends.”

```mosaic
app Main {
  window Editor { Text("the work of a day") }
  window Settings { Panel() }
}
component Panel {
  consume window
  Button(on click => window.close()) { "Close" }
}
```

`mosaic check c/u1a.mos; mosaic try c/u1a.mos 'click button "Close"'`

**Happens.** `in the window Settings`, `closed the window`, `the program has ended`. The button in the second window closes the first one, and with it the whole program. `window.set_title` has the same fixed number in the code. That is by reading: `try` prints the title and doesn't say which window gets it (c/u1c.mos).

**Should.** Only Settings closes. No sentence says which window is meant. `focus.to` means the instance that calls, and `window.width` the window of the instance. Nobody who writes a button “Close” wants to close another window. The C generator does it in this way already (crates/mosaic_c/src/views/gesture.rs:389, `mos_window_in`).

**Correction.** Find the component that calls as `request_focus` does (runtime/events.rs:345) and give its `inst().window` to both functions of the platform, which take a number already. If no component calls, it is the first window. About 10 lines. Sentence for 15:437: “`set_title` and `close` mean the window in which the calling instance is, or the first one if a service calls them by itself.”

### 14-15.5 The code of a service that leaves a function to its implementations isn't checked by itself: programs pass and then stop, wrong ones pass, and a right one is refused

`mosaic_check`. crates/mosaic_check/src/comps/services.rs:58-78 (the loop that checks such a service passes over it at :66, because :141 has set `is_checked` for the first implementation), :404-420 (`service_cell_type` then works out the value as a constant, which doesn't know `x`, and takes the error back), crates/mosaic_check/src/comps/rules/purity.rs:111 (`does[…].effects` of a body that was never looked at)

15-async.typ:335 “Its members work like those of a component” and :339 (implementations): the own code of a service that leaves something open

```mosaic
// c/t5a.mos
app Main { provide s = I(); window Main { App() } }
component App {
  consume s
  Column { Text("${s.shown}"); Button(on click => s.up()) { "up" } }
}
service s {
  state x = 1
  computed shown = x + 1
  func up()
}
service I for s { func up() { x += 1 } }

// c/t6a.mos
app Main { provide s = I(); window Main { App() } }
component App {
  consume s
  Button(on click => s.up()) { "x" }
}
service s {
  state n = 1
  func up() { n += 1 }
  func save()
}
service I for s {
  func up() { n -= 1; print("$n") }
  func save() { }
}

// c/t7a.mos
component App {
  consume s
  Button(on click => print("${s.go()}")) { "x" }
}
service s {
  func go() -> int = "text" + missing
  func up()
}
service I for s {
  func go() -> int = 1
  func up() { }
}
```

`mosaic check c/t5a.mos; mosaic tree c/t5a.mos; mosaic check c/t6a.mos; mosaic check c/t7a.mos`

**Happens.** c/t5a.mos: `check` has no problems, and the start stops with `program.unsupported: the checker has reported this as wrong` at `s.shown`. It works with a type, `computed shown: int = …` (c/t5b.mos). `state first = x + 1` fails in the same way (c/t5e.mos), and `let a: string = s.shown` is accepted (c/t5c.mos). c/t6a.mos: a right program is refused with ``effect.not_pure: this changes `n`, which pure code can't do``, and the label `this has no effects` stands at `n += 1`. The other way round, a view may call `s.next()`, whose body changes a state (c/t6c.mos). c/t7a.mos: `"text" + missing` has no problems. Without the implementation the mistakes are reported (c/t5d.mos, c/t7b.mos), and if nothing is left open c/t6b.mos works.

**Should.** The code of a service is checked by itself, once, whether somebody implements it or not. Its types and effects are known from there.

**Correction.** Run the loop :58-78 before the implementations (:43), for each service that has code and no default implementation, and set `is_checked` there. The implementations then take the code over quietly, and :404 finds the type. 5-8 lines. Besides, a net below it: if `check` has reported no error and the program holds an `ExprKind::Error`, it says so instead of `no problems`. About 10 lines. Cases in crates/mosaic_check/tests/cases/services.txt and effects.txt.

### 14-15.6 `clock.sleep(1s)` without `await` in an endless loop fills the memory, and `check` says nothing

`mosaic_check`. crates/mosaic_check/src/body/async_.rs:25 (`start`)

15-async.typ:91 “alone as a statement … This is allowed only in code that doesn't wait”

```mosaic
component App {
  consume clock
  state n = 0
  mount { while true { n += 1; clock.sleep(1s) } }
  Text("$n")
}
```

`mosaic check c/w15a.mos; (ulimit -v 2000000; mosaic try c/w15a.mos 'wait 1s')`

**Happens.** `check` has no problems. The program starts one task after the other without any time passing until the memory is full: `memory allocation of 256 bytes failed`, exit code 134, with a limit of 2 GB. Without a limit it would take what the computer has (not tried). An endless loop that starts nothing is stopped with `program.interrupted: this doesn't end, or needs far too long` (c/w15g.mos), this one isn't. With `await clock.sleep(1s)` it works (c/w15b.mos). In a handler `check` is silent too (c/w15h.mos), and so it is without a loop: `mount { clock.sleep(1s); n = 1 }` (c/w15e.mos).

**Should.** `check` says that the `await` is missing. People who come from languages where `sleep` waits will write this. In an `async func` the same line is the error `async.forgotten` (c/w15f.mos). In a `mount`, `watch` or handler without another `await` nothing is said.

**Correction.** A warning with the fix `await` in two cases: a call that only waits (`clock.sleep`, `clock.frame`) stands alone, or a call of an async function stands alone in a `while true` without a `break` in which nothing waits. 10-15 lines, and a sentence behind 15:99. That the interpreter has no stop for a full memory is known (chapter-5-6.md).

### 14-15.7 The certain fix for `store.n` inside of the service `store` makes a program that never starts, and `check` accepts a service that needs itself

`mosaic_check`. crates/mosaic_check/src/body/unknown.rs:16 (`not_consumed`, its fix at :74-85), crates/mosaic_check/src/services/mod.rs:290 (`circles` leaves the own service out), :337 (`service_circles`)

15-async.typ:388 `service.cycle` “Implementations on the same level, or default implementations, need each other in a circle to be made.”

```mosaic
// c/m28f.mos
component App {
  consume store
  Text("${store.get()}")
}
service store {
  state n = 0
  func get() -> int = store.n
}

// c/s12a.mos
service a {
  consume a
  state n = 1
  func f() -> int = a.n
}
export component App {
  consume a
  Text("${a.f()}")
}
```

`mosaic fix c/m28f.mos; mosaic check c/m28f.mos; mosaic tree c/m28f.mos; mosaic check c/s12a.mos; mosaic tree c/s12a.mos`

**Happens.** c/m28f.mos has the error `context.not_consumed` at `store.n`, with the certain fix “add `store` to `needs`”. After `mosaic fix`, `check` has no problems, and the program can't start any more: ``service.cycle: the implementation of `store` needs itself to be made, through the services that it uses``. c/m28g.mos is the same with a function that changes something. With `store.n += 1` (c/m28a.mos) there is also `state.not_owner`, whose note asks for a function in `store` that does it, and this is that function. c/s12a.mos says `consume a` itself: `check` finds nothing, and `tree` stops with `service.cycle`.

**Should.** Inside of the service the state is called `n`, so the fix takes away `store.`. A default implementation that needs its own service is a circle of one, and `check` reports it. A fix that is called certain must not lead to a program that never starts.

**Correction.** 1. In `not_consumed`: if the code belongs to the default implementation of the service that is named, say that its members are used by their names here, and offer to remove `store.`. About 10 lines. 2. `service_circles` counts a service among its own needs, because nothing is outside of a default implementation. About 5 lines. An implementation in `app`, `with` or `provide` still gets the one outside (c/s12c.mos and c/s12d.mos work). The correction of 7-8.23 looks at more levels and doesn't reach this.

## Normal

### 14-15.8 An `async computed` stops the program because of a computed value that its function names but doesn't read

`mosaic_interp`, `spec`. crates/mosaic_interp/src/runtime/tasks.rs:399 (`start_load`), :375 (`load_is_due`)

15-async.typ:271 “Remember the values of the inputs.” and :265

```mosaic
component App {
  state marks: List<int> = []
  computed average = marks.sum() / marks.count
  async computed report = write_report()
  Text(report.value ?? "")
  async func write_report() -> string {
    if marks.is_empty { return "nothing yet" }
    return "$average"
  }
}
test "x" {
  let view = render App()
  expect view.text == "nothing yet"
}
```

`mosaic check c/s2a.mos; mosaic tree c/s2a.mos`

**Happens.** `check` finds nothing. The start stops with `int.divide_by_zero` at `marks.sum() / marks.count`. `write_report` returns before it reads `average`. But the name stands in it, so `average` is an input, and its value is remembered before the call. With `func average() -> int` it works (c/s2b.mos). `computed current = items[sel]` stops with `list.index` in the same way (c/s2c.mos).

**Should.** The text is `nothing yet`. A name that stands in the code decides when the load starts again. It shouldn't decide whether the program stops.

**Correction.** An input that can't be worked out counts as a value of its own: the same as itself, and different from all others. 5-8 lines. Sentence for 15:271: “If the value of an input would stop the program, this is remembered in its place. The program stops only where the call reads it.” The same in spec/model/turns.py and mosaic_fuzz.

### 14-15.9 An `async computed` loads again although the computed value that it uses has stayed the same

`mosaic_ir`, `spec`. crates/mosaic_ir/src/text.rs:180 (`Names::named` goes on into a computed value)

15-async.typ:253 “and so on through all functions, lambdas and computed values that these name”, against 14-execution.typ:130 “So a computed value whose result stays the same doesn't make anything out of date.”

```mosaic
component App {
  state text = "a"
  computed query = text.trim()
  async computed found = search(query)
  Button(on click => text += " ") { "$query" }
  async func search(what: string) -> int {
    print("search \"$what\"")
    return 1
  }
}
test "x" {
  let view = render App()
  view.find(.button).click()
  view.find(.button).click()
  expect false
}
```

`mosaic try c/s6a.mos 'click button' 'wait 3s'; mosaic try c/s6c.mos 'click button' 'wait 3s'`

**Happens.** `search "a"` is printed at the start and again after the click, though `query` is `a` as before. If the search takes a second, the running one is cancelled and sent again (c/s6c.mos). If `query` goes to another component as a property, there is one search (c/s6b.mos).

**Should.** One search. People write `computed query = text.trim()` for this, and 14:130 promises it for all other code. The interpreter does what 15:253 says, so the sentence is wrong.

**Correction.** A computed value is an input itself and is compared by its value, together with the exception for cells that the call writes (14-15.3), about 20 lines for both. Sentence for 15:253: “A computed value is an input itself. What it is made from isn't one, unless the call can write something of that. Then the cells that it names count in its place.” The same in spec/model/turns.py and mosaic_fuzz.

### 14-15.10 What a `filter` with a lambda chooses by `self.width` is made for the wrong width first, and loads its data

`mosaic_ir`, `spec`. crates/mosaic_ir/src/text.rs:218 (`ExprKind::Closure` counts only for inputs or if it is declared)

14-execution.typ:141 “Bodies of handlers and lambdas count as code of their own.”, against docs/design/language.md:539 “so that the wrong ones are never made”

```mosaic
component App {
  Box(width: 300px) { Table() }
}
component Table {
  Row(width: 100%) {
    for from in [0, 600].filter(from => 1px * from < self.width) key from { Part(from: from) }
  }
}
component Part {
  property from: int
  async computed rows = load()
  Text("${rows.value ?? 0}")
  async func load() -> int { print("load the part from $from"); return 1 }
}
test "x" {
  let _ = render App()
  expect false
}
```

`mosaic tree --size 1280x800 c/s4a.mos; mosaic tree --size 1280x800 c/s4b.mos; mosaic tree c/s4c.mos`

**Happens.** In a window that is wider than 600px, `load the part from 0` and `load the part from 600` are printed. The second part is made for the width of the window, loads its data, and is removed after the first layout. With `.filter(fits)`, where `fits` is a function of the component with the same text, only the first is loaded (c/s4b.mos). `let f = () => self.width > 350px` with `if f() { … } else { … }` loads both branches (c/s4c.mos).

**Should.** Only the first one. language.md is right: `filter` with a lambda is how everybody writes it, and a name for the function must not change what is loaded. The model counts lambdas already (spec/model/turns.py:415).

**Correction.** Lambdas count and handlers don't. Take the condition away at :218, 1 line, and correct the comment at :21-22 and the test `a_function_that_is_given_away_counts` (crates/mosaic_ir/tests/text.rs:315). Sentence for 14:141: “A lambda in it counts too. The body of a handler is code of its own.”

### 14-15.11 The `watch` of an item that goes away in the same turn stops the program

`spec`, `mosaic_interp`. crates/mosaic_interp/src/runtime/tasks.rs:291 and :294 (`look_at_watches`), :375 (`load_is_due`)

14-execution.typ:56-58 (watches and `async computed` come before the views are updated)

```mosaic
service store {
  state items = ["a", "b"]
  func drop_last() { items.pop() }
}
component App {
  consume store
  Column {
    Button(on click => store.drop_last()) { "remove the last one" }
    for i in 0..<store.items.count { Item(i: i) }
  }
}
component Item {
  property i: int
  consume store
  Text(store.items[i])
  watch store.items[i] { print("changed $i") }
}
test "x" {
  let view = render App()
  view.find(.button).click()
  expect view.text == "remove the last one\na"
}
```

`mosaic check c/s5a.mos; mosaic try c/s5a.mos 'click button'`

**Happens.** `list.index: position 1 is outside of a list with 1 item` at `watch store.items[i]`. The item goes away in the same turn, but its `watch` is looked at before the views are updated. The same with an input of an `async computed` (c/s5c.mos). Without the `watch` it works (c/s5b.mos).

**Should.** The program goes on, because the item isn't there any more at the end of the turn. `Text(store.items[i])` in the same component is fine, and nobody can see why the line below it isn't. The interpreter does what the chapter says, so this is a decision for the chapter.

**Correction.** Proposal: if the value of a `watch` or of an input would stop the program, it is left out in this round. The views are updated, and then it is looked at again. The program stops only if the instance is still there. A sentence in the steps at 14:56-58, about 15 lines in the interpreter and 10 in the model. Not tried.

### 14-15.12 `.value` and `.reload()` of an `async computed` in a service can't be used from outside

`mosaic_check`, `spec`. crates/mosaic_check/src/body/instance.rs:474 (`load_member`, only for cells of the own component)

15-async.typ:244 “Two more things can be written after the name.” with :335 “Its members work like those of a component”

```mosaic
service cart {
  async computed prices = load()
  async func load() -> int { return 1 }
}
component App {
  consume cart
  Column {
    Text("${cart.prices.value ?? 0}")
    Button(on click => cart.prices.reload()) { "again" }
    if cart.prices is .loading { "loading" }
  }
}
```

`mosaic check c/s7a.mos`

**Happens.** `` type.unknown_member: `Load<int, never>` has no member `value` ``, and the same for `reload`. The service has to pass both on by hand, with `computed shown: int = prices.value ?? 0` and `func again() { prices.reload() }` (c/s7b.mos). Only a comment in std/core/types.mos says that both exist only where the `async computed` is written. docs/guide/from-react.md:67 sends people who know React Query to an `async computed` in a service. docs/design/language.md:669 leaves `async computed` out of what a service may have.

**Should.** `cart.prices.value` and `cart.prices.reload()` work, as `cart.prices is .loading` does. A view of such a service has to show the last value and offer another try, so everybody needs them there.

**Correction.** Let `load_member` find the `async computed` of a service too: the last value as one more value of the interface, and `reload` as a call in the instance of the service, with the effect that a function of the service has. Perhaps 40 lines in mosaic_check and mosaic_ir, not tried. If it stays as it is, a sentence at 15:244 “Both exist only in the component or service that declares it”, and a note in the message. In both cases `async computed` goes into language.md:669.

### 14-15.13 A program that waits 20,000 times with `clock.sleep(0s)` when it starts is stopped, as if it were a test

`mosaic_interp`. crates/mosaic_interp/src/runtime/drive.rs:20 (`MOMENTS`) and :47 (`settle_now`), called at crates/mosaic_interp/src/tools/session.rs:203 and from crates/mosaic_preview/src/preview.rs:112

15-async.typ:179 “Timers that become due while other timers fire wait until the platform had an opportunity to handle input and paint.”

```mosaic
export component App {
  consume clock
  state done = 0
  Text("$done")
  mount {
    for i in 1..20000 {
      done = i
      await clock.sleep(0s)
    }
    print("counted to $done")
  }
}
```

`python3 c/terminal.py c/s9a.mos 8; mosaic tree c/s9a.mos; python3 c/terminal.py c/s9b.mos 8`

**Happens.** `mosaic run` prints `error: the program goes on and on without any time passing`, and the screen stays at 19999 (c/terminal.py runs the program in a terminal of its own and prints what is seen last). `tree` gives `turn.endless`. If the `mount` begins with `await clock.sleep(300ms)`, the same loop goes on (c/s9b.mos). So the stop hits only what a program does at its start.

**Should.** It counts to 20000. `clock.sleep(0s)` is the way to do long work in pieces, and the platform can paint between two of them. The stop after 10 000 rounds is a rule for the clock of a test (19-tests.typ:76).

**Correction.** For a program that runs for somebody, `settle_now` returns after a few rounds without a stop, and the program goes on in the normal loop, as it does later. Tests and `tree` keep the stop. 5-10 lines.

### 14-15.14 `random.int` stops the program for a range of more than 2^31 numbers, and its numbers make no sense if `high` is less than `low`

`std`, `spec`. std/core/services.mos:47

15-async.typ:430 (`random`; `int` isn't described there) and the comment “A whole number from `low` to `high`, both possible.” in std/core/services.mos

```mosaic
component App {
  consume random
  state n = 0
  Button(on click { for _ in 1..50 { n = random.int(-2147483648, 2147483647) } }) { "roll" }
}
test "x" {
  let view = render App()
  view.find(.button).click()
}
```

`mosaic test c/s14a.mos; mosaic test c/s14b.mos`

**Happens.** The test stops in the library: `` float.to_int: `floor` of 2433363436.535192 isn't an `int` ``. The same for -1500000000 to 1500000000 (c/s14c.mos). Halves of the range work (c/s14d.mos). If `high` is less than `low`, the numbers make no sense: 400 calls of `random.int(5, 1)` give 2, 3 and 4, and never 5 or 1 (c/s14b.mos).

**Should.** Every pair of `int`s gives a number. If `high` is less than `low`, it is `low`. `random.int(0, -1)` gives 0 today already, so nothing changes for `random.int(0, items.count - 1)` with an empty list.

**Correction.** 4 lines in place of 1: `let at = self.float() * max(float(high) - float(low) + 1.0, 1.0)`, then `if at < 2147483648.0 { return low + at.floor() }`, then `return low + 2147483647 + 1 + (at - 2147483648.0).floor()`. Tried as a function of a component (c/s14e.mos): with the seed of a test it gives 4, 5, 6, 3, 3, 5 for 1 to 6, as `random.int` does (c/s14f.mos) and 19-tests.typ:91 says, and 5000 numbers of the whole range come without a stop. Sentence for 15:430: “`int(low, high)`: a whole number from `low` to `high`, each equally likely. If `high` is less than `low`, it is `low`.” By reading, `local/library-4` changes this line so that large ranges work, and the numbers for `high` less than `low` stay as they are.

### 14-15.15 An implementation can put a `state` in the place of an `async computed`, and then the code of the service stops the program

`mosaic_check`, `spec`. crates/mosaic_check/src/comps/services.rs:430 (`no_state` asks only for a `state`), :464 (`same_values`)

15-async.typ:340 “A `state` or computed value of the interface must keep its type. … and a computed value can become a `state`.”

```mosaic
app Main { provide s = I(); window Main { App() } }
component App {
  consume s
  Column { Text("${s.last()}"); Button(on click => s.again()) { "again" } }
}
service s {
  async computed x = load()
  func last() -> int = x.value ?? 0
  func again() { x.reload() }
  async func load() -> int { return 1 }
}
service I for s { state x: Load<int, never> = .ready(9) }
```

`mosaic check c/t9a.mos; mosaic tree c/t9a.mos`

**Happens.** `check` has no problems. The start stops with `program.unsupported: the checker has reported this as wrong` at `x.value ?? 0`. The code of the service uses `x.value` and `x.reload()`, and a `state` has neither. If only others read `s.x`, it works (c/t9b.mos).

**Should.** `service.signature` at `state x`: an `async computed` stays one. A rule that looks into the functions of the service would be worse, because a new line in the service could then break each implementation. A fake loses nothing: it writes `async func load() -> int { return 9 }`.

**Correction.** In `no_state`, treat an `async computed` of the service like a `state`, with a message of its own. About 10 lines. Sentence for 15:340: “An `async computed` stays one, because functions of s can use its `value` and `reload`.” 7-8.21 doesn't cover this. By reading, `local/attack-7-8-fixes-4` (4810b01af) changes the same sentence to “The other two can become any kind of value”, which would allow this program. An `async computed` has to be left out there.

### 14-15.16 `return spawn f()` is accepted in a function without a result type, and the caller doesn't wait for the task

`mosaic_check`. crates/mosaic_check/src/body/stmt.rs:636 (`no_result` lets `Ty::Task(_)` pass)

15-async.typ:93 “It can't be used for anything else.” and :102 `async.task_value` “A task is used as an argument, a result, a part of a value, or for an operator.”

```mosaic
component App {
  consume clock
  Button(on click { await go() }) { "x" }
  async func go() { return spawn tick() }
  async func tick() { await clock.sleep(1s); print("tick") }
}
```

`mosaic check c/t19a.mos; mosaic test c/t19g.mos`

**Happens.** `check` has no problems. The same in a handler (c/t19c.mos) and for `let t = spawn tick(); return t` (c/t19d.mos). With a result type it is reported (c/t19b.mos). The caller doesn't wait for the task that it seems to get: c/t19g.mos prints `the handler goes on` before `tick`.

**Should.** `async.task_value`, as with a result type.

**Correction.** Report a task in `no_result`, with `await` as the fix. About 5 lines.

### 14-15.17 `watch store.n needs { store }` is refused although it says what it needs

`mosaic_check`, `spec`. crates/mosaic_check/src/comps/members.rs:55-57 (`watched_value` doesn't get the `needs`, `started_block` does), crates/mosaic_check/src/body/instance.rs:159

15-async.typ:352 “or by `needs { payments }` at a function, `watch`, `mount` or handler, for this code only”, docs/design/language.md:675

```mosaic
component App {
  Button(on click => print("x")) { "up" }
  watch store.n needs { store } { print("n is ${store.n}") }
}
service store { state n = 1 }
```

`mosaic check c/t20a.mos`

**Happens.** ``context.not_consumed: the service `store` is used, but nothing here says that it is needed``, at `store.n` in front of `needs { store }`. If only the body uses the service, it works (c/t20b.mos).

**Should.** It is accepted. The `watch` says what it needs in the same line. The value and the body belong to one member, so one `needs` is enough for both.

**Correction.** Give `needs` to `watched_value` too. About 8 lines. Sentence for 15:352: “For a `watch`, this is its value and its body.”

## Small

### 14-15.18 View code depends on what it has read (chapter, model) or on what its text names (interpreter), so things are made in another order

`spec`. crates/mosaic_interp/src/runtime/update.rs:111-124 (`begin`, with the dependencies from crates/mosaic_interp/src/plan/reads.rs), spec/model/turns.py:402

14-execution.typ:128 “Code depends on the cells that it read when it ran last” and :236, against the interpreter

```mosaic
component App {
  state open = true
  state show = false
  state k = 0
  Column {
    Button(on click { open = false; k = 1 }) { "close" }
    if open { Text("old", on disappear => show = true) }
    if show && k > 0 { Panel(name: "first") }
    if !open { Panel(name: "second") }
  }
}
component Panel {
  property name: string
  async computed content = load()
  Text("$name ${content.value ?? 0}")
  async func load() -> int { print("load $name"); return 0 }
}
```

`mosaic try c/t17a.mos 'click button'; mosaic try c/t17b.mos 'click button'; python3 c/model/order.py`

**Happens.** The interpreter prints `load first`, `load second`. The model prints `load second`, `load first`, which is what the chapter says: `show && k > 0` has read only `show`, so the change of `k` doesn't count when the pass begins. The interpreter counts every cell that the text names. With `computed c = show && k > 0` and `if c` (c/t17b.mos) it prints the order of the model.

**Should.** One order for all. It is better to change the chapter: view code depends on what its text names. An implementation can then decide it before the program runs, as it does for sizes and inputs, and all targets do the same. For somebody who writes programs only the order inside of one turn changes.

**Correction.** Sentence for 14:128: “View code depends on the cells that its text names, directly or in functions that it calls, whatever ran last. A computed value counts as one cell.” The same for pieces in the model, about 10 lines, and this program as a scenario. If the chapter stays, the interpreter has to remember what each piece has really read, about 30 lines.

### 14-15.19 By the rules, a run that was cancelled while it waited for a task goes on when that task ends

`spec`. spec/model/turns.py:492 (`finish`), :507 (`cancel`)

15-async.typ:191 “Set the state of k to cancelled, and take it out of the ready queue.” and :142 (T-End)

```mosaic
component App {
  consume clock
  state n = 0
  async computed load = fetch(n)
  Button(on click => n += 1) { "add" }
  watch show(load) { print("load is ${show(load)}") }
  async func fetch(n: int) -> int {
    let t = spawn rest(20ms)
    await t
    print("after $n")
    return n
  }
  async func rest(time: Duration) { await clock.sleep(time) }
}
func show(l: Load<int, never>) -> string = match l {
  case .ready(n) => "ready $n"
  case _ => "loading"
}
test "x" {
  let clock = TestClock()
  let view = render App() with { clock }
  clock.advance(10ms)
  view.find(.button).click()
  clock.advance(100ms)
  expect false
}
```

`mosaic test c/s11a.mos; python3 c/model/cancelled.py`

**Happens.** The interpreter prints `after 1`, `load is ready 1`. The model prints `load is ('ready', None)`, `after 1`, `load is ('ready', 1)`. A run that was cancelled while it waited for a task (`await t`) is woken when that task ends, and ends with nothing. The rules allow this: T-End puts everybody into the ready queue who has nothing left to wait for, also a cancelled task.

**Should.** The interpreter is right. A run that was cancelled never gives a value.

**Correction.** Sentence for 15:191: “Set the state of k to cancelled, take it out of the ready queue, and out of for(t) of every task t that it waits for.” In turns.py, `finish` passes over cancelled tasks, 1 or 2 lines. mosaic_fuzz does it already. This program as a scenario.

### 14-15.20 An implementation can have a function of its own without a body, and the program stops at its call

`mosaic_check`. crates/mosaic_check/src/comps/services.rs:186 (the own members of the implementation are taken as they are)

15-async.typ:339 “and can't leave anything open itself”

```mosaic
service a { func f() }
service I for a {
  func f() { extra() }
  func extra()
}
component App {
  consume a
  Button(on click => a.f()) { "x" }
}
test "x" {
  let view = render App() with { a: I() }
  view.find(.button).click()
}
```

`mosaic check c/s13b.mos; mosaic test c/s13b.mos; mosaic check c/s13a.mos; mosaic check c/s13c.mos; mosaic test c/s13c.mos`

**Happens.** `check` has no problems. A click stops the test with ``program.unsupported: `I.extra` has no behavior``. If `extra` gives an `int` and `f` too (c/s13a.mos), `check` has a message, but about something else: ``effect.not_pure: `extra` has effects, so it can't be called in pure code``. With the change that it proposes, `needs { }` at `f` in the service (c/s13c.mos), `check` has no problems again, and the click stops the test.

**Should.** An error at `func extra()`, which says that it needs a body. 7-8.22 has the same for a function that the service declares. Its correction puts names of the service into `missing` and doesn't reach a function that only the implementation has.

**Correction.** At services.rs:186, report each own function without a body. About 6 lines, together with 7-8.22. By reading, `has_bodies` on `local/attack-7-8-fixes-3` (5abccc432) does this already. A case in crates/mosaic_check/tests/cases/services.txt.

### 14-15.21 Where a call of an `async` function may stand without `await` or `spawn`: `let _ = save()` in code that waits, and `save()` in a test

`spec`. crates/mosaic_check/src/body/async_.rs:25 (`start`), crates/mosaic_check/tests/cases/events.txt (“a task that may fail, where nothing can wait”)

15-async.typ:90 “in `let _ = f()`, which starts the task and says that nobody waits for it” and :91 “and tests in which an `await` stands”

```mosaic
// c/s15a.mos
component App {
  consume clock
  Button(on click { let _ = save(); await clock.sleep(1s) }) { "Save" }
  async func save() { print("saved") }
}

// c/s15b.mos
async func save() { print("saved") }
test "x" { save() }
```

`mosaic check c/s15a.mos; mosaic check c/s15b.mos; mosaic check c/s15c.mos`

**Happens.** `async.forgotten` for all three. 15:90 allows `let _ = save()` everywhere, but the checker refuses it in code that waits. 15:91 counts only tests in which an `await` stands, but the checker counts all tests, for `save()` and for `let _ = save()` (c/s15c.mos). In a handler without an `await`, `save()` alone is accepted (c/s15d.mos). `let _ = spawn save()` is accepted everywhere (c/v32b.mos).

**Should.** The checker is right, and crates/mosaic_check/tests/cases/events.txt decides the first on purpose. In code that waits, a call without a word looks like a forgotten `await`, and the message finds this mistake. A test can always wait.

**Correction.** Two sentences. 15:90: “in `let _ = f()`, in code that doesn't wait. … In code that waits, this is written `let _ = spawn f()`.” 15:91: “outside of `async` functions and lambdas and of tests, and outside of handlers, `watch` and `mount` in which an `await` stands.”

### 14-15.22 Chapter 14 names only the last window for the end of the program, and says “all in one turn” and “each window is a turn”

`spec`. crates/mosaic_interp/src/runtime/windows.rs:325 (`close`), :348 (`end`)

14-execution.typ:225 “When the last window is closed, or the platform asks the program to end, the windows are removed from the last to the first, and then the services, …, all in one turn. Each window is a turn.”, against 20-apps.typ:112 and docs/design/language.md:828

```mosaic
app Main {
  window First { Panel(name: "first") }
  window Second { Panel(name: "second") }
}
component Panel {
  consume window
  property name: string
  mount { print("$name made"); defer print("$name gone") }
  Button(on click => window.close()) { name }
}
```

`mosaic try c/t17c.mos 'click button "first"'`

**Happens.** `second gone`, `first gone`, `the program has ended`. This is right by chapter 20 and language.md, where closing the first window ends the program. Chapter 14 names only the last window. It also says “all in one turn” and “Each window is a turn” one after the other.

**Should.** Chapter 14 says what chapter 20, language.md and the interpreter say.

**Correction.** Sentence for 14:225: “When the last window or the first one is closed, or the platform asks the program to end, the windows are removed from the last to the first, each in a turn of its own. Then the services are removed, from the last to the first in the tree, all in one turn.”

### 14-15.23 The log of a scenario lacks a line, because the model was told that an `async computed` has no inputs

`spec`. spec/model/check_turns.py:799, crates/mosaic_interp/tests/model.rs:55-64, crates/mosaic_js/tests/views.rs:74

15-async.typ:253 (cells that the function names are inputs), against spec/model/scenarios/things_that_wait_for_a_size.mos

```mosaic
component App {
  state n = 20
  Column {
    Button(on click => n = 30) { "30" }
    Cell(number: n)
  }
}
component Cell {
  property number: int
  async computed content = make()
  Text("${content.value ?? 0}")
  async func make() -> int { print("make cell $number"); return 1 }
}
test "x" {
  let view = render App()
  view.find(.button).click()
  expect false
}
```

`mosaic test c/t18a.mos; python3 c/model/number_is_an_input.py`

**Happens.** The program prints `make cell 20`, `make cell 30`. The same component stands in the scenario, and there the line `make cell 30` is missing in the log, because the model was told that the `async computed` has no inputs: `Load((), …)`. Two tests of implementations pass over the difference. With `Load(("number",), …)` the model prints the line too (c/model/number_is_an_input.py makes this change and runs the scenario).

**Should.** The log has the line, and no test needs an exception.

**Correction.** Write `Load(("number",), …)`, write the log of the scenario again, and take both exceptions out. 2 lines changed, about 20 lines less.

### 14-15.24 What a context gives to code of a removed instance is written nowhere

`spec`. crates/mosaic_interp/src/runtime/cells.rs:42-46 (a context is read from the one who provides it)

14-execution.typ:222 “The cells of a removed instance keep their last values.” and :113 (`consume` of a context: “What the provider's expression gives now”)

```mosaic
context unit: int = 0
component App {
  state n = 1
  state open = true
  state kept: () -> void = () => {}
  Column {
    provide unit = n {
      if open { Child(n: n, on give(f) => kept = f) }
    }
    Button(id: "close", on click => open = false) { "close" }
    Button(id: "more", on click => n += 1) { "more" }
    Button(id: "call", on click => kept()) { "call" }
  }
}
component Child {
  property n: int
  event give(f: () -> void)
  consume unit
  Text("$unit")
  mount { give(() => print("property $n, context $unit")) }
}
test "x" {
  let view = render App()
  view.by_id("call").click()
  view.by_id("close").click()
  view.by_id("more").click()
  view.by_id("call").click()
  expect false
}
```

`mosaic test c/t19e.mos; mosaic test c/t19f.mos`

**Happens.** The first click on `call` prints `property 1, context 1`. After `Child` is removed and `n` has changed, the same function prints `property 1, context 2`. The property keeps its last value and the context doesn't. If the `provide` goes away too, the context keeps its last value (c/t19f.mos).

**Should.** The interpreter is fine: the value of a context belongs to the instance that provides it. The chapter leaves it open, and another implementation could keep the old one.

**Correction.** Sentence for 14:222: “A context isn't among these cells. Such code gets what its `provide` gave last, also if this was after the instance was removed.” It belongs beside 7-8.52.

### 14-15.25 language.md says that a resumed task is a turn of its own, and it goes on in the same turn

`docs`. crates/mosaic_interp/src/runtime/turns.rs:191 (all ready tasks go on in the round)

docs/design/language.md:687 “A turn is caused by one event, timer, finished operation, or resumed task.”

```mosaic
component App {
  consume clock
  state step = 0
  Text("$step")
  watch step { print("step $step") }
  mount {
    let t = spawn work()
    await t
    step = 2
  }
  async func work() {
    await clock.sleep(10ms)
    step = 1
  }
}
test "x" {
  let clock = TestClock()
  let _ = render App() with { clock }
  clock.advance(10ms)
  expect false
}
```

`mosaic try c/t20c.mos 'wait 1s'`

**Happens.** Only `step 2` is printed. The task that waited for `work` goes on in the same turn, before any `watch`. The chapter (14:55), the model and the interpreter agree. By language.md the resumed task would be a turn of its own, and `step 1` would come first.

**Should.** It stays as it is, and language.md changes. language.md isn't right here: a turn for each resumed task would show what lies between two lines of a program.

**Correction.** Sentence for language.md:687: “A turn is caused by one event, timer or finished operation. A task that waited for another task goes on in the same turn, before any `watch`.”

### 14-15.26 505 computed values that need each other stop the program, and chapter 6 promises 1000

`mosaic_interp`. crates/mosaic_interp/src/runtime.rs:229 (`stack_limit: 1 << 20`), crates/mosaic_interp/src/exec.rs:833 (`go_deeper`)

06-statements.typ:270 “A program can have 1000 calls of functions, lambdas and computed values active at the same time.”

```mosaic
// c/w16_505.mos, which `python3 c/chain.py 505` writes in full
component App {
  state c0 = 1
  Button(on click => c0 += 1) { "$c505" }
  computed c1 = c0 + 1
  computed c2 = c1 + 1
  // and so on, one line for each number, up to
  computed c505 = c504 + 1
}
```

`python3 c/chain.py 500 > c/w16_500.mos; mosaic tree c/w16_500.mos; python3 c/chain.py 505 > c/w16_505.mos; mosaic tree c/w16_505.mos`

**Happens.** 500 computed values that need each other work. 505 stop with `program.too_deep: too many calls inside each other`. The interpreter reaches its limit for the stack first.

**Should.** 1000, as the chapter promises.

**Correction.** 1000 need about twice as much as today, so `3 << 20` is enough, if all threads that run programs have so much. Not tried. Or the chapter gives computed values a smaller number of their own. 7-8.77 has the same for components inside each other.

### 14-15.27 Code after `defer` can't wait, and the chapter doesn't say so

`spec`. crates/mosaic_check/src/body/async_.rs:28 (`!frame.in_defer`), :131 (`can_wait`)

15-async.typ:91 (a call alone “only in code that doesn't wait”) and :99 `async.no_wait`

```mosaic
component App {
  consume clock
  Button(on click { defer { spawn tick() }; await clock.sleep(1s) }) { "x" }
  async func tick() { await clock.sleep(1s) }
}
```

`mosaic check c/m32a.mos; mosaic check c/v32d.mos`

**Happens.** `` async.no_wait: code after `defer` can't wait, so it has no use for `spawn` ``. The certain fix writes `defer { tick() }`, which is accepted although an `await` stands in the handler (also c/v32d.mos). By 15:91 `tick()` alone isn't allowed in such a handler, and 15:99 doesn't name `defer` among the places that can't wait.

**Should.** The checker is right. Code after `defer` runs at the end of its block, and nothing can wait there. The fix does what is meant.

**Correction.** Sentence for 15:91: “Code after `defer` doesn't wait, whatever is around it.” And `defer` in the list at 15:99.

### 14-15.28 A property can take the place of a computed value of the service, and the chapter names only a `state`

`spec`. crates/mosaic_check/src/comps/services.rs:430 (`no_state` looks only at a `state` of the service)

15-async.typ:340 “and a computed value can become a `state`”

```mosaic
app Main { provide s = I(size: 7); window Main { App() } }
component App {
  consume s
  Text("${s.size}")
}
service s { computed size: int = 1 }
service I for s { property size: int }
```

`mosaic check c/t38a.mos; mosaic tree c/t38a.mos`

**Happens.** A property in the place of the computed value is accepted, and the text shows 7. The chapter names only a `state`.

**Should.** It stays. `I(size: 7)` is a short way to write a fake for a test.

**Correction.** Sentence for 15:340: “and a computed value can become a `state` or a property.” By reading, `local/attack-7-8-fixes-4` (4810b01af) says this already: “The other two can become any kind of value”.

### 14-15.29 `mosaic try` and `mosaic tree` change the height of the window before the first action, and a `watch` sees it

`mosaic_tools`. crates/mosaic_tools/src/stage/trying/mod.rs:173-176 (`grow`, at :646), crates/mosaic_tools/src/stage/mod.rs:168 and :215 (`fit`)

docs/design/language.md:332 (`watch` “Doesn't run at creation”), in `mosaic try` and `mosaic tree`

```mosaic
component App {
  watch window.height { print("height ${window.height / 1px}") }
  Box(width: 100%, height: 50px)
}
```

`mosaic try c/x43a.mos 'wait 1s'; mosaic tree c/x43a.mos`

**Happens.** `try` prints `height 50` and `height 844` before the first action. `tree` prints `height 50`. The tools make the window as high as its content first, and `try` then makes it as high as a phone. The program sees each step. With an `app` no `height` is printed (c/x43d.mos).

**Should.** Nothing is printed, because nobody has changed the window.

**Correction.** Leave out `fit` where `grow` follows, and begin with the final height. About 5 lines. For `tree`, which needs `fit`, a sentence in its help.

### 14-15.30 Messages for an `async computed` that isn't a call offer an `await` that can't stand there

`mosaic_check`. crates/mosaic_check/src/body/expr.rs:94-121, crates/mosaic_check/src/body/instance.rs:384-421 (`load`; at :394-406 it returns without looking at the call)

15-async.typ:246 `load.call` “The expression of an `async computed` isn't a call of an async function.”

```mosaic
component App {
  property a: bool = true
  async computed k = if a { f() } else { g() }
  Text("${k.value ?? 0}")
  async func f() -> int { return 1 }
  async func g() -> int { return 2 }
}
```

`mosaic check c/m21a.mos; mosaic check c/m21e.mos; mosaic check c/m21d.mos; mosaic check c/m21f.mos`

**Happens.** `async.task_value` twice, with the note “its result, an `int`, is there after `await`, which `async` functions and handlers can do”. But `await` can't stand here. The same for `load() ?? 0` (c/m21e.mos), `load().value + 1` (c/m21j.mos) and `if let i = id { load(i) } else { none }` (c/m21l.mos). For a block, the proposal is `run(() => { … })` around an `await`, which only leads to other errors (c/m21d.mos). `(await http.get(…)).value` gets two errors and no way out (c/m21k.mos). `async computed page = await http.get(…)` gets the right fix, and beside it the wrong certain fix “remove `http`”, because the call behind `await` is never looked at (c/m21f.mos).

**Should.** `load.call` for all of them, with one note: put this into an `async` function, and call that here.

**Correction.** While the value of an `async computed` is checked, a task that is used as a value is `load.call` with this note. After an `await` is reported, check the call behind it quietly, so that `http` counts as used. About 15 lines.

### 14-15.31 Messages for `spawn`: a certain fix that leaves a `)` behind, and proposals that lead to the next error

`mosaic_check`. crates/mosaic_check/src/body/async_.rs:315-318 (the parentheses are taken off) and :338 (the place of the fix ends at the operand inside of them)

15-async.typ:101 `async.operand`, messages for `spawn`

```mosaic
component App {
  consume clock
  Button(on click { spawn (async () => { await clock.sleep(1s); print("x") }); await clock.sleep(1s) }) { "x" }
}
```

`mosaic check c/m23a.mos; mosaic fix c/m23a.mos; mosaic check c/m23b.mos; mosaic check c/m23c.mos; mosaic check c/m21c.mos`

**Happens.** The certain fix “remove `spawn`” also takes the `(` away and leaves a `)` behind. `check` says `mosaic fix repairs 1`, and `mosaic fix` changes nothing. For `spawn { … }` the proposal is `spawn run(() => { … })` around an `await`, which is an error too (c/m23b.mos). For `t.cancel()` it is `(await t).cancel()`, and a task has no such function (c/m23c.mos). `spawn (tick(), tick())` gets an `await` inside of the tuple proposed, twice (c/m21c.mos).

**Should.** For the first two: `spawn (async () => { … })()`, which works (c/m23d.mos). For `cancel`: nothing cancels a task from outside, it ends with the instance it belongs to. For the tuple: one `spawn` for each call.

**Correction.** Keep the place of the whole expression for the fix. Offer the call of an `async` lambda for a lambda or block, and add a note for `cancel` and for tuples. About 15 lines.

### 14-15.32 A missing `await` in a handler gets no fix

`mosaic_check`. crates/mosaic_check/src/body/expr.rs:107 (`can_wait`) and :130 (`computed_word`), with crates/mosaic_check/src/body/async_.rs:138 (`could_wait`)

15-async.typ:102 `async.task_value`, message for a missing `await`

```mosaic
component App {
  consume clock
  state n = 0
  Button(on click => n = load()) { "$n" }
  async func load() -> int { await clock.sleep(1s); return 1 }
}
```

`mosaic check c/m24a.mos; mosaic check c/m24b.mos; mosaic check c/m24e.mos`

**Happens.** The error comes without a fix, also with braces (c/m24d.mos). If another `await` stands in the handler (c/m24e.mos), or in a `mount` (c/m24c.mos), `await` is offered. `state data = load()` gets no fix either (c/m24b.mos), though `computed data = load()` is offered `async computed` (c/m24f.mos).

**Should.** `await` is offered in each handler, because a handler may wait. For the `state`: `async computed data = load()`.

**Correction.** Use `could_wait` at :107, and let `computed_word` also find the word `state`. 5-8 lines.

### 14-15.33 A `Result` that is used as its value gets no help, and a `Load` does

`mosaic_check`. crates/mosaic_check/src/body/members.rs:420 (only `Load`; `member_of_loaded` at :504), crates/mosaic_check/src/body/mismatch.rs:520

15-async.typ:431-433 (`http` and `files` give a `Result`), messages for a `Result` that is used as its value

```mosaic
component App {
  consume http
  state text = ""
  Column {
    Button(on click { let r = await http.get("https://example.com"); text = r.body }) { "x" }
    Text(text)
  }
}
```

`mosaic check c/m22e.mos; mosaic check c/m22f.mos; mosaic check c/m22g.mos`

**Happens.** `` type.unknown_member: `Result<Response, HttpError>` has no member `body` ``, and not a word more. `text = r` behind `await files.read(…)` gets only `type.mismatch` (c/m22f.mos), and `r.lines()` only `type.unknown_member` (c/m22g.mos). For a `Load` in the same places the checker names all cases and `.value`.

**Should.** The same help as for a `Load`: “it has worked or failed: `match r { case ok(r) => …; case error(e) => … }` handles both, and `r.value?.body` is `none` if it has failed”. The second is accepted (c/m22d.mos).

**Correction.** The same two places for a `Result`. About 15 lines.

### 14-15.34 The note for a `Load` proposes `case failed(e)` also where nothing can fail

`mosaic_check`. crates/mosaic_check/src/body/instance.rs:325 (`how_to_read` doesn't know the type)

15-async.typ:242, T-Load: “Any other result is `ready`, and the case `failed` is impossible.”, against the note for a `Load`

```mosaic
component App {
  async computed n = load()
  Text("${n + 1}")
  async func load() -> int { return 1 }
}
```

`mosaic check c/m30f.mos; mosaic check c/m30e.mos; mosaic check c/m30c.mos`

**Happens.** The note proposes `match n { case loading => …; case ready(n) => …; case failed(e) => … }` for a `Load<int, never>` (also c/m30g.mos and c/s7a.mos). Who writes this gets the warning `match.unreachable: no value can match this` at `failed(e)` (c/m30e.mos). Beside it: `await page` for a `Load` has the certain fix “remove `await`”, after which `p` is still the `Load` and not the response (c/m30c.mos).

**Should.** No `case failed(e)` if nothing can fail. For `await page`, the note about `match` and `.value`, and no certain fix.

**Correction.** Give `how_to_read` the type, and leave out the third case if its error is `never`. About 3 lines, and as many for `await`.

### 14-15.35 `watch {`, `onMount {` and `emit done()` get proposals that lead nowhere

`mosaic_syntax`. crates/mosaic_syntax/src/parser/postfix.rs:351-357 (a capital letter for any word), parser/lambda.rs:100, parser/primary.rs:553-560, parser/recover.rs:746-762, parser/stmt.rs:232-257; the good notes are in crates/mosaic_check/src/suggest/values.rs:131-136

Messages for what people write at first in the place of `mount`, `watch`, `async func`, an event and `with` (15-async.typ:95, :335 and :349-354)

```mosaic
// c/m26a.mos
component App {
  state n = 0
  Button(on click => n += 1) { "$n" }
  watch { print("$n") }
}

// c/m29b.mos
component App { Sub(on done => print("x")) }
component Sub {
  event done()
  Button(on click { emit done() }) { "x" }
}
```

`for f in m26a m26b m26c m26d m26e m26f m27a m27b m27c m27d m27e m28b m28c m28d m28e m29a m29b; do mosaic check c/$f.mos; done`

**Happens.** `watch {` gets “write `Watch`”. The same comes for `onMount {` (c/m26b.mos), `effect {` (c/m26c.mos), `unmount {` (c/m26f.mos), `async mount {` (c/m26e.mos) and `consume { clock }` (c/m28e.mos), each time with a capital letter. `onMount(…)` and `useEffect(…)` get a good note (c/m26h.mos, c/m26i.mos). `emit done()` becomes `emit; done()` or `emit, done()` (c/m29b.mos, c/m29a.mos), `consume store as s` becomes `consume store; as; s` (c/m28d.mos), `with { Fake() }` becomes `with { Fake,() }` (c/m28c.mos), and `on click => async { await … }` becomes `async await …` (c/m27a.mos). No help at all: `watch n (new, old) {` (c/m26d.mos), `on click async {` (c/m27b.mos), `await a, b` (c/m27c.mos), `func async load()` (c/m27d.mos), `async load() -> int` (c/m27e.mos), `with { store = Fake() }` (c/m28b.mos).

**Should.** The word of Mosaic: `mount { … }`, `watch x { … }`, `defer` in a `mount` for the end, no `async` at a handler or `mount`, `async func load()`, `await (a, b)`, an event is called by its name (`done()`), `consume store` without another name, `with { store: Fake() }`.

**Correction.** At postfix.rs:351, look first whether the word is one of those in suggest/values.rs, or `watch`, `mount`, `consume` or `needs` itself, and say how it is written. A few such words at the other places. About 40 lines. The file for chapters 9 and 10 has the same place for `Semantics`.

### 14-15.36 `turn.endless` doesn't say where, if two `mount`s send the router back and forth

`mosaic_interp`. crates/mosaic_interp/src/runtime/frames.rs:104-107 (`make_frame`), :182 (`greet` starts the `mount`s and doesn't set `begun`)

14-execution.typ:62 `turn.endless`, message without a place

```mosaic
app Main {
  route "/" => A()
  route "/b" => B()
  window Main { Router() }
}
component A {
  consume router
  mount { router.replace("/b") }
  Text("a")
}
component B {
  consume router
  mount { router.replace("/") }
  Text("b")
}
```

`mosaic tree c/m30a.mos`

**Happens.** `turn.endless: what the program does after a layout leads to another layout, without an end`, without a line of the program. Each of the two `mount`s sends the router to the route of the other one.

**Should.** The stop names the `mount` that began last. For a handler, a `watch` and an `async computed` the place is there.

**Correction.** Set `begun` in `greet`, as `begin_handler` does (runtime/turns.rs:142). About 5 lines. Another small one from the same programs, in mosaic_check: `clock.sleep(0.5)` is offered `0.5ms`, and `0.5s` is what people mean (c/m30b.mos).

## Refuted

So that nobody looks for them again:

- `focus.to` doesn't find a view: In c/s10a.mos the field belongs to a child, and docs/design/language.md:606 says that only views of the calling component are found. With the `id` at the call it works (c/s10b.mos, c/s10c.mos). A view that a function of the module makes is known: 9-10.44.
- `let n = 0` and then `n += 1` has no fix: The certain fix “make `n` a `var`” is there (c/m30d.mos).

## Known already

These were found here too, and stand in other files:

- 7-8.4: A function that is kept in a state and reads another state leaves old values on the screen.
- 7-8.5: A helper of an implementation takes the place of a function of the module in the code of the service. c/t7c.mos, where the helper of one implementation hides that another one lacks it, is corrected with it.
- docs/work/local/ports.md, no. 3, named in 7-8.25: A function of a service with type parameters can't be run (c/t8a.mos, c/t8b.mos).
- 7-8.21: An implementation puts a state in the place of a function.
- 7-8.23: Two services that need each other through `app` or `with` are found only at the start. A service that needs itself is new: 14-15.7.
- 7-8.36: An implementation in `app` that uses its own service passes `check` and doesn't start (c/s12b.mos).
- 7-8.9: A component makes a service with a call and keeps it.
- 7-8.16: An implementation changes the default of a parameter.
- 7-8.34: `needs` at a handler.
- 7-8.48: `service.missing` for exported components without an `app`.
- 7-8.40: Functions can't read `dark`.

## Tests that are missing

Some of them would have found what stands above. The others are for sentences that hold today, where no test would notice if they broke. Where a program is named, its output was compared with what stands at its end.

- The views aren't updated before no `watch` and no `async computed` starts any more (14:58): a block whose condition is true only between two watches is never made. c/t_views_wait_until_nothing_starts.mos prints only `--`.
- Several `async computed` of one component start in the order of their declarations, at the start and after a change (14:57). c/t_loads_in_the_order_of_their_declarations.mos prints `one 0`, `two 0`, `one 1`, `two 1`.
- Limits at their edge: a frame with 100 turns passes and one with 101 stops with `turn.endless` (14:62; c/t_a_frame_with_100_turns.mos, c/t_a_frame_with_101_turns.mos). 10 000 rounds of a test clock at one time pass and 10 001 stop (19:76; c/t_ten_thousand_moments.mos, c/t_ten_thousand_and_one_moments.mos).
- The order while views are updated (14:240-252): the old block of an `if`, `match` or slot goes before the new one is made (c/t_the_old_block_goes_first.mos, c/t_a_slot_gets_another_view_or_the_same.mos), new items of a `for` are made before the walk goes through the kept ones (c/t_new_items_before_kept_ones.mos), and what depends on the name of a kept item runs in the same pass (c/t_names_of_a_kept_item_in_the_same_pass.mos).
- A root view that waits for a size (14:155): the empty box has the width that the call gives. c/t_a_box_with_given_sizes_stands_for_the_root.mos prints `300`, `200`, `wide 300`, `narrow 200`.
- `resize` comes when the size of the instance is known: `resize 200 own 200`, `resize 300 own 300` (c/t_resize_comes_after_the_sizes.mos). Width and height of a window change in one turn (c/t_resize_sets_both_in_one_turn.mos).
- `blur` of the views around a field that is removed comes in a later turn, after the `watch` (c/t_blur_outer_because_removed.mos).
- Focus: the last of two calls in one turn counts, also if it is `focus.clear()` (c/t_focus_last_call_counts.mos, c/t_focus_last_call_counts_clear.mos), and the focus moves after the watches of the turn (c/t_focus_to_later_turn.mos).
- `map_async` with an empty list, with `at_once: 0`, and with more at once than there are items (15:97; c/t_map_async_edges.mos). Only `at_once: 2` has a test.
- `clock.sleep` with NaN, a negative and an infinite time (c/t_strange_times.mos): the first two end like 0, and the last one never ends.
- `.value` keeps the last value while a later run has failed (15:244; c/t_failed_keeps_the_value.mos).
- Functions among the inputs of an `async computed` never differ (c/t_functions_in_inputs_never_differ.mos prints `load 0` once).
- A default implementation sees what `app` or `with` gives, and not a `provide` further inside (15:374; c/t_a_default_service_sees_the_app_level.mos, c/t_a_default_service_sees_what_with_gives.mos).
- An operation of the platform doesn't end inside of the turn that starts it, also if its answer is there at once (c/t_operation_finishes_after_turn.mos). What a cancelled task waited for is dropped (c/t_dropped_operation.mos).
- After a stop nothing runs any more, no `defer` and no `disappear` (06:213), but for `on stop` of the app (14:320): with the stop in a handler, in a `defer`, and in the `defer` of a cancelled task (c/t_stop_in_handler_no_defers.mos, c/t_stop_in_defer.mos, c/t_stop_in_defer_of_cancelled.mos).
- Code that would stop isn't run if the block around it goes in the same pass (c/t_stop_in_condition_that_goes.mos, c/t_stop_in_child_that_goes.mos). c/s1a.mos, c/s1b.mos, c/s1d.mos, c/s1e.mos and c/s1f.mos belong beside them once 14-15.1 is corrected.
- `return` in a `mount`: the `defer`s that were reached still wait until the instance goes (c/t_return_in_mount.mos prints `--`, `first`).
- Two routes that show the same component: going from one to the other makes a new instance with a new state (c/t_two_routes_with_one_component.mos: `mount a`, `end a`, `mount b`).
- An `async` lambda of an instance that is gone goes on as a part of the task that awaits it (c/t_waits_for_a_cancelled_task.mos prints `got 1`).
- The end of a program with two open windows, by closing the first one (c/t17c.mos). The test `windows_share_services` closes them one by one.
- The random programs couldn't find 14-15.1, 14-15.3, 14-15.8 and 14-15.9: those of spec/model have no computed values, no code that can stop and no functions of the module, and those of crates/mosaic_fuzz are compared with a model that does the same as the interpreter there. Once both models are corrected, the first ones need such code: a division or `list[i]` that can stop, computed values that stay the same, and functions of the module with `needs { … }`.
- A stop inside of `arrange` or `paint`: it is reported with its place, and no `defer` and no `disappear` runs any more (14:314; c/t_stop_in_arrange.mos, c/t_stop_in_paint.mos).
- What the operands around an `await` read, if a state changes while it waits: in `n + await slow(5) + n` the first `n` is the old one and the last the new one (05-expressions.typ:61). c/t_operand_before_await.mos prints `16`, for 1 + 5 + 10.
