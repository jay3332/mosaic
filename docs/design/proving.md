# Proving

How `spec`s, refinement types, kernels and the always-on checks are decided. The language side is in [language.md](language.md), sections 3, 14 and 15. The solver is `mosaic_solver`; what is described here is `mosaic_prove`.

## The three answers

| Answer | Allowed only when |
|---|---|
| **proved** | The solver returned `Unsat` for "the inputs are allowed and the assertion is false", with a proof that its verifier accepted, for a model that contains every behavior of the real program |
| **refuted** | There is a concrete input, and **running it** (the interpreter, `mosaic_layout`) shows the assertion false. An example that exists only in the model is never shown |
| **unknown** | Everything else. Says which expression, size or loop couldn't be decided, and what to write to help. Fails the build |

The model may allow more than the program does (over-approximation), never less. That keeps *proved* right, and the replay keeps *refuted* right. A mistake in the prover can therefore only cost precision, except in one place:
the claim that the model contains every behavior. That claim is tested by running random programs with random inputs and asking whether the model allows what happened (see [Testing](#testing)).

A result is cached under a hash of the component's IR with its specs, of everything that it uses, of the themes and of the version of the prover, so unchanged components cost nothing. There are two hashes: `meaning` ignores where things are in the source, so an answer survives edits elsewhere in a file; `exact` includes the places that an example points at.

## What an assertion means

An assertion holds if it holds in every frame that is painted, in every run, for all properties, contexts, sizes of the window, results of services, events and fonts. Three things are left out on purpose:

- **Animation.** Assertions are about where things are at rest. A `transition` or `spring` passes through other places on its way.
- **Tiny differences of lengths.** The engine computes in 32 bits, so an edge can be off by up to 1/64 px. Comparisons of `px` are judged in favor of the program: *proved* allows 1/32 px, *refuted* needs 1/16 px in the run, and among the examples one that is off by 1 px is preferred. `<`, `>` and `!=` have no tolerance, and neither has a difference that is always the same by the rules of the layout, so a statement and its opposite are never both proved. Sizes that the window gives are exact, since they are multiples of 1/64. What no size of the layout takes part in is compared as the program does it, and so are numbers without a unit.
- **Runs that don't get to the end.** A handler or loop that never ends paints nothing. A component that stops the program while it is made paints nothing either; an assertion whose own code stops is wrong.

An assertion that is only wrong in a later state is *refuted* with the steps that lead there, see [States](#states). If no run gets there, it is *unknown* and names the state.

## What is assumed

Every item is either covered by a containment test or is a limit of this list, not of the program.

- Numbers from outside are finite and at most 2¹⁰⁰ in size; windows are at most 16,384 px in each direction.
- Lists and strings from outside have at most 2²⁴ items and characters. No window shows more, and a program that adds a few to such a count stays within `int`.
- `px`, times and angles are exact real numbers in code, but it is remembered which ones the program has rounded. If one of those is compared with something that differs by less than 2⁻²⁴, either answer is possible, except that rounding once never turns *at most* into *more than*. Where both are constants, they are computed as the program does. `float` and `float32` are rounded after each operation, and a result that doesn't fit is *unknown*.
- A font can make a text as wide as it wants within limits: a digit, a sign or a small letter of ASCII is at most as wide as its size, and any other letter that is usual in texts of the program (Latin, Greek, Cyrillic, `m`, `w`, `%`, `&`, `@`) 1.5 times, or 8 px if that is more. So `"99+"` at 12 px surely fits into 36 px, as does a number that is known to have at most three digits, and a text from outside, which can have any letters and any number of them, has no limit. Equal texts in the same font have the same width, the least width is that of the longest word or less, and the baseline is within one size of the middle of the line. `tests/fonts.rs` asks the bundled fonts about the letters; a font that somebody brings along and that is wider than that is a limit of the model.
- What a component gets as `children` can be any views of any size. Their boxes are among `children` and `descendants`. What they are and what is inside of them belongs to whoever passes them in, so `texts`, `images` and `controls` don't have them.
- With an `app`, only its themes are in use, and those that the program names with `theme:`. With `terminal` among the targets, the two themes of a terminal are, too. Without one, any theme of the program may be, except for `TerminalTheme` and `TerminalThemeDark`. A token is worked out in each theme by itself, where the tokens that it is made from are constants, and only its values are joined: so a color that a theme searches for until it can be read costs as little as one that is written down.
- The locale is one that `Locale.of` or the settings of a person can give: a language that the program has, with any region or none. Statements hold in all of them. A `Locale` that a program makes by hand from a tag that it doesn't have is a limit of the model. The direction of the layout isn't tied to the language, because `direction` can be set by itself.
- What a function from outside gives (`format` of a property, for example) can be anything at every call. In an example it gives the same each time.

## Values

An expression of the program is evaluated symbolically.

| Type | Symbolic value |
|---|---|
| `int`, `int64`, … | Integer variable or linear term. Results of checked arithmetic are within range, since the program stops otherwise |
| `float`, `px`, `Ratio`, `Duration`, … | Real term. The result of an operation on `float` is within a relative 2⁻⁵² of the exact one (2⁻²³ for `float32`). Constants and whole numbers below 2⁵³ are exact, and so are `px` |
| `bool` | Formula |
| enum, optional | Tag (one boolean per case, exactly one holds) and the payloads of each case, made when first needed |
| struct, tuple | Its parts |
| `Locale` | A tag that is one of the languages of the program, or one of them with an unknown region. Texts of the program are known for each. A program with many languages is looked at in four of them at a time, because the solver gives up on all at once. What a function such as `date.text()` gives is any text, a different one for each language. An example says "the language is `de`" |
| `string` | Unknown text with `count` ≥ 0, its natural and least width per font (`string` constants included, since fonts differ), and equality with constants. A text that can be more than 256 different ones, because of the ways through the code, is any text |
| list, map, set | Count ≥ 0, and items made when first needed: item *i* for a symbolic *i* satisfies the item type |
| `Color` | Constant, or unknown |
| functions | The code, when known |

- `x * y`, `x / y` with two unknowns: a fresh variable, bounded by the products of the bounds of `x` and `y`, plus sign and monotony facts. Exact when either side is one of a few constants. Where an answer depends on more, the planes that touch the surface `z = x * y` at the point of a wrong example are added as facts, and the question is asked again, up to 6 times. Each such fact is true, so this only adds precision.
- `if`, `match`, `&&`, `||`, `min`, `max`, `abs`, `clamp`, rounding: exact.
- Functions are entered up to a depth of 64 and 4 calls of the same function inside of itself, then their result is an unknown value of its type, and what they may change is unknown.
- Loops: unrolled while the bound is a constant or at most 32. Otherwise everything that a round can change, also through function values that are called in it, is unknown at the start of *some* round. The round runs once from there, so whatever stops the program or leaves the loop in any round is seen. From a fixed list of shapes (`x >= start`, `x <= start`, `x <= start + k`, `x >= start + k`, `x == start + k * step`, that a `bool` goes one way only, and that the condition of a `while` is passed by less than one round) those are kept that hold initially and that the solver proves to be preserved.
- `Service` results: unknown values of their type. A call that is awaited runs at once; what else can happen meanwhile is up to the state graph.
- Cells of services keep their value until the code calls or awaits something, writes to a cell of a service, or tells the parent something. A call on a value of an implementation (`clock.advance(1s)`) isn't followed.
- All of this counts steps. A function that takes more than 200,000 gives an unknown value, with that reason.

**The question.** A statement is taken apart into questions that all have to hold, 200 at most. Each is asked up to three times. First with only the facts that say how its quantities came about, which are found by going back from each variable to older ones: of the thousands of facts about a page, a dozen say whether a title fits. Then also with those that say something about its quantities and newer ones, such as that a row and its height fit into a page. What follows from a few facts follows from all, so both can only give *proved*. What has no such proof is asked with all facts, which also gives the example if the answer is no. These questions together may take four times as many steps as one of them, and then the answer is *unknown*, because it takes too long. Memory has a limit as well: from 40,000 facts on, code isn't followed any more, and nothing is asked with all facts. The largest pages of the examples have 30,000. The table of the solver ends at 256 MB.

## Layout

Layout of a component's own view is turned into constraints over the boxes. Horizontal and vertical are separate, as in the engine: widths first, then heights.

**Inputs.** `self.width` is a real variable with the bounds from `given` (0 to 16,384 px without one). Height is that of the content, unless the root fills, then a variable. Each text has a natural width *n* ≥ 0 and a least width *l* with 0 ≤ *l* ≤ *n* (0 for ellipsis and clip). Texts with the same words and font share them.
Images have their declared sizes or unknown natural ones.

**Row, main axis.** With available width *A* after padding, border and gaps, children *i* with base *bᵢ*, limits *loᵢ ≤ hiᵢ*, weight *gᵢ*:

- If the bases within their limits fit, a child that fills has width `clamp(bᵢ + gᵢ·λ)` with one unknown λ ≥ 0 per row, and the sum is exactly *A* unless λ has reached the space that was free at first. This is the same as the engine's freezing loop, because freezing violators only ever moves λ toward its final value. Weights that add up to less than 1 only share that part of the space. A weight that is a variable makes *gᵢ·λ* a product of two unknowns, of which only limits are known. Three facts about these products are added, since weights are mostly parts of a whole such as `x` and `1.0 - x`: their sum is λ·Σ*gᵢ*, it is λ (within 2⁻²⁰) if the weights are 1 together, and a larger weight gets more.
- Otherwise shrinking: a child has width `clamp(bᵢ - σ·iᵢ)` with one unknown 0 ≤ σ ≤ 1 per row, where *iᵢ* is the base without padding and border. Its product with an unknown base is a product of two unknowns, see above. Either the sum is *A*, or everything has its least width.
- Positions are sums. `justify` spreads the rest exactly, since counts are constant (or see lists).

**Column, cross axis, Box, percent, aspect, min and max**: exact, linear. **Natural and least widths** of containers: sums and maxima, exact.
**Grid**: column count constant, or for `.fit(min)` and `.fill(min)` a condition per count between the bounds of the width, at most 24, beyond that things are only known to be inside. The rows are exact for at most 8 children and 8 written out rows, if no child covers several and none stands for the items of a list. **Flow**: which child starts a line is a boolean per child, at most 12 children. For more, or for a list: containment, order, and that the lines are as high as one view if all fit on one line, and as all views below each other at most.
**Heights** of wrapping text: `k · line` with an integer *k* ≥ 1, `k = 1` when the width is at least *n* and the words have no line breaks (constants are looked at; other strings may have them, unless their type says `where !contains("\n")`), and *k* grows when the width shrinks.
**Scroll**: content is free along the axis and can be scrolled by any distance that it allows; the viewport's box is exact. **Smaller than its content** can be what cuts it (`clip`, `Scroll`, a field with several lines, a text with one line), and what has such a thing in a direction in which it is stretched. In a row this shrinks to its own least size, elsewhere to its frame. **Layer**: placed relative to anchor or window by the engine's rule, exact. **Custom layouts** (`arrange`): children are anywhere, with any size within their limits. **Lazy lists**: any of the items are there.
**Transforms** don't change boxes. `offset_x`, `offset_y` do.

**Conditions.** There is one tree for all inputs: every `if`, `match` and `when` is in it with all its ways, and each node has a formula that says when it is there. A size is a term whose facts depend on these formulas, made only when something asks for it, and the solver splits cases where it has to. (One question per combination was the first plan. It costs more, because most facts don't depend on most conditions.) A `when hovered` rule is a free boolean.

**Lists.** A `for` over a list of unknown length is represented by what a reader would draw: *some items*, an item, *some items*. "Some items" is a summary: a count *k* ≥ 0, a total size that is between the sizes of what the items can be like times *k*, and a largest natural size. Each item that stands for itself can be any item, so what is proved about it holds for all of them.
An assertion says how many items it talks about at once (a `forall a, b` with two different ones needs two, also as neighbors). The view is made again with that many between summaries, at most 3; an assertion that needs more is *unknown*, never guessed. A list of known length is written out.

A condition on data, such as `given forall p in people { p.age >= 18 }`, is remembered by the list and applied to each item that something looks at.

**Other components.** The view of a used component is entered, with its properties as given at the call and its state unknown (within its type and, for library components, any value). At a depth of 12 or for recursion, a component is a box of any size.

What a summary has in common is kept: a sum of items of which each is as wide as another one, or at most as wide, is as large as the other sum, or at most as large. The solver is asked for this about the item that stands for all. Without that, a row of tags whose widths are their natural widths wouldn't be known to fit its own natural width.

**Slots** (`children`, `View` properties) of the component itself are boxes that behave like any view: natural and least size unknown, filling or not, in one box per slot, or a list of them when it stands directly in a container.

## What specs can say

`self.children` are the root's direct children in order, over all cases and list summaries. `descendants`, `texts`, `controls`, `images` are collected from the whole view. Edges are relative to the component. An assertion is evaluated knowing on each place whether it has to be true or false there. A `forall` that has to hold is asked about the items that stand for themselves. An `exists` is a choice over them, with the summaries counted as "maybe" (which can only turn an answer into *unknown*).

`a.overlaps(b)`, `v.inside(w)`, `v.contrast >= x` (both colors constant in each theme: exact), `v.handles(event)`, `v.label`, `v.role`, `reachable_by_keyboard` are decided from the tree.

## States

`self.states`, `self.transitions`, `s.reaches(p)`. All of it is in `mosaic_prove::states`.

A **state** is what a component is between two turns: the values of its own cells that code changes (`state`, `async computed` and their last values), and which of its tasks wait where. A **transition** is a turn: one cause, and everything that runs because of it until nothing is due any more. (A step that ends at each `await` was the first plan. It isn't what the language says: a service may answer at once, and then the code goes on in the same turn.)

### Classes

States are put into finitely many **classes** by *aspects*:

- the case of every enum and optional, the value of every `bool`, and whether a list or string is empty, for cells and two levels deep in their values,
- whether a condition on cells and constants holds that is written in the component or in the statement, such as `count < 100`,
- how many tasks wait at each point: none, one, or several.

The options of an aspect are formulas about the state. So a class is a condition too, and nothing is lost by what it doesn't say. If there are more than 4,096 classes, conditions of the component are left out, then what is deeper in values. If that isn't enough, the answer is *unknown*.

What cells have in common is only known as far as an option says it. If a `watch` keeps `b` at twice `a`, the graph can have classes in which it isn't, to which no run gets: what is wrong only there is *unknown*, never *refuted*.

### Turns

Each turn is run once, symbolically, from a state about which nothing is known. That gives the cells afterwards as terms, and what it does (calls, events that it sends, tasks that wait or end) with conditions. The solver then says from which class it leads to which.

| Cause | What the model allows |
|---|---|
| The component is made | Its cells get their values, and loads start |
| `mount` and `on appear` | The first `mount` comes before every event of a person. Those of components inside can come at any time |
| Event of a view | Only if the view is there, isn't disabled (or `read_only`, for a change of text; Enter still submits it) and isn't behind a modal layer. A text is any text, and an item any item. Gestures see the event first, in any phase |
| A task goes on | From where it waits, with any result of its type. Before that point, it ran at some time in the past, of which only the locals are known, as far as they don't come from cells. Answers of services that are awaited together, `await (api.a(), api.b())`, come as one, in the turn of the last one |
| Something outside changes | Properties, contexts, cells of services, size and theme get any other values that meet the `given`s |

- **Answers at once.** A function of a service may answer before anybody waits. The turn has both ways. A foreign function never does, and neither does `clock`.
- **Several functions of the program awaited together**, `await (load(1), load(2))`, are tasks of their own. Whoever waits for them goes on in some turn afterwards: the model doesn't compare that with which of them still wait. This allows steps that no run makes, so such a step is never certain, and what depends on it is *unknown*.
- **Watches and loads** run again until nothing is due, at most 8 rounds. A second start cancels the task of the first. The inputs of a load are those that `mosaic_ir::text` finds, as for the backends. Which tasks a turn starts and ends is put into a normal form (first all ends, then what is still there), so a load that starts twice in a turn makes no more outcomes than one.
- **Before the first layout** the size is that of the window. A load or a first value that needs the size, and a `watch` that reads it in such an early turn, make the graph open.
- **Components inside** are entered like the library's controls: `TextField` is what a person can do with the `TextInput` in it. Their cells have any value of their type at the start of a turn, so an event that they send is one that they could send in some state.
- **A cell that holds a function** has any value of its type at the start of a turn, like every other cell, so nobody knows which function it is. That is only fine for functions that compute. One that can change a cell is given away as soon as it gets into a cell of a type that allows effects (`mosaic_ir::Program::can_hold_actions`), wherever it is in the value, and whether or not anybody calls it. For a component inside, such a cell is enough, because code that only changes cells of its own isn't run.
- What isn't followed (a function that is given away and changes cells, `defer` in a task that is cancelled, several items of a list that appear in one turn) makes the graph *open* where the solver finds that it can happen. With an open graph nothing is *proved* about "never", and the reason is in the answer.

### Possible and certain

A step from class *A* to *B* is **possible** if the solver finds a state in *A* and things from outside for which the turn leads to *B*. It is **certain** if there are things from outside, chosen once, with which that is so for *every* state in *A*: the solver finds a candidate (`.ok(order)`, the text `"a"`), fixes it, and has to prove the rest. Up to 3 candidates are tried, and several turns together may cover a class. Only what somebody can choose counts: events of a person on a view that isn't hidden, answers and time. A property that would have to change doesn't, since `reaches` leaves them as they are.

`forall s … { s.reaches(p) }` needs a path of certain steps to *p* from every class. Assertions that something never happens use possible steps. An assertion about states that isn't about time itself (`self.height <= 100px`) is asked for any state first, and then for those that have a class.

### Statements

`forall s in self.states`, `exists`, and two of them inside each other are decided class by class, with the statement itself as a formula about the state. So `t.to.count == t.from.count + 1` is exact, although `count` has no end. `s == t.from` compares the values of all cells. An inner `forall u in self.transitions where u.from == t.to` (or `== t.from`, `== s`) means the turns that can come next, so "a second click does nothing" can be said and is decided from the possible steps.

Outside of a quantifier over time, `count` is the value that the component has now. Inside of one it still is, and not that of `s`: a statement that mixes both, such as `s.count == count`, is *unknown*, and the reason says to write `s.count`.

What the IR of these facts looks like: `s is p` is `SpecStateIs(s, cell, pattern)`, and `s.reaches(p)` is `SpecCall(s, "reaches", [SpecStateIs(s, cell, pattern)])`, a condition about the later state written as one about *s*. In `t.calls(payments.charge)`, the argument is `Closure(f, [])` with the function of the service's interface. In `s.handles(click)`, it is the constant string `"click"`, and `t.event` is a string.

### Runs

*Refuted* needs a run. The graph only says that there may be one, since a state of a class isn't every state of it. So a search goes from the start with known values: in each step the solver gets the values of all cells, says what a turn makes of them, and chooses what comes from outside with the next class in mind. The way that is shortest in turns comes first; an answer at once counts as a turn, plus a little, because nobody expects it. What it finds is a plan, and `mosaic_interp` runs it in a world that does what the plan says: services with the answers of the plan, a clock, a person who clicks. After each step, the calls have to be those of the plan. The cells needn't: about the items of a list after one was added, or a product, the model knows less than the program. After a turn that leaves such cells, the search runs the way so far and goes on from what they are there (at most 60 times for an assertion). At the end the assertion is asked again with the values of the run. If it is wrong because of what can come next, the run makes that turn as well.

```text
refuted
  cents = 1
  then click button "Pay"
  then payments.charge answers .error(.offline)
  where s is {step: .failed(.offline)}
```

Limits: 3 choices of what the component gets, 1,500 questions, 12 runs. Nothing changes the properties, contexts or service cells in such a run yet, nor answers foreign functions, so an assertion that is only wrong after that is *unknown*. If the graph has a way and no run is found, the answer says so.

### For tools

`Prover::states` gives the graph as data, with `to_json`, `to_dot` and `to_mermaid`. Classes that look alike from outside are one node there: those with the same cases and waiting tasks, from which the same turns lead to the same nodes. The graph of `examples/checkout.mos` has the four nodes that its author thinks of. `mosaic states` lists it, and draws it with `--as mermaid`. `mosaic tree` can show every node once.

## Refinement types

Which programs are accepted doesn't depend on a prover: the language says that a value fits if that follows in linear arithmetic, and `mosaic_check::refine` decides exactly this. What it can't show is `refine.unproved`, always.

`Checked::obligations` hands these places over as a type and a span, and `Prover::fits` says more about each. That only changes the error: *refuted* gives arguments of the function with which it was run and the value that didn't fit, in place of an example that linear arithmetic made up; *proved* says that the value always fits, so that a `clamp` would change nothing.

The question is asked as one about kernels. The function around the place is copied twice; where the value doesn't fit, one copy returns `none` and the other the value, and everywhere else both do what the function does and then return `none`. They differ for exactly those arguments with which it goes wrong. Places outside of functions and in functions that use variables from around them are *unknown*.

## Kernels

`Prover::kernel` compares each `impl` with the `reference` as the `verify` of the kernel says. All of it is in `mosaic_prove::kernel`.

### From code to a graph

The arguments are taken apart into numbers. A struct is its fields. An optional, and an enum whose cases have parts, is looked at once for each case (at most 1,024 combinations). For a refinement type, the condition is run on an unknown number: comparisons in it narrow the range, up to 2²⁴ values are tried, and what is left stays as a condition on the input.

Both versions run on these numbers at the same time. That gives a graph of operations on integers and floats in which equal calculations are one node, a value for the result, and a condition for each way to stop. Calls are followed, `if` and `match` take both ways and join them, and loops run while their condition can hold, up to 300 rounds if the input decides how many there are. Every eight rounds, inputs and a short search show whether any input gets that far. Values of `Lanes<T>` are the value in one lane, because no function of `Lanes` lets lanes know of each other. Nothing is approximated. What can't be followed, such as a list whose length depends on the input, makes the graph *open* for the inputs that get there, and these are run one by one.

The same code runs a function for one input: its arguments are constants, so the graph has only constants.

Two versions differ where one stops and the other doesn't, or where neither stops and a part of the results differs: a field, or one byte of a larger number.

### Trying all inputs

For each part of the result, the graph says which bits of which inputs it depends on. Parts with the same bits are tried together, and the others one by one, so a sum of two colors by channel is 4 · 2¹⁶ inputs, not 2⁶⁴. `verify exhaustive` accepts a kernel if its types have at most 2³² values together, or if the sum over the parts is at most 2³². For the second, the results of both versions count and not their difference. Otherwise `a + b` against `b + a` would be fine and other kernels of the same type wouldn't.

The graph is evaluated on columns of 1,024 inputs, with numbers of 32 or 64 bits where the ranges allow it, by all cores. This happens inside of the prover instead of in a native build: the compiler of the language gives the same answer on every machine, needs no toolchain, and is fast enough (see the README for numbers).

### The solver

1. **Form.** Sums and products are written as polynomials with whole coefficients, also modulo 2ⁿ, in one order. If the condition becomes *false*, the versions are the same calculation.
2. **Few inputs.** Up to 2²⁴ inputs are tried.
3. **Circuits.** The condition becomes gates: adders, multipliers, shifts, comparisons, tables. 512 random inputs sort the gates into groups that may be equal. Going from the inputs up, each gate is compared with the first one of its group by a CDCL search (watched literals, first unique implication point, activities, restarts) and replaced by it when they are equal. Then the search looks at the condition itself. Its steps are a list of clauses, each of which follows by unit propagation. `kernel::proof` checks that on its own, against the gates as they were before anything was replaced. Without that, the answer isn't *proved*. The search gives up after a fixed number of steps and not after some time, so the answer doesn't depend on the machine.
4. **Many inputs.** Up to 2³² inputs are tried.

Operations on floats aren't taken apart in circuits. A result stands for any number, except that equal operands give equal results. So *proved* is right, and an example that uses this freedom fails its run and isn't shown.

Functions with strings and lists can't be proved this way. For them the solver asks `Prover::same` in both directions, whose answer counts if neither function has to do with floats, because numbers are exact there.

### Sampling

`verify sampled(n)` tries every combination of the least and the greatest value, zero and one of each number (for floats also infinity, NaN, ±0.5, the smallest ones and the limits of integers), then values that are mixed from all, small ones, those near the ends and near powers of two. The numbers come from a fixed seed, so the answer is the same each time. Strings and lists are made and run one by one. All other ways to verify start with 4,096 such inputs, because that is where most mistakes show.

### Examples

An input that shows a difference is made simpler: each number goes toward zero or loses digits, and strings and lists lose items, as long as the versions differ. Then both versions are run, and only what comes out of these runs is shown.

## Taking apart

An assertion is a tree of `&&`, `||` and quantifiers, and with a few views it soon says a hundred things. Each part of a conjunction is asked on its own, up to 200 of them, because many small questions are cheaper than a large one and what one of them learned helps the next. The assertion is *proved* if all are.

## Smallest examples

A case in which an assertion is wrong is made concrete, and run by `mosaic_layout`. The solver may have found one that only the model has: a product that is off, items of a summary that can't be alike, a text with an impossible number of lines. What such a case got wrong is added, and the search goes on, up to 5 times. Nothing is known about single rounds of a loop that isn't unrolled, so the last try is a model in which such loops have at most 3 rounds. That isn't true, but only a run counts here.

Among the cases the simplest is taken: first the violation is made visible (at least 1 px if there is such an example), then the fewest list items and shortest path through conditions, then the smallest `|self.width - w₀|` where *w₀* is the nearest of 320, 768, 1280 px, then natural widths. Numbers are rounded to whole pixels if the replay still fails. After that the window becomes as wide as the component and 800 px high, if it still fails, so that most examples need no other size than `self.width`. In a run, unmentioned items of a list are like the ones that are known.
Texts are shown as an example string whose width in the theme's font is closest above the number: *"a name of 311 px, such as "Wolfeschlegelstein…"*.

## What people read

`Checker` turns answers into diagnostics. A sentence says **what fails, then for which input**, and the labels in the source say **why**, with numbers that add up:

```text
error[spec.refuted]: `Text` sticks out of its `Row` by 23px when `self.width` is 320px and `name` is 143px wide
```

- Sizes are named with the property whose text has them, not with a variable of the solver. A text from outside is shown as a string that has about this width in a usual font, made of names, words and sentences, and the shortest that still fails.
- Of the inputs, those are named that decide the answer. An input that can go back to the smallest value of its type (0, `false`, an empty text or list) without changing what fails isn't mentioned, and one with that value is only if another value would help: *`TextInput` has no label when `hint` is ""*.
- A contradiction in the `given`s points at a smallest set of them that excludes each other.
- *unknown* says at which expression the model gives up, and what to write to help.

`tests/messages` has the exact words for a set of programs, so that a change of the wording is seen in a review.

## Fixes

For a refuted layout assertion the prover tries a fixed list of small edits at the views involved, nearest first: `overflow: .ellipsis` for a text, or for all texts of a line; `min_width: 0px`; `width: 200px` → `width: .fill, max_width: 200px`; `height` → `min_height`; `Row` → `Flow`; the next smaller token for `gap` and `pad`; wrapping in `Scroll`. It offers the first two with which the assertion **is proved** and every assertion of the component that was proved before still is, so a fix is never a guess about the component. The second is another remedy than the first, not the same one for the view beside it. It says nothing about other components that use this one; `mosaic check` does when it runs again.

A fix is found on a copy of the IR and written as an edit of the source. `tests/fixes.rs` applies the edits, compiles the result and asks again, so the two can't drift apart. At most 16 edits are tried, with a tenth of the usual number of steps for the solver.

Where only a person knows the answer, there is no fix: a missing `label` can't be made up.

## Always on

Independent of specs, and cheap because it asks the same model:

| Check | Asked |
|---|---|
| Labels, required events, exhaustive matches | By the checker, no solver |
| Contrast of theme pairs | By the checker, exact |
| Target size of controls | By the checker, no solver, since the size is in the IR: `access.small_target` for a call of the library with a constant size below 24 px, `access.small_view` for other views that can be pressed, and `access.line_height` for what is only high enough in a terminal |
| Lines that overflow | `layout.overflow`, a warning: a child of a `Row`, `Column` or `Flow` sticks out, for widths 320 px to 7680 px and with words of usual length. Only what has an example is reported, never *unknown*. After the first finding the same is asked without the line that it is about, up to four times |
| `mosaic check --strict` | `fits(self)` for each component without a `given` for its width: no child is outside its parent, and no text is cut without a sign, for 320 px to 7680 px of room and any text. A component whose root has a width of its own takes that instead. *refuted* and *unknown* are errors |

Nobody wrote the last two into the program, so they are only about what people do with it:

- What is passed as `children` or as another `View` is used well: it fits where the component puts it, needs no more width than the views around it leave, and has a height of its own with which everything around it still fits into the window or into the height that the component sets. It doesn't align or move itself. An `Extent` that is passed, such as the width of a column of a `Table`, is a share of what there is (`.fill`, `2fr`). What goes wrong when nothing is passed is still found, and whoever passes something is asked as well, with its real size. (A `Scroll` that is passed to a `Column` could make it as high as the window, however low that is. And no dialog has room for a hundred buttons.)
- The window is at least 320 px wide and 256 px high: what is left of 1280 by 1024 at a zoom of 400%, as WCAG 2 asks for in 1.4.10. The component is at least that high, and at most as large as the window.
- If it isn't clear whether the component gets into a state in which something doesn't fit, the search for a way to it is short.

`accessible(c)`, `fits(c)` and `no_dead_ends(c)` are ordinary spec functions in `std/ui/specs.mos`.

## Weakening

When a spec changes, `weaken::weakened` asks whether everything that the old version demanded is still demanded. It compares the statements themselves, after bringing both into one form (names of bound variables, order of `&&`, `||`, `==`, `a > b` and `b < a`, `in 1..5` and two comparisons), and not what follows from them for the program at hand: a program for which a weaker spec happens to be as good can change tomorrow. An old statement is still demanded if a new one says the same or more for the same inputs or more of them: an equal one, a tighter constant, a larger range in a `given`, a dropped `given`, one more part of an `&&`, one part less of an `||`. Everything else is a weakening and names what is missing.

`mosaic approve` records an accepted one in `mosaic.lock`:

```toml
[approval.spec."app.checkout.Checkout"]
hash = "9f2c41d0b7a3e865"
by = "mira"
on = "2025-11-03"
```

The hash is that of the meaning of the new specs, so an approval ends with the next change of them, but not with a change of comments or places.

## Testing

- **Containment** (keeps *proved* right): random trees with random styles are laid out by `mosaic_layout`; the resulting boxes, put into the constraints, must satisfy them, for known texts and for texts of unknown width. Random functions run in the reference evaluator of `mosaic_ir`; what they give, change, and where they stop must be among what the model allows. For the state graph, hand-made and random components run in `mosaic_interp` with random events, answers and times: every step has to be in the graph, with its calls and cells, and every step that the graph calls certain is made.
- **Agreement**: a *proved* assertion must hold in random runs of the component (150 per assertion by default, any number on request), and a *refuted* one comes with a replay that fails. Answers about random functions are compared with the reference evaluator.
- **Precision**: about 370 assertions on 105 hand-made components, each with the answer that a person would give. *unknown* there is a failure, unless a person would say so too.
- **Kernels**: the simplifying graph, its columns, the normal form, the bits that a part depends on, circuits and the search are each compared with trying all inputs of random calculations. The checker of proofs gets wrong ones. Runs of random functions are compared with the reference evaluator, and the graph for all inputs with single runs. Each function of `Lanes` is compared with the table in the specification. Every kernel of the examples gets mistakes, and each has to be found.
- **Speed**: `InviteRow` with its five assertions in under 10 ms, any component in the library that is proved to fit in under 100 ms. To find a mistake, or that something isn't known, can take longer: half of the 250 components and versions of the library take under 15 ms, nine of ten under 0.3 s, and the slowest, a table whose cells come from outside, 3.4 s. Whole pages of the examples take up to 8 s. The test of the library fails when anything takes more than 20 s.
