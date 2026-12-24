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
- **Tiny differences of lengths.** The engine computes in 32 bits, so an edge can be off by up to 1/64 px. Comparisons of `px` are judged in favor of the program: *proved* allows 1/32 px, *refuted* needs 1/16 px in the run, and among the examples one that is off by 1 px is preferred. Sizes that the window gives are exact, since they are multiples of 1/64. Numbers without a unit are compared exactly.
- **Runs that don't get to the end.** A handler or loop that never ends paints nothing. A component that stops the program while it is made paints nothing either; an assertion whose own code stops is wrong.

An assertion that is only wrong in a state that isn't the first one is *refuted* only if the state graph knows a way there. Until then it is *unknown* and names the state.

## What is assumed

Every item is either covered by a containment test or is a limit of this list, not of the program.

- Numbers from outside are finite and at most 2¹⁰⁰ in size; windows are at most 16,384 px in each direction.
- `px` are exact real numbers in code. `float` and `float32` are rounded after each operation, and a result that doesn't fit is *unknown*.
- A font can make any text as wide as it wants, but equal texts in the same font have the same width, the least width is at most the natural one, and the baseline is within one size of the middle of the line.
- What a component gets as `children` can be any views of any size. Their boxes are among `children` and `descendants`. What they are and what is inside of them belongs to whoever passes them in, so `texts`, `images` and `controls` don't have them.
- Without an `app`, every theme of the program may be in use; with one, only its themes.

## Values

An expression of the program is evaluated symbolically.

| Type | Symbolic value |
|---|---|
| `int`, `int64`, … | Integer variable or linear term. Results of checked arithmetic are within range, since the program stops otherwise |
| `float`, `px`, `Ratio`, `Duration`, … | Real term. The result of an operation on `float` is within a relative 2⁻⁵² of the exact one (2⁻²³ for `float32`). Constants and whole numbers below 2⁵³ are exact, and so are `px` |
| `bool` | Formula |
| enum, optional | Tag (one boolean per case, exactly one holds) and the payloads of each case, made when first needed |
| struct, tuple | Its parts |
| `string` | Unknown text with `count` ≥ 0, its natural and least width per font (`string` constants included, since fonts differ), and equality with constants |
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

## Layout

Layout of a component's own view is turned into constraints over the boxes. Horizontal and vertical are separate, as in the engine: widths first, then heights.

**Inputs.** `self.width` is a real variable with the bounds from `given` (0 to 16,384 px without one). Height is that of the content, unless the root fills, then a variable. Each text has a natural width *n* ≥ 0 and a least width *l* with 0 ≤ *l* ≤ *n* (0 for ellipsis and clip). Texts with the same words and font share them.
Images have their declared sizes or unknown natural ones.

**Row, main axis.** With available width *A* after padding, border and gaps, children *i* with base *bᵢ*, limits *loᵢ ≤ hiᵢ*, weight *gᵢ*:

- If the bases within their limits fit, a child that fills has width `clamp(bᵢ + gᵢ·λ)` with one unknown λ ≥ 0 per row, and the sum is exactly *A* unless λ has reached the space that was free at first. This is the same as the engine's freezing loop, because freezing violators only ever moves λ toward its final value. Weights that add up to less than 1 only share that part of the space.
- Otherwise shrinking: a child has width `clamp(bᵢ - σ·iᵢ)` with one unknown 0 ≤ σ ≤ 1 per row, where *iᵢ* is the base without padding and border. Its product with an unknown base is a product of two unknowns, see above. Either the sum is *A*, or everything has its least width.
- Positions are sums. `justify` spreads the rest exactly, since counts are constant (or see lists).

**Column, cross axis, Box, percent, aspect, min and max**: exact, linear. **Natural and least widths** of containers: sums and maxima, exact.
**Grid**: column count constant, or for `.fit(min)` a condition per count between the bounds of the width, at most 24, beyond that things are only known to be inside. **Flow**: which child starts a line is a boolean per child, at most 12 children, otherwise only containment and order.
**Heights** of wrapping text: `k · line` with an integer *k* ≥ 1, `k = 1` when the width is at least *n* and the words have no line breaks (constants are looked at; other strings may have them, unless their type says `where !contains("\n")`), and *k* grows when the width shrinks.
**Scroll**: content is free along the axis and can be scrolled by any distance that it allows; the viewport's box is exact. **Layer**: placed relative to anchor or window by the engine's rule, exact. **Custom layouts** (`arrange`): children are anywhere, with any size within their limits. **Lazy lists**: any of the items are there.
**Transforms** don't change boxes. `offset_x`, `offset_y` do.

**Conditions.** There is one tree for all inputs: every `if`, `match` and `when` is in it with all its ways, and each node has a formula that says when it is there. A size is a term whose facts depend on these formulas, made only when something asks for it, and the solver splits cases where it has to. (One question per combination was the first plan. It costs more, because most facts don't depend on most conditions.) A `when hovered` rule is a free boolean.

**Lists.** A `for` over a list of unknown length is represented by what a reader would draw: *some items*, an item, *some items*. "Some items" is a summary: a count *k* ≥ 0, a total size that is between the sizes of what the items can be like times *k*, and a largest natural size. Each item that stands for itself can be any item, so what is proved about it holds for all of them.
An assertion says how many items it talks about at once (a `forall a, b` with two different ones needs two, also as neighbors). The view is made again with that many between summaries, at most 3; an assertion that needs more is *unknown*, never guessed. A list of known length is written out.

A condition on data, such as `given forall p in people { p.age >= 18 }`, is remembered by the list and applied to each item that something looks at.

**Other components.** The view of a used component is entered, with its properties as given at the call and its state unknown (within its type and, for library components, any value). At a depth of 12 or for recursion, a component is a box of any size.

**Slots** (`children`, `View` properties) of the component itself are boxes that behave like any view: natural and least size unknown, filling or not, in one box per slot, or a list of them when it stands directly in a container.

## What specs can say

`self.children` are the root's direct children in order, over all cases and list summaries. `descendants`, `texts`, `controls`, `images` are collected from the whole view. Edges are relative to the component. An assertion is evaluated knowing on each place whether it has to be true or false there. A `forall` that has to hold is asked about the items that stand for themselves. An `exists` is a choice over them, with the summaries counted as "maybe" (which can only turn an answer into *unknown*).

`a.overlaps(b)`, `v.inside(w)`, `v.contrast >= x` (both colors constant in each theme: exact), `v.handles(event)`, `v.label`, `v.role`, `reachable_by_keyboard` are decided from the tree.

## States

`self.states`, `self.transitions`, `s.reaches(p)`.

A **state** is a valuation of the component's own state cells, split into finitely many **classes**: one per combination of the cases of its enums, optionals and booleans (nested up to 2 levels), and for each comparison `cell op constant` that occurs in a condition of the program or the spec, whether it holds. Counts of lists are split into 0, 1, more. At most 4,096 classes, otherwise *unknown* with a hint which cell to simplify.

**Transitions** come from running a handler, watch, mount, or the continuation of a task after an `await`, symbolically from a class:

- An event can happen only if a view with that handler exists in that class, is not disabled, and is not behind a modal layer.
- Library controls are used through what a person can do with them (`Button`: click; `TextField`: any string; `Checkbox`: the other value), by entering their code like that of any component.
- An `await` ends the step. Waiting tasks are part of the class (which await point, at most 2 of the same kind). Their continuation runs later with any result of its type; `cancel` and removal of the instance end it.
- A step from class *A* to *B* is **possible** when the solver finds inputs for some state in *A*, and **certain** when from every state in *A* there are inputs that lead to *B* (the state's variables are universal, event data and results of services existential; decided by checking that the path condition doesn't restrict the state's variables beyond *A*).

`forall s … { s.reaches(p) }` needs, for every class reachable by possible steps, a path of certain steps to *p*. Assertions that something never happens use possible steps. A refutation is a shortest sequence of actions, replayed in the interpreter with a scripted service, and printed in the language of `mosaic try`.

The graph is also a tool: `mosaic explore --states C` draws it, and `mosaic tree` can show every class once.

## Refinement types

Obligations `value ∈ type` come from the checker with the facts of the path (conditions, loop bounds, types). The checker's own interval analysis settles most. What it can't, it hands over here as a formula. The answer *refuted* shows the smallest values for the local variables, after running the code before that place and the condition on them, worded as "if `x` is 101 here".

## Kernels

- `verify exhaustive`: all inputs, when there are at most 2³² combinations, on the native build with all cores; independent bytes of a pixel are recognized and tried separately (so `blend` needs 2²⁴, not 2⁶⁴).
- `verify solver`: bit-vectors. Reference and implementation become circuits over the input bits (adders, multipliers by constants, saturating operations, shifts, comparisons), joined, and handed to a CDCL search with structural hashing. Multiplications of two unknown bytes are tables.
- `verify sampled(n)`: random and boundary inputs, reported as *tested*.

Both are asked with the same function as assertions: `Prover::question` for a place in a function, `Prover::same` and `always` for whole functions. Their examples are replayed by running the code on constants.

## Smallest examples

A case in which an assertion is wrong is made concrete, and run by `mosaic_layout`. The solver may have found one that only the model has: a product that is off, items of a summary that can't be alike, a text with an impossible number of lines. What such a case got wrong is added, and the search goes on, up to 5 times. Nothing is known about single rounds of a loop that isn't unrolled, so the last try is a model in which such loops have at most 3 rounds. That isn't true, but only a run counts here.
Among the cases the simplest is taken: first the violation is made visible (at least 1 px if there is such an example), then the fewest list items and shortest path through conditions, then the smallest `|self.width - w₀|` where *w₀* is the nearest of 320, 768, 1280 px, then natural widths. Numbers are rounded to whole pixels if the replay still fails. In a run, unmentioned items of a list are like the ones that are known.
Texts are shown as an example string whose width in the theme's font is closest above the number: *"a name of 311 px, such as "Wolfeschlegelstein…"*.

## Fixes

For a refuted layout assertion the prover tries a fixed list of small edits at the views involved, and offers the first two that make the whole spec hold (**each is checked by proving it**, so a fix is never a guess): `overflow: .ellipsis`; `fill: true` on the longest text; `min_width: 0px` or a smaller one; `max_width`; `Row` → `Flow`; wrapping in `Scroll(axis: .horizontal)`; `gap`/`pad` one step smaller; the missing `label`.

## Always on

Independent of specs, and cheap because it asks the same model:

| Check | Asked |
|---|---|
| Labels, required events, exhaustive matches | By the checker, no solver |
| Contrast of theme pairs | By the checker, exact |
| Target size of library controls | One question per use with a changed size |
| `mosaic check --strict` | `fits(self)`: no child is outside its parent's content box, and no text is cut without an ellipsis, for widths 320 px to 7680 px |

`accessible(c)`, `fits(c)` and `no_dead_ends(c)` are ordinary spec functions in `std/ui/specs.mos`.

## Weakening

When a spec changes, the old and the new version are compared under the new program: *new assertions ⇒ old assertion*, for the old `given`s. If that isn't proved, the change is a weakening. Accepted ones are recorded by `mosaic approve` in `mosaic.lock` with the hash of the spec and who approved.

## Testing

- **Containment** (keeps *proved* right): random trees with random styles are laid out by `mosaic_layout`; the resulting boxes, put into the constraints, must satisfy them, for known texts and for texts of unknown width. Random functions run in the reference evaluator of `mosaic_ir`; what they give, change, and where they stop must be among what the model allows. Same for steps against the state graph.
- **Agreement**: a *proved* assertion must hold in random runs of the component (150 per assertion by default, any number on request), and a *refuted* one comes with a replay that fails. Answers about random functions are compared with the reference evaluator.
- **Precision**: about 180 assertions on hand-made components, each with the answer that a person would give. *unknown* there is a failure, unless a person would say so too.
- **Speed**: `InviteRow` with its five assertions in under 10 ms, any component in the library with `fits` in under 100 ms.
