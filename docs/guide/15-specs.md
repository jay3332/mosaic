# 15 Promises

A test tries one case. But a title can have any length, and a window any width. In a `spec` you write what must hold in *every* case, and Mosaic proves it or shows you a case in which it doesn't.

`mosaic bench`, `mosaic approve` and `mosaic check --strict` are being written.

## Nothing sticks out

Here is a row for a book, with a note such as "Lent to Ana". It looks right:

```mosaic
import std.ui.{Button}

export component BookRow {
  property title: string
  property note: string
  event open()

  Row(pad: space.md, gap: space.md) {
    Text(title, fill: true, overflow: .ellipsis)
    Text(note, color: color.text_muted, overflow: .ellipsis)
    Button(min_width: 64px, on click => open()) { "Open" }
  }

  spec {
    given self.width in 320px..7680px
    assert forall v in self.children { v.left >= self.left && v.right <= self.right }
    assert forall a, b in self.children where b.index == a.index + 1 { a.right + 12px <= b.left }
    assert forall t in self.texts { t.width >= t.natural_width || t.overflow is .ellipsis }
  }
}
```

![A row with a title, a gray note and a button](spec-row.png)

Read the `spec` aloud:

- *Given* that the row is between 320 and 7680 pixels wide,
- for all children: they begin and end inside of the row;
- for all two that are neighbors: there are at least 12 pixels between them;
- for all texts: they are shown as a whole, or end in dots.

```sh
mosaic prove
```

All three are **proved**. That doesn't mean that some widths and titles were tried. It holds for every width, every title and every note, in every font.

In this version, a package without an `app` is only proved for the usual size of text. With an `app`, it is proved for every size that people can choose there.

Now take away `overflow: .ellipsis` from the note, which is easy to forget, and ask again. This is the first answer:

```
error[spec.refuted]: `v.right <= self.right` is false for `Text` when `self.width` is 320px and `note` is 298px wide
  --> src/main.mos:14:63
14 |     assert forall v in self.children { v.left >= self.left && v.right <= self.right }
   |                                                               ^^^^^^^^^^^^^^^^^^^^^
 --> src/main.mos:8:5
8 |     Text(note, color: color.text_muted)
  |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ this is 298px wide and 24px high, at 24px from the start and 18px from the top
  note: in this example, `note` is "Rechtsschutzversicherungsgesellschaften"
  fix (proved): cut `note` with `overflow: .ellipsis`
  fix (proved): let long words of `note` break with `min_width: 0px`
```

This is **refuted**: there is a case in which it is wrong, and you see the simplest one that was found. It was really laid out, to be sure. The two corrections were tried too, and with each of them this promise holds.

A long German word would have found this mistake one day. Now it is found before anybody has seen it.

The third possible answer is **unknown**: Mosaic couldn't decide it, and says which part was too hard. That counts as a failure, too. Often it helps to say more in `given`, or to write the part in a simpler way.

## No dead ends

The other kind of promise is about time: what a person can do, step by step. Here somebody borrows a book. That can fail.

```mosaic
import std.ui.{Button}

struct Loan { days: int }

enum LendError { case offline, case lent_out }

service desk {
  async func lend(book: string) -> Result<Loan, LendError>
}

enum Step {
  case asking
  case waiting
  case failed(LendError)
  case done(Loan)
}

export component Borrow {
  property book: string
  consume desk
  state step: Step = .asking

  async func lend() {
    step = .waiting
    match await desk.lend(book) {
      case ok(loan) { step = .done(loan) }
      case error(e) { step = .failed(e) }
    }
  }

  Column(pad: space.xl, gap: space.md, align: .start) {
    match step {
      case asking => Button(use Primary, on click => lend()) { "Borrow “$book”" }
      case waiting => Text("One moment …")
      case failed(_) {
        "That didn't work."
        Button(on click => lend()) { "Try again" }
      }
      case done(loan) => Text("It is yours for ${loan.days} days.")
    }
  }

  spec {
    assert forall s in self.states { s is done || s.reaches(.done) }
  }
}
```

![A blue button 'Borrow "Emma"'](spec-steps.png)

`self.states` are all states that this component can ever be in, by clicks, by answers, by time. The promise says: from each of them, there is a way to `done`. It is proved.

`mosaic states` followed by the name of a component lists these states, and what leads from one to another. Read it when you write such a promise, or when you wonder what else can happen. `nothing leads out of 3` is right for a last page, and a mistake for one where people wait.

Take away the button "Try again", and you read how somebody gets stuck: *click button "Borrow …", then desk.lend answers .error(.offline)*. A form that hangs after an error is easy to miss, because nobody sees it while everything works.

You can also look at the changes from one state to the next. `assert forall t in self.transitions where t.calls(desk.lend) { t.from is asking || t.from is failed }` says that a book is only borrowed from these two states, so nobody borrows it a second time while the first answer is on its way.

## What you can talk about

| About | You can ask for |
|---|---|
| A view | `left`, `right`, `top`, `bottom`, `width`, `height`, `natural_width`, `overflow`, `contrast`, `visible`, `label`, `role`, `index`, `reachable_by_keyboard` |
| Two views | `a.overlaps(b)`, `a.inside(b)` |
| Several | `self.children`, `self.descendants`, `self.texts`, `self.controls`, `self.images` |
| A state | `s is …`, `s.reaches(…)`, `s.handles(event)` |
| A change | `t.from`, `t.to`, `t.event == "click"`, `t.calls(function)` |

- `forall x in … { … }` means "for all", `exists x in … { … }` "there is at least one".
- `where` takes only some of them: `forall c in self.controls where c.width < 44px { … }`.
- Three promises are ready to use: `assert fits(self)`, nothing sticks out and no text is cut without a sign; `assert accessible(self)`, every control has a name and can be reached with the keyboard, and every text stands out from its background; `assert no_dead_ends(self)`, from every state something leads to another one. The last isn't for something that ends, such as `Borrow`.

`mosaic check` looks at some things without a `spec`: names for pictures and for boxes that can be pressed, contrast in themes, that `match` covers all cases, and that no event is forgotten. `mosaic tree` also finds buttons without a name. `mosaic check --strict` asks of every component whether it fits.

A warning can be right in general and wrong in one place. Then say so there, with the reason:

```mosaic
func save(name: string, overwrite: bool) -> string = if overwrite { name } else { "new $name" }

@allow(call.unnamed, "every call in this file overwrites")
func again() -> string = save("notes", true)
```

It is about what follows it, but not about what stands there in braces, so a line in front of a component doesn't hide what is wrong in it. Errors can't be allowed. When the warning is gone, `mosaic fix` takes the line away.

## Quick enough

A `budget` is a promise about time. It is measured, not proved: `budget self.update_time <= 2ms on .mid_android` in a `spec`, and then `mosaic bench`.

## When to write one

Write a promise where a mistake would hurt: rows with texts from people, everything about money, steps in which somebody could get stuck. Three good ones are better than twenty that only repeat the code.

If a promise doesn't hold, it is tempting to make it weaker. `mosaic prove` notices that, and says so: `spec.weakened`. Only a person can allow it, with `mosaic approve`. That is meant for programs that help you write code, which like to take the short way.

---

[Tests](14-tests.md) · [Contents](README.md) · Next: [Drawing](16-drawing.md)
