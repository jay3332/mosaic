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

The view becomes a tree of nodes with styles made of terms. Nothing is left out: a node inside of an `if` is there with the condition for it, and a rule such as `when hovered { … }` makes the property one of two values. Where `theme:` puts another theme in force, tokens have the values of that one, for every theme that it can be. Here there are no conditions:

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

A page has thousands of facts, and a question needs few of them. So the solver first only gets those from which the sizes in the question were made (`Solver::prove_near`), then also those that compare these sizes with others (`Solver::prove_beside`), and all of them if that isn't enough. If it takes too long with all of them, `Solver::cases_near` looks for cases that are wrong and meet the facts near the question. They may break others, so only a run says whether one is an example (`refute_near` in `prove::search`).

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

## What happens over time (`states`)

```mosaic
enum Step { case review, case paying, case failed(PayError), case paid(Order) }

component Checkout {
  …
  async func pay() {
    step = .paying
    match await payments.charge(cents) {
      case ok(order) { step = .paid(order) }
      case error(e) { step = .failed(e) }
    }
  }
  …
  spec { assert forall s in self.states { s is paid || s.reaches(.paid) } }
}
```

1. **Turns** (`turns`, `due`, `follow`). Each thing that can happen runs once, on a state about which nothing is known: a click on "Pay", the answer of `payments.charge`, another size of the window. The click gives `step = .paying` and a task that waits, or, if the service answers at once, one of `.paid(…)` and `.failed(…)`. A click is only possible if the button is there, which is so if `step is review`.
2. **Classes** (`aspects`, `graph`). States are told apart by what the program tells them apart by: which case `step` is, and which one the error in `.failed` is. The solver says which turn leads from which class to which others, starting from `.review`. Here that gives six classes, and four nodes in the drawing that tools get.
3. **Certain steps** (`certain`). From *failed*, does "Try again" and then the answer `.ok(…)` lead to *paid* in every state of the class? The solver has to find the answer once and to prove that it does for all states. So each class has a certain way to `.paid`, and the assertion is *proved*.
4. **A run** (`walk`, `plan`, `stage`, `world`). Without the button "Try again", there is no way from *failed*. A search goes there with known values, and what it finds is run by `mosaic_interp`: a real click, a service that answers what it is told, and after each step a look at the cells. Only then the answer is *refuted*:

```text
refuted
  window.width = 1280px
  cents = 1
  then click button "Pay"
  then payments.charge answers .error(.offline)
  where s is {step: .failed(.offline)}
```

An assertion about the view is asked for all states first. If it is wrong in one, the same search looks for a way to a state in which it is.

`Prover::states` gives the graph to tools. As Mermaid text:

```text
s0 --> s1 : click button "Pay", calls payments.charge
s1 --> s2 : payments.charge answers .ok
s1 --> s3 : payments.charge answers .error
s3 --> s1 : click button "Try again", calls payments.charge
```

## In words (`check`, `fix`)

A person doesn't want the list above but a sentence. `check::Checker` makes it from the same data:

```text
error[spec.refuted]: `Text` is cut: it is 278px wide and needs 294.5px when `self.width` is 320px and `label` is 294.5px wide
  --> app.mos:14:37
14 |     assert forall t in self.texts { t.width >= t.natural_width }
   |                                     ^^^^^^^^^^^^^^^^^^^^^^^^^^ 
 --> app.mos:8:5
8 |     Text(label, fill: true, overflow: .ellipsis)
  |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ this is 278px wide and 24px high, at 30px from the start and 0px from the top
  --> app.mos:14:37
14 |     assert forall t in self.texts { t.width >= t.natural_width }
   |                                     ^^^^^^^^^^^^^^^^^^^^^^^^^^ `t.width` is 278px and `t.natural_width` is 294.5px
  note: in this example, `label` is "The meeting moves to Thursday because"
  fix (proved): let the `Row` scroll sideways
```

The change was found by trying: a copy of the program with a `Scroll` around the `Row` goes through all steps from the start, and is only offered if the assertion is *proved* there, along with everything that was proved before. The test `messages` compares these words with files in `tests/messages`.

## Kernels

```mosaic
kernel fade(a: uint8, b: uint8, t: Weight) -> uint8 {
  reference = uint8.clamped((int(a) * (256 - t) + int(b) * t + 128) >> 8)
  impl portable = uint8.clamped(int(a) + (((int(b) - int(a)) * t) >> 8))
  verify exhaustive
}
```

This is another kind of question: about bits, not about sizes and texts, so it has its own way through `kernel`.

1. **Numbers.** The input is three numbers: 0 to 255 twice, and 0 to 256, which is what the condition of `Weight` leaves.
2. **A graph.** Both versions run on these numbers at once and share the calculations that they have in common. The result is one condition: *the values differ*.
3. **An answer.** All 256 · 256 · 257 inputs are tried, 1,024 at a time. `verify solver` turns the condition into gates instead and shows that it never holds, with a proof that a separate checker goes through.
4. **An example.** The first input with a difference is made simpler as long as there is one, and both versions run with it:

```text
wrong for a = 0, b = 128, t = 1: the reference gives 1, this gives 0
```

What isn't modelled stays *unknown*: products with too many unknown factors, and most equations about floats, since circuits don't look inside of float arithmetic. Every input can still be tried, or some of them.

Time on one core with optimizations, measured on a machine that was busy with other things:

| | |
|---|---|
| `add_light` and `fade` of `examples/kernels.mos`, each version | 0.5 to 10 ms |
| The 34 kernels of `tests/cases/lanes.mos` | under 0.1 s each, those with `sampled(200000)` 0.3 to 1.4 s |
| Counting the bits of a `uint32`, a loop against the usual trick, by circuits | 15 s |
| All 2³² values of a `float32` or an `int`, about ten operations | 85 to 110 s, shared by all cores |
| Until circuits give up | 20 s |

## Where to look

| Module | |
|---|---|
| `prove` | `Prover`: the questions that can be asked. `search` finds examples |
| `answer` | `Verdict` and everything in it, as data with `to_json` |
| `exec` | `Machine`: runs code. `Effects`: what code does besides computing |
| `scene`, `boxes` | The view as a tree, and layout as constraints |
| `exec::arrange`, `boxes::custom` | A `layout`: its `arrange` runs on the sizes of the model, where it is known which children there can be |
| `spec` | Quantifiers, facts about views, `MoreFacts` for what only the state graph knows |
| `states` | What a component can do over time: turns, classes, certain steps, and runs that get to a state. `Graph` is the picture for tools |
| `math` | The solver with ranges, products and a record of what isn't exact |
| `replay` | Runs an example |
| `kernel` | Whether the versions of a kernel match its `reference`, and whether a value fits into a refinement type |
| `key` | Under which key an answer can be stored |
| `check` | `mosaic check`: answers in words, `--strict`, lines that overflow |
| `fix` | Changes that make an assertion right: the views to change, the change in a copy of the program and in the source |
| `weaken` | Specs that say less than in an older version, and the approvals in `mosaic.lock` |

How to build on this (states, kernels, wording) is in the documentation of `lib.rs`.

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
| `states` | The state graph: a checkout that is right, with five mistakes, each with its shortest run, statements about hand-made components in `tests/flow/cases.mos`, and the output for tools |
| `states::tests` | Random components run in the interpreter with random events and answers. Every step has to be in the graph with the cells that it left. Every class has to be reached by a run, and every certain step has to be made in one |
| `checkout` | `examples/checkout.mos` with the library, compiled by `mosaic_check`: needs `--features check` |
| `messages` | The programs in `tests/messages` with every word that is said about them. `MOSAIC_PROVE_WRITE=1` writes the expected texts |
| `fixes` | Every change that is offered for these programs is made in the source, and the result is checked again |
| `weaken` | Pairs of specs, and which of them is weaker |
| `fonts` | No usual letter of the bundled fonts is wider than the model says |
| `key` | Which changes of a program change the key |
| `kernel::tests` | The graph of a kernel, its columns, its normal form, circuits, the search and its proofs, each against trying all inputs of random calculations. Runs of random functions against the reference evaluator |
| `kernels` | The kernels of the examples as the checker makes them, others with the answers that they should get, every function of `Lanes` against its rule in the specification, mistakes in the kernels of the examples, and what the checker hands over: needs `--features check` |
| `library` | `mosaic check --strict` for every component of the library, of which none may be refuted, and `mosaic check` for the examples, none of whose `spec`s may be refuted. The test names those that aren't decided, and why. `MOSAIC_PROVE_SHOW=1` prints every word, `MOSAIC_PROVE_IN=std` and `MOSAIC_PROVE_ONLY=Dialog` choose a program and a component, and `MOSAIC_PROVE_STD` a folder with another version of the library: needs `--features check` |
| `programs` | Functions of the library, compiled by `mosaic_check`: `cargo test -p mosaic_prove --features check` |

`MOSAIC_PROVE_SEEDS` and `MOSAIC_PROVE_FROM` choose the random programs of `layout` and `exec`, and `MOSAIC_PROVE_RUNS` the number of runs in `agree`. `MOSAIC_PROVE_ONLY=lists.Groups` prints the answers of one component of `spec`. Whoever changes the layout engine or adds to the language changes the model too: `layout` and `exec` say what is missing.

The other sources in `tests` go through a small compiler in `tests/small`, which knows just enough of the language. That way a test can say something about code that `mosaic_check` refuses, and doesn't need the library.
