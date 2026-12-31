#import "../lib/spec.typ": *

= Async and services <async>

The first half of this chapter defines tasks: code that waits without holding up the program. The second half defines services, through which a program reaches everything outside of it.
Both use the configurations and turns of #sec("execution").

== Tasks <async-tasks>

A #term[task] is one run of code that can wait. Each call of an `async` function or lambda makes one, and so does each run of a handler, `watch`, `mount` or test. A task is in one of these states:

#table(
  columns: (auto, 1fr, 1fr),
  table.header[State][Meaning][Next],
  [running], [Its code runs now], [waiting, ended],
  [waiting], [It has reached an `await` that isn't over], [ready, running, cancelled],
  [ready], [What it waited for is over, and it is in the ready queue], [running, cancelled],
  [ended], [Its code has ended, and its value is known], [none],
  [cancelled], [Nothing of it will run again], [none],
)

*Owners.* Every task has an owner, which cancels it when it is removed. The #term[current instance] of a piece of code is

- for the functions, handlers, `watch`, `mount` and lambdas of a component or service, the instance they belong to, also if something else calls them;
- for a function of a module or a type, the current instance of the code that called it;
- in a test, outside of what it renders, the test.

A call that is awaited is a part of the task that awaits it, whatever it calls. The call of an `async computed` counts as awaited by the instance that has it (#sec("async-load")).
Every other task belongs to the instance whose function it runs: the current instance of the code of this function. So a function of a component gives a task of the component, one of a service a task of the service, and one of a module or a type a task of the current instance of the code that called it. The same holds for `spawn`.

In other words, a component's own tasks end with the component, also while they wait for a function of a service. What it has asked a service to do, without waiting for it, goes on.

#example[After a click, the note is saved, though the form is gone by then: the task belongs to `notes`. With `await notes.save(text)` it would be a part of a task of the form, and `sent()` would have to come after it.
```mosaic
import std.ui.{Button}

component Form {
  event sent()
  consume notes
  state text = ""
  Button(
    on click {
      notes.save(text)
      sent()                                 // the owner removes the form
    },
  ) { "Save" }
}
service notes {
  consume clock
  state all: List<string> = []
  async func save(text: string) {
    await clock.sleep(400ms)
    all.push(text)
  }
}
```]

=== Calls <async-calls>

The type of a call of an `async` function is that of a task. It is written $code("task") T$ here, but can't be written in a program.

#rules(
  infer(
    inline: true,
    name: "T-Async-Call",
    $Gamma tack f : code("async") #code("(")S_1, ..., S_n#code(")") code("->") T$,
    $Gamma tack e_i : S_i$,
    $Gamma tack f#code("(")e_1, ..., e_n#code(")") : code("task") T$,
  ),
  infer(inline: true, name: "T-Await", $Gamma tack e : code("task") T$, $Gamma tack code("await") e : T$),
  infer(
    inline: true,
    name: "T-Await-All",
    $Gamma tack e_i : code("task") T_i$,
    $n >= 2$,
    $Gamma tack code("await") #code("(")e_1, ..., e_n#code(")") : #code("(")T_1, ..., T_n#code(")")$,
  ),
  infer(
    inline: true,
    name: "T-Spawn",
    $Gamma tack f#code("(")...#code(")") : code("task") T$,
    $Gamma tack code("spawn") f#code("(")...#code(")") : code("task") T$,
  ),
)

In words: calling an async function gives a task, `await` gives its result, and `await` of a tuple waits for several tasks and gives a tuple of their results. `spawn` takes a call and gives its task.

A call $f(...)$ of an async function can stand in four places:

+ after `await`, also as a part of a tuple there;
+ after `spawn`, or as the body of a lambda that is short for an async one (#sec("expressions-lambdas"));
+ in `let _ = f()`, in code that doesn't wait. This starts the task and says that nobody waits for it, and that it doesn't matter whether it fails. In code that waits, it is written `let _ = spawn f()`;
+ alone as a statement, or as the body of a lambda whose result is `void`, in code that doesn't wait. The task is started and its result dropped.

Code that waits is that of `async` functions and lambdas, of tests, and of handlers, `watch` and `mount` in which an `await` stands outside of lambdas. Code after `defer` doesn't wait, whatever is around it.

A name with the type of a task, as in `let t = spawn f()`, can be awaited, any number of times, and can be used in lambdas. It can't be used for anything else.

`await` can stand in `async` functions and lambdas, in tests, and in the blocks of `watch`, `mount` and handlers. In a `key` handler that gives a value it can't, because the value is needed at once (#sec("input-keys")), and neither can it after `defer`.

*Waiting for many.* `items.map_async(change, at_once: n)` is an async function of lists. It gives the list of the results of `change(item)`, in the order of the items. It works like this: $min(max(n, 1), code("items.count"))$ tasks are started one after the other. Each of them takes the next item that none has taken, awaits `change(item)`, and does the same again until there is no item left. The call ends when all of these tasks have ended. They belong to it, so they are cancelled with it.

#error-rule("async.no_wait")[`await` or `spawn` stands where code can't wait: in a function or lambda that isn't `async`, in a `key` handler that gives a value, after `defer`, or where code must be pure.]
#error-rule("async.forgotten")[In code that waits, an async function is called without `await` and `spawn`. The compiler offers both as fixes.]
#error-rule("async.no_pause", severity: "warning")[In code that doesn't wait, a function of `clock` that only waits stands alone. Or a `while true` that no `break`, `return` or `?` leaves starts tasks and has no `await`. The compiler offers `await` as a fix.]
#error-rule("async.operand")[`await` stands before something that isn't a task or a tuple of tasks, or `spawn` before something else than a call of an async function.]
#error-rule("async.task_value")[A task is used as an argument, a result, a part of a value, or for an operator.]

#example[
```mosaic
import std.ui.{Button}

component Backup {
  consume files, clock
  state busy = false

  Button(on click => save()) { "Save" }       // starts a task of this instance

  async func save() {
    busy = true
    defer busy = false
    let slow = spawn clock.sleep(1s)
    let (a, b) = await (files.read("a.txt"), files.read("b.txt"))
    if a is .ok && b is .ok { await write("both") }
    await slow                                // busy for at least a second
  }
  async func write(name: string) needs { files } {
    let done = await files.write(name, "…")
  }
}
```]

=== The first of several, and limits <async-first>

`first` of the module `std.tasks` takes two to four functions `async () -> T`, the works, and gives a `T`:

+ It calls the works in order. Each of them runs up to its first wait.
+ When a work ends, it has won, and `first` gives its result. This is decided by the end alone: an `.error` is a result like others.
+ In the same step, before any other code runs, the other works are cancelled (#sec("async-cancellation")), the one that was started last first. Works that haven't been called yet never are.

If two works could go on at the same moment, the order of timers and tasks decides which one ends first, as it does without `first`. The works belong to the call of `first`, so they are cancelled with it. A task that has a name isn't a part of the work that awaits it, and goes on.

`within(limit, work)` calls `work` and gives its result, or `none` if `work` hasn't ended after `limit`. It means #code("first(async () => await work(), async () => { await clock.sleep(limit); return none })"), so a work that sleeps exactly for `limit` and nothing else ends in time.

#example[
```mosaic
import std.tasks.{within}
import std.ui.{Button}

component Weather {
  consume http, clock
  state said = ""

  Button(on click => {
    let answer = await within(5s, () => http.get("/weather")) else {
      said = "It took too long"
      return
    }
    said = if answer is .ok { "Here it is" } else { "It didn't work" }
  }) { "Ask $said" }
}
```
]

=== Until something holds <async-until>

`until(holds)` of the module `std.tasks` calls `holds`, a function `() -> bool`. If it gives `true`, `until` ends at once, and no other code runs in between. Otherwise it waits:

+ `holds` is called again in each round of each turn, when no task is ready any more and before the watches (#sec("execution-turns")). So what holds only in the middle of a handler isn't seen.
+ Of several calls that wait, only one ends at a time: the one that has waited longest among those whose condition holds. The task that awaits it goes on in the same step. The others are asked again when that task has ended or waits, and no other task is ready.

So after `await until(holds)`, `holds()` is still `true`. If the call of `until` is a part of something else that is awaited, as a work of `first`, the task around that goes on later, and other code can run before.

The code of a test runs outside of turns (#sec("tests-running")). While it, or something that it awaits, waits with `until`, `holds` is called again each time when the program has nothing left to do. So there it can be about what a view shows. If nothing can happen any more and it doesn't hold, the test stops (#code-ref("test.waits")).
What the test starts with `spawn` goes on in turns, like the program. It can look at views there, which show what they did when they were updated last, but not do anything with them.

#error-rule("async.until_constant")[Nothing that the condition of an `until` reads can change: it reads no state, property, context or token, and of services only the time.]

#example[Of the clicks, one sends at a time, in the order of the clicks.
```mosaic
import std.tasks.{until}
import std.ui.{Button}

component Sender {
  consume http
  state is_sending = false
  state sent = 0

  Button(on click {
    await until(() => !is_sending)
    is_sending = true
    defer is_sending = false
    let _ = await http.get("/send")
    sent += 1
  }) { "Sent $sent" }
}
```
]

=== How tasks run <async-running>

A configuration has for each task $k$ a record $K(k)$ with its owner, its state and what is left to run. $op("left")(k)$ is the number of tasks that $k$ still waits for, and $op("for")(k)$ is the sequence of tasks that wait for $k$, in the order in which they began to.

#algorithm("Start a task", takes: [an owner and a call])[
  + Evaluate the arguments of the call.
  + Make a task with the state _running_, and run the code of the function at once, until it ends or waits.
  + If it waits now, the owner is removed, and the call isn't part of an `await`, cancel it (#rule("T-Late")).
  + Go on with the code that made the call.
]

As transitions of the tasks and the ready queue, $conf(K, Q)$:

#step($conf(K, Q)$, $conf(K[k |-> ("running", e)], Q)$, name: "T-Start", when: $k "is new, and" e "is called"$)
#step($conf(K[k |-> ("running", code("await") (k_1, ..., k_n))], Q)$, $conf(K[k |-> ("running", (v_1, ..., v_n))], Q)$, name: "T-Await-Now", when: $"each" k_i "has ended with" v_i$)
#step($conf(K[k |-> ("running", code("await") (k_1, ..., k_n))], Q)$, $conf(K[k |-> ("waiting", ...)], Q)$, name: "T-Await-Wait", when: $op("left")(k) > 0; k "joins " op("for")(k_i) "of each" k_i "that has not ended"$)
#step($conf(K[k |-> ("running", v)], Q)$, $conf(K[k |-> ("ended", v)], Q dot.c R)$, name: "T-End", when: $R "is the part of " op("for")(k) "whose " op("left") " is now" 0$)
#step($conf(K, [k] dot.c Q)$, $conf(K[k |-> ("running", (v_1, ..., v_n))], Q)$, name: "T-Resume", when: $"a turn takes" k "from the queue"$)
#step($conf(K[k |-> ("waiting", ...)], Q)$, $conf(op("cancel")(k, K), Q)$, name: "T-Late", when: $"the owner of" k "is removed, and no task awaits its call"$)

In words: a call runs until its first wait before the caller goes on. `await` doesn't wait if everything it needs has ended. When a task ends, those that wait for nothing else go to the end of the ready queue, in the order in which they began to wait. #Sec("execution-turns") says when tasks are taken from the queue.

- In `await (f(), g())`, `f` is started first and runs until it waits or ends. Then `g` is. The task goes on when the last of them has ended.
- A task whose value nobody awaits ends without a trace. This includes a `Result` that is an error.
- A function without any `await` that is called with `await` never waits. No other code runs between the call and what follows it.

#example[`first` and `second` are printed in this order, in the same turn. A wait for `t` later goes on at once.
```mosaic
import std.ui.{Button}

component Two {
  consume clock
  Button(on click {
    let t = spawn clock.sleep(1s)
    let wait = async (name: string) => {
      await t
      print(name)
    }
    spawn wait("first")
    await wait("second")
    await t
  }) { "Go" }
}
```]

== Waiting for the world <async-await>

An async function without a body, such as `clock.sleep`, starts an #term[operation]: something that the platform does while the program goes on.
The task that called it waits for the operation. When the operation has finished, this is the cause of a turn, in which the task continues with the result.

- Even if the result is known at once, an operation finishes in a later turn. So `await clock.sleep(0s)` always waits.
- Two operations that finish are two turns, also if both finish at the same moment.
- An operation of a foreign function works in the same way (#sec("interop-extern")).

*Timers.* `clock.sleep(d)` in a turn with the time $t$ is due at $t + max(0, d)$. If `d` is NaN it is due at $t$, and if it is infinite, never. The turn happens at that time or later. `clock.until(m)` is a `sleep` for the time from now to the moment $m$, so what waits for moments that are a second apart doesn't fall behind.
Timers that become due while other timers fire wait until the platform had an opportunity to handle input and paint.

#choice[How much later than its time a timer fires depends on the platform. It never fires earlier than its time, by the clock that `clock.now()` shows.]

`clock.frame()` finishes at the start of the next frame (#sec("execution-layout")). It gives the time from the turn of the call to that frame, and never less than 0. The turn that it causes has the time of the frame, so in a loop, `frame()` gives the time between two frames. A task that waits for it makes a frame needed.
The next frame is the first one with a later time than the last frame before the call. So if two windows are painted at the same moment, this is one frame for a loop, not two.

== Work in the background <async-background>

`in_background(work)` starts an operation that gives the value of `work()`. While it runs, turns go on. What may be in `work` is said in #sec("statements-background").

- _The value_ is the one that `work()` has in the turn of the call, at the moment of the call. Every variable, cell, token and fact about the surroundings that `work` reads, directly or through functions and computed values, is what it is then. What changes later isn't seen.
- _It arrives_ as the cause of a later turn, like the result of every operation. Works begin in the order of their calls. In which order they arrive isn't said.
- _If `work` stops_, the program stops in the turn in which the value would have arrived, with the same code and place.
- _`print`_ in `work` shows its lines in that turn, in their order and before anything else happens.
- _If the operation is dropped_ (#sec("async-cancellation")), a work that hasn't begun doesn't begin, and one that runs is given up. Then there is no value, no stop and no line of `print`. A foreign function that has been called goes on to its end.
- A work has the same limits for calls inside each other and for memory as a turn, but none for its time.

If `T` is `void`, only the effects of foreign functions are left. Without any, this is #code-ref("statement.unused").

#choice[How many works run at the same time depends on the platform. All others wait for their turn, however many there are.]

#example[It prints `3` if there were three items.
```mosaic
import std.threads.{in_background}
import std.ui.{Button}

component Basket {
  state items = ["a", "b", "c"]
  async func count() {
    let total = spawn in_background(() => items.count)
    items.push("d")
    print("${await total}")
  }
  Button("Count", on click => count())
}
```]

== Cancellation <async-cancellation>

A task is #term[cancelled] in three cases: its owner is removed, the `watch` or `async computed` that started it starts again, or a task that awaits its call is cancelled. A program has no other way to do it.

#algorithm("Cancel a task", takes: [a task $k$ that has not ended])[
  + Set the state of $k$ to _cancelled_, and take it out of the ready queue, and out of $op("for")(t)$ for every task $t$ that it waits for.
  + If $k$ waits for calls that belong to it, cancel those that haven't ended, the last one started first.
  + If $k$ waits for an operation, drop the operation.
  + Run the `defer`s of the blocks that $k$ is in, from the innermost block to the outermost, and in each block the last one first.
]

In words: a task is cancelled from the inside out, and only its `defer`s run. Its `await` never gives a value.

- A task is never cancelled while it runs. In the three cases above, the code that runs belongs to no task or to another one. A `watch` can't start again while its own block runs, for example, but only when that block waits.
- `defer`s can write state and start tasks as usual. If the owner is removed, such a task is cancelled at its first wait, together with all calls that it awaits. In `await (f(), g())`, `g` is still started.
- A task that isn't awaited by its call but by its name, as `await t`, isn't cancelled with the task that waits for it. It belongs to the instance whose function it runs.
- A task that waits for a cancelled one waits until it is cancelled itself. This can happen only if a lambda with the name of the task has outlived the owner of the task.

*Dropped operations.* A timer that is dropped never fires. For everything else, the platform tries to stop what it is doing, and ignores the result.

#choice[Whether a dropped request still reaches the server, and whether a dropped write to a file still happens, depends on the platform. A file is never left half written because of it.]

#example[Leaving the page while it sends prints `stopped`. The state is still there while the `defer` runs.
```mosaic
component Upload {
  property text: string
  consume http
  state sent = false
  "Sending…"
  mount {
    defer if !sent { print("stopped") }
    let answer = await http.post("https://example.com/notes", .text(text))
    sent = answer is .ok
  }
}
```]

== Async computed values <async-load>

`async computed name = f(…)` runs `f` when the instance has been made and again whenever its inputs change. The value of `name` says how far it is. It has this type of the library:

```mosaic
enum Load<T, E> {
  case loading
  case failed(E)
  case ready(T)
}
```

#infer(
  name: "T-Load",
  $Gamma tack f#code("(")...#code(")") : code("task") R$,
  $(T, E) = cases((A, B) & "if" R = code("Result<") A#code(",") B #code(">"), (R, code("never")) & "otherwise")$,
  $Gamma tack code("async computed") x code("=") f#code("(")...#code(")") : code("Load<")T#code(",") E#code(">")$,
)

In words: if the function gives a `Result`, an error becomes `failed`. Any other result is `ready`, and the case `failed` is impossible.

Two more things can be written after the name. `x.value`, of the type `T?`, is the last value that was `ready`, or `none`. `x.reload()` asks for another run; it is an #t[effect].

#error-rule("load.call")[The expression of an `async computed` isn't a call of an async function.]

=== Inputs <async-inputs>

The #term[inputs] of an `async computed` are the cells that its call can read, as far as this can be seen in the program:

+ the cells that are named in the arguments;
+ the cells that are named in the function, if it belongs to the same component or service, or in a function of a module or type that is called, and so on through all functions and lambdas that these name;
+ but not the cells that are named in functions of other services;
+ and not a cell that the call can write, in the same sense.

A computed value is an input itself, and what it is made from isn't one. But if the call can write something that it is made from, the cells that the computed value names count in its place.

As with #t("own size")[sizes], the text alone decides this, not what runs. A name in a branch that is never taken counts, both for reading and for writing.

A value of an input differs from another as in #sec("execution-cells"), except that functions and views in it never differ.

#note[The last two exceptions keep a run from being the reason for the next one: a function that counts its tries, or a service that remembers answers, would otherwise run forever. The functions are left out because most are made anew whenever the owner's views are updated.]

=== Runs <async-runs>

An `async computed` is #t[due] if it hasn't been started yet, if it has been asked to reload since it was started last, or if the value of an input differs from the one that it had then. But if the code of an input or of an argument would stop the program now, it is #t[put off] (#sec("execution-turns")).

#algorithm("Start an async computed", takes: [an `async computed` $x$ that is due or put off])[
  + Forget that it was asked to reload.
  + If the last run hasn't ended, cancel it. Its `defer`s run now.
  + Set $x$ to `loading`. `x.value` stays.
  + Remember the values of the inputs. If the code of one would stop the program, remember that in place of a value. It differs from every value, and the program stops only if the call reads this input.
  + Evaluate the arguments, and start the call as a task of the instance, also if the function is one of a service.
  + When this task ends, set $x$ to `ready(v)` and `x.value` to $v$, or $x$ to `failed(e)`. This happens at once, before the task's end has any other effect.
]

- When an instance is made, all its `async computed` are `loading`. The turn starts them when the views are up to date (#sec("execution-turns")), in the order of their declarations. So the arguments of the first run have the values of that moment. One can be an input of another, also if it is declared later.
- `reload()` changes nothing at once. The new run starts when the turn gets to it (#sec("execution-turns")). Asking several times before that gives one run.
- A function that ends without waiting gives its result in the same turn. No frame shows `loading`.
- After the instance is removed, nothing starts.

*If it only computes*, a change of its inputs doesn't end the run that is on its way. An `async computed` only computes if its call, in the sense of the inputs above, waits for works in the background and for nothing else, calls no function of a service, sends no event and writes no cell.

- While its run is on its way and an input differs, the run is _out of date_, and $x$ stays `loading`.
- If the run ends then with a value $v$, `x.value` becomes $v$ and nothing else changes. After it, whatever it gives, the next run starts with the inputs of that moment.
- When a run has been out of date for 250ms without a break, it is cancelled, and the next one starts. The clock is that of the instance.
- `reload()` cancels a run at once.

So a value that changes with every movement of a slider has results on the way, and there is never more than one run.

As a table, with $v$ for the last `ready` value:

#table(
  columns: (auto, 1fr, 1fr, 1fr),
  table.header[Before][the run ends with `.ok(w)`][the run ends with `.error(e)`][an input changes, or `reload()`],
  [`loading`, $v$], [`ready(w)`, $w$], [`failed(e)`, $v$], [`loading`, $v$],
  [`failed(e)`, $v$], [—], [—], [`loading`, $v$],
  [`ready(v)`, $v$], [—], [—], [`loading`, $v$],
)

#example[While the next page loads, the old one stays on the screen, with a sign that something happens.
```mosaic
import std.ui.{Button}

component Pager {
  property page: int
  consume http
  async computed items = fetch(page)
  Column(opacity: if items is .loading { 60% } else { 100% }) {
    for item in items.value ?? [] { Text(item) }
    if let .failed(e) = items {
      Text(e)
      Button(on click => items.reload()) { "Try again" }
    }
  }
}

async func fetch(page: int) -> Result<List<string>, string> needs { http } {
  let answer = await http.get("https://example.com/items?page=$page")
  match answer {
    case ok(r) => return .ok(r.text.lines())
    case error(e) => return .error(e.message)
  }
}
```]

== Services <async-services>

A #term[service] is a named set of functions and values that a program uses to reach something shared or something outside.

```mosaic
service payments {
  async func charge(cents: int) -> Result<string, string>
}

service Bank for payments {
  property fee: int = 0
  consume http
  async func charge(cents: int) -> Result<string, string> {
    let answer = await http.post("https://bank.example/charge", .text("${cents + fee}"))
    if let .ok(r) = answer { return .ok(r.text) }
    return .error("The bank doesn't answer")
  }
}
```

A service can have properties, `state`, `computed`, `async computed`, `consume`, `watch`, `mount` and functions. It has no views and no events. Its members work like those of a component, and it runs as an #t[instance].

- `service s { … }` declares the service $s$ and its #term[interface]: its functions, `state` and computed values. A function without a body is left open. If there is one, the service can also leave values open, which then have a type and no `=`: `state token: string?`, `computed signed_in: bool`.
  If nothing is left open and each of its properties has a default, it is also its own _default implementation_.
- `service I for s { … }` declares another #term("service implementation")[implementation] of $s$. For each member of $s$ it has a member with the same name, and otherwise the one of $s$. It must have every function and value that $s$ leaves open, and can't leave anything open itself.
  A function must have the same parameters, with names and defaults, the same type parameters without further bounds, the same result, and `async` where the one in $s$ has it. Defaults are the same if they have the same value, or where that can't be known, if the same is written. A `state`, computed value or property of $s$ must keep its type. A `state` stays a `state`, because functions of $s$ can assign to it, and an `async computed` stays one, because they can use its `value` and `reload` it. A `computed` and a property can become any kind of value.
  What it has besides isn't visible to those who use $s$, nor to the code of $s$: a name there means what it means in $s$ alone. Its `watch`es and `mount`s come after those of $s$. First values are given in the order of $s$, and then in the order of what the implementation has besides.
- A function of $s$ that calls another function of $s$ calls the one that the implementation has.
- #Sec("declarations-private") says who can use and implement members with `private`.

#error-rule("service.incomplete")[An implementation lacks a function or value that the service leaves open, or has a function without a body.]
#error-rule("service.signature")[A member of an implementation has another type, other parameters or another kind than the one in the service, or is private although the one in the service isn't.]
#error-rule("service.not_a_service")[What stands after `for`, or before `=` in a `provide` with a call of a service, isn't a service that the call implements.]

*Using a service.* Code uses a service by its name. `payments.charge(5)` calls a function, `cart.items` reads a state. The name must be declared:

- by `consume` in the component or service, for all of its code;
- or by `needs { payments }` at a function, `watch` or `mount`, for this code only. For a `watch`, this is its value and its body. A handler uses what its component consumes.

In the code of a service, its own members are used by their names, as in a component.

Code that calls a function must declare everything that this function declares in `needs`. A component or service has the needs of its members in addition to what it consumes. For the instance there is no difference: it gets each of its services when it is made (#sec("async-provide")).

Only code of the service writes its states. Everyone else reads them, and what has read them follows, as for the cells of a component. This includes `watch`.

Functions of a service run in its instance. A call of an async one that nobody awaits is a task of the service, and goes on when the caller is gone. An awaited one is a part of the caller's task (#sec("async-tasks")).

== Providing services <async-provide>

Which implementation a name stands for depends on where the instance is. #term("scope")[*Scopes*] form a chain. Each has one level with entries for services and contexts, and the scope around it. There are these levels, from the outside in:

+ the default implementations of all services;
+ what `app` provides, services and contexts, or in a test what `render … with { … }` lists;
+ one level for each `provide` that the place is in.

The scope of an instance is that of the place where it is shown. So a component can provide a service for the children it is given.
Code always uses the scope of its own instance, wherever its views are shown. So a component doesn't see what it provides itself, and neither does the code in a slot; the instances in the slot do.

#algorithm("Find a service", takes: [a service $s$ and a scope], gives: [an instance])[
  + Go outward from the scope to the first level with an entry for $s$.
  + If the entry has no instance yet, make one now, with the arguments of the entry and with this scope:
    + for a default implementation, the level that `app` or `with` gives, and what is around it;
    + for any other entry, the level where the entry is, but without the entry itself.
  + The instance is that of the entry.
]

When an instance is made, it finds each service that it uses in this way, in the order in which the names occur in its declaration, before its first `state` gets a value. It keeps them until it is removed.

- An implementation exists once for each level, not once for each use. One that nobody uses is never made.
- A call of an implementation that nothing provides, as in `let clock = TestClock()`, makes an instance without a place in the program. This is for tests and the functions that they call. In a component, a service or a constant it is the error #code-ref("name.not_a_value").
- An implementation of $s$ that uses $s$ gets the one outside of it. It can pass calls on, for example to write them into a log.
- All entries of one `app` or `with` see each other, whatever their order. A default implementation sees them too.
- An instance made for a `provide` is in the tree inside the `provide`, before its views, and is removed after them. All others live as long as the program.
- The arguments of an entry are evaluated again when they change, as for a component. For `app` and `with` they are evaluated once.

#error-rule("service.missing")[A place where a service without a default implementation is used can be reached from the app or a `render` of a test, and nothing on the way provides it.]
#error-rule("service.cycle")[Implementations on the same level, or default implementations, need each other in a circle to be made.]

`service.missing` is decided from the text: the views that a component can show, the slots that it fills, and the `provide`s around them are followed through all branches. For an exported component of a library, the services it needs are part of its interface instead.

#example[`Audit` writes a line for every payment and passes it on. In the test, `SlowBank` gets the clock of the test, though it is listed first.
```mosaic
import std.test.{TestClock}

service Audit for payments {
  consume payments, log
  async func charge(cents: int) -> Result<string, string> {
    log.info("charge $cents")
    return await payments.charge(cents)
  }
}

component Shop {
  property children: View
  provide payments = Audit() { Column { children } }
}

service SlowBank for payments {
  consume clock
  async func charge(cents: int) -> Result<string, string> {
    await clock.sleep(1s)
    return .ok("A-17")
  }
}

test "pays" {
  let clock = TestClock()
  let view = render Shop { "…" } with { payments: SlowBank(), clock }
  clock.advance(1s)
}
```]

== Built-in services <async-builtin>

These services are part of every target. Their functions without a body are calls to the platform. Each such call can be observed (#sec("introduction-behavior")). All of them can be replaced, like any other service.

#table(
  columns: (auto, 1.35fr, 1fr),
  table.header[Service][What it does][Results, and what can fail],
  [`clock`], [`now()`: the time of the turn. `sleep(d)`, `frame()`: see #sec("async-await"). `time()`: the time of day at that moment. `utc_offset(at)`: how far the clocks of this place are from UTC at that moment. `today`: the date where the person is. The last two are values and not effects. When the person is in another time zone or its rules have changed, and when a new day begins, that is a cause, and everything that has read one of them is worked out again. If the program couldn't run at midnight, the new day begins when it runs again], [Never fail],
  [`random`], [`float()`: a number $x$ with $0 <= x < 1$, a multiple of $2^(-53)$, from a source that programs can't predict. `int(low, high)`: a whole number from `low` to `high`, each equally likely. If `high` is less than `low`, it is `low`. `id()`: 12 letters and digits. `secret(bytes: n)`: $min(max(n, 16), 1024)$ bytes from the source of the system that is meant for keys, in Base64 with `-` and `_` and without `=`; the default is 32], [`secret` stops the program if the system has no such source, and the others never fail],
  [`http`], [`send(request)`: one HTTP request. `timeout` counts from the call to the last byte. The `Body` says what is sent (see below). Redirects are followed, at most 20, unless the request has `redirects: false`. `get` finds the files of the program by itself (#sec("apps-files"))], [`.ok` for a status from 200 to 299. Otherwise `status`, `offline`, `timeout` or `failed`],
  [], [`get(url)`, `post(url, body)`: `send` with this method. `query` is a map whose pairs are added to the query of the address, as `UrlQuery.from` writes them], [As `send`],
  [], [`parts(request, part, start)`, `lines(request, line)`, `events(request, event)`: `send`, whose answer is given to a function while it comes (see below). `http.download(request, to: path, received)` writes it into a file], [As `send`. A connection that breaks in the middle is `offline`. A line or event that is longer than `max_size`, and a file that can't be written, are `failed`],
  [], [`http.subscribe(request, event, problem)`: `events`, again and again. `http.upload(request, sent)`: `send`, which tells how much of the body has left (see below)], [As `events` and `send`],
  [`storage`], [`get`, `set` and `remove` texts by key. What one call writes, the next reads, also after the program has ended. `changed(key)` waits until somebody else has changed the value (see below)], [`none` for a key without a value. A change that can't be kept is no failure: see below],
  [], [`save(key, value)`: `set` with the text of `json.encode`. `load(key)`: the value of the text that `get` gives, as `json.decode` reads it (see below)], [`none` for a key without a value, or with a text that doesn't fit],
  [`files`], [Reads and writes whole files. A path is relative to the folder of the app, or absolute where the platform has files. `write` replaces a file in one step. With `overwrite: false` it only makes a file that isn't there, also if others try the same at that moment. `changed(path)` waits until somebody else has changed the file (see below)], [`not_found`, `denied`, `failed`, and `already_exists` with `overwrite: false`. `read` of bytes that aren't UTF-8 is `failed`],
  [], [`read_part(path, from, to, whole_lines)`: some of the bytes of a file (see below). `append(path, data)`: writes behind the last byte, and makes the file if there is none], [As `read` and `write`. More than 2147483647 bytes in one part are `failed`],
  [], [`entry(path)`: the file or folder at a path, as a `File` without its data. `entries(folder)`: what is in a folder, by name], [`not_found`, `denied`, `failed`],
  [], [`make_folder(path)`: also those above it. One that is there is no failure. `move(from, to, overwrite)` and `copy(from, to)`: a file, or a folder with all that is in it (see below)], [`already_exists` if something is at `to`, or a file at the path of `make_folder`],
  [], [`choose(types, many)`: the user chooses files with one of these endings, or with any if the list is empty. `choose_folder()`: a folder. `choose_place(name)`: where a file is to be written. These give `File`s, and nothing is read. `save_as(name, data)`: the user chooses where to save, or on the web the data is downloaded], [An empty list, `none` or `false`, if the user doesn't choose or the target can't ask. `choose_place` is also `none` where a program can't write to a chosen place],
  [`clipboard`], [`read_text()`, `write_text(s)`], [`none` without text or permission. `write_text` gives `false` if the text isn't in the clipboard afterwards],
  [], [`read_picture()`, `write_picture(data)`: the same with a picture, as the bytes of a PNG file], [`none` without a picture or permission. `write_picture` gives `false` as `write_text` does, for bytes that don't begin as a PNG file does, and where only text can be copied, as in a terminal],
  [`router`], [The place in the app and its history (#sec("apps-routes")). It has a default implementation in Mosaic], [],
  [`arrivals`], [Addresses and files that the system opens with the program (#sec("apps-arrivals")). It has a default implementation in Mosaic], [],
  [`window`], [`close`: the window in which the instance is that calls, or the first one if a service calls it by itself. `open_url`], [No result. `open_url` ignores what isn't an `https`, `http`, `mailto` or `tel` address],
  [], [`open(which)` opens another window of the app, or brings it to the front (#sec("apps-more-windows"))], [Where there is one window, the other one covers it],
  [], [`announce(text, urgent)`: assistive technology says the text, which isn't on the screen (see below)], [`false` where it can't be told, such as in a terminal],
  [], [`set_full_screen(on)`: the window fills the screen, or gets its place back (see below)], [Whether it is as asked now],
  [], [`keep_awake()` keeps the screen on while it waits (see below)], [It only ends if that isn't possible, with `.unsupported` or `.refused`],
  [], [`closing()` waits until the user, or another part of the program, wants to close this window, and keeps it open (see below)], [No result],
  [`focus`], [`to(id)`: the focus goes to the first view in tree order that has this `id` and belongs to the calling instance. `clear()`], [Without such a view nothing happens],
  [`notifications`], [`request()`: asks for permission, if that is needed. `show(title, text, to)`: a message of the system. Asks first, too], [`false` without permission, or where there are none],
  [], [`ask(title, text, buttons, to, id)`: a message with buttons, and waits for what becomes of it. Asks for permission first, too (see below)], [A `MessageAnswer`: `.opened`, `.button(at)`, `.closed` or `.refused`],
  [], [`schedule(title, text, at, id, to)`: a message at the moment `at`, or now if that has passed. Asks first, too. `withdraw(id)` takes it back (see below)], [`.by_system`, `.while_running` or `.refused`: who shows it],
  [`share`], [`send(text, title, url)`: opens the system's sheet for sharing. Where there is none, it puts the text and the address into the clipboard], [`.shared`, `.copied` or `.cancelled`. Where the system doesn't say what the user did, it is `.shared` as soon as the sheet is open],
  [`haptics`], [From `std.haptics`. `tap(t)`: the device gives a short tap that the user feels, as the system has it for `.selection`, `.impact`, `.success`, `.warning` and `.error` (see below)], [No result. Nothing happens where there is nothing to feel],
  [`speech`], [From `std.speech`. `say(text, language)`: reads a text aloud, and waits until its end (see below)], [`Result<void, SpeechError>`: `.unsupported`, `.refused`, `.no_voice` or `.failed`],
  [`system`], [`platform()`: fixed when the program is built, so it has no effects and views can call it. `language()`: a BCP 47 tag such as `en-US`], [Never fail],
  [`log`], [`info(s)`, `error(s)`: one line each, as with `print`], [],
)

#error-rule("clock.old_date", severity: "warning")[The whole first value of a `state` is `Date.at(clock.now(), clock.utc_offset(…))`, and nothing gives the state another value.]
#error-rule("notification.buttons")[The `buttons` of `notifications.ask` are a list that is written out and has more than three values.]
#error-rule("notification.request")[`notifications.ask` is called without arguments. The compiler offers `request`.]

- `url` in the answer of `http` is the address that has answered, without a fragment.
- A `Body` is sent as these bytes. The header `Content-Type` has the type in the second column, unless the request has a header with this name, in capital or small letters. `.json(v)` is `.bytes` with the UTF-8 of `json.encode(v)` and the type `application/json`.

#table(
  columns: (auto, auto, 1fr),
  table.header[Case][Type][Bytes],
  [`.empty`], [no header], [None],
  [`.text(s)`], [`text/plain;charset=UTF-8`, or no header if `s` is empty], [`s` in UTF-8],
  [`.bytes(b, type: t)`], [`t`, or `application/octet-stream` if `t` is empty], [`b`],
  [`.form(fields)`, all of them `.text` or `.empty`], [`application/x-www-form-urlencoded`], [The names and values as an HTML form writes them: a space is `+`, and everything but letters, digits and `*-._` is escaped],
  [`.form(fields)` with `.bytes`], [`multipart/form-data` with a `boundary` that isn't in the content], [One part for each field, in order. In a name, `"`, a carriage return and a line feed are `%22`, `%0D` and `%0A`. A part of `.bytes` has the name of its field as `filename`, and its own type],
)

- In a form, `.empty` is an empty text, and each line break in a name or a text becomes a carriage return and a line feed. The same form always gives the same bytes. A form inside of a form gives `.failed("a form can't be inside of a form")`, and nothing is sent.
- The `body` of an answer is `.empty` if no bytes have come, `.text` if all of them are UTF-8 and they don't begin with the byte order mark, and otherwise `.bytes` with the header `Content-Type` as its type. The headers have no influence on the case. An answer never is a `.form`.
- `text` of a `Request` or a `Response` is the text in the body. Bytes are read as UTF-8 without a byte order mark at the start, and every sequence that isn't UTF-8 is U+FFFD, as the Encoding Standard says it. `bytes` are the bytes that are sent or have come.
- `.status(code, body)` has the text of the first 64000 bytes of the answer, less a character that is cut there.
- With `redirects: false`, an answer with the status 301, 302, 303, 307 or 308 and a header `Location` is `.ok`. A browser tells pages nothing about it but that there is one: there, its status is 0, and it has no headers and no body.
- A redirect is followed as the Fetch Standard says it. After 303, and after 301 and 302 if the method was `.post`, the next request is `.get` without a body and without the headers that begin with `Content-`. After all other redirects, method and body are the same again. `.head` stays `.head`. If scheme, host or port are others than before, the headers `Authorization` and `Cookie` are left out from there on. An address that isn't `http` or `https` gives `.failed`, and so does a 21st redirect. `timeout` counts for the whole way.
- An answer that has more bytes than `max_size` after it was unpacked is `.failed`, and the rest isn't loaded. Without another value it is `100mb`. No answer can have more than $2^31 - 2$ bytes.
- These requests are `.failed` before anything is sent: `.get` or `.head` with a body that has bytes; a header `Connection`, `Content-Length`, `Expect`, `Host`, `Keep-Alive`, `Proxy-Connection`, `TE`, `Trailer`, `Transfer-Encoding` or `Upgrade`, in capital or small letters; two headers whose names differ only in this.
- Headers that a server sends behind the body of an answer aren't in it.
- `http.parts` calls `start` with the answer, whose `body` is `.empty`, when its status and headers are there, and then `part` with its bytes in their order. No part is empty, and what is in which one means nothing. Each call is in a turn of its own, and the next one comes after it. Native programs keep at most 256 kB that `part` hasn't had yet. When there is more, they don't read from the network.
- `http.lines` calls `line` with each line, without its end, which is a line feed, a carriage return, or both. The last one needs no end. `http.events` reads the answer as the HTML Standard says it for an event stream, and calls `event` with a `ServerEvent` for each event that has data. It sends the header `Accept: text/event-stream` if the request has none with this name. It asks once. Both read bytes as UTF-8, without a byte order mark at the start. What isn't UTF-8 is U+FFFD.
- `http.download` writes into the file at `to` with `.part` behind its name, and gives it its own name when the answer is complete, in the place of a file that is there. If it fails or is cancelled, the file with `.part` is removed, and nothing is changed at `to`. `received` gets a `Transfer` at the start and after each part. `done` counts the bytes after unpacking. `total` is the `Content-Length` of an answer that isn't packed, and otherwise `none`.
- For these four, `timeout` is the longest time in which nothing comes. If the status is outside of 200 to 299, none of their functions is called, and the result is `.error(.status(…))` as for `send`. When all has come, the result has an empty `body`. After a cancel no function is called any more, and the connection is closed. They ask the `http` that is provided: if that only has a `send` of its own, its whole answer is one part.
- `http.subscribe` asks for the same events again after every end of an answer but these: the status is 204, which gives `.ok`; the status is from 400 to 499, but not 408 or 429; the `Content-Type` is there and isn't `text/event-stream`; an event is larger than `max_size`. The last three give an `.error`. A request with another method than `.get`, with a body, or with an address that a request can't have, is `.failed` before anything is sent.
- `http.subscribe` sends the last `id` that the server gave with a finished event as the header `Last-Event-ID`, if it isn't empty. A header with this name in the request is the first `id`.
- The first pause of `http.subscribe` is 1s, or the last `retry` of the server, which counts as at least 100ms and at most 1h. Each pause is twice as long as the one before, up to 30s, or up to `retry` if that is more. After an answer that had an event, or that took 10s, the first one comes again. With the status 429 or 503, a pause is at least as long as the header `Retry-After` says, in seconds or as a date, but not more than 1h of it. To each pause comes a random time of up to half of it. When nothing has come for the `timeout` after the start of an answer, the pause is 100ms.
- `problem` of `http.subscribe` is called with the error whenever a connection breaks or can't be made, and with `none` when the server answers with events again. If the server closes an answer after less than 10s without an event, that is a `.failed`. A silence and an end after events aren't told.
- `http.upload` gives what `http.send` gives, but its `timeout` is the longest time in which nothing leaves and nothing comes. `sent` gets a `Transfer` with 0 before the request is sent, then at most ten times a second when more has left, and at the end. `total` is the size of the whole body, and `done` counts its bytes that the program has given to the system. When a redirect sends the body again, `done` stays until more has left than before. In a browser with `redirects: false`, only the first call is made.
- `storage.problem` is a cell. It says why the last change couldn't be kept: `.full` if there is no room, `.refused` if the program isn't allowed to keep anything, and `none` if it was kept. It gets its value in a turn after the one with `set` or `remove`. After `.full` the change is dropped, and `get` gives the value from before. After `.refused` changes last until the program ends. The program goes on in both cases, and writes a line for developers in every build.
- `storage.load` with a text that doesn't fit its type prints a line that begins with `error: `, in every build. `storage.save` in the place of a text that doesn't fit the type of the new value sets the old text under the key with `.old` behind it first. `save` and `load` stand beside the service: they use the `get` and `set` of the implementation that is provided, and an implementation can't replace them.
- Browsers allow `clipboard.write_text`, `clipboard.write_picture`, `notifications.request` and `window.set_full_screen(true)` only for a short time after the user has pressed something. An implementation must ask the browser before the turn ends in which they are called, so that they work if nothing was awaited before them. If the browser says no because nobody has pressed anything, there is a line for developers in every build.
- `notifications.request` gives `true` at once if permission was given before, and on systems where a program needs none.
- `to` of a message is a place in the app (#sec("apps-routes")). A click on the message brings the first window to the front and shows it, as an address that the platform opens with the program (#sec("apps-arrivals")). A `to` that is empty or doesn't begin with `/` shows nothing else. If the program has ended by then, the platform starts it with this place if it can.
- `notifications.ask` ends with `.opened` after a click on the message, when `to` is shown already; with `.button(at)` after a press on a button, counted from 0, which doesn't show `to`; with `.closed` when nobody can answer any more, because the message was put away, was taken back with `withdraw`, or another one has taken its place; and with `.refused` if nobody has seen it. A platform that doesn't tell that a message was put away leaves the call waiting. If the call is cancelled, the message is taken back. If the program has ended, a press on a button does what a click does. Only the first three buttons are shown, and none on a platform that has no buttons.
- `notifications.schedule` ends as soon as it is known who shows the message, and doesn't wait for `at`. With `.by_system` it is shown also if the program has ended by then, and with `.while_running` only if it still runs. The system may be late. There is at most one message for each `id`: a new one takes the place of the last, whether it is planned, shown, or still waits for permission, in which case the earlier call gives `.refused`.
- `notifications.withdraw(id)` takes back what is planned with this `id`, also by an earlier run of the program if the system shows it, and takes a message away that is shown, where the platform can do that. Without such a message it does nothing.
- `files.changed(path)` and `storage.changed(key)` end when the file or the value is another one than the program knows, or is gone, or is there again. The program knows what it has read or written last, or else what was there when it began to wait. So its own changes don't count, and none is lost between two calls. Several changes may end one call. A program that reads right afterwards may find a file that isn't written to its end, and is told again then.
- `focus.to` acts when the turn is over, before the next frame, so that it can name a view that this turn makes. If it is called several times in a turn, the last call counts.
- `window.announce(text)` belongs to the window of the instance that calls, like `close`. The text is said when the turn is over and after what is being said now, or with `urgent: true` at once. If there are several in a turn, all that aren't urgent are said, in order, and of the urgent ones only the last has to be. The same text is said each time. It is also said if the calling instance is removed in the same turn, or while a modal layer is open. `true` says that the platform has a way to tell assistive technology, and not that anybody listens.
- `haptics.tap(t)` acts at once and asks nobody. Phones have it, a Mac while a finger is on its trackpad, and browsers that have `navigator.vibrate` after the user has touched the page. A program can't find out whether something was felt. #note[So a tap must not be the only sign of something.]
- `speech.say(text, language)` reads one text at a time. A call that comes meanwhile waits until those before it are over, in the order of the calls. When a call is cancelled, its text ends at once, or is never begun if it still waits. `language` is a BCP 47 tag, and without it the text is in the language of `Locale.current()`. A voice from another region reads it if there is none from this one. If no voice speaks the language, the result is `.no_voice`, and nothing is read. A text of white space alone gives `.ok` at once. `.unsupported` says that the platform has no voices, and `.refused` that a browser doesn't read before the user has pressed something. #note[It isn't for assistive technology, whose users have a voice already. `window.announce` is.]
- `window.set_full_screen(on)` belongs to the window of the instance that calls, like `close`. If the window is so already, it gives `true` at once. If the platform doesn't do it within 3 seconds, or the window isn't the program's own, it gives `false`. When it gives `true`, `window.full_screen` (#sec("apps-windows")) has changed in a turn before.
- `window.keep_awake()` belongs to the window of the instance that calls, like `close`. The screen stays on as long as at least one call waits in a window that is visible. When the instance is removed, its call is cancelled and holds nothing. `.unsupported` says that the platform has nothing for it, and `.refused` that it has said no, or that it doesn't do it any longer. Then all calls of the program end, and nothing tries again by itself.
- `window.closing()` belongs to the window of the instance that calls, like `close`. When a window is to be closed and calls of its instances wait, it stays open, and these calls end. A window whose closing closes others, because the program ends with it, also stays open if a call in one of those waits. `window.close()` closes the window of its caller without asking what waits in this one. A call that has ended holds nothing any more, so a component that wants to be asked again calls `closing` again. When the instance is removed, its calls are cancelled, and hold nothing. After a failure has stopped the program, every window closes. The end of a session, and a system that ends the program, don't wait for it.
- Values that come in from the platform are checked like those of foreign functions (#sec("interop-checks")).
- `files.read_bytes(path)` and `files.write_bytes(path, data)` are `read` and `write` for what isn't text.
- `files.whole_path(path)` gives an absolute path of the same place, for foreign code. The folders above it are there afterwards, and nothing else is made. In a test it begins with `/`, and `/a` is the same file as `a`. Where the platform has no paths for foreign code, as on the web, it is `failed`.
- `files.read_part` gives the bytes from `from` up to but not including `to`. What is before the start or behind the end of the file isn't there, so a part can be shorter, or empty. With `whole_lines: true`, a part that isn't empty ends behind its last byte 10. If there is none in it, it goes on to the next one, or to the end of the file.
- `files.move` and `files.copy` make the folders above `to`. Nothing is overwritten, and a folder can't go into itself, which is `failed`. Only with `overwrite: true`, `move` puts a file into the place of another one, in one step, and a folder at one of the two places is `already_exists`. If `copy` fails, `from` is as it was, and there is nothing at `to`. The same holds for `move` on one disk. Between two disks, and on the web, `move` copies, and removes the old one when all of it is there. If removing a folder fails in the middle, `move` is `failed`, the whole folder is at `to`, and a part of the old one can be gone. Nobody finds half of a copy at `to`, but on the web others see a folder there while it is copied. If the program is ended in the middle, what was copied stays: on the web at `to`, and elsewhere beside it, in a folder whose name begins with `.mosaic-` and ends with `.new`, and which `entries` leaves out.
- Only files and folders can be used. Pipes, sockets and devices are `failed`, and so is a folder where a file is needed. Only `read` and `read_bytes` in a program of the command line take a pipe or a device, such as `/dev/stdin`. They end when nobody writes into it any more, and nothing else waits for them, neither the other functions of `files` nor the end of the program.
- `files.changed(path, since: file)` ends when the size or the time of the file is another one than in `file`, or when it is gone. It ends at once if that is so already, and it doesn't matter who has changed it.
- The path of a `File` that the user has chosen or dropped is for the functions of `files`, and is right until the program ends. On the web such a path is made up. Where a browser only lets pages read what was chosen, changing it is `denied`. If the file has changed on the disk since, reading it is `failed` there.
- `print` isn't a service, and needs no declaration. It writes a line to the place for messages of developers.

*What needs what.* Nothing outside of the program can be reached without a service or a foreign function:

#table(
  columns: (1fr, 1fr),
  table.header[To do this][code must declare],
  [read the time, wait], [`clock`],
  [get a random number or a new identifier], [`random`],
  [use the network], [`http` or `socket`],
  [keep something after the program ends], [`storage` or `files`, and `secrets` for what others mustn't read],
  [read or change what other parts of the program share], [the service that holds it],
  [change the place in the app, the title, the focus], [`router`, `window`, `focus`],
  [show something outside of the app], [`notifications`, `share`],
  [know the platform or the language of the user], [`system`],
  [call a foreign function that has effects], [`needs { … }` with what the foreign function declares],
)

The size of the window, `dark`, `reduced_motion`, `can_hover` and `direction` are cells, which all code of a component, template, layout, drawing or gesture may read without `consume`. A function gets them as arguments.
So are `window.visible`, `window.active` and `window.full_screen` (#sec("apps-windows")). Services may read these three as well.

== Sockets <async-sockets>

The service `socket` of the module `std.sockets` is one connection to a server that stays open: a WebSocket of RFC 6455. It has no default implementation. `Socket(url, protocols, hello)` implements it, and `TestSocket(hello)` of `std.test` does in tests.

#table(
  columns: (auto, 1fr),
  table.header[Member][Meaning],
  [`connected`], [Whether the connection is there],
  [`problem`], [`none` while there is a connection, and before the first one has failed. Otherwise a `SocketError`: `.offline`, `.closed(code, reason)` or `.failed(message)`],
  [`unsent`], [The size of what was given to `send` and `send_bytes` and hasn't left the program yet, texts as UTF-8],
  [`send(text)`, `send_bytes(data)`], [Put a message behind all others that wait to be sent. When the socket is over, they do nothing],
  [`next()`, `next_bytes()`], [Wait for a message, and take it. `none` when the socket is over and no message is left. If several calls wait, each gets one, in the order of the calls],
  [`sent()`], [Waits until `unsent` is `0b`],
)

#algorithm("Run a socket", takes: [an instance of `Socket`])[
  + Let $p$ be 1 s.
  + Connect to `url`, and offer the names in `protocols`. If this fails, go on with step 5.
  + Send `hello`, with the value that it has now, unless it is empty. Then send the messages of the queue in their order. One leaves the queue when it has left the program. So one that was on its way when the connection broke is sent again.
  + When the connection has ended: if it was there for 10 s or longer, let $p$ be 1 s.
  + If the socket is _over_, stop. Otherwise wait for $p$ times $(0.5 + r / 2)$, where $r$ is what `random.float()` gives, or until the system says that the network is back. Let $p$ be twice as long, but at most 30 s, and go on with step 2.
]

- It is over when the server closes the connection with the code 1000, 1008 or one from 4000 on, or refuses it with a status from 400 to 499 other than 408 and 429, which are the `code` in `.closed` then. It is also over with `.failed` if `url` isn't an address with `ws` or `wss`. Messages that wait to be sent are dropped then, and those that have come can still be taken.
- A server that refuses with another status is `.failed`, and one that can't be reached or whose connection breaks is `.offline`. A browser doesn't tell a page why there is no connection: there, each of these is `.offline`, and it tries again.
- When `url` changes, the connection is closed, both queues are emptied, and the algorithm begins again, also if the socket was over. Calls of `next` go on waiting. A change of `protocols` or `hello` counts from the next connection on.
- When the instance is removed, the connection is closed with the code 1000.
- `next` turns bytes into a text as the UTF-8 decoder of the Encoding Standard of the WHATWG does, without looking for a byte order mark: what isn't UTF-8 becomes U+FFFD. `next_bytes` gives the UTF-8 of a text.
- While more than `16mb` wait to be taken, a native program doesn't read from the network. On the web, the socket is over with `.failed` then.
- A native program asks a server that has said nothing for 30 s whether it is there. Without an answer for 10 s, the connection is broken.

A `TestSocket` is the server, too. `arrive(text)` and `arrive_bytes(data)` send something, `sent_texts` and `sent_bytes` are what has come, `drop()` breaks the connection, `close(code, reason)` closes it, and `refuse(status)` lets the server refuse. `connections` counts how often it was connected. After a break, it connects at `accept()`, which is also the moment when the network is back, so a test needs no clock. After each of these functions the program runs until it is idle.

#example[
```mosaic
import std.sockets.{Socket, socket}

component Page {
  provide socket = Socket("wss://chat.example/rooms/5") { Room() }
}

component Room {
  consume socket
  state lines: List<string> = []
  mount {
    while let text = await socket.next() { lines.push(text) }
  }
  Column { for line in lines { Text(line) } }
}
```]

== Sound <async-sound>

The module `std.media` has two services: `sounds` for short sounds that may overlap, and `player` for long recordings. Both are used without being provided. `Sounds` and `Player` implement them again, for a part of a program that wants its own, or with other properties.

A `Media` is a recording: `address: string`, `title`, `by` and `album` with the default `""`, `cover: image?`, `length: Duration?`, `size: Size?` and `data: Bytes?`. `asset(path)` gives one for a file of the package (#sec("declarations-modules")), `Media.url(address)` one with nothing but an address, and `Media.bytes(data)` one of a file in memory, whose address is the same for equal data. Two with the same `address` are the same recording for a player.

`sounds.play(sound, volume, speed, side, at)` begins a sound and gives a `Playing`. `playing.stop(fade)` ends it, also before it has begun.

- `volume` is from 0% to 100%. `speed` changes how high it is, too. `side` is from -1 to 1. The left ear gets it with the factor $min(1, 1 - "side")$, and the right ear with $min(1, 1 + "side")$.
- With `at` it begins at that moment. It is left out if it would begin more than 200ms late, also because its data isn't there.
- At most 32 sound at once. Another one ends the oldest. Those that wait for their moment don't count.
- While no window is visible, nothing sounds and nothing begins, unless `background` is `true`.
- `sounds.volume` is how loud all short sounds of the program are, and `set_volume` changes it.

#table(
  columns: (auto, 1fr),
  table.header[Cell of `player`][Meaning],
  [`queue`, `at`, `media`], [What it plays, the number of the one that it is at, and that one, or `none`],
  [`playing`], [What the person wants. It doesn't change when data is missing or no window is visible],
  [`waiting`], [It should play, but there is no data yet],
  [`blocked`], [The browser has refused to begin, because nobody has pressed anything yet. `playing` is `false` then],
  [`ended`], [The last one is over],
  [`problem`], [`none`, or a `PlayError`: `.offline`, `.not_found`, `.unsupported` or `.failed(message)`. `playing` is `false` then],
  [`position`, `length`, `progress`], [Where it is, how long it is or `none`, and how much of it was heard, 0% without a length],
  [`size`], [The size of the picture of a video, or `none`],
  [`picture`], [What a video shows. See #sec("async-video")],
  [`volume`, `muted`, `speed`, `repeat`], [What `set_volume`, `set_muted`, `set_speed` (from 0.25 to 4) and `set_repeat` (`.off`, `.all`, `.one`) have set. The pitch stays the same at every speed],
  [`has_next`], [Whether `next` leads to something],
  [`has_volume`], [`false` where a program can't change how loud it is: in browsers on iPhone and iPad],
)

- `play_all(q, from: i)` begins the item `i` of `q`, limited to the list, at 0s, also if it is what plays now. An empty list is the same as `stop()`. `play(m)` is `play_all([m])`.
- `set_queue(q)`: if `q` has items with the address of the one at `at`, the one nearest to `at` becomes `at`, and nothing is interrupted. Otherwise the item with the old number, or the last one, is there from 0s. An empty list is the same as `stop()`.
- `next()` begins the next item, or with `repeat == .all` after the last one the first, or does nothing. `previous()` begins the one before if `position` is under 3s and there is one. Otherwise it goes to 0s.
- At the end of an item, `.one` begins it again. Otherwise the next one begins, as with `next()`. If there is none, `playing` is `false`, `ended` is `true`, and `position` is the length.
- `pause()` and `resume()` set `playing`, and `toggle()` does the one that changes it. After a `problem`, `resume()` tries again, and after the end it begins the last item again. With an empty queue it does nothing.
- `prepare(m)` is `play(m)` that stays at 0s with `playing == false`, and other players go on. `resume()` begins it.
- `seek(to)` sets `position` at once, to at least 0s and at most the length.
- `stop()` pauses, and empties the queue.
- `finished()` goes on at once if `playing` is `false`. Otherwise it goes on when `ended` is `true`, when there is a `problem`, or when another item begins.
- `position` follows what is heard, every 100ms while a window is visible and every second otherwise.
- Of all players that play, aren't muted and don't have `mix`, only the last one that was asked to play goes on. For the others `playing` becomes `false`. What the system says, such as that a call comes in, does the same.
- Without `background`, a player is silent while no window is visible, and goes on afterwards.
- When an instance is removed, its sound ends, and all sound ends with the program, also when it stops (#sec("execution-stopping")). Nothing is loaded before something is played.

#error-rule("media.long", severity: "warning")[`sounds.play` is given a recording whose `length` is known and is more than 30s.]
#error-rule("media.format", severity: "warning")[The `app` names a target that plays files with the ending of this recording only if something else is installed, or not at all.]
#error-rule("access.unasked_sound", severity: "warning")[A `mount` that runs when the program starts calls `play`, `play_all` or `resume` of `player` in any case, and not `set_muted` before, or `sounds.play` with a recording whose `length` is known and is more than 3s.]

#example[
```mosaic
import std.media.{Media, player, sounds}
import std.ui.{Button}

const songs = [asset("songs/needle.mp3").with(title: "Needle", by: "Ana Lind")]

component Deck {
  consume player, sounds
  Row(gap: space.sm) {
    Button(on click => sounds.play(asset("coin.wav"), side: -0.5)) { "Coin" }
    Button(on click => player.play_all(songs)) { "Play" }
    if let song = player.media { Text(song.title) }
  }
}
```]

== Video <async-video>

A video is a recording that has a picture, too. `player.picture` is an `image` that is the same value for as long as the video is loaded, while what it shows changes. This is a _live picture_. A component that shows it isn't evaluated for a new picture, and nothing is arranged again.

- It shows the picture for what is heard at this moment. If one comes too late for that, it is left out. A video without sound goes by the clock of the device.
- While a video pauses, it shows the picture at `position`. After `prepare` that is the first one.
- It is `clear` until something is loaded. For a recording without a picture it is the `cover`, if there is one.
- While no view shows it, no picture is made, and the sound goes on.
- Videos with more than 4096 #sym.times 2304 pixels, and those that the platform can't play, are the problem `.unsupported`.

`Video(source, label: l, captions: c, muted: m, repeat: r, autoplay: a)` is a component that shows a recording with a `PlayerBar`, in a `player` of its own.

- `c` is `none` or the text of a WebVTT file. The captions for `position` are shown in the picture, if they are on. A button turns them on and off. At first they are on if the video begins without sound.
- With `a`, it plays from the beginning, without sound, unless `reduced_motion` is `true`. Otherwise it is prepared.
- Another button lets it fill the window, and the screen where `window.set_full_screen` can do that.

`cues(of: s)` reads the text of a WebVTT file as a `List<Cue>` in the order of `from`. A `Cue` has `from`, `to` and `text`. Names of speakers, colors, places and notes are left out, and so are parts that can't be read.

#error-rule("access.captions", severity: "warning")[A `Video` has no `captions`, not even `none`, and isn't `muted: true`.]

#example[
```mosaic
import std.media.{Cue, Media, Video, cues}

const said = "WEBVTT\n\n00:01.000 --> 00:03.500\nFold it in half.\n"

component Lesson {
  Video(
    Media.url("https://example.org/crane.mp4"),
    label: "Folding a paper crane",
    captions: said,
  )
}

test "captions have times" {
  expect cues(of: said) == [Cue(from: 1s, to: 3500ms, text: "Fold it in half.")]
}
```]

== Gamepads <async-gamepads>

The service `gamepad` of the module `std.gamepad` has the gamepads that are connected to the device. Its default implementation asks the platform.

#table(
  columns: (auto, 1fr),
  table.header[Member][What it does],
  [`pads`], [A `List<Pad>` in the order of their numbers. A `Pad` has a `number`, a `name`, a `kind` (`xbox`, `playstation`, `nintendo` or `other`) and `can_rumble`. A new gamepad gets the lowest number from 1 on that none has],
  [`problem`], [`none`, `.unsupported` if this platform has no gamepads, or `.refused` if one is connected that the program may not read],
  [`read(pad)`], [A `PadReading` of how the gamepad with this number is held now. Without a number, a button is down if it is down on any, and a stick is the one that is moved furthest. Nothing depends on it, so nothing runs again when a stick moves (#sec("execution-cells"))],
  [`listen(press)`], [Calls `press` with a `PadPress` for each button that goes down while the call waits. It never returns],
  [`as_keys()`], [Makes keys of what is pressed while the call waits, as described below. It never returns],
  [`rumble(pad, strong, weak, time)`], [Shakes a gamepad whose `can_rumble` is `true`, or all of them. Otherwise it does nothing],
)

- A `PadButton` is a place: `south`, `east`, `west` and `north` are the four buttons on the right, whatever is written on them. `pad.sign(button)` is what the maker prints there.
- In a `PadReading`, `left` and `right` are vectors with a length of at most 1, whose `y` points down. For a stick at $v$ with $l = |v|$, the result is 0 if $l <= 0.15$, and otherwise $v / l times min((l - 0.15) / 0.8, 1)$. A trigger at $t$ gives $(t - 0.05) / 0.9$, limited to 0 to 1, and counts as a button that is down from $t = 0.5$ on.
- While no window of the program has the keyboard, `read` gives a `PadReading` in which nothing is held, no press is told, and what was held is let go.
- While no component uses the service, the program doesn't look for gamepads.

`as_keys` presses keys in the window that has the keyboard. `south` is Enter and `east` is Escape. The cross and the left stick are the arrow keys. The stick counts from 0.5 on and until it is below 0.4, in the direction in which it points furthest. An arrow that stays held is repeated after 400 ms, and then every 100 ms. If several calls wait, only the last one does this.
- An arrow that nothing uses moves the focus. If nothing has it, it goes to the first view that Tab can go to. Otherwise it goes to one of those that begin behind the middle of the focused view, in the direction of the arrow. Of these it takes the one with the least $a + 2 b$, where $a$ is the distance to it in that direction and $b$ the distance beside it.
- An Escape that nothing uses calls `router.back()`.

A `TestGamepad` begins with one gamepad of the kind `xbox`. `press`, `hold` and `let_go_of` are for buttons, `tilt(left, right)` for sticks and `pull(left, right)` for triggers. `connect(name, kind, can_rumble)` gives the number of a new one, `disconnect(pad)` takes one away, and `fail(problem)` takes all. `rumbles` is what the program has asked for, and `backs` counts what would have been a call of `router.back()`. After each of these functions the program runs until it is idle. An arrow is repeated only with a `sleep`, as in `TestGamepad(sleep: clock.sleep)`.

== Secrets <async-secrets>

The service `secrets` of the module `std.secrets` keeps small texts where the system keeps its own. They belong to the `id` of the app, and are there again when the program starts the next time.

#table(
  columns: (auto, 1fr),
  table.header[Function][Meaning],
  [`get(name)`], [`.ok(text)`, or `.ok(none)` if nothing is kept under this name],
  [`set(name, value)`], [Keeps the text in place of the one before. If it fails, the one before is still kept],
  [`remove(name)`], [Forgets the text. It is `.ok` if there is none],
)

All three are `async`, may wait until the user has answered the system, and are done in the order of the calls. They give a `SecretError` if they fail:

- `.unsupported`: there is no such place. A web page never has one. Nothing is kept anywhere else instead.
- `.locked`: the user has to unlock the place, and can't be asked where the program runs.
- `.refused`: the user or the system doesn't allow it.
- `.failed(message)`: anything else. The `message` doesn't contain the secret.

An implementation shows `•••` in place of a text that was given to `set`, or that `get` has given: in what `print` writes, in the message of a program that stops, and in what its tools tell about the program. It looks for the text itself, also inside of another one, in quotes, in JSON and in an address. A text with four to seven characters is only hidden where no letter or digit is next to it, and one with fewer only where it is a value by itself. What the program computes from it isn't hidden, and neither is what it writes into a file, `storage` or a request. In a web page, which never keeps a secret, a text that was given to `set` is one like any other.

In a test, `secrets` is empty at first and works. `TestSecrets` of `std.test` is one that can fail (#sec("tests-running")).

== Where the device is <async-location>

The service `location` of the module `std.location` finds out where the device is. It only does so for a program that somebody uses, so there is nothing for the time when it isn't seen.

#table(
  columns: (auto, 1fr),
  table.header[Member][Meaning],
  [`now(precision)`], [Gives a place that was measured in the last 10 s, or the newest one while other calls let the device measure. Otherwise waits for a new one, for 30 s at most],
  [`follow(precision, moved)`], [Calls `moved` with the place, and with each new one after that. It only ends if nothing more comes, and gives the reason],
)

A `Place` has a `latitude` from -90 to 90 and a `longitude` from -180 to 180, in degrees of WGS 84, an `accuracy`, and the moment `at` which it was measured. The accuracy is the radius in meters of a circle around the place in which the device most likely is. `a.distance(b)` is the number of meters between two places on a ball with the mean radius of the earth, 6371008.8 m.
The `precision` is what the program needs. With `.rough`, which is the default, that is a few kilometers. With `.exact` it is the best that the device can. A place can be more or less exact than that, since the person decides too.

- The person is asked by the first call, and never at the start of the program. Where the system shows no reason itself, which is only so on Android, the program shows the `location_reason` of its `app` (#sec("apps-declaration")) if the person has said no before.
- The device measures only while a call waits for a place and a window of the program is visible. When the instance that has called is removed, the call is cancelled.
- After `.unavailable`, `follow` tries again every 10 s if it has had a place before.
- A web page is only told a place if it comes with `https` or from the same device. A browser may forget the answer of the person when the page is closed.
- An implementation writes no place into a log, a message about an error or a recording, and its tools show the numbers of a place as those of a password.

The errors are `LocationError`s:

#table(
  columns: (auto, 1fr),
  table.header[Error][When],
  [`refused`], [The person has said no, or the system doesn't allow it. No further question appears until they change that in the settings],
  [`unsupported`], [Nothing there knows a place: in a terminal, without a window, in a page without `https`, and in a program that is part of another one],
  [`unavailable`], [No place was found, or the person has switched it off for the whole device],
)

In a test, `TestLocation()` of `std.test` is the device. `move(latitude, longitude, accuracy)` says where it is, and `fail(why)` gives an error until the next `move`. `is_wanted` is whether the program waits for a place. After these functions the program runs until it is idle.

#example[
```mosaic
import std.location.{LocationError, Place, location}

component Here {
  consume location
  state place: Place? = none
  state problem: LocationError? = none
  mount { problem = await location.follow(.exact, new => place = new) }
  if let problem = problem {
    Text(problem.message)
  } else if let place = place {
    Text("Within ${place.accuracy.round()} m")
  }
}
```]

== The microphone <async-microphone>

The service `microphone` of `std.media` is used without being provided. `microphone.record(at_most: d)`, with 2min if nothing is said, gives a `Result<Media, MicrophoneError>`.

- `record` cancels a recording that goes on, and every player that sounds and doesn't have `mix` pauses. Then `waiting` is `true` until the person has allowed it and the device has begun. After that `recording` is `true`.
- After `at_most`, after `stop()`, or when the device goes, it gives `.ok` with what there is: a WAV file with one channel, 24000 samples in a second and 16 bits for each. Its `data` and its `length` are there.
- `cancel()`, `stop()` while `waiting`, and a second `record` make it give `.error(.cancelled)`. If the task that waits is cancelled, the same happens.
- `level` is how loud it was in the last 100ms: 0% for -60 dB and less, 100% for the loudest sample that there can be. `position` is how long the recording is. When nothing is recorded, `level` is 0%.
- The device is open only while `waiting` or `recording`, and it is closed when the program ends or stops.
- The person is asked by the first `record`, and never at the start of the program. On Android, where the system shows no reason itself, the program shows the `microphone_reason` of its `app` (#sec("apps-declaration")) if the person has said no before.
- `MicrophoneError` is `.refused` if the person or the system says no, `.unsupported` where nothing can record, `.not_found` without a microphone, `.cancelled`, or `.failed(message)`. Each has a `message` for people.

== The camera <async-camera>

The service `camera` of `std.media` is used without being provided. The device is open exactly while a call of `camera.follow` waits, a window is visible and there is no `problem`.

#table(
  columns: (auto, 1fr),
  table.header[Member][What it does],
  [`follow(side: s)`], [Waits as long as the camera sees something, and gives a `CameraError` when that is over. It begins with `problem == none`, so it tries again after a problem. If several calls wait, `s` of the last one counts],
  [`picture`], [A live picture (#sec("async-video")) of what it sees, `clear` while it is off. If it looks at the person, the picture is mirrored],
  [`photo()`], [A `Result<Snapshot, CameraError>` with the next picture. It is `.error(.closed)` if the camera is off],
  [`waiting`, `is_open`], [Whether the person is asked or the device begins, and whether it sees something],
  [`side`, `sides`], [Where it looks, `.back` or `.front`, and what there is to choose from, which is known once it was open],
  [`size`, `problem`], [The size of its picture, and why there is none, or `none`],
)

- `s` is a wish: a device that has only one camera gives that. Cameras of computers are `.front`, unless their name says otherwise.
- The picture has 1280 #sym.times 720 pixels, or what the device has that is nearest to that. It stands upright, however the device is held.
- A `Snapshot` has `data`, which is a JPEG file, `size` and `picture`. It is never mirrored.
- The person is asked by the first `follow`, and never at the start of the program. On Android, where the system shows no reason itself, the program shows the `camera_reason` of its `app` (#sec("apps-declaration")) if the person has said no before.
- `CameraError` is `.refused` if the person or the system says no, `.unsupported` where nothing can see, `.not_found` without a camera, `.busy` if another program has it, `.closed`, or `.failed(message)`. Each has a `message` for people.

`CameraView(label: l, side: s)` is a component that shows `camera.picture` and calls `follow(side: s)` as long as it is there, and again when a window gets visible.

A tool that shows or records what a program does has gray in place of what a camera sees, and `Snapshot(•••)` in place of a photo.


== Addresses <async-addresses>

`Url` is a struct of the library with the parts of an address. `Url.parse(s)` gives them as the URL Standard of the WHATWG says for the text $s$ without a base, and `none` where its parser fails. `u.text()` is the way back, so `Url.parse(s)?.text()` is the address in the form that browsers give it.

#table(
  columns: (auto, 1fr),
  table.header[Part][What it is for `HTTPS://Ada@Files.dev:8080/a/../my notes?page=2#top`],
  [`scheme`], [`https`],
  [`user`, `password`], [`Ada`, and an empty text],
  [`host`], [`files.dev`. An IPv6 address keeps its brackets],
  [`port`], [`8080`, or `none` if there is none or if it is that of the scheme],
  [`path`], [`/my%20notes`],
  [`query`], [a `UrlQuery` with the `text` `page=2`, and with `pairs`, `get(name)` and `all(name)`, which decode it],
  [`fragment`], [`top`],
  [`slashes`], [whether `//` stands behind the scheme, unlike in `mailto:ada@files.dev`],
)

It differs from the standard in these points:
- A `?` or a `#` with nothing behind it is dropped.
- A host with characters outside of ASCII is only put into lower case. It isn't converted to its form with `xn--`, and of these characters only those from U+0080 to U+00A0 are refused.
- `C:` at the start of the path of a `file` address is an ordinary name.
- A name or a value in a query whose bytes aren't UTF-8 stays as it is written.

`url.encode(s)` writes each byte of the UTF-8 encoding of $s$ as `%` and two digits in upper case, except letters and digits of ASCII and `-`, `.`, `_` and `~`. `url.decode(s)` puts bytes in place of all `%` with two digits, and gives the text with these bytes. It is `none` if a `%` has no two digits behind it, or if the bytes aren't UTF-8. `UrlQuery.from(pairs)` writes names and values like `url.encode`, with `=` and `&` between them. In what `UrlQuery` reads, a `+` is a space.

== Determinism <async-determinism>

Everything that comes from outside enters a program at one of these points: the cause and the time of a turn, the result of an operation, the result of a call to the platform, and the result of a foreign function. A #term[recording] is the sequence of all of them.

*A program that is given the same recording does the same, on every target and at every setting.* This holds because each step is fixed by the configuration and the recording:

+ code of the program runs one piece at a time, and its order is fixed (#sec("execution-turns"));
+ expressions have one result, also for `float` (#sec("types-numbers"));
+ lists, maps and sets have a fixed order;
+ nothing in the language gives the address, the hash or the age of a value.

Two things that a frame shows can be different: what #sec("apps-fidelity") allows, and the sizes that follow from the fonts of a platform. If a program reads such a size, through `self.width`, `resize`, `arrange` or `measure`, then the size is a part of the recording.
