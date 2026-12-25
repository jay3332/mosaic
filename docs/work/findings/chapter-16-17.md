# Chapters 16 and 17, specs and kernels: where the program does something else

Two readers compared chapters 16 and 17 of the specification with the prover, the checker and the interpreter, one of them sentence by sentence, the other one with programs that try to break it. A third one tried to refute each finding, and joined those that say the same. **What stands here is what was left: 67 findings.**

On 25 December 2026 their programs ran once more with `f71a7a58`, and what stands below is what came out. Line numbers are those of `f71a7a58` too. Two runs weren't repeated, and their text says so: 16-17.58 on the card, and the one of 400 rounds in 16-17.25. What no command can ask yet (16-17.35, 16-17.52, and other numbers of steps in 16-17.31) went to the crate `mosaic_prove` itself as it was in `6fc7bc77`; `weaken/` and `check/mod.rs` haven't changed since.

Three findings are left out because they stand in other files:

- 16-17.45, that no other command says that it has left out the proofs, is 18-20.9.
- 16-17.53, that `left` contains `offset_x`, is in docs/design/additions.md:152.
- 16-17.63, the certain fix `_` for a name after `forall`, is 5-6.44. It breaks the program of whoever applies certain fixes in an editor, so it weighs more than it says there. Another way to correct it is to read `_` after `forall` and `exists`, as after `for`.

`mosaic prove` answers *proved*, *refuted* with an example, or *unknown* for each `assert` and each `impl` of a kernel. *Serious* means that something is proved that is false when the program runs, that a program which can be used counts as one that can't, that the command never ends, or that a fix which is offered as certain breaks the program. It is *normal* if something is refuted that always holds, if the answer is *unknown* where the chapter promises one, if a mistake isn't noticed, or if the chapter promises something else than what is proved. *Small* are messages, rare cases, and sentences of the specification that are easy to misread. No correction was tried, so how many lines one takes is an estimate.

Under each heading stand the crate and the place in the code, the sentence of the specification, a program with its command, what happens, what should happen, and a correction. **Where the crate is `spec` or `docs`, the program is right,** and the text says something else or nothing.

Names such as `c/tolerance.mos` are programs in [`chapter-16-17-programs.txt`](chapter-16-17-programs.txt), whose first lines say how to unpack it. Files such as `16-specs.typ` are in `spec/src/chapters`. Numbers such as 5-6.44 are findings in the files of those chapters. `mosaic tree` and `mosaic try` show a window of 390x844 unless the command says another size.

| | Serious | Normal | Small |
| --- | --- | --- | --- |
| `mosaic_prove` | **18**: 1, 3 to 5, 8 to 11, 15, 20, 21, 23 to 27, 29, 32 | **11**: 13, 17, 18, 28, 30, 31, 33, 36, 41, 42, 52 | **10**: 12, 19, 22, 34, 35, 39, 40, 43, 44, 69 |
| `mosaic_check` |  | **6**: 37, 46, 49, 51, 60, 61 | **7**: 48, 50, 55, 56, 59, 64, 65 |
| `spec` |  | **5**: 2, 6, 7, 14, 16 | **6**: 38, 54, 57, 66 to 68 |
| `docs` |  |  | **2**: 58, 70 |
| `mosaic_scene` |  |  | **1**: 47 |
| `mosaic_syntax` |  | **1**: 62 |  |

In this table and the next one, 9 is 16-17.9. A finding stands once, where most of its correction belongs. For these, the specification needs a sentence as well, or a sentence is the other way to correct them: 1, 3, 13, 17, 19, 27, 29, 31, 33, 37, 43, 47, 48, 50 to 52, 55, 56, 59.

Files in which two findings or more meet that need other code, so that whoever changes one of them can take the others along:

| File | Here | In other chapters |
| --- | --- | --- |
| `crates/mosaic_prove/src/check/words.rs` | 39, 41, 42, 44 |  |
| `crates/mosaic_prove/src/prove/mod.rs` | 1, 15, 30, 31 |  |
| `crates/mosaic_prove/src/spec/meaning.rs` | 10, 12, 13, 19 |  |
| `crates/mosaic_check/src/kernels.rs` | 51, 64, 65 |  |
| `crates/mosaic_check/src/problems/targets.rs` | 46, 48, 56 |  |
| `crates/mosaic_prove/src/exec/cells.rs` | 4, 5, 23 |  |
| `crates/mosaic_prove/src/kernel/domain.rs` | 34, 65, 69 |  |
| `crates/mosaic_prove/src/states/judge.rs` | 26, 27, 43 |  |
| `crates/mosaic_check/src/body/kernel.rs` | 61, 64 |  |
| `crates/mosaic_check/src/body/spec/budget.rs` | 56, 64 |  |
| `crates/mosaic_prove/src/exec/unknown.rs` | 21, 22 |  |
| `crates/mosaic_prove/src/prove/example.rs` | 41, 42 |  |
| `crates/mosaic_prove/src/prove/search.rs` | 28, 30 |  |
| `crates/mosaic_prove/src/spec/facts.rs` | 9, 29 |  |
| `crates/mosaic_scene/src/dump/problems.rs` | 47, 48 | 11.31, 12-13.91 |

## Serious

### 16-17.1 `10px <= 9.97px` and `5px < 5px` are proved, because the prover lets sizes be 1/32px off, also where no layout is involved

`mosaic_prove`. crates/mosaic_prove/src/spec/mod.rs:195 (`judged_comparison`, adds a tolerance to `<` and `<=`), crates/mosaic_prove/src/prove/mod.rs:27 (`slack_to_prove`, 1/32px) and :32 (`slack_to_refute`, 1/16px)

16-specs.typ:76, "Meaning of an assertion", *proved*: "Only if C ⊩ p is established for all allowed environments, without exceptions"

```mosaic
// c/tolerance.mos
export component Plain {
  Text("${10px <= 9.97px} ${5px < 5px}")
  spec {
    assert 10px <= 9.97px
    assert 5px < 5px
    assert self.left > 0px
    assert self.width < self.width
  }
}

// c/touching.mos
export component C {
  Column { Text("a")  Text("b") }
  spec {
    assert self.texts[0].bottom < self.texts[1].top
    assert self.texts[0].bottom > self.texts[1].top
  }
}
```

`mosaic prove c/tolerance.mos; mosaic tree c/tolerance.mos; mosaic prove c/touching.mos`.

**Happens.** "Plain: 4 proved". The program itself shows "false false". In c/touching.mos both `bottom < top` and `bottom > top` are proved, and both edges are at 24px. In c/moves.mos, `width == 9.97px` and `width == 9.99px` are both proved for a box that is 10px wide, and `t.to.w == t.from.w` for a button that adds 0.01px. In c/filled.mos, `width > 0px` is proved for a box with the width 0. Only `px` has this; times, shares, angles and `float` are compared exactly (c/units.mos).

**Should.** Proved only if it is true. A statement and its opposite are never both proved. docs/design/proving.md:23 wants the tolerance ("Comparisons of `px` are judged in favor of the program: *proved* allows 1/32 px"), because an edge that is computed in 32 bits may be 1/64px off (11-layout.typ:484). That is a reason for `<=`, `>=` and `==` about sizes from the layout. It is none for two constants, and none for `<` and `>`.

**Correction.** Compare exactly when no size from the layout takes part. With sizes from the layout, allow the tolerance only for `<=`, `>=` and `==`, never for `<`, `>` and `!=`. Say in chapter 16 and in proving.md how large it is. About 20 lines and two sentences.

### 16-17.3 Sizes, times, angles and shares count as exact numbers, so something is proved that is false in the program because of rounding

`mosaic_prove`. crates/mosaic_prove/src/exec/ops.rs:39 (`Ty::Dim(_) => Kind::Exact`), and the comment at :22 that says why

16-specs.typ:76, "Meaning of an assertion", *proved*: "Only if C ⊩ p is established for all allowed environments, without exceptions"

```mosaic
export component Sum {
  property a: px
  property b: px
  Row {
    Text("a")
    if a + b - b != a { Text("b") }
  }
  spec { assert self.texts.count == 1 }
}
```

`mosaic prove c/rounding.mos; mosaic tree c/rounding.mos --props '{"a":0.1,"b":0.2}'`.

**Happens.** "1 proved". The tree has both texts. In c/seven.mos and c/sevenths.mos other sums and quotients of `px` are proved wrongly. In c/tenth.mos, `0.1px + 0.2px == 0.3px` is proved, though it is false in the program, and `d * 0.1 * 10.0 == d` is refuted for a time and a share for which it is true: "`d * 0.1 * 10.0` is 1ms and `d` is 1ms". For the same program with `float` the prover says *unknown* (c/float_sum.mos).

**Should.** Sizes, times, angles and shares are computed with rounding, as the program does. Then the first one is refuted. docs/design/proving.md:34 assumes that "`px` are exact real numbers in code", and the chapter has no such exception.

**Correction.** Compute dimensions like `float`: with rounding, by the same code. Whole numbers and sizes that are only added and compared can stay exact where the prover knows that nothing is lost. About 30 lines. The other way is a sentence in chapter 16: sizes, times, angles and shares count as exact numbers. But then the two refutations in c/tenth.mos have to go all the same, because the case that they show is true in the program.

### 16-17.4 With an `app`, a theme that is only given with `theme:` is left out, and a proof doesn't hold under it

`mosaic_prove`. crates/mosaic_prove/src/exec/cells.rs:157 (`themes`; with an app, only the two of the window)

16-specs.typ:57, "Meaning of an assertion", what an environment is: "the theme, one of those that the program can use, and the cells of the window"

```mosaic
theme Big { space { md = 40px } }
export component Card {
  Column { Box(width: space.md, height: 10px, background: color.accent) }
  spec { assert self.children[0].width <= 20px }
}
export component App { Box(theme: Big) { Card() } }
app Demo {
  id = "demo.mosaic.example"
  title = "Demo"
  window Main { App() }
}
```

`mosaic prove c/theme_arg.mos; mosaic tree c/theme_arg.mos:App`.

**Happens.** "Card: 1 proved". In the program, the box is 40px wide: `Box 0,0 40x10`. Without an `app` (c/theme_lib.mos), the prover does look at `Big` and refutes it, but the message then names a variable of the prover: "when … `theme BaseDark` is false".

**Should.** With an `app`, the prover looks at the themes of the window and at every theme that some `theme:` in the program names. A message names only what a person can write. docs/design/proving.md:37 ("With an `app`, only its themes are in use") changes with it.

**Correction.** Add the themes that `theme: X` names anywhere in the program. About 15 lines. Leave the names of the prover's own conditions out of messages.

### 16-17.5 For a program that runs in a terminal, the prover uses the themes and sizes of a window

`mosaic_prove`. crates/mosaic_prove/src/exec/cells.rs:159 (`Window::new(false, is_dark)`, never a terminal), :166 (leaves the terminal themes out)

16-specs.typ:57, "Meaning of an assertion", what an environment is: "the theme, one of those that the program can use, and the cells of the window"

```mosaic
export component App {
  Column {
    Box(width: space.md, height: control.height, background: color.accent)
    Text("${space.md} ${control.height} ${space.md >= 10px}")
  }
  spec {
    assert self.children[0].width == 12px
    assert self.children[0].height >= 24px
    assert space.md >= 10px
  }
}
app Demo {
  id = "demo.mosaic.example"
  title = "Demo"
  targets { terminal }
  window Main { App() }
}
```

`mosaic prove c/terminal.mos; mosaic run c/terminal.mos --target terminal --size 320x160`.

**Happens.** "App: 3 proved". The program in a terminal shows "8px 16px false".

**Should.** For an app whose targets include `terminal`, the prover also looks at a window in a terminal, with the themes for terminals and their sizes. docs/design/proving.md:37 leaves these two themes out only for programs without an `app`.

**Correction.** With `terminal` among the targets, add the two windows of a terminal, and let them take the themes that lie on top of the terminal themes. About 10 lines.

### 16-17.8 Black text on a black border, on a black shadow or outside of its parent is proved to have enough contrast

`mosaic_prove`. crates/mosaic_prove/src/spec/color.rs:138 (`behind`, takes the background of the parent also where the text has left it) and :271 (`paints`, knows no border and no shadow)

16-specs.typ:132, "Facts", `contrast`: "For a `Text` or `Icon`, the contrast of its color with what is painted behind it"

```mosaic
// c/border_behind.mos
export component Unreadable {
  Box(width: 100px, height: 100px, background: #ffffff) {
    Box(width: 100px, height: 100px, border: Border(width: 50px, color: #000000))
    Text("under", color: #000000)
  }
  spec { assert self.texts[0].contrast >= 4.5 }
}

// c/moved_text.mos
export component Moved {
  Row(background: #000000) {
    Box(width: 100px, height: 40px, background: #ffffff) { Text("out", color: #000000, offset_x: 200px) }
  }
  spec { assert self.texts[0].contrast >= 4.5 }
}
```

`mosaic prove c/border_behind.mos; mosaic tree c/border_behind.mos; mosaic prove c/moved_text.mos; mosaic tree c/moved_text.mos`.

**Happens.** Both are proved. The tree says for both texts: "has a contrast of 1:1 (#000000 on #000000)". In c/shadow_behind.mos the shadow of a sibling is behind the text: also proved, also 1:1.

**Should.** What is painted behind a text can also be a border, a shadow or something outside of its parent. If the prover can't say which color is there, the answer is unknown.

**Correction.** Count a border and a shadow as something painted there, and look outside of the parent if the text can be moved out of it. Where it isn't certain what is behind, answer *unknown*. About 35 lines.

### 16-17.9 A view that `scale` makes reach into what clips it is proved to be invisible, and is painted

`mosaic_prove`. crates/mosaic_prove/src/spec/facts.rs:388 (`is_visible`)

16-specs.typ:131, "Facts", `visible`: "It is painted: its box isn't empty, nothing around it hides or clips it completely, …"

```mosaic
export component Enlarged {
  Box(width: 100px, height: 100px, clip: true) {
    Box(width: 20px, height: 20px, offset_x: 105px, scale: 3.0, background: #ff0000)
  }
  spec { assert !self.children[0].visible }
}
```

`mosaic prove c/enlarged.mos; mosaic tree c/enlarged.mos`.

**Happens.** "1 proved". The tree has the red box at 85,-20 with 60x60, so a part of it is inside the clipping box and painted.

**Should.** What is painted is the box after `offset_x`, `offset_y`, `scale` and `rotate`. The answer is refuted.

**Correction.** Compare the painted box with what clips it. With `rotate`, take the box around it, or answer *unknown*. About 10 lines.

### 16-17.10 A button beside a text field in a focus group is proved to be reachable with the keyboard, and no key gets there

`mosaic_prove`. crates/mosaic_prove/src/spec/meaning.rs:243 (`is_reachable`, doesn't ask for `focus_group`)

16-specs.typ:136, "Facts", `reachable_by_keyboard`: "The focus can get to it with the keys of" chapter 13; 13-input.typ:256-267, "Focus groups"

```mosaic
export component C {
  state v = ""
  Row(focus_group: .horizontal) {
    TextInput(value: bind v, label: "x")
    Button("b", on click => print("x"))
  }
  spec { assert forall c in self.controls { c.reachable_by_keyboard } }
}
```

`mosaic prove c/reach_group.mos; mosaic try c/reach_group.mos 'press "tab"; press "right"; press "tab"'`.

**Happens.** "1 proved". With the keyboard, the focus goes to the text field, and after that `mosaic try` says "nothing changed", for Tab and for Right: Tab sees the group as one stop, and in a text field Right moves the text cursor.

**Should.** Refuted: no key gets the focus to the button. This is a mistake that people without a mouse meet.

**Correction.** In a focus group, a view is reachable if Tab goes to it, or if the arrow keys of the group get to it from there. A text field lets only Up and Down through, and only if it has a single line. About 30 lines.

### 16-17.11 A `Layer` that `offset_x` moves out of the window is proved to be inside

`mosaic_prove`. crates/mosaic_prove/src/boxes/layer.rs:92 (`layer_edge`); crates/mosaic_prove/src/boxes/mod.rs:449 returns it before :458, where other views get their offset

16-specs.typ:134, "Facts", `inside(w)`: "For a `Layer`, the window takes the place of `w`"

```mosaic
export component Menu {
  state open = true
  Column(width: 100px, height: 100px) {
    Text("a")
    if open { Layer(anchor: .below, offset_x: 200px, on dismiss => open = false) { Box(width: 20px, height: 20px) } }
  }
  spec {
    given window.width == 150px
    given window.height == 150px
    assert !open || self.children[1].inside(self)
    assert !open || self.children[1].left == 0px
    assert fits(self)
  }
}
```

`mosaic prove c/layer_moved.mos; mosaic tree c/layer_moved.mos --size 150x150`.

**Happens.** "Menu: 3 proved". In a window of 150x150 the tree has `Layer 200,100 20x20`, so the layer is outside of the window, and its left edge is at 200px. The tree also says "problems: none".

**Should.** All three refuted. A layer is moved by `offset_x` and `offset_y` like any other view.

**Correction.** Add `offset_x` or `offset_y` to the edge in `layer_edge`. About 4 lines, and a case in the tests of layers. `local/direction` changes the same function, so it goes in first.

### 16-17.15 `assert false` is proved behind a `given` that nothing can meet, such as `n * n == 2`

`mosaic_prove`. crates/mosaic_prove/src/prove/mod.rs:300 (`met_in`), :307 (`Outcome::Sat(_) => Met::Yes`)

16-specs.typ:27, "Clauses", `spec.contradiction`: "No value satisfies all `given`s of a component together. Every assertion would be true, about nothing. If this can't be decided, the code is `spec.unknown`."

```mosaic
export component Square {
  property n: int
  Text("$n")
  spec {
    given n * n == 2
    assert false
  }
}
```

`mosaic prove c/square.mos`.

**Happens.** "Square: 1 proved", for `assert false`. No whole number has the square 2, so nothing meets the `given`. The solver finds a model in which `n * n` is just some number, and the prover takes this as proof that the condition can be met.

**Should.** `spec.contradiction`, or `spec.unknown` if it can't be decided, as the sentence says.

**Correction.** Say that the `given`s can be met only after a case that meets them has been run, as is done before a refutation is shown. Otherwise answer *unknown*. About 10 lines.

### 16-17.20 `int.from(2.5)` isn't `none` for the prover, so what depends on it is proved wrongly

`mosaic_prove`. crates/mosaic_prove/src/exec/intrinsics.rs:255-273 (`int.from` cuts the fraction off)

16-specs.typ:76, "Meaning of an assertion", *proved*: "Only if C ⊩ p is established for all allowed environments, without exceptions"; 04-types.typ:146, `int.from(x)`: "for a `float`: x if it is a whole number in the range of the result"

```mosaic
export component C {
  property x: float
  Column { if int.from(x) == none { Text("a") } }
  spec {
    given x in 0.0..10.0
    assert self.texts.count == 0
  }
}
```

`mosaic prove c/half.mos; mosaic tree c/half.mos --props '{"x":2.5}'`.

**Happens.** "1 proved". For 2.5 the tree has the text: `int.from` gives `none` for a number that isn't whole. `int64.from` goes through the same lines, and the same is proved for it (c/half_int64.mos).

**Should.** Refuted, for example with 0.5.

**Correction.** Give `none` also for numbers that aren't whole. About 4 lines, for both.

### 16-17.21 `Set.from([1, 2])` and `Set.from([2, 1])` are different for the prover

`mosaic_prove`. crates/mosaic_prove/src/exec/unknown.rs:694 (`equal_to`), :759 (compares the items one by one)

16-specs.typ:76, "Meaning of an assertion", *proved*: "Only if C ⊩ p is established for all allowed environments, without exceptions"; 05-expressions.typ:329, when two sets are equal: "they have the same keys, and for a map equal values for each. The order doesn't matter"

```mosaic
export component C {
  Column { if Set.from([1, 2]) == Set.from([2, 1]) { Text("a") } }
  spec { assert self.texts.count == 0 }
}
```

`mosaic prove c/sets.mos; mosaic tree c/sets.mos`.

**Happens.** "1 proved". In the program both sets are equal, and the text is there. For two maps with the same pairs in another order (c/map_order.mos), and for two sets from outside (c/maps.mos), the answer is *unknown*.

**Should.** Refuted. Two sets are equal if each item of one is in the other, in whatever order they were put in.

**Correction.** For sets, compare the counts and look for each item of one in the other. Where not all items are known, answer *unknown* rather than guess. About 25 lines.

### 16-17.23 Where sizes depend on each other in a circle, anything is proved, and `check` doesn't see the circle

`mosaic_prove`. crates/mosaic_check/src/comps/rules/sizes.rs:244 (`circular`, doesn't follow a row that gives its height to its children); crates/mosaic_prove/src/exec/cells.rs:123 (`instance_size`)

16-specs.typ:67, "Meaning of an assertion": "For each allowed environment of C, p is true in each painted frame of its run"; 16-specs.typ:27, `spec.contradiction`: "No value satisfies all `given`s of a component together."

```mosaic
component A {
  Box(width: .fill, min_width: 0px, height: if self.width > 200px { 100px } else { 50px })
}
component B {
  property on: bool
  Box(height: 100%) { Box(width: if on && self.height > 60px { 150px } else { 10px }, height: 1px) }
}
export component C {
  property on: bool
  Row(width: 300px) { A()  B(on: on) }
  spec { assert !on }
}
test "it is on" {
  let view = render C(on: true) at (400px, 300px)
  expect view.text == ""
}
```

`mosaic check c/circle.mos; mosaic prove c/circle.mos; mosaic test c/circle.mos; mosaic prove c/circle2.mos`.

**Happens.** `check`: no problems. `prove`: "1 proved", so `on` is said to be always false, though it is a property. The test stops with `turn.endless`: the height of A depends on its width, the width of B on the height of the row, and the width of A on the width of B. In c/circle2.mos the same circle makes the prover say "no input meets these conditions together", at std/core/collections.mos:1:1, though there is no `given`. When the circle isn't closed (c/circle_tall.mos), the answer is right.

**Should.** `mosaic check` reports `layout.cyclic`, as it does for a width that depends on a height in one component. The prover answers *unknown* where a size depends on itself, and never points into a file of the library that has nothing to do with it. 11.1 to 11.12 are other circles that `check` lets through.

**Correction.** In mosaic_prove, remember while a size is computed which one it is, and answer *unknown* if it asks for itself. In mosaic_check, follow the sizes that a `Row` or `Column` passes on through `align: .stretch`, `.fill` and shares. About 40 lines together. By reading: the rule that was accepted for 11.1 is about each axis by itself, and this circle goes through both, so it would stay. It would end if a component that uses `self.height` counted for the widths around it, too, as if it showed nothing. That is what `container-type: size` does on the web.

### 16-17.24 `while true` in a function fills the memory until the prover ends

`mosaic_prove`. crates/mosaic_prove/src/exec/loops.rs:166 (`few`: for `while`, a condition that is a constant counts as few rounds, :180); crates/mosaic_solver/src/simplex.rs:227 (`widen`, grows without a limit)

16-specs.typ:78, "Meaning of an assertion", *unknown*: "In all other cases."

```mosaic
func f(n: int) -> int {
  var i = 0
  while true {
    if i == n { return i }
    i += 1
  }
  return i
}
export component C {
  property n: int
  Text("${f(n)}")
  spec {
    given n in 0..10
    assert f(n) <= 10
  }
}
```

`(ulimit -v 1500000; mosaic prove c/forever.mos)`.

**Happens.** The memory grows without an end: 1.2 GB after 17 seconds, where the last run was ended by hand. An earlier one at `dd972407`, with the limit in the command, ended with "memory allocation of 2147483648 bytes failed" and exit 134. With the `given`, the function ends for every `n`. docs/design/proving.md:66 has a limit ("from 40,000 facts on, code isn't followed any more"), and it doesn't help here.

**Should.** An answer, here *proved*, otherwise *unknown*. A prover never takes all the memory.

**Correction.** `while true` isn't few rounds: ask the other conditions of the body, or answer *unknown*. Give the solver's table a largest size, after which it gives up. `local/direction` does this second part, with 256 MB (by reading; it wasn't tried with this program). About 10 lines.

### 16-17.25 For a loop without a known end in a kernel, `verify solver` never gives an answer

`mosaic_prove`. crates/mosaic_prove/src/kernel/decide.rs:28 (`ALL` = 2^32) and :482 (for the solver, `ALL` inputs are tried, whatever one costs); crates/mosaic_prove/src/kernel/sweep.rs (`Effort`)

17-kernels.typ:183, "Verification": "`solver` has three answers. Proved is given only with a proof for all inputs. Refuted is given only with an input for which running both bodies gives different results. Everything else is unknown"

```mosaic
export kernel count(n: int) -> int {
  reference {
    var i = 0
    while i != n { i += 1 }
    return i
  }
  impl portable = n
  verify solver
}
```

`timeout 120 mosaic prove c/endless_kernel.mos`.

**Happens.** No answer after 120 s. With an end, `while i != n && i < 50`, the command takes half a second (c/loop50.mos), and with 200 rounds 5 to 8 seconds (c/loop200.mos). With 400 rounds an earlier run had no answer after 400 s (c/loop400.mos). Samples of the stack show two places where the time goes: the simulation of a sweep, whose limit counts only clauses, and after it a table with one entry for each of the 2^32 values of `n`, each computed through all rounds of the loop.

**Should.** *Unknown* after a bounded time, as the chapter allows.

**Correction.** Limit the inputs that are tried by what one costs: inputs times nodes of the graph, for example 2^30. Let the simulation of the sweep count toward its effort. About 12 lines.

### 16-17.26 Of two modal layers the prover takes neither for the one in front, so a button that can be pressed counts as out of reach

`mosaic_prove`. crates/mosaic_prove/src/states/judge.rs:175 (`handles`, uses only `possibly`), crates/mosaic_prove/src/states/turns.rs:577 (`front_of`)

16-specs.typ:158, "Facts", `s.handles(e)`: "Some view listens to the event `e`, isn't disabled and can be reached: no modal layer is in front of it"; 09-views.typ:160: "Of layers with the same `z`, one that was made later is in front."

```mosaic
export component C {
  Column {
    Layer(modal: true) { Text("b") }
    Layer(modal: true) { Button("a", on click => print("a")) }
  }
  spec { assert forall s in self.states { s.handles(click) } }
}
```

`mosaic prove c/two_modals.mos; mosaic prove c/two_modals_not.mos; mosaic try c/two_modals.mos 'click "a"'`.

**Happens.** Refuted, and the opposite `!s.handles(click)` (c/two_modals_not.mos) is proved. But `mosaic try` clicks the button and prints "a". Of two layers, the later one is in front, and the button is in it.

**Should.** Proved, and the opposite refuted.

**Correction.** Say that of two modal layers that are shown in the same turn, the later one in the tree is in front. Where it isn't certain which one is in front, answer *unknown* instead of counting both ways as in front. About 10 lines.

### 16-17.27 The state of a component inside doesn't count: a click that changes it is proved to change nothing, and `no_dead_ends` is refuted

`mosaic_prove`. crates/mosaic_prove/src/states/judge.rs:318 (`is_same_time`, compares only the cells of the component itself); spec/src/chapters/16-specs.typ:151

16-specs.typ:151, "Facts": "A state here is a configuration between two turns."; 16-specs.typ:166, `t.from` and `t.to`: "The states before and after"; 16-specs.typ:224, `no_dead_ends`: "From every state something leads on."

```mosaic
component D {
  state n = 0
  Button("a $n", on click => n += 1)
}
export component C {
  Column { D() }
  spec { assert forall t in self.transitions where t.event == "click" { t.from == t.to } }
}
```

`mosaic prove c/inner_state.mos; mosaic prove c/no_way_on.mos`.

**Happens.** "1 proved", though each click changes the state `n` of D, and with it what is on the screen. In c/no_way_on.mos, `no_dead_ends(self)` is refuted for the same component: the prover sees only the cells of C, and C has none.

**Should.** A configuration includes the state of the components inside. Then `t.from == t.to` is refuted and `no_dead_ends` proved. That matters: a page made of inputs that remember their own text would always count as a dead end.

**Correction.** Compare the cells of all instances in the component, not only its own. About 15 lines. If that makes too many states, say at 16-specs.typ:151 that only the component's own cells count, and leave `no_dead_ends` unknown when a component inside has state.

### 16-17.29 `fits` and `accessible` prove a component whose root is itself a cut text, a pale text or a button that no key reaches

`mosaic_prove`. crates/mosaic_prove/src/spec/facts.rs:58 (`texts`); std/ui/specs.mos:4-11 (`fits`, `accessible`); spec/src/chapters/16-specs.typ:127-128

16-specs.typ:214, `fits`: "Nothing sticks out of its container, and no text is cut without a sign."; 16-specs.typ:219, `accessible`: "Everyone can perceive and use everything."; 16-specs.typ:127-128, `texts` and `controls`: "Those of the descendants that are" one

```mosaic
export component CutText {
  Text("a long text that is cut", max_lines: 1, overflow: .clip, width: 40px)
  spec { assert fits(self) }
}
export component Pale {
  Text("nobody can read this", color: raw #fefefe, background: raw #ffffff)
  spec { assert accessible(self) }
}
export component NoKey {
  event click()
  Button("a", tab_index: -1, on click => click())
  spec { assert accessible(self) }
}
```

`mosaic prove c/cut_root.mos; mosaic tree c/cut_root.mos:CutText; mosaic tree c/cut_root.mos:Pale; mosaic tree c/cut_root.mos:NoKey`.

**Happens.** "3 proved". The tree reports a cut text, a contrast of 1:1, and a button that the keyboard can't reach. The functions only ask about `self.texts` and `self.controls`, and these are what is inside of `self`, without `self`.

**Should.** Refuted. A component whose root is itself a text or a button is the smallest that people write, and there these functions check nothing.

**Correction.** `texts`, `images` and `controls` of `self` include the root view if it is one of these, with a sentence at 16-specs.typ:127. About 10 lines. Or the functions of the library also ask about `self`, about 6 lines in std/ui/specs.mos.

### 16-17.32 Fixes that are offered as certain break the program, or make the assertion one about another view

`mosaic_prove`. crates/mosaic_prove/src/fix/mod.rs:132 (`helps`, asks only the prover) and :300 ("scroll sideways")

docs/design/language.md:716: "**refuted** with the smallest failing input and a fix that has been proved"; docs/design/proving.md:250: "so a fix is never a guess"

```mosaic
// c/fix_circle.mos
export component Reads {
  Column(height: 100px) {
    if self.height > 50px { Box(height: 120px) }
  }
  spec { assert fits(self) }
}

// c/fix_wraps.mos
export component C {
  property xs: List<int>
  Row { for x in xs { Box(width: 10px, height: 10px) } }
  spec {
    given xs.count <= 3
    assert self.children.count <= 1
  }
}
```

`mosaic prove c/fix_circle.mos; mosaic check c/fix_circle_after.mos; mosaic prove c/fix_wraps.mos; mosaic prove c/fix_wraps_after.mos`.

**Happens.** The fix for c/fix_circle.mos, marked as certain, is `min_height: 100px`. With it, `mosaic check` says `layout.cyclic`: the program no longer compiles (c/fix_circle_after.mos). For c/fix_scroll.mos, one fix is to let the `Row` scroll; with it, `mosaic check` says `view.key` (c/fix_scroll_after.mos). For c/fix_wraps.mos the fix puts the root view into a `Scroll`. Then `self` is the `Scroll`, and `self.children.count <= 1` is proved about something else. `mosaic fix` doesn't apply these. Whoever follows the message, or lets an editor do it, gets the broken program.

**Should.** A fix that is offered as certain compiles, and makes the assertion true about the same views as before.

**Correction.** Check the changed program with all rules of mosaic_check, and offer the fix only if nothing new is reported. Don't wrap the root view if the assertion is about `self` or `self.children`. About 25 lines.

## Normal

### 16-17.2 `t.calls(f)` doesn't see what a service calls

`spec`. crates/mosaic_prove/src/states/judge.rs:102; spec/src/chapters/16-specs.typ:168

16-specs.typ:168, "Facts", `t.calls(f)`: "In this turn, a function of a service is called, such as `payments.charge`"

```mosaic
service log {
  state n: int = 0
  func write() { n += 1 }
}
service shop {
  consume log
  func buy() { log.write() }
}
export component Order {
  consume shop
  consume log
  Column {
    Button("order", on click => shop.buy())
    Text("${log.n}")
  }
  spec { assert forall t in self.transitions { !t.calls(log.write) } }
}
```

`mosaic prove c/calls.mos; mosaic prove c/calls_own.mos; mosaic prove c/calls_later.mos`.

**Happens.** "1 proved", though `shop.buy()` calls `log.write()` in this turn. If the component calls `log.write()` itself (c/calls_own.mos), the same assertion is refuted. In c/calls_later.mos the service waits a second and then calls `log.write()`: 2 proved, also `t.event != "timer"`, and the test in the file shows the change after a second.

**Should.** The sentence reads as "by anybody in this turn". What is meant has to be written there, because people assert it about money and about sending things.

**Correction.** A sentence at 16-specs.typ:168: "Only calls by the code of the component and of the components in it count. What a service calls because of them isn't seen; that a consumed value has changed later is an event `change`."

### 16-17.6 In a terminal, sizes are rounded to cells, and proofs are about the sizes before that

`spec`. spec/src/chapters/16-specs.typ:120 (table of facts)

16-specs.typ:16, "Clauses": "`e` is true in every painted frame of every run that is considered"; 16-specs.typ:120, "Facts", `left` and the others: "Edges of the box from layout"

```mosaic
export component App {
  Column(width: 100px, height: 20px) { Text("${self.width} ${self.height}") }
  spec {
    assert self.width == 100px
    assert self.height == 20px
  }
}
app Demo {
  id = "demo.mosaic.example"
  title = "Demo"
  targets { terminal }
  window Main { App() }
}
```

`mosaic prove c/cells.mos; mosaic run c/cells.mos --target terminal --size 320x160`.

**Happens.** "App: 2 proved". In the terminal, the program shows "104px 16px", because there sizes are rounded to cells.

**Should.** Specs talk about the sizes before that. If they followed the cells, almost no exact size could be asserted for a program that also runs in a terminal.

**Correction.** A sentence after the table at 16-specs.typ:137: "In a terminal, these are the sizes before they are rounded to cells."

### 16-17.7 The prover has limits for numbers, counts, windows and letters, and the chapter says "anything" and "without exceptions"

`spec`. docs/design/proving.md:32-35; spec/src/chapters/16-specs.typ:54-65

16-specs.typ:63, "Meaning of an assertion": "What isn't narrowed by a `given` or a type can be anything."; 16-specs.typ:61: "for each text and font any natural width n ≥ 0"; 16-specs.typ:76: "without exceptions"

```mosaic
export component Numbers {
  property x: float
  property xs: List<int>
  Text("${x == x} ${x < 1.0 || x >= 1.0} ${x < 1e200}")
  spec {
    assert x == x
    assert x < 1.0 || x >= 1.0
    assert x < 1e200
    assert xs.count <= 20000000
    assert self.width <= 16384px
  }
}
export component App {
  state zero = 0.0
  Numbers(x: zero / zero, xs: [])
}
```

`mosaic prove c/numbers.mos; mosaic tree c/numbers.mos:App; mosaic tree c/numbers.mos:Numbers --props '{"x":1e300,"xs":[]}'`.

**Happens.** "Numbers: 5 proved". The program shows "false false false" for NaN and "true true false" for 1e300. In c/letters.mos, `natural_width <= 100px` and `natural_width > 0px` are proved for "OK", though the chapter allows any width for each text and font. docs/design/proving.md:32-35 has these limits, the chapter doesn't.

**Should.** The prover's limits are sensible: a proof about NaN or about a letter that is a mile wide helps nobody. But then the chapter has to say them, because "without exceptions" is what people rely on.

**Correction.** A paragraph in chapter 16 with the limits: no `float` is NaN or infinite, and how large numbers, counts and window sizes are at most, and between which widths a letter is.

### 16-17.13 Every component that opens a modal layer of its own fails `accessible`

`mosaic_prove`. crates/mosaic_prove/src/spec/meaning.rs:253 (`!self.is_behind_modal(id)`) and :257; spec/src/chapters/16-specs.typ:136

16-specs.typ:136, "Facts", `reachable_by_keyboard`: "The focus can get to it with the keys of" chapter 13; 16-specs.typ:139: "The view behind a slot of the component itself is anything that a caller could pass"

```mosaic
export component Page {
  state open = false
  Column {
    Button("open", on click => open = true)
    if open {
      Layer(modal: true, on dismiss => open = false) { Button("close", on click => open = false) }
    }
  }
  spec {
    assert forall x in self.controls { x.reachable_by_keyboard }
    assert accessible(self)
  }
}
```

`mosaic prove c/dialog.mos; mosaic prove c/slot_modal.mos`.

**Happens.** Both refuted: "`Button` can't be reached with the keyboard when `open` is true". So every component that opens a modal layer of its own fails `accessible`. In c/slot_modal.mos, `self.children[0].reachable_by_keyboard` is proved, although a caller can pass a modal layer into the slot, and then Tab doesn't reach the button either.

**Should.** That a view behind an open modal layer can't be reached is meant: the layer goes away again. So it counts as reachable if the keyboard gets to it without the layer. Then both programs get the answer that people expect.

**Correction.** Leave out `!is_behind_modal` in `is_reachable` (about 5 lines), and say at 16-specs.typ:136: "A view behind a modal layer counts as if the layer weren't there."

### 16-17.14 What is animated counts only where it comes to rest, and the chapter says every painted frame

`spec`. spec/src/chapters/16-specs.typ:16 and 22

16-specs.typ:16, "Clauses": "`e` is true in every painted frame of every run that is considered"

```mosaic
component Shows { Box(width: .fill, height: 10px) { Text("${self.width}") } }
component Grows {
  state open = false
  Column {
    Button("a", on click => open = !open)
    Box(width: if open { 200px } else { 100px }, height: 20px, animate: .curve(1s, 0.0, 0.0, 1.0, 1.0, 0s)) { Shows() }
  }
  spec { assert self.children[1].width == 100px || self.children[1].width == 200px }
}
test "in the middle" {
  let clock = TestClock()
  let view = render Grows() with { clock, motion: true }
  view.find(.button, "a").click()
  clock.advance(500ms)
  expect view.text == "a\n100px" || view.text == "a\n200px"
}
```

`mosaic prove c/motion.mos; mosaic test c/motion.mos`.

**Happens.** "1 proved". The test fails: in the middle of the animation the box is 150px wide, in a painted frame. c/motion_if.mos: the same with an `if` on the width.

**Should.** The prover looks at animated values at their end. For people who write specs that is better than counting every step in between. docs/design/proving.md:22 says it ("Assertions are about where things are at rest"). But the chapter says every painted frame.

**Correction.** A sentence in chapter 16: "While something is animated, `given` and `assert` take the value that the animation goes to. What is in between isn't looked at."

### 16-17.16 Two `spec` blocks count each by itself, and the chapter says that they count as one

`spec`. spec/src/chapters/16-specs.typ:10 and 27; crates/mosaic_prove/src/prove/mod.rs:259 (each `spec` by itself)

16-specs.typ:10, "Clauses": "A component can have several; they count as one with all their clauses."; 16-specs.typ:27: "No value satisfies all `given`s of a component together."

```mosaic
export component A {
  property w: px
  Box(width: w, height: 10px)
  spec { given w >= 100px }
  spec { assert self.width >= 100px }
}
export component B {
  property w: px
  Box(width: w, height: 10px)
  spec { given w >= 100px  assert self.width >= 100px }
  spec { given w < 50px  assert self.width < 50px }
}
```

`mosaic prove c/two_specs.mos`.

**Happens.** A is refuted, because the `given` of the first block doesn't count for the second one. B: 2 proved, though both `given`s together can't be met.

**Should.** What the prover does is better: one block for narrow windows and another for wide ones. A test of the comparison of versions wants it too (`each_spec_has_its_own_conditions` in crates/mosaic_prove/tests/weaken.rs:198). The sentence says the opposite.

**Correction.** 16-specs.typ:10: "A component can have several. Each has its own conditions: a `given` counts for the assertions of its own block." And 16-specs.typ:27: "all `given`s of a block".

### 16-17.17 An assertion is refuted because a single letter is broken into two lines

`mosaic_prove`. crates/mosaic_prove/src/replay/tree.rs:49 (`count`)

16-specs.typ:61, "Meaning of an assertion", what an environment is: "for each text and font any natural width n ≥ 0 and any least width l with 0 ≤ l ≤ n"

```mosaic
export component One {
  Column { Text("a") }
  spec { assert self.children[0].height == 24px }
}
```

`mosaic prove c/one_letter.mos`.

**Happens.** Refuted: "when `self.width` is 15px and "a" is 16px wide", and the text is 48px high, so it has two lines. One letter can't be broken into two lines in any font.

**Should.** Proved: a text can only break between two letters, so a letter has one line. c/one_digit.mos is the same for a number of one digit.

**Correction.** At most as many lines as the text has letters (grapheme clusters). About 6 lines, and a sentence with the rule in chapter 16.

### 16-17.18 An assertion is refuted with the state before `mount`, which nobody ever sees

`mosaic_prove`. crates/mosaic_prove/src/states/graph.rs:226 (a class right after the start), :289

16-specs.typ:16, "Clauses": "`e` is true in every painted frame of every run that is considered"; 14-execution.typ:303: "before anything is painted, every instance that shows something has got a size, has been mounted, …"

```mosaic
export component Greeting {
  state name = ""
  mount { name = "you" }
  Text("Hello $name")
  spec { assert name != "" }
}
```

`mosaic prove c/mounted.mos; mosaic tree c/mounted.mos`.

**Happens.** Refuted, with the empty name that the state has before `mount`. The first picture says "Hello you". c/mounted_enum.mos is the same with an enum. In c/first_mount.mos an assertion about all states is unknown, because "the program does something else than expected in step 0".

**Should.** Proved. `mount` runs before the first picture, so nobody ever sees the empty name.

**Correction.** In a component with `mount` or `appear`, the state between the start and that turn isn't one of a painted frame. An `assert` that isn't about `self.states` or `self.transitions` doesn't look at it. About 15 lines.

### 16-17.28 Assertions are refuted with a focus that nobody can bring about

`mosaic_prove`. crates/mosaic_prove/src/prove/search.rs:314 (`one_person`) and crates/mosaic_prove/src/replay/mod.rs:189 (`check_person`): neither asks whether the view can have the focus at all

16-specs.typ:77, "Meaning of an assertion", *refuted*: "Only with an allowed environment and a painted frame in which p is false, and only after running this case"; 13-input.typ:242: "A view can have the focus if it is a control or has `focusable: true`"

```mosaic
// c/focused.mos
export component C {
  Column { Box(width: 10px, height: 10px, when focused { set width = 20px }) }
  spec { assert self.children[0].width <= 10px }
}

// c/covered.mos
export component C {
  Column {
    Button("a", when focused { set width = 200px }, width: 100px, on click => print("a"))
    Layer(modal: true) { Button("b", on click => print("b")) }
  }
  spec { assert self.children[0].width <= 100px }
}
```

`mosaic prove c/focused.mos; mosaic prove c/covered.mos`.

**Happens.** Both are refuted, the first when "the `Box` has the focus", the second when "the `Row` has the focus", which is the button. A `Box` without a handler can't get the focus. In c/covered.mos the button is behind a modal layer that is always there, and nothing can move the focus to it. For the run that shows the case, the prover sets the focus by hand.

**Should.** Both proved: no person can bring about these cases.

**Correction.** A view can have the focus only if it can take it by chapter 13 (`focusable`, a control, a handler for `click` or `key`) and is not behind a modal layer in the same case. About 30 lines.

### 16-17.30 A `given` is met with a tolerance of 1/64px, so assertions are refuted with inputs that it excludes

`mosaic_prove`. crates/mosaic_prove/src/prove/mod.rs:37 (`slack_of_givens`, 1/64px) and :426; crates/mosaic_prove/src/prove/search.rs (`runs` allows the same)

16-specs.typ:63, "Meaning of an assertion": "An environment is allowed if all `given`s are true in it at every moment"; 16-specs.typ:77, *refuted*: "Only with an allowed environment"; 16-specs.typ:27, `spec.contradiction`

```mosaic
// c/narrow.mos
export component C {
  Column(width: 100%) { if self.width < 600px { Text("narrow") } else { Row { Text("wide")  Text("wide") } } }
  spec {
    given self.width < 600px
    assert self.texts.count == 1
  }
}

// c/nine.mos
export component Nine {
  property a: px
  Row { Box(width: a * 9.0, height: 1px) }
  spec {
    given a in 0px..10px
    assert self.children[0].width <= 90px
  }
}

// c/none_left.mos
export component C {
  property w: px
  Row { Box(width: w, height: 10px) }
  spec {
    given w > 5px && w < 5px
    assert self.children.count == 0
  }
}
```

`mosaic prove c/narrow.mos; mosaic prove c/nine.mos; mosaic prove c/none_left.mos; mosaic prove c/three.mos`.

**Happens.** c/narrow.mos is refuted with a width of 600px, which the `given` excludes. c/nine.mos is refuted with `a` = 10.02px. c/none_left.mos, where nothing meets the `given`, is refuted with `w` = 4.98px instead of being a contradiction. c/three.mos: `a * 3.0 <= 30px` and, inside the part of the language where the answer can't be unknown, `v.right <= 64px`, are unknown for "a difference of less than 1/16 px". With a refinement type for the property (c/refined_px.mos), the answer is right.

**Should.** Conditions hold exactly as they are written. They are about inputs, and an input has no rounding from the layout. Then c/narrow.mos and c/nine.mos are proved, and c/none_left.mos is `spec.contradiction`.

**Correction.** No tolerance for `given`s, also when an example is run. About 10 lines. With the correction of 16-17.1, c/three.mos is then decided.

### 16-17.31 32 rounds of a `for` are unknown, and the chapter promises an answer for them

`mosaic_prove`. crates/mosaic_prove/src/prove/mod.rs:64 (`steps: 2_000_000`)

16-specs.typ:86-91, "Meaning of an assertion": "So there is a part of the language where the answer can't be unknown", with "no `for`, or only one over a range or list with a constant length of at most 32"

```mosaic
export component Bars {
  property n: int
  Row(width: 2000px) { for i in 0..<32 { if n >= i { Box(width: 10px, height: 1px) } } }
  spec { assert forall a, b in self.children where b.index == a.index + 1 { a.right <= b.left } }
}
```

`mosaic prove c/bars.mos; mosaic prove c/bars28.mos`.

**Happens.** Unknown: "it takes too long to decide", after 0.6 s. With 28 and 29 rounds it is proved (c/bars29.mos), with 30, 31 and 32 not (c/bars30.mos). Asked through the crate with 4,000,000 steps in place of 2,000,000, it is proved, and with 3,000,000 not. 32 `bool`s as conditions of 32 `if`s (c/bools32.mos) need between 16 and 32 million steps, which take 0.6 s.

**Should.** Proved, as the chapter promises for this part.

**Correction.** In the part that the chapter describes, take up to 40,000,000 steps. About 5 lines. Or say 24 instead of 32 at 16-specs.typ:91.

### 16-17.33 `verify exhaustive` is unknown for kernels with few inputs that make texts or use `print`

`mosaic_prove`. crates/mosaic_prove/src/kernel/trace/expr.rs:110 and :519, crates/mosaic_prove/src/kernel/trace/intrinsic.rs:52 and :457

17-kernels.typ:178, "Verification": "An implementation accepts `verify exhaustive` for every kernel with at most 2³² inputs."

```mosaic
export kernel digits(a: uint8, b: uint8, c: bool) -> int {
  reference { return "$a$b".count }
  impl portable = "$a".count + "$b".count
  verify exhaustive
}
export kernel quiet_one(a: uint8) -> uint8 {
  reference { return a }
  impl portable { print("portable ran"); return a }
  verify exhaustive
}
```

`mosaic prove c/digits.mos; mosaic prove c/digits_sampled.mos`.

**Happens.** Both are unknown, `digits` with 131,072 inputs: "a text that depends on the input isn't modelled". `quiet_one` prints a text that doesn't depend on anything, and is told "`print` with values that depend on the input isn't modelled". With `verify sampled(1000)`, `digits` is tested by running it.

**Should.** Accepted. With so few inputs, the reference and the `impl` can be run for each one, as `sampled` does.

**Correction.** If the prover's model lacks something and there are at most, say, 2^20 inputs, run both for every input. `print` with a constant isn't in the way: compare only what comes out. About 40 lines. Until then, say at 17-kernels.typ:178 what is excepted.

### 16-17.36 Every assertion in a `draw` or a `layout` is unknown

`mosaic_prove`. crates/mosaic_prove/src/scene/mod.rs:205 (for a `draw` or `layout`, `not_looked_into`)

16-specs.typ:10, "Clauses": "`spec { … }` is a member of a component, a `layout` or a `draw`."; 16-specs.typ:24: "In a `layout` or `draw` the parameters take the place of properties"

```mosaic
export draw Ring(part: float) {
  func paint(canvas: Canvas, size: Size) {
    canvas.fill_rect(Rect(x: 0px, y: 0px, width: size.width * part, height: size.height), color.accent)
  }
  spec {
    given part >= 0.0 && part <= 1.0
    assert part <= 1.0
  }
}
export layout Pile(gap: px) {
  func arrange(children: Children, limits: Limits) -> Size {
    return Size(0px, 0px)
  }
  spec {
    given gap >= 0px
    assert gap > -1px
  }
}
```

`mosaic prove c/ring.mos`.

**Happens.** Both are unknown: "the prover doesn't follow a component that doesn't consist of views". Every assertion in a `draw` or a `layout` gets this answer, also one that is only about properties.

**Should.** An assertion that is only about properties is decided like in a component.

**Correction.** For a `draw` or `layout`, decide the assertions about properties and the window. Only facts about its views and its size are unknown. About 15 lines.

### 16-17.37 In a `spec`, a property named `children` or `width` takes the place of the fact

`mosaic_check`. crates/mosaic_check/src/body/members.rs:189-198 and crates/mosaic_check/src/body/spec/mod.rs:212 (`fact_of_self`, asked only after the members of the component)

16-specs.typ:20, "Clauses": "In them, `self` is the component: a view with the facts of" the section "Facts"; 08-components.typ:25: "`self.name` always means the member."

```mosaic
// c/slot_name.mos
export component Card {
  property children: View
  Column(pad: 10px) { children }
  spec { assert forall v in self.children { v.left >= 10px } }
}

// c/width_name.mos
export component Card {
  property width: px
  Row(width: 100%) { Box(width: 600px, height: 10px) }
  spec {
    given self.width >= 600px
    assert fits(self)
  }
}
```

`mosaic prove c/slot_name.mos; mosaic prove c/width_name.mos`.

**Happens.** c/slot_name.mos: `type.not_iterable`, "this is a `View`", because `self.children` is the property. c/width_name.mos: refuted, "when `self.width` is 320px and `width` is 600px": the condition was read as one about the property. A `children` property is the usual name of a slot, and many components of the library have a property named like a fact.

**Should.** In a `spec`, `self.name` is the fact if there is one with this name. The property is written `name`. So `self.children` in a spec means the same in each component.

**Correction.** In `given` and `assert`, look for the fact first. About 10 lines. Sentences at 08-components.typ:25 and 16-specs.typ:20: "In a `spec`, a fact comes before a member with the same name."

### 16-17.41 The message says that `o` isn't `none`, and it is

`mosaic_prove`. crates/mosaic_prove/src/prove/example.rs:528 (an optional with any case is shown as `some`), crates/mosaic_prove/src/check/words.rs:398

16-specs.typ:97, "Meaning of an assertion", which case is shown: "it should be small, and it must be true"; 16-specs.typ:77: "The message shows it: the properties, …"

```mosaic
export component NoneBreaks {
  property o: px?
  Row(width: 100%) { if let x = o { Box(width: 10px, height: 1px) } }
  spec {
    assert self.children.count == 1
    assert o != none
  }
}
```

`mosaic prove c/none.mos`.

**Happens.** "`self.children.count == 1` is false when `o` isn't `none`", with 0 children, and "`o != none` is true when `o` isn't `none`" for an assertion that is refuted. In this case `o` is `none`. The JSON has `.some` as its value.

**Should.** "when `o` is `none`".

**Correction.** Show `none` when the case is the empty one. About 6 lines, and a test with an optional that is `none`.

### 16-17.42 Messages leave out the inputs that decide the answer if they are 0, empty or a size

`mosaic_prove`. crates/mosaic_prove/src/prove/example.rs:458 (`is_special`: 0 isn't named) and :338 (only 8 of the plain ones are tried), crates/mosaic_prove/src/check/words.rs:398-402 (sizes are left out)

16-specs.typ:77, "Meaning of an assertion", *refuted*: "The message shows it: the properties, the sizes, the events in order, and the views for which p is false"

```mosaic
// c/left_out.mos
export component Left {
  property p: px
  property q: px
  property xs: List<int>
  Row {
    Text("a")
    if window.height == 77px { Text("b") }
  }
  spec {
    assert p + q >= 10px
    assert exists i in 0..3 { xs[i] == xs[i] }
    assert self.texts.count == 1
  }
}

// c/zeros.mos
export component C {
  property a: int
  property b: int
  Column { if a * b == 0 && a >= 0 { Text("a") } }
  spec { assert self.texts.count == 0 }
}
```

`mosaic prove c/left_out.mos; mosaic prove c/zeros.mos; mosaic prove c/wide_only.mos`.

**Happens.** c/left_out.mos: "`p + q >= 10px` is false when `self.width` is 320px": `p` and `q` are 0 and aren't named, and the width has nothing to do with it. The last assertion depends on a window height of 77px, and the message has no reason at all. c/zeros.mos: "is false", without `a` and `b`, also in the JSON. c/wide_only.mos: "when `n` is 4", but it is only false above a width of 700px, and that isn't said.

**Should.** Every input that decides the answer is named, also if it is 0, `false` or empty, and also sizes. An input that has nothing to do with it isn't.

**Correction.** Name an input if the assertion holds with another value for it, whatever the value is. Name a size under the same rule. About 25 lines.

### 16-17.46 Of nine controls of the library that are made too small, `check` reports only `Button` and `Link`, and it is the same without a focus ring

`mosaic_check`. crates/mosaic_check/src/problems/targets.rs:232 (`is_control`: only a view or a component as the root; `Checkbox`, `Switch` and `MenuButton` have an `if` there, `ListRow` a function)

16-specs.typ:252, 255 and 257, "Always checked", `access.small_target`, `access.in_picture` and `access.focus_ring`, which speak of "a control of the library" and of "something that can be pressed or changed"

```mosaic
// c/small_checkbox.mos
export component Tiny {
  state on = false
  Column {
    Checkbox(value: bind on, label: "b", height: 10px)
    Switch(value: bind on, label: "c", height: 10px)
    MenuButton("m", height: 16px) { MenuItem("n", on click => print("n")) }
  }
}

// c/pictures.mos
export component Pictures {
  state on = false
  Box(role: .image, label: "x") { Checkbox(label: "a", value: on, on change(to) => on = to) }
}
export component Pressed {
  Box(role: .image, label: "x") { Button("a", on click => print("a")) }
}
export component Other {
  Button("a", on click => print("a"))
}
export component Through {
  Box(role: .image, label: "x") { Other() }
}
```

`mosaic check c/small_checkbox.mos; mosaic tree c/small_checkbox.mos; mosaic check c/rings.mos; mosaic check c/pictures.mos`.

**Happens.** "no problems" for c/small_checkbox.mos. The tree says for each of the three that it is "too small to hit". In c/small_controls.mos, of nine controls of the library that are made too small, only `Button` and `Link` are reported. In c/rings.mos, of six controls whose focus ring is taken away, only `Button` and `Link`. In c/pictures.mos the `Checkbox` in a picture isn't reported, and a `Button` in one is.

**Should.** All controls of the library, as the chapter says.

**Correction.** Go through `if`, `match` and functions at the root, and take it as a control if each way leads to one. About 15 lines. Then test every control of the library in one test.

### 16-17.49 `focus_ring: .clear` on a `Column` gives a warning about what is inside, which keeps its ring

`mosaic_check`. crates/mosaic_check/src/problems/rings.rs:36 (uses `inherited`, crates/mosaic_check/src/problems/mod.rs:145)

16-specs.typ:257, "Always checked", `access.focus_ring`; 13-input.typ:279, `.clear`: "It counts for the view itself only: what is inside inherits the ring that the view would have without it."

```mosaic
export component Around {
  Column(focus_ring: .clear) {
    Box(width: 40px, height: 40px, label: "a", on click => print("a"))
  }
}
```

`mosaic check c/ring_around.mos; mosaic tree c/ring_around.mos`.

**Happens.** The warning "nothing shows that this has the keyboard focus", with "this takes the ring from everything inside". That isn't so: the box keeps its ring, as chapter 13 says.

**Should.** No warning.

**Correction.** For `.clear` and other colors that can't be seen, look only at the view itself. About 6 lines, and a case for each in crates/mosaic_check/tests/cases/components.txt.

### 16-17.51 A kernel that comes back to itself as a value or through `<` passes the check and stops the program

`mosaic_check`. crates/mosaic_check/src/kernels.rs:366 (`kernels_in_themselves`), crates/mosaic_check/src/effects.rs:524 (`each_call`, only direct calls)

17-kernels.typ:78, `kernel.itself`: "The `reference` or an `impl` of a kernel calls the kernel, directly or through other functions."

```mosaic
// c/itself.mos
func apply(f: (int) -> int, a: int) -> int = f(a)
export kernel round_and_round(a: int) -> int {
  reference { return apply(round_and_round, a) }
}
export component App { Text("${round_and_round(1)}") }

// c/itself3.mos
struct P { x: int }
extend P: Comparable {
  func compare(other: P) -> Order = if less(self, other) { .less } else { .greater }
}
kernel less(a: P, b: P) -> bool {
  reference { return a < b }
}
export component App { Text("${less(P(x: 1), P(x: 2))}") }
```

`mosaic check c/itself.mos; mosaic tree c/itself.mos; mosaic check c/itself3.mos; mosaic tree c/itself3.mos`.

**Happens.** `check`: no problems. Both programs stop with `program.too_deep`. The kernel comes back to itself as a value, or through `<` of a type that calls it. A direct call is refused (c/itself4.mos).

**Should.** `kernel.itself` in both cases.

**Correction.** Count a kernel or function that is passed as a value as called, and the functions of operators and traits too. About 10 lines. In the rule: "calls the kernel or uses it as a value".

### 16-17.52 Versions that promise less aren't noticed: a narrower type, another token, a method of a trait, a second kernel of the same name

`mosaic_prove`. crates/mosaic_prove/src/weaken/mod.rs:290-297 (`kernels`, finds them by their name alone), crates/mosaic_prove/src/weaken/reader.rs:172 (`type_condition`, only a property whose own type is refined), :257-269 (names of the environment and of properties without a difference), :289 (tokens by name), :350 (calls of traits), :598 (`combined`, computes exactly)

16-specs.typ:293, "Weakening", `spec.weakened`: "The spec of the new version isn't at least as strong as the old one, and nobody has approved this."; 16-specs.typ:303: "each from its own version"; 16-specs.typ:331: "The conditions of the refinement types of properties are in G and G′."

```mosaic
// c/versions/old/small.mos
export type Positive = int where self > 0
export component Sums {
  property x: int
  Text("$x")
  spec { assert x < 5 || x + 1 > 0 }
}

// c/versions/new/small.mos
export type Positive = int where self > 0
export component Sums {
  property x: uint8
  Text("$x")
  spec { assert x < 5 || x + 1 > 0 }
}

// c/versions/two_old/src/other.mos
export kernel fade(a: uint8) -> uint8 {
  reference { return a }
  impl portable = a
  verify exhaustive
}

// c/versions/two_new/src/other.mos
export kernel fade(a: uint8) -> uint8 {
  reference { return a }
  impl portable = a
  verify sampled(10)
}
```

No command does this yet, because `mosaic approve` is planned. It was asked with a few lines of Rust: `mosaic_prove::weaken::weakened(&old, &new)` with the two checked programs.

**Happens.** "nothing is weaker" for each of these, although the new version promises less, or promises it for fewer inputs:

- `int` becomes `uint8` (small.mos), and `List<int>` becomes `List<Positive>` (list.mos). A property that gets the type `Positive` itself is noticed (plain.mos).
- A method of a trait promises less (trait.mos).
- The theme's `space.md` goes from 20px to 2px (token.mos). A constant is noticed (const.mos).
- A new property `dark` takes the place of the theme's `dark` (dark.mos).
- In a package with two modules, the kernel `other.fade` is checked with 10 samples instead of all inputs (two_old and two_new). It is mixed up with `main.fade`. With another name it is noticed.
- `x + 0.4 + 0.3 <= 0.9` becomes `x <= 0.2` (moved.mos). For 0.2 the first is false and the second true (c/versions/moved.mos shows "false true").

When a component is gone, that is noticed, but the message points at std/core/collections.mos:1:1. The files are in c/versions/old and c/versions/new.

**Should.** `spec.weakened` for the first five. docs/design/proving.md:278 says that statements are compared "and not what follows from them for the program at hand", but in these the statement itself means something else in the new version. The last one is rounding, and a sentence is enough.

**Correction.** Find kernels by module and name (4 lines). Take the limits of smaller integers, and of types inside lists, structs and optionals, into the conditions (15). Look into the methods of traits (10). Replace tokens by their values in each version, or say in the chapter that they don't count (10). Look for the component's own names before names from the environment (5). Point at the new file where a component is gone (3). Say in the chapter that the comparison treats numbers as exact.

### 16-17.60 `reaches(.two(y: false, x: true))` is refuted and `reaches(.two(x: true, y: false))` proved: the names of the parts don't count

`mosaic_check`. crates/mosaic_check/src/body/spec/states.rs:127 (`pattern_of` goes through the arguments in order and ignores their names)

16-specs.typ:157, "Facts", `s.reaches(P)`: "a continuation, with the properties as they are, in which `s is P` is true after some turn or already"

```mosaic
// c/case_order.mos
enum Step { case open  case two(x: bool, y: bool) }
export component C {
  state s: Step = .open
  Button("a", on click => s = .two(x: true, y: false))
  spec {
    assert forall t in self.states { t.reaches(.two(x: true, y: false)) }
    assert forall t in self.states { t.reaches(.two(y: false, x: true)) }
  }
}

// c/case_names.mos
enum Step { case open  case two(x: int, y: int) }
export component C {
  state s: Step = .open
  Button("a", on click => s = .two(1, 2))
  spec { assert forall t in self.states { t.reaches(.two(foo: 1, bar: 2)) } }
}
```

`mosaic prove c/case_order.mos; mosaic check c/case_names.mos`.

**Happens.** The first is proved, and the second is refuted, "for `t` = {s: .open}", though both name the same value: in a call, `.two(y: false, x: true)` and `.two(x: true, y: false)` are equal. In `reaches`, the parts are taken in the order in which they are written, whatever their names are. Names that don't exist, `.two(foo: 1, bar: 2)`, are accepted without a word (c/case_names.mos).

**Should.** Both proved. For `foo` and `bar` the error that a call with a wrong name gets.

**Correction.** Use the same matching of arguments as for calls. About 8 lines.

### 16-17.61 `k.over([[1], none])` is refused, and the same list as a property is accepted

`mosaic_check`. crates/mosaic_check/src/body/kernel.rs:338 (`could_be`: `none` in a list doesn't count as a list of optionals)

17-kernels.typ:53, "Many values at once": "For a parameter of type T, the argument is checked against `List<T>`. If it doesn't fit, it is checked against T, and is one value that is used for all."

```mosaic
// c/over_none.mos
kernel k(xs: List<int>?) -> int { reference = if let x = xs { x.count } else { -1 } }
export component App { Text("${k.over([[1], none]).count}") }

// c/over_none2.mos
kernel k(xs: List<int>?) -> int { reference = if let x = xs { x.count } else { -1 } }
export component App {
  property all: List<List<int>?>
  Text("${k.over(all).count}")
}
```

`mosaic check c/over_none.mos; mosaic check c/over_none2.mos`.

**Happens.** "`over` runs `k` for every item of a list, and none is given", and then two type errors as if the parameter were a list of numbers. The same value as a property is accepted (c/over_none2.mos).

**Should.** Accepted: a list whose items are a list or `none`.

**Correction.** `none` fits an optional, and an optional item is looked at below its `?`. About 5 lines.

### 16-17.62 The certain fix "remove the commas" leaves a file that still can't be read

`mosaic_syntax`. crates/mosaic_syntax/src/parser/foreign/mod.rs:260 (`odd_comma`, always `Certain`)

03-grammar.typ:395, what follows `forall`; chapter 17, `impl` and `verify`

```mosaic
// c/comma_forall.mos
export component C {
  Column { Text("a")  Text("b") }
  spec {
    assert forall a in self.children, b in self.texts { a.width >= b.width }
  }
}

// c/comma_verify.mos
export kernel k(a: uint8) -> uint8 {
  reference = a
  impl simd = a
  verify solver, exhaustive
}
```

`mosaic check c/comma_forall.mos; mosaic check c/comma_impl.mos; mosaic check c/comma_verify.mos`.

**Happens.** "declarations are separated by line breaks, not commas", with the certain fix "remove the commas". `mosaic fix` applies it, and the file can't be read afterwards either: `forall a in self.children b in self.texts`, `impl avx2 sse4 = a`, `verify solver exhaustive`.

**Should.** No certain fix here. Better: for `forall`, propose `forall a in self.children { forall b in self.texts { … } }`; for `impl` and `verify`, say that there is one for each line.

**Correction.** Offer the fix only if what follows the comma starts a declaration on its own. About 5 lines. Proposals for these three cases, about 15 lines.

## Small

### 16-17.12 A view with `hidden` has the `role` and the `label` that it would have without it

`mosaic_prove`. crates/mosaic_prove/src/spec/meaning.rs:37 (`roles`)

16-specs.typ:129, "Facts", `role` and `label`: "What assistive technology is told; `""` without a label"

```mosaic
export component Decor {
  Column { Text("x", hidden: true); Button("in", hidden: true, on click => print("in")) }
  spec {
    assert self.children[0].role == .text
    assert self.children[1].role == .button && self.children[1].label == "in"
  }
}
test "what assistive technology is told" {
  let view = render Decor()
  expect view.has(.button, "in")
}
```

`mosaic prove c/decor.mos; mosaic test c/decor.mos`.

**Happens.** 2 proved. The test fails, because nodes with `hidden` aren't in the accessibility tree (19-tests.typ:184). Assistive technology is told nothing about these views.

**Should.** For a view that is left out of the accessibility tree, `role` is `none` and `label` is `""`.

**Correction.** In `roles`, a view that is `hidden`, or in something `hidden`, has no role, and `label_of` gives `""` for it. About 5 lines.

### 16-17.19 An empty `label` counts as no name for the prover, and the program takes the texts inside

`mosaic_prove`. crates/mosaic_prove/src/spec/meaning.rs:126 (`label_of`, returns the argument if it is given)

16-specs.typ:129, "Facts", `label`: "What assistive technology is told; `""` without a label"

```mosaic
// c/no_label.mos
export component NoLabel {
  Column { Column(label: "", on click => print("a")) { Text("words") } }
  spec { assert forall x in self.controls { x.label != "" } }
}

// c/label.mos
export component NoLabel {
  Column { Column(label: "", on click => print("a")) { Text("words") } }
}
test "what a button without a name is called" {
  let view = render NoLabel()
  expect view.has(.button, "words")
}
```

`mosaic prove c/no_label.mos; mosaic tree c/no_label.mos; mosaic test c/label.mos`.

**Happens.** Refuted: "`Column` has no label". The tree and the test call this button "words": an empty `label` counts as none, and the texts inside give the name.

**Should.** The same answer as the program: `x.label` is `"words"`. For people, a button without a name is no use, so the runtime is right.

**Correction.** Take the argument only if it isn't empty. About 3 lines. Also in 19-tests.typ, where the label is defined: "the argument `label`, if it isn't empty".

### 16-17.22 An unknown `Set<bool>` can have three items, or the same one twice

`mosaic_prove`. crates/mosaic_prove/src/exec/unknown.rs:305 (an unknown set is an unknown list)

16-specs.typ:77, "Meaning of an assertion", *refuted*: "Only with an allowed environment"; 16-specs.typ:63: "all values are of their types"; 04-types.typ:364: "A `Set<T>` is a finite sequence of values without two of the same key."

```mosaic
export component C {
  property s: Set<bool>
  Column { Text("a") }
  spec {
    assert s.count <= 2
    assert s.count != 2 || s.to_list()[0] != s.to_list()[1]
  }
}
```

`mosaic prove c/sets_of_bool.mos`.

**Happens.** Both refuted, the first "when `s` has 3 items", the second with a set whose two items are both `false`. No `Set<bool>` is like that.

**Should.** Both proved. A set has each item once, and at most as many items as its type has values.

**Correction.** For a set: items at different places are different, and the count is at most the number of values of the type, if that is finite. About 10 lines.

### 16-17.34 Eleven optional parameters are "too many inputs", and there are only 177,147

`mosaic_prove`. crates/mosaic_prove/src/kernel/domain.rs:49 (`SHAPES` = 1024: each optional doubles the number of shapes)

17-kernels.typ:178, "Verification": "An implementation accepts `verify exhaustive` for every kernel with at most 2³² inputs."; 17-kernels.typ:171: a `T?` has "one more than `T`"

```mosaic
export kernel eleven(a: bool?, b: bool?, c: bool?, d: bool?, e: bool?, f: bool?, g: bool?, h: bool?, i: bool?, j: bool?, k: bool?) -> bool {
  reference { return a ?? false }
  impl portable = a ?? false
  verify exhaustive
}
```

`mosaic prove c/eleven.mos; mosaic prove c/ten.mos`.

**Happens.** "there are too many inputs to try them all", for 3^11 = 177,147 inputs. With ten parameters (c/ten.mos) it is proved.

**Should.** Proved. 2^32 inputs are allowed, and these are far fewer.

**Correction.** Limit the inputs and not the shapes, or make a shape for each optional part only when it is needed. About 15 lines.

### 16-17.35 What `--strict` will ask forgets the component's own `given`s

`mosaic_prove`. crates/mosaic_prove/src/check/mod.rs:299 (`fits`, `let givens = &[]`)

16-specs.typ:263, "Always checked": "`mosaic check --strict` adds `given self.width in 320px..7680px` and `assert fits(self)` to each component that has no `given` for its width."

```mosaic
// c/strict.mos
export component NeverWide {
  property wide: bool
  Row { Box(width: if wide { 500px } else { 10px }, height: 10px) }
  spec { given !wide }
}

// c/strict_cut.mos
export component Cut {
  Column { Text("some words in a line", max_lines: 1, overflow: .clip) }
}
```

No command does this yet, because `mosaic check --strict` is planned. It was asked with a few lines of Rust: `Checker::new(&prover, sources, Options { strict: true, fixes: false, overflow: false })` of `mosaic_prove::check`, and `component(id)` of that.

**Happens.** c/strict.mos is refuted, with `wide` true: "it is 500px wide and ends at 500px". The component says `given !wide`, and that is forgotten. And for a text that is cut, the message says "`Cut` is false for `Text`" (c/strict_cut.mos), where `Cut` is the component.

**Should.** "Adds": the `given`s of the component count too. Then `fits(self)` holds. The message says that the text is cut.

**Correction.** Pass the `given`s of the component's specs. If there are several blocks, prove it under each of them. About 6 lines.

### 16-17.38 The chapter doesn't say what happens to the spec of a generic component that nothing uses

`spec`. spec/src/chapters/16-specs.typ:5

16-specs.typ:5: "An implementation must prove it or find a case in which it is false."

```mosaic
export component Pair<T: Describable> {
  property a: T
  property b: T
  Row { Text("$a"); Text("$b") }
  spec { assert self.texts.count == 3 }
}
```

`mosaic prove c/generic.mos`.

**Happens.** "1 not looked at, because nothing uses it", with exit 0. The assertion is false.

**Should.** The answer is fine: a generic component is proved for each type that it is used with. But the introduction allows only three answers, and the chapter doesn't say what happens here.

**Correction.** A sentence: "A generic component is proved for each use of it in the program. Without any, its specs aren't looked at, and the implementation says so."

### 16-17.39 The advice for an unknown answer about a state is a `given`, which is refused

`mosaic_prove`. crates/mosaic_prove/src/check/words.rs:582

16-specs.typ:78, "Meaning of an assertion", *unknown*: "The message names the expression that couldn't be decided, and what could be written to help"

```mosaic
export component Hovers {
  state a = 0
  Box(width: 40px, height: 40px, label: "x", on hover(h) => a = 1)
  spec { assert a == 0 }
}
```

`mosaic prove c/hovers.mos`.

**Happens.** "it doesn't when `a` is -1, and no way to get there was found", with the advice "if this can't happen, say so with a `given`". `a` is a state. A `given` about a state is refused, so the advice leads to an error. And -1 is no value that the component ever gets.

**Should.** For a state, the advice is to assert what the state can be.

**Correction.** If the input is a state of the component, write "assert first which values it can have, for example `a >= 0`". About 4 lines.

### 16-17.40 The steps of an example aren't in the words that `mosaic try` understands

`mosaic_prove`. crates/mosaic_prove/src/states/stage.rs:667 and :672

16-specs.typ:77, "Meaning of an assertion", *refuted*: "The message shows it: the properties, the sizes, the events in order, and the views for which p is false"

```mosaic
export component Twice {
  state n = 0
  Column {
    Box(width: 40px, height: 40px, label: "x", role: .group, on double_click => n = 1)
    Box(width: 40px, height: 40px, label: "y", role: .group, on context_menu => n = 2)
  }
  spec {
    assert n != 1
    assert n != 2
  }
}
```

`mosaic prove c/twice.mos; mosaic try c/twice.mos 'double_click group "x"'`.

**Happens.** "it gets there like this: double-click group "x"" and "right-click group "y"". The first is `double_click group "x"` in `mosaic try`. For the second, `mosaic try` has no action at all.

**Should.** The steps can be given to `mosaic try` as they stand, so that people can see them happen.

**Correction.** Write the steps with the words of `mosaic try`. Give `mosaic try` an action for the context menu, or say in the message that it has none. About 5 lines, and the action.

### 16-17.43 The turns of `mount` and `appear` have no name in messages, and the chapter doesn't name them

`mosaic_prove`. crates/mosaic_prove/src/states/judge.rs:90 (the names "mount" and "appear"); spec/src/chapters/16-specs.typ:167

16-specs.typ:167, "Facts", `t.event`: "The name of the event that caused the turn, such as `click`, or `timer`, `result` or `change` for a timer, an operation that finished, and a changed property"

```mosaic
export component Appears {
  state a = 0
  Text("$a", on appear => a = 1)
  spec {
    assert forall t in self.transitions { t.event == "appear" }
    assert forall t in self.transitions { t.event != "appear" }
  }
}
```

`mosaic prove c/appears.mos; mosaic prove c/first_mount.mos`.

**Happens.** Both refuted, "for `t` =  from {a: 0} to {a: 1}": there are two spaces where the event should be, and in the JSON the name is empty. Inside, the event is "appear", and in c/first_mount.mos "mount". The table in the chapter has neither name.

**Should.** "for `t` = appear from {a: 0} to {a: 1}". The chapter names all events that `t.event` can give.

**Correction.** Write the event's name in the message and in the JSON, about 3 lines. Add "`mount` or `appear`" at 16-specs.typ:167.

### 16-17.44 A layer is counted among the views that need room in a `Column`

`mosaic_prove`. crates/mosaic_prove/src/check/words.rs:516

16-specs.typ:97, "Meaning of an assertion", which case is shown: "it should be small, and it must be true"

```mosaic
export component Opened {
  state open = true
  Column(width: 100px, height: 100px) {
    Text("a")
    if open { Layer(on dismiss => open = false) { Box(width: 200px, height: 200px) } }
  }
  spec {
    given window.width >= 300px
    given window.height >= 300px
    assert forall v in self.descendants { v.inside(self) }
  }
}
```

`mosaic prove c/opened.mos`.

**Happens.** The box in the layer sticks out of the column, which is right. But the note says: "the views in the `Column` are 24px and 200px high with 276px between them, and there is room for 100px". The layer isn't in the column, and the 276px are only the distance to where the layer is.

**Should.** A layer isn't counted among the views that need room in a `Column`.

**Correction.** Leave layers out of the list of siblings in this note. About 3 lines.

### 16-17.47 `mosaic tree` doesn't find a line without length or a control in a picture

`mosaic_scene`. crates/mosaic_scene/src/dump/problems.rs:28 (the kinds that are looked for)

16-specs.typ:261, "Always checked": "The last six are reported where the code decides it for every size of the window and every theme. What depends on more is found when a window is painted."

```mosaic
export component Line {
  Column { Text("a")  Divider(align_self: .center)  Text("b") }
}
export component Aligned {
  Column(align: .center) { Text("a")  Divider()  Text("b") }
}
```

`mosaic check c/dividers.mos; mosaic tree c/dividers.mos:Line; mosaic tree c/pictures.mos:Pictures`.

**Happens.** The `Divider` in `Line` is `195,24 0x1`, so nobody can see it. `check` reports only the one in `Aligned`, and the tree says "problems: none". For the checkbox in a picture (c/pictures.mos), both say nothing.

**Should.** The second sentence of the rule: when a window is painted, `mosaic tree` finds the ones that `check` didn't.

**Correction.** Add a line without length and a control in a picture to the problems that the tree finds. About 40 lines. Or take the second sentence out at 16-specs.typ:261.

### 16-17.48 A view that is too small in each case of an `if` gets no warning, and the tree says the size before `scale`

`mosaic_check`. crates/mosaic_check/src/problems/targets.rs:91 (`small_view`, only a constant size), crates/mosaic_check/src/problems/around.rs:218 (`is_pressed_around`); crates/mosaic_scene/src/dump/problems.rs:355-362

16-specs.typ:253, "Always checked", `access.small_view`: "A view with a handler for `click` always has a size that isn't enough for a control of the library either. Nothing makes it larger, sticks out of it, or takes the click around it."

```mosaic
export component Views {
  property b: bool
  Column {
    Box(width: if b { 10px } else { 12px }, height: 40px, label: "a", on click => print("a"))
    Box(width: 40px, height: 40px, scale: 0.5, label: "b", on click => print("b"))
    Box(width: 10px, height: 40px, label: "c", on click => print("c"))
  }
}
```

`mosaic check c/small_view.mos; mosaic tree c/small_view.mos; mosaic check c/small_inside.mos`.

**Happens.** `check` reports only the last one. The first is 10px or 12px wide, always too small. The tree finds all three, but for the second it says "is 40x40px, too small to hit", which is the size before `scale`. In c/small_inside.mos an inner box of 10x10 is reported, though a larger clickable box is around it; the code only asks for `pointer_down` around it.

**Should.** Reported if every possible size is too small. The tree shows the size that is painted.

**Correction.** Look at the size in each case of an `if` or `match`, about 6 lines. Show the scaled size in the tree, about 2 lines. Say at 16-specs.typ:253 what "takes the click around it" is: a handler for `pointer_down` around it.

### 16-17.50 The warning about contrast is silent as soon as there is a second child or an `if`

`mosaic_check`. crates/mosaic_check/src/problems/contrast.rs:116 (`behind`), :157 (18.66px, or 24px with a weight below 700)

16-specs.typ:258, "Always checked", `access.contrast`: "A `Text` always has a contrast below 3 to the opaque `background` that is directly behind it, or below 4.5 if its font is written out and small"

```mosaic
export component One {
  Column(background: raw #ffffff) { Text("a", color: raw #bbbbbb) }
}
export component Two {
  Column(background: raw #ffffff) { Text("a", color: raw #bbbbbb)  Text("b", color: raw #000000) }
}
export component Either {
  property on: bool
  Column(background: raw #ffffff) { Text("a", color: if on { raw #eeeeee } else { raw #dddddd }) }
}
```

`mosaic check c/contrasts.mos; mosaic tree c/contrasts.mos:Two`.

**Happens.** Only `One` is reported. In `Two`, where there is a second text, and in `Either`, where both colors are too pale, `check` says nothing. The tree says 1.91:1 for `Two`. Most columns have more than one child, so the warning hardly ever comes.

**Should.** The same warning in all three.

**Correction.** A sibling only matters if it can lie over the text. Look at each case of an `if`. About 10 lines. Say at 16-specs.typ:258 that "small" is below 18.66px, or below 24px and lighter than 700.

### 16-17.54 `handles` also asks what is around the view, and the chapter speaks of the view only

`spec`. spec/src/chapters/16-specs.typ:135

16-specs.typ:135, "Facts", `handles(e)`: "It listens to the event with the name `e`, as in `handles(click)`, and isn't disabled"

```mosaic
export component C {
  property off: bool
  Column(disabled: off) { Button("a", on click => print("a")) }
  spec {
    given off
    assert forall v in self.controls { !v.handles(click) }
  }
}
```

`mosaic prove c/handles_around.mos`.

**Happens.** Proved: that the column around the button is disabled counts, too. That is right for people, because `disabled` holds for everything inside. The sentence only speaks of the view itself. (10-style.typ:243 has the rule: "`disabled` is true for a view if it is true for the view or for one around it.")

**Should.** The chapter says it.

**Correction.** 16-specs.typ:135: "… and neither it nor anything around it is disabled".

### 16-17.55 The message says that the component decides the state of a service

`mosaic_check`. crates/mosaic_check/src/comps/specs.rs:210; spec/src/chapters/16-specs.typ:20

16-specs.typ:20 and 23, "Clauses": "They can't use `print`, services, or anything that waits." and "`assert` can use everything that code in the component can read"

```mosaic
service counter {
  state n = 0
  func up() { n += 1 }
}
export component C {
  consume counter
  Button("a", on click => counter.up())
  spec {
    given counter.n >= 0
    assert counter.n >= 0
  }
}
```

`mosaic check c/services.mos; mosaic prove c/services2.mos`.

**Happens.** "`counter.n` is a state, which `C` decides itself". That isn't true: a service decides it, and any component can change it. In an `assert`, reading the state of a service works (c/services2.mos), and the first sentence reads as if it didn't.

**Should.** A message that is true. The chapter says that an `assert` may read what a service has, and may not call it.

**Correction.** For a consumed value: "`counter.n` is decided by the service `counter`; what comes from outside can only be asserted". About 4 lines. At 16-specs.typ:20: "They can read the state of services, but not call them".

### 16-17.56 Budgets that nothing can meet are accepted, and `min_width` doesn't count for `access.small_target`

`mosaic_check`. crates/mosaic_check/src/body/spec/budget.rs:55 (`budget`); crates/mosaic_check/src/problems/targets.rs:51 (`small_controls`)

16-specs.typ:276, "Budgets", `budget.form`: "A budget isn't a comparison with `<=` or `<` of one measure with a constant"; 16-specs.typ:252, `access.small_target`

```mosaic
// c/unusual_budget.mos
export component Bud {
  Text("a")
  spec {
    budget self.memory <= 1mb / 0
    budget self.memory <= -1mb
    budget self.update_time <= 1ms / 0.0
    budget self.update_time <= -1ms
    budget self.update_time <= 0ms
  }
}

// c/min_wins.mos
export component Wide {
  Column {
    Button("d", width: 10px, min_width: 44px, on click => print("a"))
    Button("e", height: 10px, min_height: 44px, on click => print("a"))
  }
}
```

`mosaic check c/unusual_budget.mos; mosaic check c/min_wins.mos`.

**Happens.** c/unusual_budget.mos: "no problems", with budgets of 1mb divided by 0, of -1mb and of 0ms. c/min_wins.mos: the error "`Button` is only 10px wide", though `min_width: 44px` makes it 44px wide.

**Should.** A budget that nothing can meet, or that has no value, is an error. A size that `min_width` or `min_height` raises above 24px isn't reported.

**Correction.** Compute the limit, and report it if it isn't above 0 and finite. About 6 lines. In `small_controls`, take the larger of the size and its minimum. About 4 lines, and the same in the sentence at 16-specs.typ:252.

### 16-17.57 A sentence about lanes that stop draws the wrong conclusion

`spec`. spec/src/chapters/17-kernels.typ:131

17-kernels.typ:131, "Matching": "So such a body can match only a reference that never stops."

```mosaic
export kernel always(a: int16) -> int {
  reference { let n = 70 + int(a) - int(a); return 1 << n }
  impl simd { let n = 70; return a.to_int().shift_left(n) }
  verify exhaustive
}
```

`mosaic prove c/always_stops.mos`.

**Happens.** Proved, which is right: both stop for every input, with the same code. The sentence before says that a body on lanes stops for all inputs or for none.

**Should.** The conclusion of the sentence before.

**Correction.** "So such a body can match only a reference that stops for all inputs or for none."

### 16-17.58 OpenGL compilers also change the order of sums, and the documents speak only of the last digits

`docs`. docs/design/gpu.md:45-46; crates/mosaic_shader/src/lib.rs:23-25; spec/src/chapters/11-layout.typ:569

docs/design/gpu.md:45-46: "GLSL and WGSL let the compiler round `a * b + c` once and divide by multiplying, so the last digits can differ there."; 11-layout.typ:569: "the last digits of a result may differ"

```mosaic
export func cancel(x: float32, y: float32) -> float32 = (x + y) - x
export func to_sixteenths(x: float32, y: float32) -> float32 = (x + float32(1000000.0)) - float32(1000000.0)
```

No command does this. The two functions of c/sums.mos ran as kernels in `mosaic_compute`, on a card of NVIDIA with OpenGL and its driver for Linux. That was before `f71a7a58`, and wasn't repeated.

**Happens.** On the card, `(x + y) - x` gives `y`, and the trick of rounding by adding and subtracting a large number does nothing. The shader keeps the order of the operations; the compiler of the driver changes it. The documents only speak of the last digits.

**Should.** The documents name it: with OpenGL, a compiler can also change the order of sums, and then the result differs by far more than the last digits.

**Correction.** In all three: "With GLSL, sums may also be put in another order, so tricks that round by adding a large number don't work there." Metal and Vulkan weren't tried.

### 16-17.59 For `targets`, `Lanes<T>.all` and a generic kernel, the proposal, the table and the message lead nowhere

`mosaic_check`. crates/mosaic_check/src/apps/app.rs:260; spec/src/chapters/17-kernels.typ:95; crates/mosaic_syntax/src/parser/system.rs:270 (`syntax.missing_body` for a kernel)

17-kernels.typ:95, "Lanes": "`Lanes<T>.all(v)`"; chapter 20, how `targets` are written; 17-kernels.typ:36, what a kernel has

```mosaic
// c/targets.mos
app Tiny {
  targets = [.linux, .terminal]
  window Main { Text("a") }
}

// c/lanes_all.mos
export kernel three(a: uint8) -> uint8 {
  reference = 3
  impl simd { return Lanes<uint8>.all(3) }
  verify exhaustive
}

// c/first_generic.mos
export kernel first<T>(a: T, b: T) -> T {
  reference { return a }
}
```

`mosaic check c/targets.mos; mosaic check c/targets2.mos; mosaic check c/lanes_all.mos; mosaic check c/first_generic.mos`.

**Happens.** For c/targets.mos the proposal is `targets { .linux, .terminal }`, and with that the file doesn't parse (c/targets2.mos). `Lanes<uint8>.all(3)`, as the table writes it, is `syntax.type_args`. c/first_generic.mos is told "needs its `reference { … }`", and it has one.

**Should.** The proposal is `targets { linux, terminal }` (c/targets3.mos, which is accepted). The table shows how it is written: `Lanes.all(v)`. The message for a generic kernel says what is missing: a type for `T`.

**Correction.** Take the dots off in the proposal (2 lines). "`Lanes.all(v)`" in the table. For a generic kernel, say that a kernel can't have type parameters, or that it needs a type (5 lines).

### 16-17.64 Seven proposals or notes for kernels, budgets and `forall` don't work or aren't true

`mosaic_check`. crates/mosaic_check/src/body/arguments.rs:14 (`of_a_list`, also for a call with a receiver), crates/mosaic_check/src/body/kernel.rs:134 (`whole_kernel` replaces only `self`), crates/mosaic_check/src/body/lanes.rs:175 (`lanes_negated`, for lanes of any type), crates/mosaic_check/src/kernels.rs:464 (always 10000), crates/mosaic_check/src/body/spec/budget.rs:131 (keeps the range), crates/mosaic_check/src/members.rs:808 (names the first type only), crates/mosaic_check/src/body/variables.rs:93

17-kernels.typ:96, 100 and 107, "Lanes", `min`, `not` and `shift_right`; 17-kernels.typ:203, `keep if`; 17-kernels.typ:151, `sampled(n)`; 16-specs.typ:276, `budget.form`; 05-expressions.typ:442, `forall`

```mosaic
// c/min_of_two.mos
export kernel mean(a: uint8, b: uint8) -> uint8 {
  reference = uint8.clamped((int(a) + int(b) + 1) >> 1)
  impl simd = a.min(b, a)
  verify exhaustive
}

// c/budget_range.mos
export component Bud {
  Text("a")
  spec { budget self.update_time in 0ms..2ms }
}

// c/keep_self.mos
export kernel mean(a: uint8, b: uint8) -> uint8 {
  reference = uint8.clamped((int(a) + int(b) + 1) >> 1)
  impl simd = a.average(b)
  verify exhaustive
  keep if self >= 1.2x
}
```

`mosaic check c/min_of_two.mos; mosaic check c/shift_uint8.mos; mosaic check c/keep_self.mos; mosaic check c/sample_word.mos; mosaic check c/budget_range.mos; mosaic check c/twice_name.mos; mosaic check c/not_uint8.mos`.

**Happens.** Proposals that don't work: for `a.min(b, a)`, `a.[b, a].min()`, marked as certain; for `keep if self >= 1.2x`, `self.speedup >= 1.2x >= 1.2x`; for `verify sample(100)`, `sampled(10000)` instead of the 100 that was written; for `in 0ms..2ms`, `<= 0ms..2ms`; for `!a` with lanes of `uint8`, `a.not()`, which only lanes of `bool` have (c/not_uint8.mos). Messages that are wrong: "only `Lanes<int16>` has it" for `shift_right`, and `Lanes<int>` has it too (c/shift_uint8.mos); "leave out the `let`" for `forall a, a in …` (c/twice_name.mos), where there is no `let`.

**Should.** A proposal gives a program that compiles and means what was meant, and a message is true.

**Correction.** Offer the list only for `min(a, b)` without a receiver; replace the whole comparison after `keep if`; keep the number of samples; for a range take its upper end; offer `not()` only for lanes of `bool`; name all types that have a member; leave the note about `let` out in a `forall`. About 25 lines together.

### 16-17.65 `check` says nothing about `verify exhaustive` with a `string`

`mosaic_check`. crates/mosaic_check/src/kernels.rs:415 (`kernel_is_verified`), crates/mosaic_prove/src/kernel/domain.rs:413 (`count`)

17-kernels.typ:179, "Verification", `kernel.too_many_inputs`: "A kernel with `verify exhaustive` has a parameter with infinitely many values, or more inputs than the implementation can cover."

```mosaic
export kernel k(s: string) -> int {
  reference = s.count
  impl portable = s.count
  verify exhaustive
}
```

`mosaic check c/exhaustive_string.mos; mosaic prove c/exhaustive_string.mos`.

**Happens.** `check`: "no problems". Only `prove` reports `kernel.too_many_inputs`. That a `string` has endlessly many values is known without a proof.

**Should.** `check` reports it, too, so that an editor shows it while the kernel is written.

**Correction.** In mosaic_check, report `verify exhaustive` with a parameter whose type has endlessly many values, such as `string`, a list or a map. What has too many, such as two `int64`, stays with the prover, because only it knows what it can cover. About 15 lines.

### 16-17.66 `self` without a member has two codes, one in chapter 8 and one in chapter 16

`spec`. spec/src/chapters/16-specs.typ:28; spec/src/chapters/08-components.typ:28

16-specs.typ:28, "Clauses", `spec.outside`: "A fact such as `self.children`, `self` without a member name, or a function with a parameter for views or components, is used outside of a spec."; 08-components.typ:28, `component.self`

```mosaic
export component C {
  computed me = self
  Text("a")
}
```

`mosaic check c/me_self.mos`.

**Happens.** `component.self`: "`self` stands for the instance of `C` and isn't a value". Chapter 8 has this code for it, and it is the better one.

**Should.** One code in both chapters.

**Correction.** Take "`self` without a member name" out of 16-specs.typ:28.

### 16-17.67 The opacity around a layer doesn't count for `visible`, and the chapter says that it does

`spec`. spec/src/chapters/16-specs.typ:131

16-specs.typ:131, "Facts", `visible`: "and its opacity multiplied with that of everything around it isn't 0"; 19-tests.typ:167: "up to the layer that it is in"

```mosaic
export component C {
  Column(opacity: 0%) { Layer { Box(size: 40px, background: raw #ff0000) } }
  spec { assert forall v in self.descendants { !v.visible } }
}
```

`mosaic prove c/faded_layer.mos; mosaic tree c/faded_layer.mos`.

**Happens.** Refuted, and the tree and the picture have the red box. A layer isn't faded by what is around it. The table of what tests can ask says it right: "That of the view times those of all views around it, up to the layer that it is in". This sentence says "everything around it".

**Should.** The same rule in both chapters. 9-10.73 is the same sentence in chapter 10.

**Correction.** 16-specs.typ:131: "… and its opacity multiplied with that of everything around it, up to the layer that it is in, isn't 0".

### 16-17.68 Proofs are about text in its usual size, and the chapter doesn't say so

`spec`. spec/src/chapters/16-specs.typ:54-65

16-specs.typ:54-61, "Meaning of an assertion", what an environment is

```mosaic
export component C {
  Column { Text("a", max_lines: 1)  Text("b", max_lines: 1) }
  spec { assert self.height == 48px }
}
```

`mosaic prove c/two_lines.mos; mosaic tree c/two_lines.mos --text-scale 1.5`.

**Happens.** Proved. With text that is 1.5 times as large, which people can set, the height is 72px.

**Should.** The chapter says that specs are about the usual text size. Whether a component also works with larger text can be tested, and asserted once there is a cell for it.

**Correction.** A sentence in the list of what an environment is: "The size of text is the usual one, 100 %."

### 16-17.69 The number of inputs counts values that a refinement type excludes

`mosaic_prove`. crates/mosaic_prove/src/kernel/domain.rs:192 (`refined`) and :413 (`count`)

17-kernels.typ:174, "Verification", how many values a refinement type has: "the values for which the condition holds"

```mosaic
type Half = float32 where self >= 0.0 && self <= 1.0
kernel n_half(x: Half, y: int64) -> bool {
  reference { return x > 0.5 && y > 3 }
  impl portable = y > 3 && x > 0.5
  verify exhaustive
}
export component App { Text("${n_half(0.2, 3)}") }
```

`mosaic prove c/thirds.mos`.

**Happens.** "78918677559783224745947824128 inputs are too many to try them all". This counts all values of `float32`. From 0 to 1 there are 1,065,353,218 of them, so with `int64` it is 19,652,298,160,548,900,011,442,700,288.

**Should.** The number by the table. Here it doesn't change the answer, but with a smaller second parameter it can.

**Correction.** Narrow the values of a leaf also if the condition isn't exact but gives limits, or say "at most" in the message. About 8 lines.

### 16-17.70 language.md names a fact `events` that doesn't exist

`docs`. docs/design/language.md:719

docs/design/language.md:719: "`self` adds `states transitions events update_time memory`"

```mosaic
export component C {
  Button("a", on click => print("a"))
  spec { assert self.events.count == 0 }
}
```

`mosaic prove c/events_fact.mos`.

**Happens.** `spec.fact`: "nothing is known about `events` of a component". Chapter 16 has no such fact either. Its `t.event` gives the name of the event of each turn, and that is enough.

**Should.** Both documents name the same facts. Chapter 16 is right.

**Correction.** Take `events` out of the sentence in language.md.

## Not counted

So that nobody looks for them again:

- Everything is *unknown* in a component with `color.text_accent` or another color that the theme computes (16-specs.typ:86-93): Corrected meanwhile, in b7a7d1b83. c/accent.mos is proved.
- `layout.overflow` is never reported (16-specs.typ, "Always checked", "Children fit into their line"): Known: docs/work/findings/chapter-11.md:1519 and docs/design/proving.md:265.
- `mosaic check` has no option `--strict` (16-specs.typ:263): Known: docs/work/local/site.md:755. What the prover will answer then is 16-17.35.
- Bodies of kernels run without being verified (17-kernels.typ, "Selection"): The interpreter runs the reference, as the chapter allows while developing: c/print_impl.mos prints "reference ran". By reading, the generator for C does the same for one value. For `k.over(…)` it takes an `impl` and doesn't ask whether it was verified (crates/mosaic_c/src/code/kernel.rs:66-97). Generators weren't part of this work, so it isn't counted.

## Tests that are missing

Most of them would have found what stands above. The others are for sentences that hold today, where no test would notice if they broke.

- For every pair of a statement and its opposite: never both proved. Edges that touch, equal widths, and sizes of 0 are the cases where it went wrong (16-17.1).
- Random programs from exactly the part of the language for which 16-specs.typ:86-93 promises an answer: *unknown* is a failure there. Up to 32 rounds and 32 conditions, every color of the theme, every control of the library (16-17.31).
- Each refutation runs again with exactly the `given`s as they are written, without a tolerance. And an example at the limit of a `given`: `< 600px`, `in 0px..10px`, two conditions that exclude each other (16-17.30).
- `int.from` and `int64.from` for numbers with a fraction, for NaN and beyond the range, and `Set.from` with its items in another order (16-17.20 and 21).
- Limits of time and memory for the prover: `while true`, and a kernel with `while i != n` and `verify solver` (16-17.24 and 25).
- Sizes that depend on each other through a `Row` that stretches its children, through `.fill` and through shares: `mosaic check` reports `layout.cyclic`, and the prover never proves anything there (16-17.23).
- Facts that hardly a case of the prover uses: `parent` by itself, `images`, `overflow` and `contrast` of a view that isn't a text, `overlaps` for boxes that touch or have the width 0, edges in a window from right to left, the order of `descendants`.
- `contrast` with a border, a shadow, an image, and a text moved by `offset_x`, behind a text and beside it (16-17.8).
- `visible` with `scale` and `rotate` next to something that clips (16-17.9).
- A component whose root is itself a `Text`, a `Button` or an `Image`, for `fits`, `accessible` and `self.texts` (16-17.29).
- `reachable_by_keyboard` with `focus_group`, `tab_index`, `inert`, two modal layers and a modal layer from a slot, compared with what `mosaic try` does for `press "tab"` (16-17.10 and 13).
- `s.handles` with several modal layers, and `t.from == t.to` and `no_dead_ends` with a state in a component inside (16-17.26 and 27).
- States between the start and `mount` or `appear`: an `assert` about a painted frame doesn't look at them, and the message names the turns "mount" and "appear" (16-17.18 and 43).
- For each event of chapter 13 and each cell of the window, one component that changes with it, and an `assert` about the result.
- Examples that nobody can bring about: the focus on something that can't have it, and a control behind a modal layer that is always there (16-17.28).
- A refutation names every input that decides it, also `none`, 0, `false` and an empty text, and the size of the window if it matters (16-17.41 and 42).
- Every fix that the prover offers is applied, and the changed file goes through `mosaic check` and `mosaic prove`. The assertion is still about the same views (16-17.32).
- Several `spec` blocks in one component, each with its own `given`s, also with ones that exclude each other (16-17.16).
- All controls of the library with a constant size below 24px, in a picture, and with `focus_ring: .clear`, in one test that compares `mosaic check` with the problems of `mosaic tree` (16-17.46 to 50).
- `kernel.itself` through functions as values, lambdas, `map` and the operators of a type (16-17.51).
- `k.over` with a list of optionals, with `none` in a list that is written there, and with a list of lists (16-17.61).
- `verify exhaustive` with several optionals, with refinement types, and with few inputs whose code uses texts or `print` (16-17.33, 34 and 69).
- A theme that is used only at `theme: X` inside of an app, and apps for terminals: the prover uses their themes and sizes (16-17.4 and 5).
- The comparison of two versions with tokens, methods of traits, lists of refined types, smaller integers, a new property that is named like something from the environment, and two kernels of the same name in different modules (16-17.52).
- Each fix that `mosaic check` calls certain is applied to every program in the tests, and the changed file can be read (16-17.62).
