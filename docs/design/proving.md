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

A result is cached under a hash of the component's IR, what it uses, and the spec, so unchanged components cost nothing.

## Values

An expression of the program is evaluated symbolically.

| Type | Symbolic value |
|---|---|
| `int`, `int64`, … | Integer variable or linear term. Results of checked arithmetic are within range, since the program stops otherwise |
| `float`, `px`, `Ratio`, `Duration`, … | Real term. Rounding of `float` is covered by widening each operation's result by a relative 2⁻⁵² (exact for constants and for sums of multiples of 1/64 below 2⁴⁰, which is all of ordinary layout) |
| `bool` | Formula |
| enum, optional | Tag (one boolean per case, exactly one holds) and the payloads of each case, made when first needed |
| struct, tuple | Its parts |
| `string` | Unknown text with `count` ≥ 0, its natural and least width per font (`string` constants included, since fonts differ), and equality with constants |
| list, map, set | Count ≥ 0, and items made when first needed: item *i* for a symbolic *i* satisfies the item type |
| `Color` | Constant, or unknown |
| functions | The code, when known |

- `x * y`, `x / y` with two unknowns: a fresh variable, bounded by the products of the bounds of `x` and `y`, plus sign and monotony facts. Exact when either side is constant after case splits.
- `if`, `match`, `&&`, `||`, `min`, `max`, `abs`, `clamp`, rounding: exact.
- Pure functions are entered up to a depth and size limit, then their result is an unknown value of its type. Refinement types and `where` conditions of the result still hold.
- Loops: unrolled while the bound is a constant of at most 32. Otherwise every variable that the loop assigns becomes unknown (with the facts of its type and those comparisons with loop bounds that hold initially and are preserved, tried from a fixed list of shapes: `x >= start`, `x <= limit`, `x == start + k * i`).
- `Service` results: unknown values of their type.

## Layout

Layout of a component's own view is turned into constraints over the boxes. Horizontal and vertical are separate, as in the engine: widths first, then heights.

**Inputs.** `self.width` is a real variable with the bounds from `given` (0 to 7680 px without one). Height is that of the content, unless the root fills, then a variable. Each text has a natural width *n* ≥ 0 and a least width *l* with 0 ≤ *l* ≤ *n* (0 for ellipsis and clip). Texts with the same words and font share them.
With `.exact` fidelity and constant words the real widths of the bundled fonts are used. Images have their declared sizes or unknown natural ones.

**Row, main axis.** With available width *A* after padding, border and gaps, children *i* with base *bᵢ*, limits *loᵢ ≤ hiᵢ*, weight *gᵢ*:

- A child that fills has width `max(loᵢ, min(hiᵢ, gᵢ·λ))` with one unknown λ ≥ 0 per row. This is the same as the engine's freezing loop, because freezing violators only ever moves λ toward its final value.
- If the bases fit (`Σ bᵢ ≤ A`), children that don't fill have their base. If there are children that fill and not all are at their maximum, the sum is exactly *A*.
- Otherwise shrinking: a share in proportion to a natural width that is itself unknown is not linear. The width is an unknown *wᵢ* with `leastᵢ ≤ wᵢ ≤ bᵢ`, `Σ wᵢ = A` if `Σ leastᵢ ≤ A`, else `wᵢ = leastᵢ`. When all but one *bᵢ* are constants the exact formula is used.
- Positions are sums. `justify` spreads the rest exactly, since counts are constant (or see lists).

**Column, cross axis, Box, percent, aspect, min and max**: exact, linear. **Natural and least widths** of containers: sums and maxima, exact.
**Grid**: column count constant, or for `.fit(min)` a case per count between the bounds of the width, at most 24, beyond that a symbolic count with the facts `count · min + (count - 1) · gap ≤ A` replaced by its bounds. **Flow**: which child starts a line is a boolean per child, at most 12 children, otherwise only containment.
**Heights** of wrapping text: `k · line` with an integer *k* ≥ 1, `k = 1` when the width is at least *n* and the words have no line breaks (constants are looked at; other strings may have them, unless their type says `where !contains("\n")`), and *k* grows when the width shrinks.
**Scroll**: content is free along the axis; the viewport's box is exact. **Layer**: placed relative to anchor or window by the engine's rule, exact. **Custom layouts**: `arrange` is evaluated symbolically if its loops can be handled, otherwise children are anywhere.
**Transforms** don't change boxes. `offset_x`, `offset_y` do.

**Conditions.** `if`, `match` and `when` in views make cases. The prover asks one question per combination that matters and shares facts between them through assumptions, instead of making one large formula. A `when hovered` rule is a free boolean.

**Lists.** A `for` over an unknown list is represented by what a reader would draw: *some items*, item *i*, item *i + 1*, *some items*. "Some items" is a summary: a count *k* ≥ 0, a total size ≥ 0 (= *k* times the size when all items have the same constant size), a largest natural size. An assertion about `forall v in self.children` is checked for *i*,
and one about neighbors (`b.index == a.index + 1`) for the pair *i*, *i + 1* and for the ends with their outer neighbors. Assertions about two arbitrary items use *i*, *some*, *j*. An assertion that needs more is *unknown*, never guessed. A list of known length is written out.

**Other components.** The view of a used component is entered, with its properties as given at the call and its state unknown (within its type and, for library components, any value). At a depth of 12 or for recursion, a component is a box with least and natural size unknown and the clamps given at the call.

**Slots** (`children`, `View` properties) of the component itself are boxes that behave like any view: natural and least size unknown, filling or not, in one box per slot, or a list of them when it stands directly in a container.

## What specs can say

`self.children` are the root's direct children in order, over all cases and list summaries. `descendants`, `texts`, `controls`, `images` are collected from the whole view. Edges are relative to the component. An assertion is negated with fresh names for its `forall`s; `exists` under it becomes a finite choice over the representatives, with the summaries counted as "maybe" (which can only turn an answer into *unknown*).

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

Obligations `value ∈ type` come from the checker with the facts of the path (conditions, loop bounds, types). The checker's own interval analysis settles most. What it can't, it hands over here as a formula. The answer *refuted* shows the smallest values for the local variables, without a replay, worded as "if `x` is 101 here".

## Kernels

- `verify exhaustive`: all inputs, when there are at most 2³² combinations, on the native build with all cores; independent bytes of a pixel are recognized and tried separately (so `blend` needs 2²⁴, not 2⁶⁴).
- `verify solver`: bit-vectors. Reference and implementation become circuits over the input bits (adders, multipliers by constants, saturating operations, shifts, comparisons), joined, and handed to a CDCL search with structural hashing. Multiplications of two unknown bytes are tables.
- `verify sampled(n)`: random and boundary inputs, reported as *tested*.

## Smallest examples

A refuted layout assertion is minimized: first the fewest list items and shortest path through conditions, then the smallest `|self.width - w₀|` where *w₀* is the nearest of 320, 768, 1280 px, then natural widths, then the violation is made visible (at least 1 px if there is such an example). Numbers are rounded to whole pixels if the replay still fails.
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

- **Containment** (keeps *proved* right): random components (the generator of the fuzzer) with random inputs are laid out by `mosaic_layout`; the resulting boxes, put into the constraints, must satisfy them. Same for symbolic execution of functions against the interpreter, and for steps against the state graph.
- **Agreement**: for random components and random assertions, a *proved* assertion must hold in 1,000 random layouts, and a *refuted* one must come with a replay that fails.
- **Precision**: a list of about 100 hand-made components with the answer that a person would give. *unknown* there is a failure.
- **Speed**: `InviteRow` with its five assertions in under 10 ms, any component in the library with `fits` in under 100 ms.
