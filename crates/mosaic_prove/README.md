# mosaic_prove

Decides what a Mosaic program says about itself. For every `assert` in a `spec` the answer is one of these:

- **proved**: it holds for every width, every text in every font, every value of every property, in every state.
- **refuted**: here is a case in which it doesn't. That case was laid out by the real engine, and the assertion was false.
- **unknown**: could not be decided, because of this expression at this place.

The rules for each construct of the language, and what is assumed, are in [docs/design/proving.md](../../docs/design/proving.md). This page follows one component through the crate.

## An example

```mosaic
component Tag {
  property label: string

  Row(gap: 8px, pad_x: 12px) {
    Box(size: 10px)
    Text(label, fill: true, overflow: .ellipsis)
  }

  spec {
    given self.width in 100px..400px
    assert forall a, b in self.children where b.index == a.index + 1 { a.right + 8px <= b.left }
    assert forall t in self.texts { t.width >= t.natural_width }
  }
}
```

### 1. Unknown values (`exec`, `value`, `text`)

Everything from outside gets a variable when something looks at it: the width *W* of the component, and for the text its natural width *n* and its least width *l*. A string has no other content: fonts differ, so a text can have any width.

```text
0 <= W <= 16384        0 <= l <= n
```

Code runs on such values as it does on numbers. A number is a linear term (`W - 24`), a condition is a formula, and an `if` whose condition isn't known takes both ways and joins the results. So `diameter / 2.0` in a property is just another term, whatever `diameter` is.

### 2. One tree (`scene`)

The view becomes a tree of nodes with styles made of terms. Nothing is left out: a node inside of an `if` is there with the condition for it, and a rule such as `when hovered { … }` makes the property one of two values. Here there are no conditions:

```text
Row#1  gap 8, padding 12 on both sides
├ Box#1   width 10, height 10
└ Text#1  weight 1, least width 0 because of .ellipsis
```

### 3. Boxes (`boxes`)

A size or position is computed when something asks for it, together with the facts that it needs. The rules are those of `mosaic_layout`. The text is asked for its width, so the row shares its space:

```text
space       = W - 24 - 8                      padding and gap
Box#1       = 10
Text#1      = max(0, λ)                       one unknown λ >= 0 for the whole row
Box#1 + Text#1 = space                        because the bases, 10 and 0, fit
```

The engine finds these widths with a loop that freezes one view after another. The constraint says what is true at the end of that loop, and the solver finds λ. Positions are sums: `Box#1.right = 12 + 10` and `Text#1.left = 12 + 10 + 8`.

Whatever has no linear description becomes a variable of which only limits are known, and the place is remembered. This is where *unknown* comes from.

### 4. The question (`spec`, `prove`)

The conditions become facts: `100 <= W <= 400`. A tiny difference is always judged so that no real case is lost, here by 1/64 px on both sides.

The first assertion has the only pair of neighbors, so it is `12 + 10 + 8 <= 12 + 10 + 8`. The second one is `max(0, W - 42) >= n`. The solver is asked whether the facts and the opposite of the assertion can hold together:

```text
first:   30 > 30                  they can't. Proved, and the proof is checked
second:  max(0, W - 42) < n       they can, for example with W = 100 and n = 1000
```

### 5. An example that a person understands (`prove::search`, `replay`)

The case above isn't what anyone would want to read, and the model may allow cases that no program has. So the solver looks for the simplest one: as few items and special cases as possible, a usual width (320, 768 or 1280 px), short texts, and a difference that can be seen. The values are rounded and then **run**: `mosaic_layout` computes the boxes, and the assertion is evaluated on them. Only if it is false there, the answer is *refuted*:

```text
refuted
  self.width = 320px
  label = "a"
  width of "a" = 280px
  where t is Text#1
  where 278px >= 280px is false
  Row#1: 320 by 24 at (0, 0)
  Box#1: 10 by 10 at (12, 7)
  Text#1: 278 by 24 at (30, 0)
```

If the run disagrees, the search continues with what it learned. If nothing is found, the answer is *unknown* with the places where the model says less than the program.

## With more in the component

| In the source | In the model |
|---|---|
| `if busy { Spinner() }` | The node has the condition `busy`. The gap beside it only counts if it holds. There is still one set of facts for all cases |
| `for p in people { Person(p) }` | *Some people*, one person, *some people*. The one person can be any of them, so what holds for it holds for all. Two at once (`forall a, b`) need two that stand for themselves, and the tree is made again |
| `Card(…)` | The view of `Card`, with its properties as given and its state unknown |
| `children` | Any number of boxes of any size |
| Text that wraps | *k* lines, with *k* = 1 if the width is at least *n* |
| `width * ratio` | A variable. If an answer depends on it, the solver is told more about the product where it was wrong, and asked again |
| `while i < n { … }` | Anything that the loop changes is unknown at the start of some round, except for what the solver proves to be the same in all rounds |

## Where to look

| Module | |
|---|---|
| `prove` | `Prover`: the questions that can be asked. `search` finds examples |
| `answer` | `Verdict` and everything in it, as data with `to_json` |
| `exec` | `Machine`: runs code. `Effects`: what code does besides computing |
| `scene`, `boxes` | The view as a tree, and layout as constraints |
| `spec` | Quantifiers, facts about views, `MoreFacts` for what only the state graph knows |
| `math` | The solver with ranges, products and a record of what isn't exact |
| `replay` | Runs an example |
| `key` | Under which key an answer can be stored |

How to build on this (state graph, kernels, fixes) is in the documentation of `lib.rs`.

## Tests

*Proved* is only right if the model allows everything that programs do. So most tests compare the two:

| Test | |
|---|---|
| `layout` | Random trees are laid out by `mosaic_layout`, and the boxes must satisfy the constraints |
| `exec` | Random functions run in the reference evaluator of `mosaic_ir`. What comes out, changes or stops must be allowed |
| `agree` | Every proved assertion of the cases must hold in random runs |
| `question` | The same for questions about functions, by hand and random |
| `spec` | The components in `tests/cases`, each statement with the answer that it should get |
| `service` | What may be concluded from cells of services |
| `key` | Which changes of a program change the key |
| `programs` | Functions of the library, compiled by `mosaic_check`: `cargo test -p mosaic_prove --features check` |

`MOSAIC_PROVE_SEEDS` and `MOSAIC_PROVE_FROM` choose the random programs of `layout` and `exec`, and `MOSAIC_PROVE_RUNS` the number of runs in `agree`. `MOSAIC_PROVE_ONLY=lists.Groups` prints the answers of one component of `spec`. Whoever changes the layout engine or adds to the language changes the model too: `layout` and `exec` say what is missing.

The other sources in `tests` go through a small compiler in `tests/small`, which knows just enough of the language. It was needed because `mosaic_check` didn't make components yet.
