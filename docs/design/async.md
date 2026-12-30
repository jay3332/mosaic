# Waiting: the first of several, a limit, a condition

> Part of [one proposal](proposal.md) of December 2026, designed, not built.

Status: a design. **Everything marked "new" is not built.** Examples marked "ran" ran with today's compiler, with a stand-in for the new functions that can't end the losers.

## 1. In short

| Question | Answer |
| --- | --- |
| The first of several | new: `await first(() => load_a(), () => load_b())` |
| A time limit around any work | new: `await within(5s, () => load(id))`, `none` when it takes too long |
| Wait until something holds | new: `await until(() => !busy)` |
| Where | new module `std.tasks`. Nothing in the prelude, no new syntax, no new type |
| `task.cancel()` | No. A state says what should run (section 6) |
| Tasks in a state, a list, an argument | No, as today |
| Schedulers of one's own | No |
| Retry, debounce, throttle, progress, streams | Nothing new. Recipes in the guide (section 11) |

### What is different from the sketch

| The sketch | Now | Why |
| --- | --- | --- |
| `within(5s, load(id))` | `within(5s, () => load(id))` | A call starts at once, and a started task can't be an argument. With a function, `within` starts the work itself, so it is clear that it may end it. Several steps fit under one limit. `map_async`, `in_background` and `in_thread` take functions too |
| `first(load_a(), load_b())` | `first(() => load_a(), () => load_b())` | The same |
| `task.cancel()` | Not added | No example program would be better with it (section 6) |

## 2. The module (new)

```mosaic
/// Starts the works and gives what the first one gives that ends. The others are cancelled.
export async func first<T>(
  a: async () -> T,
  b: async () -> T,
  c: (async () -> T)? = none,
  d: (async () -> T)? = none,
) -> T needs { }

/// Gives what `work` gives, or `none` when it takes longer than `limit`. Then `work` is cancelled.
export async func within<T>(limit: Duration, work: async () -> T) -> T? needs { clock } =
  await first<T?>(
    async () => await work(),
    async () => { await clock.sleep(limit); return none },
  )

/// Goes on as soon as `holds` gives `true`.
export async func until(holds: () -> bool) needs { }
```

`first` and `until` are functions of the runtime. `within` is ordinary Mosaic.

Up to four works are parameters and not a list, because types are found better that way: `first([() => load(1), () => load(2)])` needs `first<string>([…])` today. A list could also be empty. More than four: put one `first` into another.

`std.tasks` is a module of its own because nothing in it runs on another thread, so `std.threads` would be the wrong place. A program without the import pays nothing.

## 3. How it looks

A limit (ran):

```mosaic
import std.tasks.{within}
import std.ui.{Button}

component Reader {
  consume api, clock
  property id: int
  state said = ""

  Column {
    Button(on click {
      let result = await within(5s, () => api.page(id)) else { said = "It took too long"; return }
      match result {
        case ok(page) => said = page.title
        case error(e) => said = e
      }
    }) { "Load" }
    Text(said)
  }
}
```

Several steps under one limit (ran):

```mosaic
import std.tasks.{within}

let all = await within(3s, async () => {
  let a = await answer(1s, "a")
  let b = await answer(1s, "b")
  return a + b
})
```

Works of different types. Each work gives a case of an enum, and `match` checks that none is forgotten (ran):

```mosaic
import std.tasks.{first}

enum Next { case message(string), case over, case late }

async func listen() {
  while true {
    let next = await first(
      async () => if let text = await socket.next() { Next.message(text) } else { .over },
      async () => { await clock.sleep(30s); return .late },
    )
    match next {
      case message(text) => heard.push(text)
      case over => return
      case late { heard.push("quiet for 30 s"); return }
    }
  }
}
```

A question that code waits for, such as "Delete this?" (ran):

```mosaic
import std.tasks.{until}

service questions {
  state asked: string? = none
  state said: bool? = none
  func reply(yes: bool) { said = yes }

  async func ask(text: string) -> bool {
    await until(() => asked == none)
    asked = text
    said = none
    defer asked = none
    await until(() => said != none)
    return said ?? false
  }
}
```

Then a handler says `if await questions.ask("Delete $name?") { … }`.

## 4. The rules of `first`

1. The works are called in order, each up to its first wait.
2. When one ends, it has won. Works after it that haven't started never start.
3. All others are cancelled **in the same step**, the last started first. Their `defer`s run before the line after `first`.
4. The first that **ends** wins, also with an `.error`. `first` doesn't look into a `Result`.
5. If two are due at the same moment, the usual order of timers decides: the one that began to wait first. So `within(5s, …)` with a work that sleeps once for 5 s gives its value.

### What cancels what

| What happens | Is cancelled | Goes on |
| --- | --- | --- |
| A work wins, or the time is over | The other works and every call that they await | Tasks that have a name, and calls that nobody awaits |
| The owner goes away, or the `watch` starts again | Whoever waits for `first`, and all works | Tasks of others |
| A named task ends or is cancelled elsewhere | Nothing in `first` but section 7 | |

There is no new rule in this table. Today, what is awaited by its call is a part of the task that waits, and what is awaited by its name isn't. This also answers "what if others wait for it too": such a task has a name, so it goes on (ran):

```mosaic
import std.tasks.{within}

let slow = spawn answer(10s, "slow")
let early = await within(1s, async () => await slow)   // none after 1 s, and `slow` goes on
let late = await slow
```

A work can't be `() => slow` with a named task. It must be `async () => await slow`, as today.

### Results and optionals

| The work gives | `within` gives | Too long, and the rest |
| --- | --- | --- |
| `T` | `T?` | `?? value`, or `else { return }` |
| `Result<T, E>` | `Result<T, E>?` | `(await within(5s, () => load(id))) ?? .error("It took too long")` |
| `string?` | `string??` | `none` is "too long". `let next = … else { … }` takes one layer off (ran) |
| `void` | `void?` | `== none` is "too long" (ran) |

## 5. The rules of `until`

1. It looks at once. If the condition holds, the code goes on without waiting.
2. Otherwise it is looked at in each round of a turn, when no task is ready any more, and before the `watch`es.
3. Only one task goes on at a time, the one that has waited longest. It runs at once. So after `await until(() => !busy)`, `busy` is still `false` on the next line, and `busy = true` there is a lock for one at a time.
4. That promise is only for `until` awaited directly. Inside `first`, the caller goes on a little later.
5. What is true only in the middle of a handler isn't seen, as with `watch`.
6. A condition that reads no state can never change. New error `async.until_constant`: "nothing in this condition can change; to wait for a time, use `clock.sleep`".
7. Two tasks that wake each other for ever stop the program with `turn.endless`, as `watch`es do. 10,000 calls of `until` in one turn are the limit.

`until` is for the interface's thread. Between threads, `Shared.update(when:)` does this.

## 6. Cancelling

### Why there is no `task.cancel()`

Ten functions in five example programs make sure by hand that old work doesn't write any more:

| Program | Functions | How today | Better |
| --- | --- | --- | --- |
| glow | `search`, `say` | a number that is counted up | `watch` on a state |
| piano_roll | `repeat`, `end_later` | a number | `watch` on a state |
| drawing_board | `hold_on` | a number | `watch` on a state |
| uptime | `look_at`, several at once in a service | a number for each monitor | new: `first` with `until` |
| glow | `follow`, `reload`, `look_for_changes` | is it still the same document? | stays, the comparison is right |
| compass | `start` | is it still the same address? | stays |

In none of the ten does the code that cancels stand in the function that started the task. So `t.cancel()` on a local name would help nowhere. Each would need a task **in a state**, and that is a big step: states are compared, kept over a reload while developing, and followed by the prover. A task is none of that. The state "what is shown" and the task "what runs" could also disagree.

### What to write instead

**One thing at a time: a state and a `watch`.** This works today (ran):

```mosaic
import std.ui.{Button}

component Chat {
  consume assistant
  state asked: string? = none
  state answers: List<string> = []

  watch asked {
    let question = asked else { return }
    let at = answers.count
    answers.push("")
    await assistant.answer(question, more: part => answers[at] += part)
    asked = none
  }

  Column {
    Button(on click => asked = "hello") { "Ask" }
    if asked != none { Button(on click => asked = none) { "Stop" } }
    for (i, text) in answers.enumerated() key i { Text(text) }
  }
}
```

Two things to know, both for the guide:

- `asked = none` at the end starts the `watch` once more. What must not happen then stands after the guard.
- The same value again doesn't start it. For "the same again", put a number into the state: `state said: (int, string)?`.

**One of several, in a service: `first` with `until`** (ran with the stand-in):

```mosaic
let finding = await first<string?>(
  async () => await find_out(id),
  async () => { await until(() => asking[id] != question); return none },
) else { return }
```

What is gained over today is that the request really ends, and isn't only ignored.

If a real program shows later that this isn't enough, `cancel` can be added without breaking anything.

## 7. A small rule to change: waiting for a cancelled task

Today, a task that waits by name for a cancelled task waits until its own owner goes away. Its `defer`s don't run until then. With a waiting service, that is for ever (tried).

**New:** whoever waits for a cancelled task is cancelled too, and its `defer`s run. A work of `first` to which this happens is out. If all works are out, whoever waits for `first` is cancelled.

This is rare: a function with the task's name must have outlived the owner of the task. But "busy" that never ends is hard to find. A test that itself waits for such a task fails already with `test.waits`, and keeps doing so.

## 8. Threads

`first` with `channel.next()` is where things get lost in other languages. A model of all orders (two threads that send, two that take, `first` on two channels beside another `next`) shows which rules are needed:

| Rule | Without it |
| --- | --- |
| An item leaves the channel only when the task that waited goes on (already in the design for threads) | items are lost |
| The losers are cancelled in the same step in which the winner ends | items are lost |
| No further work starts once one has ended | items are lost |
| **To be added there:** whoever is woken and then cancelled wakes the next one instead | a thread sleeps beside an item |

With all four, nothing is lost and nobody sleeps beside an item: 225 states, and 356 with a limit that can end at any point. The last rule also holds for `Channel.send` and `Shared.update(when:)`.

- A loser that is `in_thread` or `in_background` is told, and leaves at its next `await` or round of a loop. `first` doesn't wait for that. Its value is dropped.
- `Shared.update` without `when:` happens anyway, also in a loser.
- Advice for the guide: take **one** thing in a work and end. Do the rest after `first`. A work that takes an item and then waits again can be cancelled with the item in its hand.

## 9. Tests, `async computed`, the prover

**Tests.** `within` uses the clock of its caller, so `clock.advance(5s)` of a `TestClock` ends the limit (ran). `until` needs no clock. `every_order` also tries the end of a limit at each point after its start.

**`async computed`.** Put the limit into the function, so that "too long" is an error like others (ran):

```mosaic
async func page_soon(id: int) -> Result<Page, string> needs { api, clock } =
  (await within(5s, () => api.page(id))) ?? .error("It took too long")

async computed page = page_soon(id)
```

New inputs start the limit again. `within(…)` directly in an `async computed` would give a `ready(none)`, which is easy to miss.

**Prover.**

| New | What the model allows |
| --- | --- |
| `first` | Any of the works ends, and the others are gone afterwards |
| `within` | `none` is always possible |
| `until`, awaited directly | It goes on only when its condition holds, and that is known on the next line |

Works are followed like several functions awaited together today: as tasks of their own. A `defer` in a loser makes the graph open, as `defer` in a cancelled task does today.

## 10. How it is built

| Part | What | Measured in a trial |
| --- | --- | --- |
| Web pages | `first` as a generator of about 10 lines. `until` is a list that is looked at in each round | 108 bytes for `first`, 92 for `until`, 199 for both (compressed, beside a page script of 4,222 bytes). Nothing without the import |
| Native code | `first` is a task with several calls, like `map_async`, and a mark "one is enough" in the place where a call ends | 53 lines. 100,000 random programs gave what a model gives, without memory errors or leaks. The random tests of today gave the same as before |
| Native `until` | A list in `task.c`, asked when no task is ready | 4,000 random programs against a model |
| Interpreter, prover, checker | As above | Not tried |

One thing stays true in native code: a task is never cancelled while it runs, because the losers always wait when the winner ends. A free `cancel()` would break that.

**Built:** `first`, `within`, `until`, and the messages of section 12 that are about names. The rule of section 7, what the prover knows of `first`, and a message for a list of works are not.

Order: 1. the messages of section 12, which help today, 2. `first` and `within`, 3. `until`, 4. the rule of section 7, 5. the prover. The rule for channels goes into the design for threads now.

## 11. What else programs need

There are 596 files in the examples, and 72 of them wait for something.

| Need | By hand today | New? | What to write |
| --- | --- | --- | --- |
| The first of several | 0 | yes, `first` | Every other language has it, and `within` and stopping one of several are built on it |
| A limit around a call | 0, only the `timeout` of http | yes, `within` | |
| Wait for a condition | 1 in the library (messages that are held ask every second) | yes, `until` | |
| Cancel by name | 6 functions with a number | no | section 6 |
| Debounce | at least 6 places in 5 programs, all with `watch` | no | `watch query { await clock.sleep(300ms); … }` |
| Throttle | 0 | no | `watch` with a state `rests`, below |
| Retry with growing waits | 0, only "Try again" buttons | no | the recipe below |
| Progress, streams, chat answers | 3 programs, with a function `more:` | no | the function, or `while let x = await socket.next()` |
| Errors of one of several | 0 | no | `await (a(), b())` gives both results |
| The first success | 0 | no | could later be an optional parameter of `first` |

Retry (ran):

```mosaic
/// Tries again after 1 s, 2 s, 4 s and so on.
async func retry<T, E>(
  work: async () -> Result<T, E>,
  times: int = 4,
  pause: Duration = 1s,
  again: (E) -> bool = _ => true,
) -> Result<T, E> needs { clock } {
  var wait = pause
  for _ in 1..<times {
    let result = await work()
    if let .error(e) = result, again(e) { await clock.sleep(wait) } else { return result }
    wait *= 2
  }
  return await work()
}
```

It isn't in the library because which errors are worth another try is a decision of each program. For event streams, standards decide it, so `http.subscribe` does it by itself ([cores 10](cores.md#10-http)).

At most one every 100 ms, and always the last one (ran):

```mosaic
watch (place, rests) {
  if rests || sent.last == place { return }
  sent.push(place)
  rests = true
  rest()
}
async func rest() { await clock.sleep(100ms); rests = false }
```

## 12. What agents write from habit

"Today" was tried. "New" isn't built.

| Habit | Today | New message |
| --- | --- | --- |
| `within(5s, load(1))`, `first(load(1), load(2))` | proposes `await load(1)`, which is wrong | "`within` starts the work itself, so that it can end it". **Fix:** `() => load(1)` |
| `let t = load(1)` and then `within(5s, t)` | proposes `spawn` | "`t` runs already. A limit ends only the waiting." Maybe: `async () => await t` |
| `first([() => a(), () => b()])` | a wrong hint about `await` | "the works stand one after the other, without a list". **Fix:** without `[ ]` |
| `Promise.race`, `Promise.any` | a note about `await (a(), b())` | "`first` of `std.tasks`: the others are cancelled". For `any` also: "an error can win" |
| `asyncio.wait_for`, `withTimeout`, `timeout` | "there is no name", without help | "a limit is `await within(5s, () => load())`, from `std.tasks`" |
| `withTimeout(5s) { … }` | "only names in UpperCamelCase take children" | the same |
| `tokio::select! { … }` | three errors of syntax | one error, with an example of `first` and an enum |
| `AbortController`, `signal` | "there is no name" | "work ends with its owner or with the `watch` that started it: change the state that says what should run" |
| `t.cancel()` | a good note | the same note, and "stop it by the state that a `watch` follows" |
| `t.abort()` | proposes `(await t).abort()`, which is wrong | as `cancel` |
| `state job: Task<string>?` | "no type `Task`" | "a task can't be kept. Keep what should run" |
| `debounce(…)`, `throttle(…)`, `clearTimeout` | "there is no name" | an example with `watch` and `clock.sleep` |
| `waitUntil`, `waitFor` | "there is no name" | "`until` of `std.tasks`" |
| `async let x = f()` | an error of syntax | **Fix:** `let x = spawn f()` |
| `for await x in …` | an error of syntax | "`while let x = await next()`" |
| `launch { }`, `Task { }` | proposes a type, or nothing | "call the function, or `spawn` it" |

If `first`, `within` or `until` is used without an import, `mosaic fix` writes it.