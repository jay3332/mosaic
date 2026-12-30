#import "../lib/spec.typ": *

= Execution <execution>

This chapter defines the machine that runs a program: what it consists of at one moment, and the steps from an event to a painted frame.
#Sec("async") adds tasks and services to it.

#note[`spec/model/turns.py` is this chapter as a small program, in which each algorithm and rule is one function. `spec/model/scenarios` holds difficult programs with what they must print. An implementation can use them as tests.]

== Configurations <execution-configurations>

A program runs on one thread. Code of the program is never interrupted by other code of the program; it runs until it ends or waits.
Between two pieces of code, everything about a running program is its #term[configuration]:

#table(
  columns: (auto, 1fr),
  table.header[Part][Content],
  [$T$, the tree], [The services, windows, instances, block instances and nodes that exist now],
  [$sigma$, the store], [For each cell its value and its version (#sec("execution-cells"))],
  [$K$, the tasks], [The tasks that haven't ended, each with its owner and with what is left of it to run (#sec("async-tasks"))],
  [$Q$, the ready queue], [A sequence of tasks that can go on],
  [$W$, the waits], [Timers and other operations that haven't finished, each with a number that counts up as they start],
  [$N$, the new ones], [Instances whose `mount` hasn't run, and nodes that haven't been sent `appear`],
  [$t$, the time], [The time of the turn (#sec("execution-turns"))],
)

*The tree.* At its top are the services that belong to the whole program, and then the windows, in the order in which they were opened. A service takes its place behind the other services when its creation (#sec("components-life")) is over. So the services that it uses come before it.
Four kinds of things are in it:

- An #t[instance] of a component or a service. It contains what its root block shows.
- A #term[block instance]: one appearance of a block, such as the chosen branch of an `if`, one item of a `for`, or the children that another component shows. It has a cell for each `let` and for each name that the block binds. It contains what the block shows.
- A #term[node]: a built-in view, a `draw`, a `layout` or a platform view. It contains what its children show.
- A place for block instances, one for each `if`, `match`, `for`, `provide` and slot in a block.

A block instance belongs to the instance in whose component the block is written, wherever it is shown. Its code uses the cells of that instance.
So `children` that `Card` shows are inside the card in the tree, but belong to the component that wrote them.

#term("tree order")[*Tree order*] puts a thing before what it contains, and what it contains from first to last. The reverse is _reverse tree order_: from last to first, and what a thing contains before the thing itself.

== Turns <execution-turns>

A program runs in #term("turn")[turns]. Each turn has one #term[cause]. These are the causes:

- the program starts, or a window is opened or closed;
- the scene sends an event to one node (#sec("input-events"));
- a timer is due, or another operation has finished (#sec("async-await"));
- the size or a setting of the window has changed, or whether somebody looks at it: `window.width`, `window.height`, `window.visible`, `window.active`, `window.full_screen`, `dark`, `reduced_motion`, `can_hover`, `direction`;
- the person has followed a link to a place in the app (#sec("apps-routes")), or is in another time zone now (#sec("async-builtin"));
- layout has found new sizes, or there are new instances to mount (#sec("execution-layout"));
- a test calls something (#sec("tests-running")).

#algorithm("Turn", takes: [a cause])[
  + Do what the cause asks for: make or remove instances, call a handler, continue a task, or set cells. Code runs until it returns or waits.
  + Finish the turn. Repeat this, each time being one _round_:
    + End everything that is removed and hasn't been ended, in the order in which it was removed (#sec("execution-life")).
    + While the ready queue isn't empty, take its first task away and continue it. When it is empty, ask the conditions of the calls of `until` that wait, the oldest call first (#sec("async-until")). End the first one that gives `true`, continue the task that awaits it, and begin this step again.
    + Go through all watches: the instances in tree order, and in each its watches in the order of their declarations. Start each one that is due when its turn comes (#sec("execution-watches")).
    + Go through all `async computed` in the same way. Start each one that is due (#sec("async-load")).
    + If neither of the last two steps has started anything, update the views (#sec("execution-updates")).
    + If nothing removed is left to be ended, no task is ready, no condition of an `until` holds, no watch or `async computed` is due and no view code is out of date, nothing is left but what this round has #t[put off]. The turn is over if that is nothing. Otherwise start the first of it.
]

#stop-rule("turn.endless")[After 100 rounds a turn isn't over, 10 000 calls of `until` have ended in one turn, or a frame needs more than 100 turns in its step 3.]

#limit("Rounds in a turn", "100")[A turn that needs a round 101 stops the program. Each turn counts from zero.]

*What is put off.* A watch is evaluated to find out whether it is due. If its code would stop the program, the watch is #term[put off]: it isn't due, and the round goes on. An `async computed` is put off if it would be due, but one of its inputs has no value (#sec("async-inputs")) or one of its arguments would stop the program. The views may be about to remove the instance, or a watch may change what is wrong, so the next round looks at it again. Only when nothing else is left to do, the first one starts all the same: watches come before `async computed`, and each kind in the order in which a round goes through it. A watch stops the program then. An `async computed` does so if its arguments or the code that it calls do.

As transitions, with $n$ for the number of the round, $L$ for the watches and `async computed` that this round hasn't looked at, $s$ for whether the round has started one, and $E_C$ for what is removed and waits for its end:

#step($conf(C, "idle")$, $conf(op("run")(c, C), 1, "tasks")$, name: "X-Cause", when: $c "is the next cause"$)
#step($conf(C, n, "tasks")$, $conf(op("end")(i, C), n, "tasks")$, name: "X-End", when: $E_C = [i] dot.c E'$)
#step($conf(C, n, "tasks")$, $conf(op("continue")(k, C), n, "tasks")$, name: "X-Resume", when: $E_C = [] "and" Q_C = [k] dot.c Q'$)
#step($conf(C, n, "tasks")$, $conf(op("continue")(k, C), n, "tasks")$, name: "X-Until", when: $E_C = Q_C = [] "and" k "awaits the oldest" code("until") "whose condition holds"$)
#step($conf(C, n, "tasks")$, $conf(C, n, L, "no")$, name: "X-Look", when: $E_C = Q_C = [], "no condition holds, and" L = op("watches")(T_C) dot.c op("asyncs")(T_C)$)
#step($conf(C, n, [r] dot.c L, s)$, $conf(op("start")(r, C), n, L, "yes")$, name: "X-Start", when: $op("due")(r, C)$)
#step($conf(C, n, [r] dot.c L, s)$, $conf(C, n, L, s)$, name: "X-Skip", when: $not op("due")(r, C)$)
#step($conf(C, n, [], "no")$, $conf(op("update")(C), n, "end")$, name: "X-Update")
#step($conf(C, n, [], "yes")$, $conf(C, n, "end")$, name: "X-Started")
#step($conf(C, n, "end")$, $conf(C, "idle")$, name: "X-Done", when: $op("settled")(C) "and " op("late")(C) = []$)
#step($conf(C, n, "end")$, $conf(op("start")(r, C), n + 1, "tasks")$, name: "X-Late", when: $op("settled")(C) "and " op("late")(C) "begins with" r "and" n < 100$)
#step($conf(C, n, "end")$, $conf(C, n + 1, "tasks")$, name: "X-Again", when: $not op("settled")(C) "and" n < 100$)
#step($conf(C, 100, "end")$, $conf(op("stop")(code("turn.endless")))$, name: "X-Endless", when: $not op("settled")(C) "or " op("late")(C) != []$)

In words: these are the steps of the algorithm, one at a time. $op("settled")(C)$ is the condition of its last step, and $op("late")(C)$ is what is put off, in the order in which a round goes through it. Exactly one rule applies to every configuration that isn't idle or stopped, so a turn has only one possible result.

*Order of causes.* The order in which causes arrive comes from outside, with these exceptions. Timers of one clock fire in the order of the times at which they are due, and those due at the same time in the order in which they were started. An operation finishes after the turn that started it.
What happens while a turn runs, such as a view that loses the focus because it is removed, is a cause for a later turn.

One input can be the cause of several turns. Which nodes get the event is decided when the input arrives (#sec("input-hit")), and then each of them gets it in a turn of its own. A node that is no longer in the tree when its turn comes gets nothing.
The result of an operation that was dropped does nothing either.

*Time.* Each turn has a time, and it is never earlier than that of the turn before. `clock.now()` gives this time, so it doesn't change within a turn.

#example[One click is one turn. `total` is 2 when `print` reads it, and the screen changes once.
```mosaic
import std.ui.{Button}

component Twice {
  state count = 0
  computed total = count * 2
  Button(on click {
    count += 1
    print("$total")
    count += 1
  }) { "$total" }
}
```]

== Cells and dependencies <execution-cells>

A #term[cell] holds one value of an instance or a block instance. These are the kinds:

#table(
  columns: (auto, 1fr),
  table.header[Cell][Its value],
  [`property`], [What the owner's code gave last. It is set when the owner's views are updated],
  [`state`], [What was assigned last],
  [`computed`, the default of a property], [What its expression gives now],
  [a `let` in a view block], [For view code, what its expression gives now. For all other code, what it gave when the views were updated last],
  [`async computed`], [`loading`, `failed(…)` or `ready(…)` (#sec("async-load")), and in a cell of its own `.value`],
  [`consume` of a context], [What the provider's expression gave last. It is set when the provider's views are updated],
  [names that `for`, `match`, `if let` and slots bind], [Set when the block instance is made or updated],
  [`self.width`, `self.height`], [The size of the root view, set in #sec("execution-layout"). #Sec("execution-size") says what holds before that],
  [`self.hovered`, `self.pressed`, `self.focused`], [What holds for the root view (#sec("style-conditions")). They are set in a turn of their own, before the events that belong to it],
  [`window.width`, `window.height`, `window.visible`, `window.active`, `window.full_screen`, `dark`, `reduced_motion`, `can_hover`, `direction`], [Set by the platform],
)

*Changes.* A cell has a #term[version], which counts its changes. To set a cell to a value $v$ means:

#step($conf(op("set")(c, v), sigma)$, $sigma[c |-> (v, n)]$, name: "S-Same", when: $sigma(c) = (w, n) "and" v "is identical to" w$)
#step($conf(op("set")(c, v), sigma)$, $sigma[c |-> (v, n + 1)]$, name: "S-New", when: $sigma(c) = (w, n) "and" v "is not identical to" w$)

In words: the cell has the new value afterwards. It counts as a change only if the value isn't #t[identical] to the last one.
"Differs" always has this meaning in this chapter and the next one: NaN doesn't differ from NaN, and `0.0` differs from `-0.0`.

*Dependencies.* Code _depends_ on the cells that its text names, directly or in functions that it calls, whatever ran last. A computed value counts as one cell. The code is #term[out of date] if one of these cells has another version now than when it ran last.

- A computed value, a default, and a `let` in a view block that isn't #t[steady] are evaluated when they are read and out of date, or were never evaluated. Then their own cell is set to the result as above, and the first result isn't a change. So a computed value whose result stays the same doesn't make anything out of date.
- To find out whether such a cell has another version now, it is evaluated in the same way, but this isn't reading. If its code would stop the program, the program goes on. The cell has no value from then on, which is a change like another value, and the program stops when code reads it.
- View code, which gives the arguments of views, the conditions, subjects and items of `if`, `match` and `for`, and the values of steady `let`s, runs again when the views are updated.
- Watches and `async computed` start again as #sec("execution-watches") and #sec("async-load") say.
- Handlers, functions, tasks, `mount` and the first value of a `state` never run again because of a change.

*A `let` in a view block* is #term[steady] if its name stands in code that isn't view code: in the body of a handler or a lambda, in the condition of a handler, or in an index of a place behind `bind`. The text alone decides this. Its cell is set when its block instance is made, and when the views are updated (#sec("execution-updates")), like that of a name that a `for` binds. Reading it evaluates nothing. So whatever a handler, a function value or a task has changed, a steady `let` keeps the value that the views were updated with last. If its expression stops the program, that happens when it is set, also if nothing reads it.
A `let` that isn't steady is read only by view code.

#example[The handler assigns 100 to `left`, but `few` is still 5: the button was there because `left` was less than 10. When the views are updated, the button goes.
```mosaic
import std.ui.{Button}

type Small = int where self < 10

component Refill {
  state left = 5
  state last: Small = 0
  Column {
    if left < 10 {
      let few: Small = left
      Button(
        on click {
          left = 100
          last = few
        },
      ) { "Refill" }
    }
    Text("$last")
  }
}
```]

#choice[Pure code may run more often than this, or less often if its result can't be different. Whatever stops the program must still stop it, at the same step. `print` in pure code may therefore print more or fewer times.]

#example[The click takes the last name away. To find out whether the text is out of date, `people[1]` is evaluated and would stop the program. But the text is removed in the same update, so nothing reads `person` any more, and the program goes on.
```mosaic
import std.ui.{Button}

component Names {
  state people = ["Ana", "Ben"]
  Column {
    Button(on click => people.pop()) { "Less" }
    for i in 0..<people.count {
      let person = people[i]
      Text("${i + 1}. $person")
    }
  }
}
```]

=== Waiting for a size <execution-size>

The #term("own size")[size] of an instance is _unknown_ until a layout has found it (#sec("execution-layout")). Read while it is unknown, `self.width` gives `window.width`, and `self.height` gives `window.height`. A component that is a thing in space has no size (#code-ref("space.argument")).

Code _needs the size_ of the instance that it belongs to if `self.width` or `self.height` stands in it, or the name of a computed value, a `let`, a default or a function of the component that needs it. The text alone decides this, not what runs: a name counts in a branch that is never taken too. A lambda in it counts too. The body of a handler is code of its own.

A component _uses_ `self.width` if the name stands anywhere in it, also in handlers, lambdas, conditions of `when` and code that never runs, and in the same way `self.height`. Only the sides that a component uses make a size new for its instances (#sec("execution-layout")).

While the size of an instance is unknown, these wait:

- *Views.* An `if`, `match`, `for`, `provide` or slot shows nothing if its condition, subject, items, keys or value need the size. So does a call of a component, a `draw`, a `layout` or a platform view if an argument needs it.
- *An `async computed`* whose call needs the size isn't started. Its value is `loading`.
- *A `watch`* whose expression needs the size remembers no value, and isn't due.

As soon as the size is known, the views count as #t[out of date], the `async computed` is due, and the `watch` remembers the value that its expression has then. Everything else, such as the argument of a built-in view or a #t[steady] `let`, is evaluated with the size of the window, and again when the real one is known.

So nothing is made for a wrong size, and nothing is painted with one. Only the first value of a `state` is never evaluated again: if it needs the size, it is made with that of the window.

*The root view itself.* If the root statement of a component waits, there is no root view whose size could be found. Until there is one, layout puts an empty `Box` in its place. In each direction in which the component reads its size, the box has the extent, the minimum and the maximum that all of its root views have in common (#sec("layout-container")), or those that a call of the component gives instead.

#example[When the program starts, neither branch is made. After the first layout the width is known, and one of them is made, once. Its components load their data once, and the frame that is painted first shows it.
```mosaic
component Shell {
  property list: View
  property page: View
  if self.width >= 800px {
    Row(width: .fill) {
      list
      page
    }
  } else {
    Box(width: .fill) { page }
  }
}
```]

== Watches <execution-watches>

For each `watch e { … }`, an instance remembers a value. It is the value of $e$ when the instance was complete, and later the value with which the block was started last.
The watch is #term[due] if $e$ is out of date and its value now differs from the one remembered. If $e$ has no value now, because its code would stop the program, the watch is #t[put off].

#algorithm("Start a watch", takes: [a watch that is due or put off])[
  + Remember the value that $e$ has now.
  + If the last run of the block is a task that hasn't ended, cancel it (#sec("async-cancellation")). Its `defer`s run now.
  + Call the block. It runs until it returns or waits. If it waits, the rest is a task of the instance.
]

In one round, watches are looked at one after the other. So one that comes later sees what the blocks of earlier ones have written, and starts in the same round. One that comes earlier is looked at again in the next round.
This is also the order of all watches of one context or of one cell of a service: that of the tree, and not that in which the instances were made.
A context and a property change with the views, so a watch of one starts a round later than a watch of the state that it is made from.

#example[What happens with `n` after a click that sets it to 1:
#table(
  columns: (1fr, 1.5fr),
  table.header[Watch][Result],
  [`watch n { n += 1 }`], [`turn.endless`, after the block has run 100 times],
  [`watch n { if n < 4 { n += 1 } }`], [The block runs for 1, 2, 3 and 4. Then `n` is 4],
  [`watch n { n = n.clamp(0, 10) }`], [The block runs once, or twice if it changes the value],
  [`watch n > 0 { n = 5 }`], [The block runs once. The condition is still true for 5],
)]

A value that changes and changes back within a round starts nothing. Neither does a block that has written a `defer` with an assignment, if the assignment restores the value that is remembered.

#note[The value is remembered before the old run is cancelled, so a `defer` of the old run that changes `e` starts the watch again. The other order would lose this change.]

== Making and removing <execution-life>

#Sec("components-life") says how instances are made and removed. This section adds what it says nothing about: block instances, nodes, and what is left afterwards.

*Making.* A block instance is made like the root block of a component: first its cells, then its views, from first to last, each completely before the next. The steady `let`s are set in the order in which they are written. Another `let` isn't evaluated before something reads it.
A node is made in this order: its arguments, in the order in which they are written, then what is in it.
Everything that is made is in the tree at once. An event that a child sends while the views of its owner are made is handled at once, as at any other time. It changes the owner's cells, and view code that ran before is then out of date.

#algorithm("Remove", takes: [an instance or a block instance])[
  + From now on, it is #term[removed]. An event that a removed instance sends does nothing.
  + Remove the instances and block instances in it, from last to first.
  + Its nodes are gone from the tree. It waits for its end, behind all that wait already.
]

#algorithm("End", takes: [a removed instance or block instance])[
  + If it is an instance, cancel its tasks, the one started last first. Repeat this until none is left.
  + Send `disappear` to each of its nodes that listens to it, in reverse tree order.
  + If it is an instance, run the `defer`s that its ended `mount`s have left (#sec("execution-layout")). The `mount` that ended last comes first, and in each the last `defer`.
]

If something is removed by an `if`, a `match`, a `for` or a slot, one thing comes before this: the code of `exit` of each view in it runs once more, in tree order, whether it is out of date or not (#sec("views-motion-enter")). All cells are still there then. An implementation may leave out the `exit` of a view that doesn't show it because what is around it leaves too.

Removing runs no other code of the program. What the screen still shows of the nodes is only a picture (#sec("views-motion-enter")). A window that is closed is removed in a turn of its own.

A handler that runs at the end of a block instance sees the names that it binds, and its steady `let`s, with the values that they had last.

#note[If a handler of `disappear` ran while views are updated, it could change a cell that a condition around the views had tested before: the views in it would then run although the condition no longer holds. Now all of a pass sees the same values of all states.]

*What is left.* Function values can refer to an instance that is removed, and tasks of services can call them. The cells of a removed instance keep their last values. Code that belongs to it reads and writes them as before, and computed values follow. The names and the steady `let`s of a removed block instance stay as they are. A context isn't among these cells: such code gets what its `provide` gave last, also if this was after the instance was removed. But nothing reacts: no watch and no `async computed` of it starts, and none of its views are updated.
A task that such code starts is cancelled at its first wait (#rule("T-Late")).

*The end of the program.* When the last window or the first one is closed, or the platform asks the program to end, the windows are removed from the last to the first, each in a turn of its own. Then the services are removed, from the last to the first in the tree, all in one turn. Each is ended before the next is removed. If the platform ends the program without asking, as when a page is closed or a process is killed, nothing runs.

== Updating views <execution-updates>

To update the views means to run the view code that is out of date, once, in tree order. #Sec("views-updating") says what the results do to the tree. This section says which code runs when.

A piece of view code is the code of one argument, of the condition of an `if`, the subject of a `match`, the items of a `for` with their keys, the value of a slot or a `provide`, the condition of a rule, the value of a `set`, or of a steady `let`. It is evaluated, and its result applied, in one go. The value of a `set` is evaluated only while the conditions around it hold, and a condition only while those around it do. Where only the view knows whether a condition holds, as with `hovered`, the code may also run while it doesn't.
The pieces of an instance are those in its root block and in all block instances that belong to it, wherever they are shown.

#algorithm("Update the views")[
  + Go through the tree in tree order, starting with the services. Things that are made on the way are not gone through, because they are up to date.
  + At an instance:
    + Note which of its pieces are out of date now. Only these run in this pass, each when the walk comes to its place.
  + At a node, a call of a component, or a place for block instances:
    + Run its pieces that are noted, with the values that the cells have at that moment.
    + Apply the results. An instance gets its new properties, and the walk goes on in it before it comes to what follows. An `if`, `match`, `for` or slot removes and makes block instances.
    + If names that a kept block instance binds have got other values, note the pieces that depend on them too.
  + At a block instance, and at an instance for its root block, before what is in it:
    + Run the pieces of its #t[steady] `let`s that are noted, in the order in which they are written, and set the cells. If one has got another value, note the pieces that depend on it too.
]

In words: parents come before children, everything in a child comes before what follows the child, and each piece runs at most once in a pass.

Nothing that runs in a pass can write a cell of a state. What handlers of `disappear`, `defer`s and async functions change afterwards is for the next round.

*Order in a `for`.* The keys of all items are computed first. Then
+ the block instances whose key isn't there any more are removed, from last to first,
+ those for new keys are made, in the order of the items,
+ the walk goes through the ones that were kept, in the order of the items, and gives each its item.

*Order in an `if`, `match` or slot.* If another block has to be shown, the old block instance is removed first. Then the new one is made.

#example[A click on `close` removes `old` and makes `second` in one pass. After it, the handler of `old` sets `n`, and `second` starts to load. The next round makes `first`. All are there before anything is painted, and the program prints `load second` and then `load first`.
```mosaic
import std.ui.{Button}

component Later {
  state open = true
  state n = 0
  Column {
    Button(on click => open = false) { "close" }
    if open { Text("old", on disappear => n = 1) }
    if n > 0 { Panel(name: "first") }
    if !open { Panel(name: "second") }
  }
}

component Panel {
  property name: string
  async computed content = load()
  Text(name)
  async func load() -> int {
    print("load $name")
    return 0
  }
}
```]

#choice[An implementation may skip pieces that aren't out of date in any way it likes, and may move nodes in any order. The order in which instances and block instances are made and removed is fixed, because their tasks and handlers can be observed.]

== Layout and mounting <execution-layout>

A #term[frame] is what brings the result of turns onto the screen. A frame is needed when one of these holds:

- the tree or something in it has changed since the last frame, or an animation runs;
- an instance or node waits for `mount` or `appear`;
- a size that the program can read has to be set;
- a task waits for `clock.frame()`.

#choice[When a frame happens is up to the platform, as long as each needed frame happens some time. Several turns can come before it.]

#algorithm("Frame", takes: [a time])[
  + Finish the operations `clock.frame()` that wait, in the order in which they were started. Each is a turn.
  + Move all animations to the time of the frame.
  + Repeat this:
    + Lay out the tree (#sec("layout")).
    + Find the sizes that are new. An instance with a root view, or with a box in its place, has a new size if its component uses `self.width`, and this is unknown or differs from the width of that view, or if the same holds for `self.height`. A node has a new size if it listens to `resize` and has another size than it was told last. Skip those that this step has found before in this frame, not counting the time when it was their first size.
      If there are any, do one turn whose cause is: set `self.width` and `self.height` of all of them, let the watches that waited remember their values, then send `resize` to the nodes, in tree order. Go on with the next repetition.
    + If instances haven't been mounted or nodes haven't been sent `appear`, do one turn whose cause is: go through them in tree order. For an instance, run its `mount`s, in the order of the declarations. Send `appear` to a node. Go on with the next repetition.
    + Otherwise leave the repetition.
  + Paint what has changed, and tell assistive technology.
]

In words: before anything is painted, every instance that shows something has got a size, has been mounted, and has been laid out again if this changed something. After its first size, an instance or node is told at most one other in the same frame.

- Only what a component uses counts. If it uses only `self.width`, another height is no new size for its instances: no turn happens because of it, and another width in the same frame is still told. For a node that listens to `resize`, both sides count.
- The `mount`s of services come before those of components, because services come first in tree order. In a component they come before the `appear` of its nodes, and before the `mount`s of the components in it.
- An instance or node that was removed before its `mount` or `appear` could run doesn't get it, and doesn't get `disappear` later either.
- Everything in one repetition of step 3 is one turn. The watches that a `mount` causes to start therefore run after all `mount`s and `appear`s of this repetition.

*A `mount`* is called like an async function, and is a task of the instance. The `defer`s that stand directly in its block don't run at its end. They are kept until the instance is removed. If the task is cancelled, they run then, as in any task.

== Stopping <execution-stopping>

A program #t("stop")[stops] when code of the program does something that #sec("appendix-stops") lists. This can happen in a turn, in layout (`arrange`) and in painting (`paint`).

#step($conf(C, dots)$, $conf(op("stop")(k, m, p))$, name: "X-Stop", when: $"the next step gives the stop" (k, m, p)$)

In words: wherever the program is, it ends with a code $k$, a message $m$ and a place $p$ in the source. There is no step from there.

- Nothing of the program runs any more: no `defer`, no `disappear`, no other task. Only `on stop` of the app follows (#sec("execution-last-moment")). Files and connections are closed by the platform.
- What the code had done before in the same turn stays done, such as requests that were sent. No other frame of the program is painted.
- In a development build, the message, the place and the cause of the turn are shown. In a test, the test fails (#sec("tests-running")).

#choice[What a release build shows after a stop is up to the platform: it may end the process or show a message. It must report the code, the message and the place where the platform keeps such reports, such as the console or the standard error output.]

Too many active calls and full memory are stops like the others (#sec("statements-functions")). They are the only ones that can happen at different places on different targets.

=== The last moment <execution-last-moment>

An `app` can have a block `on stop(p) { … }`. It isn't a way back: the program has stopped, and stays so. It can save what would be lost, and note what has happened.

```mosaic
import std.ui.{TextArea}

service drafts {
  state text = ""
  func write(new: string) { text = new }
}
component Editor {
  consume drafts
  TextArea(label: "Text", value: drafts.text, on change(new) => drafts.write(new))
}
app Notes {
  window Main { Editor() }
  on stop(problem) {
    storage.set("draft", drafts.text)
    storage.set("problem", "${problem.code} at ${problem.place}: ${problem.message}")
  }
}
```

#algorithm("The last moment", takes: [a stop $(k, m, p)$ of a program whose app has `on stop`])[
  + Run the block once, before a window closes. Its parameter has the type `Problem` of the library, with the code $k$, the message $m$ and the place $p$ as texts. The place is empty where a build doesn't know it.
  + If it stops too, it ends there, and nothing is reported about that.
  + What it has started with calls of the functions of `files` that write or remove is finished by the platform. Nothing else that it has started goes on.
]

The block reads services by their names, without a declaration. They are those of the app: what its `provide` gives, or their defaults. A service that the program hasn't used until then is made now. States are as the code that stopped has left them, also in the middle of a function that wanted to change two of them.
The block can call functions with effects. No `watch` and no view follows what it changes. It isn't `async`: there is nothing left that could wait.
It doesn't run in tests, which have no app, and not when somebody ends the program from outside.

An `on` for something else than `stop` in an `app` is the error #code-ref("event.unknown"), and a second one for `stop` is #code-ref("event.duplicate").

== What can be observed <execution-observable>

An implementation can do anything that leaves the #t[observable behavior] as it is (#sec("introduction-behavior")). For the machine in this chapter this means:

#table(
  columns: (1fr, 1fr),
  table.header[Must be kept][Can change],
  [The order of calls of services and foreign functions with effects, and their arguments],
  [How often pure code runs, and what is kept in between],
  [The order in which things are made and removed, as far as code with effects runs in it],
  [How the tree, the store and versions are represented, and whether they exist],
  [What every painted frame shows],
  [When frames are painted, and which work is done between turns],
  [Whether, where and with which code the program stops],
  [Which of two equal messages is shown for a stop in code that was joined from several places],
  [The order of tasks that become ready],
  [Whether a task that never waits is a task at all],
)

Turns make this simple to check: *with the same causes at the same times, and the same answers from outside, two implementations do the same in each turn.* A recorded sequence of causes can be replayed in another one, up to the turn where the first difference is.

#note[Instances without tasks, watches, `mount` and handlers for `disappear` can't be observed being made. A compiler can join them with the component around them, or make them later.]
