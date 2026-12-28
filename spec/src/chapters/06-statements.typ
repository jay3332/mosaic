#import "../lib/spec.typ": *

= Statements and functions <statements>

This chapter defines what each statement does, how a variable changes, how blocks, loops and functions end, and which code may have effects.
Blocks of views look similar, but are evaluated in another way; #sec("views-blocks") defines them.

== Blocks and scope <statements-blocks>

A block is a list of statements, which run one after the other.

#judgment($sigma tack s arrow.b.double o tack.l sigma'$)[In the state $sigma$, the statement or block $s$ ends with the outcome $o$, and leaves the state $sigma'$.]

The outcome is _done_, or a way of leaving: _return_ $v$, _break_ or _continue_. The first statement that isn't done decides the outcome of the block, and those after it don't run.

#rules(
  infer(inline: true, name: "S-Next", $sigma tack s arrow.b.double "done" tack.l sigma_1$, $sigma_1 tack b arrow.b.double o tack.l sigma_2$, $sigma tack s ; b arrow.b.double o tack.l sigma_2$),
  infer(inline: true, name: "S-Leave", $sigma tack s arrow.b.double o tack.l sigma_1$, $o != "done"$, $sigma tack s ; b arrow.b.double o tack.l sigma_1$),
)

*Scope.* A name that a statement binds can be used from the next statement to the end of the block, also in blocks inside of it. When the block ends, its variables are gone.
A name can hide one from a block or declaration further out. Two names in the same block can't be equal (#sec("declarations-lookup")).

*Expressions as statements.* An expression can stand as a statement. It is evaluated, and its value is dropped.

#error-rule("statement.unused", severity: "warning")[An expression whose value is dropped has no effect: it calls no function with effects, no mutating function and no `print`, and its type isn't `void` or `never`.]
#error-rule("statement.lost_error", severity: "warning")[An expression whose value is dropped has effects, and is a `Result<T, E>` where `E` isn't `never`, so nothing looks at whether it has failed. The same goes for a call that only starts a task with such a result (#sec("async-calls")). `let _ = e` says that it doesn't matter.]

*The value of a block.* The blocks of an `if` with `else`, and of the arms of a `match`, have a value: that of the last statement if it is an expression, which includes `if` and `match`, and otherwise the value of `void`. The bodies of functions and lambdas, and all other blocks, have none. They need `return`.

#error-rule("function.missing_return")[The end of the body of a function or lambda can be reached, though its result type isn't `void`. If the last statement is an expression that fits, the message suggests `return`. #Sec("input-keys") says when the handler of a `key` needs one.]

*Blocks that always leave.* Whether the end of a statement can be reached is decided by its form:

- `return`, `break`, `continue`, `go` and an expression of type `never` always leave.
- A block always leaves if one of its statements does.
- An `if` with `else` always leaves if both of its blocks do, and a `match` if all of its arms do.
- `while true` always leaves if no `break` in its body belongs to it.
- Everything else doesn't, whatever the values are.

The type of a block that always leaves is `never`. So one branch of an `if` can `return` while the other gives a value.

#error-rule("statement.unreachable", severity: "warning")[A statement follows one that always leaves, in the same block.]

#example[
```mosaic
func price(count: int, code: string?) -> int {
  let discount = if let code = code {
    match code {
      case "SPRING" => 20
      case _ => 0
    }
  } else if count > 100 {
    5
  } else {
    return count * 10
  }
  return count * (10 - discount / 10)
}
```]

== Bindings <statements-bindings>

`let p = e` evaluates `e` and gives names to its parts. The pattern `p` must match every value (#sec("expressions-patterns")); mostly it is a single name or a tuple.
`var p = e` does the same, but each name is a variable.

#rules(
  infer(inline: true, name: "S-Let", $Gamma tack e => T$, $p : T tack.l Delta$, $Gamma tack #code("let") p #code("=") e tack.l Gamma, Delta$),
  infer(inline: true, name: "S-LetAs", $Gamma tack e arrow.l.double T$, $p : T tack.l Delta$, $Gamma tack #code("let") p #code(":") T #code("=") e tack.l Gamma, Delta$),
)

In words: the type is the written one, or else the type of the value. $tack.l Gamma, Delta$ is the environment for the statements that follow.
`e` can't use the names that it is bound to: in `let x = x + 1`, the right `x` is one from further out.

Every name gets a value where it is declared, so there is no variable without one.

*`let p = e else { … }`* allows a pattern that doesn't match every value. An optional is opened, as in `if let`: after `let user = session.user else { return }`, `user` is the value inside. If the pattern doesn't match, the block runs, and it must always leave. The names of `p` can't be used in it.

#error-rule("name.unused", severity: "warning")[Nothing uses a name that is given by `let`, `var`, a pattern or a parameter of a lambda, a state, computed value or function of a component, or a function of a `layout` or `draw`. `_` takes the place of a value that isn't needed. An arm `case x` for the value in an optional can only have it behind an arm for `none`, because `_` matches `none`, too. In a package that has an `app` and that no other package depends on, this also counts for each declaration, for a property with a default that no call gives, and for a token of a theme that is only given a value. In others, it counts for each declaration without `export` in a module that exports something. Both are only reported when the program has no errors.]
#error-rule("statement.else_continues")[The end of the block after `else` of a `let` can be reached.]

== Assignment <statements-assignment>

`t = e` gives a new value to a #t[place]. A place starts with a variable, and is followed by any number of these steps:

#table(
  columns: (auto, 1fr, auto),
  table.header[Step][Goes to][Allowed],
  [`.name`], [a field of a struct], [anywhere],
  [`.0`], [a part of a tuple], [anywhere],
  [`[i]`], [the item of a list at the position $i$], [anywhere],
  [`[a..<b]`], [a part of a list], [anywhere],
  [`[k]`], [the entry of a map for the key $k$], [as the last step, with `=`, and in front of `?.`],
  [`?`], [the value in an optional, if there is one], [in front of `.`],
)

*Parts of lists.* `xs[a..<b] = ys` gives the items at these positions the values of `ys`, which needs to have as many. `xs[a..<b].f()` with a mutating `f`, and an assignment to something in a part, change a copy of the part, which then goes back to where it was taken from, also with the same count. First $a$ and $b$ are evaluated, then the arguments or the new value, and then the copy is taken. The list can't be behind a `?.`.
Another count, and positions that the list doesn't have, stop the program with `panic`.

The variable is a `var` of the same function, a state of the same component or service, or in a `mutating` function `self` or a field of `self` by its name.

#infer(
  name: "S-Assign",
  $t "is a place of type" T$,
  $Gamma tack e arrow.l.double T$,
  $Gamma tack t #code("=") e$,
)

For `m[k] = e` on a `Map<K, V>`, $T$ is `V`. The entry is added or replaced (#sec("types-collections")).

`t += e` means `t = t + e`, except that the path is evaluated only once, and the same goes for `-=`, `*=`, `/=`, `%=`, `&=`, `|=`, `^=`, `<<=` and `>>=`. The type of `t + e` must fit $T$.

#algorithm("Assign", takes: [a place $x.pi$ with a variable $x$ and steps $pi$, a value `e`, and perhaps an operator $plus.o$])[
  + Evaluate the indexes and keys in $pi$ from left to right, once.
  + If there is an operator, read the value $v$ of the place now. An index outside of its list stops the program here.
  + Evaluate `e` to $w$.
  + If there is an operator, compute $v plus.o w$ and call it $w$.
  + Take the value that $x$ has now, and follow $pi$ in it with the indexes from step 1. An index outside of its list stops the program.
  + Give $x$ the value that differs from this one only at the end of $pi$, where it has $w$.
]

So if `e` waits (#sec("async-tasks")), `t += e` writes what $t$ was before the wait, and what has changed $t$ in the meantime is lost.

#error-rule("async.old_value", severity: "warning")[The value that is assigned to a state is made from what that state was before an `await` in the same assignment, as in `t += await f()` and `t = t + await f()`.]

*Behind `?.`.* `page?.count = 3` changes what is in the optional `page`, and the optional then has the changed value. If there is no value, nothing happens. So step 1 goes along $pi$ and looks at the optional in front of each `?.`: at the first `none`, the assignment ends, and neither the indexes behind it nor `e` are evaluated.
An index can change what stands in front of a `?.`, and evaluating `e` can take it away, or wait while other code does. Therefore steps 2 and 5 look at the optionals again, and at a `none` the assignment ends there, without a change.

In `m[k]?.n = e`, the optional is the entry of a map. The entry is replaced if there is one, and none is added.

A target with `?.` that isn't one place in the end is an error like any other: `x` in `x?.n = 1` must be a variable, and in `(x?.n) = 1` the parentheses end the chain, whose value is no place.

#infer(
  name: "E-Assign",
  $sigma tack i arrow.b.double n tack.l sigma_1$,
  $sigma_1 tack e arrow.b.double w tack.l sigma_2$,
  $0 <= n < |sigma_2 (x)|$,
  $sigma tack x#code("[")i#code("] =") e arrow.b.double "done" tack.l sigma_2 [x |-> sigma_2 (x)[n |-> w]]$,
)

In words, for a list in a variable: first the index, then the value, and then the item is replaced in the list as it is by then.

#example[In a component, functions can change the state that is being assigned to.
```mosaic
component Order {
  state xs = [10, 20, 30]
  func first() -> int { print("first"); return 0 }
  func drop() -> int { xs.remove(at: 1); return 5 }
  mount {
    xs[first()] += drop()
    xs[2] = 1
  }
  Text("${xs.count}")
}
```
The first statement of `mount` prints `first` once, reads 10, takes out 20, and stores 15 in what is left: `[15, 30]`. The second one stops the program, because position 2 doesn't exist any more.]

#error-rule("assign.target")[Something is assigned to that isn't a place: a name bound by `let`, `for` or a pattern, a parameter, a constant, a computed value, a part of a text or a payload, or the result of a call.]
#error-rule("assign.map_entry")[Another step or a call of a mutating function follows an entry of a map without `?.`, or an operator such as `+=` is used on it. `m[k]` is an optional, so it must be clear what happens without an entry: `m[k] = (m[k] ?? 0) + 1`, or `m[k]?.n += 1`.]
#error-rule("assign.refined")[A part of a value with a refinement type is assigned to, or a mutating function is called on such a value. The condition is about the whole value, so the whole is replaced: `range = range.with(end: 5)`, with a proof or `from`.]
#error-rule("statement.lost_change", severity: "warning")[A variable of a function or lambda is changed by an assignment, or by a call of a mutating function whose result is `void` or dropped, and on no way from there is the variable read before it gets another value or its block ends. `t += e` doesn't count as reading `t`. Only the last change of each variable is reported.]

=== Functions that change their value <statements-mutating>

A `mutating func` of a type computes a new value for the place that it is called on. In its body `self` is a variable, and so its fields and items are places.

`t.f(a)` for a mutating `f` runs like this:

+ Evaluate the indexes in the path of `t`.
+ Evaluate the arguments.
+ Read the value of the place, as it is now, and run the body with it as `self`.
+ When the body has ended, give the place the value that `self` has now, as in the last two steps of an assignment.
+ The value of the call is that of the `return`.

The path can go through `?.`, as in an assignment. Without a value at step 1 or 3, nothing after that happens, and the chain that the call belongs to is `none` (#sec("expressions-operators")).

While the body runs, the place still has its old value. This can be seen only if an argument is a function that reads it; if such a function writes the place, the last step replaces what it wrote.

#error-rule("assign.mutating")[A mutating function is called on something that isn't a place. For a `let`, the message suggests `var`. For an entry of a map it is `assign.map_entry`.]

`xs.push(1)` on a copy changes only the copy: after `var b = a`, `b.push(1)` leaves `a` as it is.

=== Places that a call lends <statements-lending>

A parameter with `mutating` in front changes a place of the caller. In the body it is a variable. The call writes `&` before the place:

#example[`into` is `all`, and `all` has three items afterwards.
```mosaic
func add_all(from: List<int>, mutating into: List<int>) {
  for x in from { into.push(x) }
}
func three() -> List<int> {
  var all = [1]
  add_all([2, 3], into: &all)
  return all
}
```]

After `&` stands a place that could be assigned to here (#sec("statements-assignment")), or a part of a list (`&xs[a..<b]`). It has exactly the type of the parameter, because the value goes both ways. The path can't go through `?.`. That of the value on which the function is called can, as in `t?.take(&m)`.

A call with such arguments runs like this:

+ Evaluate the operands in the order in which they are written. For a place after `&`, and for the one that a `mutating` function is called on, these are the indexes in its path, and the ends of ranges.
+ Read the value of each of these places, as it is now, and run the body with them as the parameters.
+ When the body has ended, by itself, with `return` or with `?`, give each place the value that its parameter has now, in the order of the parameters, with `self` first. A part of a list needs to have as many items as before, or the program stops with `panic`.

So the same place as a plain argument of the same call gives its old value.

*Two places of one call can't meet.* They meet if they start with the same variable, and neither their fields nor constant indexes make them different. For a part of a list, the whole list counts. So `&a.x, &a.y` and `&xs[0], &xs[1]` are right, and `&xs[i], &xs[j]` isn't.

*A state* can be lent only to a function without effects.

`mutating` parameters are for functions of modules and types. A function that has one isn't `async` or `const`, and can only be called, not used as a value. Functions of traits, services, components and `extern` blocks, templates and kernels have none, and neither have lambdas.

#error-rule("lend.missing")[An argument for a `mutating` parameter has no `&`.]
#error-rule("lend.needless")[An argument has a `&`, and it isn't for a `mutating` parameter.]
#error-rule("lend.place")[What stands after `&` isn't a place that can change here, or its path goes through `?.` or an entry of a map, or it belongs to a state and the function has effects.]
#error-rule("lend.twice")[Two places of a call can meet.]
#error-rule("lend.parameter")[A parameter is `mutating` where that isn't allowed, or it has a default value.]
#error-rule("lend.value")[A function with a `mutating` parameter is used as a value.]
#error-rule("lend.waits")[An `async` function has a `mutating` parameter.]

== Loops <statements-loops>

`while c { … }` tests its conditions (#sec("expressions-conditions")) before each round and ends when one fails.

`for p in e { … }` evaluates `e` once, and runs its block for each item of this value, in order. The names of `p` are new in each round.

#table(
  columns: (auto, auto, 1fr),
  table.header[`e` is][`p` is for][Order],
  [`List<T>`], [`T`], [the positions, from 0],
  [`Set<T>`], [`T`], [as in #sec("types-collections")],
  [`Map<K, V>`], [`(K, V)`], [as in #sec("types-collections")],
  [`string`], [`char`], [the positions, from 0],
  [`a..b`, `a..<b` on integers], [their type], [upward; no round if $a > b$],
)

The block can change the variable that `e` came from; the loop goes through the items that were there at the start.

`break` ends the innermost loop around it, and `continue` its current round. They can't reach a loop outside of the lambda or `defer` in which they stand.

#error-rule("type.not_iterable")[`for` goes through something else than the types in the table.]
#error-rule("statement.no_loop")[`break` or `continue` stands outside of a loop.]
#error-rule("statement.key")[`key` is used in a `for` that doesn't make views.]

== Leaving early <statements-leaving>

`return e` evaluates `e`, which must fit the result type, and ends the innermost function, lambda, handler, `watch`, `mount` or test. `return` alone does so where the result type is `void`.
The result type of a handler, a `watch`, a `mount` and a test is `void`. Only handlers of `key` can give a value (#sec("input-keys")).
Postfix `?` (#sec("expressions-optionals")) does the same with the value that it returns.

On the way out, the `defer`s of each block that is left run, from the innermost block to the outermost.

#error-rule("statement.return")[`return` has a value of another type than `void` where the result is `void`, or none where it isn't. Or it has a value in a handler whose condition has said already that the key is used (#sec("input-keys")).]

If the program stops, nothing runs any more, not even a `defer`.

#stop-rule("program.panic")[`panic(message)` is called. The message is that of the stop.]

== Defer <statements-defer>

`defer s` does nothing at first. When the block in which it stands ends, in whatever way, `s` runs, if the `defer` itself was reached. Several run in the opposite order.

- `s` sees the variables as they are when it runs.
- The value after `return` is computed before. `s` can't change it.
- In a loop, the block of each round has its own `defer`s.
- In a `mount`, those that stand directly in its block run when the instance is removed (#sec("components-effects")).
- They also run when a task is cancelled (#sec("async-cancellation")).

#error-rule("defer.leaves")[The code after `defer` contains, outside of lambdas, `return`, postfix `?`, `await`, or a `break` or `continue` for a loop around the `defer`.]

#example[Prints `body`, `second`, `first`, and gives 1.
```mosaic
func f() -> int {
  var n = 1
  defer print("first")
  defer { n = 5; print("second") }
  print("body")
  return n
}
```]

== Functions <statements-functions>

A `func` has a name, parameters with types, a result type, and a body. Without `->`, the result type is `void`.
The parameters are bound like names of a `let`, so they can't be assigned to, except those with `mutating` (#sec("statements-lending")). The names of the parameters are the names for arguments.

#error-rule("function.duplicate_parameter")[Two parameters of a function, two type parameters, or a parameter and a type parameter have the same name.]

A body with `=` is one expression, which must fit the result type. If the result is `void`, it must have the type `void`. A block gives its result with `return`.

*Modifiers.* A function can have these:

#table(
  columns: (auto, 1fr, 1.2fr),
  table.header[Modifier][Allowed for functions of][Not together with],
  [`async`], [modules, types, traits, components, services], [`mutating`],
  [`static`], [types, `extend`s, traits], [`mutating`],
  [`const`], [modules, themes, types, `extend`s], [`async`, `mutating`, and `needs`],
  [`mutating`], [types, `extend`s, traits], [`async`, `static`, `const`, and `needs`],
  [`pure`], [`extern` blocks], [`async` and `needs`],
  [`intrinsic`], [the standard library], [a body],
)

#Sec("expressions-const-calls") says what `const` does.

A function has a body, except in a trait, a service or an `extern` block, and with `intrinsic`. A function without a body in a service must be given by every implementation (#sec("async-services")).

#error-rule("function.modifier")[A function has a modifier where it isn't allowed, or two that exclude each other. `static` and `mutating` before a function of a module are `syntax.modifier`, and `intrinsic` is `syntax.reserved`.]

*Calls.* A call evaluates the arguments (#sec("expressions-calls")) and then runs the body with the parameters bound to them. Functions can call each other in any order, and themselves.

#limit("Calls inside each other", "at least 1000")[A program can have 1000 calls of functions, lambdas and computed values active at the same time. An implementation says how many more it allows.]
#stop-rule("program.too_deep")[More calls are active at the same time than the implementation allows, or a value is nested too deep for JSON.]
#stop-rule("program.out_of_memory")[The memory that the program may use is full.]

#choice[The number of calls that can be active, from 1000 up, and the memory that a program may use.]

== Purity and needs <statements-purity>

An #term[effect] is something that a piece of code does besides giving its value. These are effects:

+ writing a state of a component or service, by assignment or by a mutating function;
+ calling an event, and `go` and `claim()` in a gesture;
+ calling a function that has an effect;
+ calling a function of a service that has no body, or that is `intrinsic`;
+ calling a foreign function that isn't marked `pure`;
+ calling an #t("action")[action], that is, a function value whose result type is `void` or that is `async`;
+ `await`, `spawn`, and starting a task by calling an `async` function.

Reading a state, a context or a token, writing a local `var`, and making a lambda aren't effects. `panic` isn't one either.
Painting on a `Canvas` isn't one, and neither is calling `place` of a child of a `layout`. A canvas exists only while something is painted, and only `paint` of a `draw` is given one (#sec("layout-custom")). So whoever calls a function with a parameter `Canvas` has got one, and such a function needs no `needs`.
`print` isn't an effect, but it isn't allowed in constants, tokens, conditions of refinement types and specs.

Code is _pure_ if it has no effects. Its value then depends only on the names in it and on the states that it reads.

#choice[Pure code may run again, or not at all if its value is known. Only `print` may show the difference; whether and where the program stops can't depend on it.]

*Which functions have effects.*

- A function of a module or of a type must be pure, unless it declares `needs`. `needs { a, b }` allows it to use the services and contexts `a` and `b`, and to have effects. `needs { }` allows effects without a service.
- A function of a component or a service may have effects.
- A function of a service has effects if it gives no value or declares `needs`, whatever its body does, and one without a body also if it is `async`. Any other one without a body has none, and may stand in pure code.
- Whether a function that may have effects has any is found by following its calls. All calls in its text count, also those that would never run.
- A function of a trait without a body, called on a type parameter, counts as having all effects if it has `needs`, and as pure otherwise. An implementation has the same `needs`.
- A function that implements one of a service may have effects only if the one of the service has.

#error-rule("effect.not_pure")[Code that must be pure has an effect, and #code-ref("state.in_view") doesn't apply. The message names the effect, and the calls that lead to it.]
#error-rule("needs.missing")[A function, `watch` or `mount` calls a function, other than one of a service, whose `needs` name a service or context that isn't in its own `needs`, and that the component or service around it neither consumes nor names in the `needs` of a member. Or a handler calls one, and its component neither consumes what this needs nor names it in the `needs` of a member.]
#error-rule("needs.unused", severity: "warning")[A function names a service in `needs` that it doesn't use, directly or by a call.]

A service that is used without any declaration is the error #code-ref("context.not_consumed").

*Where code must be pure:* in view blocks and arguments of views, except for the bodies of handlers; in computed values, defaults, constants, themes and templates; in the conditions of `when`, `watch` and refinement types; in the condition and the body of a quantifier; in specs and kernels; in functions that are pure by the list above.

*The first value of a state* must be pure too, except that the effects 4 and 5 are allowed in it, also through functions. This is safe because it is evaluated exactly once. So `state items = load(storage.get("items"))` is right, and starting a task there is an error.

=== Functions as values <statements-function-values>

Whoever calls a function value doesn't know which function it is. So the type says whether it can have effects: calling an #t("action")[action] always counts as an effect, and calling any other function value never does. For this to be true, a value of any other function type must be pure:

- A lambda or a named function with effects fits only a type of actions. If the type is that of a parameter or field, its form in the declaration counts, before type arguments are put in: `() -> T` isn't a type of actions, also if `T` is `void` in a call. If a type argument makes a type of functions with a `Canvas` out of a type of actions in the result of a call, as `Canvas` does with `() -> (T) -> void`, the call is wrong.
- There are two exceptions, for a lambda that is written directly as an argument for a parameter with any function type, if nothing that is left after the call can hold it: with the type arguments put in, neither the result type of the function that is called, nor for a `mutating` one the type of the value that it is called on, nor the type of a `mutating` parameter contains a function type or `View`:
  - If that function is pure, the lambda may have effects. Such a call has the effects of the lambda.
  - If that function is foreign and not pure, the lambda may call foreign functions without `needs`, also through other functions, and have no other effects. This is how it reads what a library passes to it: `sum_by(rows, row => size(row))`.

The first is safe because a pure function can use the lambda only while it runs. One that could keep it, as `mutating func add(make: () -> int)` of a struct with a `List<() -> int>`, takes none with effects: a computed value could call it later. The second is, because the call is an effect itself, and foreign code that calls the lambda later is stopped (#sec("interop-functions")).

#error-rule("effect.hidden")[A function with effects is used where none of these rules allows it.]

Making an action in pure code is allowed. This is how a view says what happens later: `Command(title: "Reply", run: () => reply(letter))`.

#example[
```mosaic
service numbers {
  state next = 0
  func take() -> int { next += 1; return next }
  func several(n: int) -> List<int> = (1..n).map(_ => take())
}

func each<T>(items: List<T>, act: (T) -> void) needs { } {
  for x in items { act(x) }
}
```
`several` has effects, because of the lambda. `each` calls an action, so it needs `needs { }`.
```mosaic-part
service numbers {
  state next = 0
  state maker: () -> int = () => take()       // error effect.hidden
  func take() -> int { next += 1; return next }
}
```]

=== Work in the background <statements-background>

`in_background(work)` runs a piece of code beside the program (#sec("async-background")). It is a function of the library with the type `async <T>(work: () -> T) -> T`, but three rules hold only for it.

+ `work` is a lambda without parameters that is written in the call, or the name of a function. A value of a function type isn't allowed: nobody knows what it reads.
+ The code of `work` must be pure, except that it may call functions of `extern c`, `extern rust` and `extern wasm` with effects. It may call functions of the component around it that keep to this. States and computed values of a service may be read, but none of its functions may be called.
+ What `work` reads and what it gives must not be, or contain, a function, a `View`, a task, a `Canvas`, a service, or a value of a foreign type of JavaScript, Swift or Kotlin. Functions that `work` makes and uses itself are fine.

Neither #code-ref("effect.hidden") nor #code-ref("lambda.stale") is given for the lambda, since it is used once, at the call.

#error-rule("background.lambda")[The argument of `in_background` is neither a lambda nor the name of a function.]
#error-rule("background.effect")[Code that runs in the background has an effect that isn't allowed there, waits, or calls a function of a service. The message names the calls that lead to it.]
#error-rule("background.type")[A value of a type that stays with the window goes to the background, or comes from there. The message names the part.]

#example[
```mosaic
import std.threads.{in_background}
import std.ui.{Button}

component Report {
  state rows: List<float> = []
  state shown = ""
  computed large = rows.filter(row => row > 100.0)
  func sum() -> float = large.sum()

  Column {
    Button("Add up", on click { shown = "${await in_background(() => sum())}" })
    Text(shown)
  }
}
```
```mosaic-part
component Report {
  state shown = 0
  async func count(text: string) {
    await in_background(() => { shown = text.count })    // error background.effect
    shown = await in_background(() => text.count)
  }
}
```]
