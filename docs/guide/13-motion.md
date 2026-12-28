# 13 Motion

Motion shows where something comes from and where it goes. A little of it makes a program easier to understand. In Mosaic you don't write how something moves from frame to frame. You say what is true before and after, and that the change should be soft.

## Changes

`animate` on a view makes every change of its own look and size gradual, and of its place when views beside it come, go or change their order:

```mosaic
import std.ui.{Button}

export component App {
  state page = 20

  Column(pad: space.xl, gap: space.lg, max_width: 420px) {
    Box(height: 12px, radius: radius.full, background: color.surface_sunken, align: .start) {
      Box(
        height: 12px,
        width: 1x * (float(page) / 100.0),
        radius: radius.full,
        background: if page == 100 { color.success } else { color.accent },
        animate: motion.settle,
      )
    }
    Row(gap: space.sm) {
      Button(disabled: page == 0, on click => page -= 20) { "Back" }
      Button(use Primary, disabled: page == 100, on click => page += 20) { "Read on" }
    }
  }
}
```

![A bar that is one fifth full, and two buttons](motion-bar.png)

The bar grows when `page` does, and becomes green at the end. If you click again before it has arrived, it goes on from where it is, without a jump.

The theme has motions for the usual cases:

| Token | For |
|---|---|
| `motion.quick` | Answers to the pointer, such as a color. So short that you hardly notice |
| `motion.settle` | Things that move or grow. A spring, which slows down softly |
| `motion.enter`, `motion.exit` | What comes and goes |
| `motion.page` | Large parts of the screen |

A `Motion` is the same for everything that changes. If the color should answer at once while the rest takes its time, give each part its own: `animate: Motions(motion.settle, color: motion.quick)`. There are four parts:

| Part | What moves with it |
|---|---|
| `place` | `offset_x`, `offset_y`, `scale`, `rotate`, and the way to another place in a list |
| `size` | `width`, `height`, `pad`, `gap`, `radius`, and how thick a border is |
| `color` | `background`, `color`, the color of a border, and `shadow` |
| `opacity` | `opacity` and `blur` |

The first motion, without a name, is for all parts that you don't name.

## Come and go

`enter` says from where a view comes, `exit` where it goes. The view is written as usual, behind an `if` or in a `for`:

```mosaic
import std.ui.{Button, IconButton}

struct Book {
  id: int
  title: string
}

export component App {
  state books = [Book(id: 1, title: "Emma"), Book(id: 2, title: "Dune")]
  state next_id = 3

  Column(pad: space.xl, gap: space.md, max_width: 420px) {
    Row(gap: space.sm) {
      Button(
        use Primary,
        on click {
          books.insert(Book(id: next_id, title: "Book $next_id"), at: 0)
          next_id += 1
        },
      ) { "Add" }
      Button(on click => books = books.reversed()) { "Turn around" }
    }
    Column {
      for book in books key book.id {
        Row(
          pad: space.sm,
          gap: space.sm,
          border_bottom: color.line,
          animate: motion.settle,
          enter: .expand,
          exit: .expand,
        ) {
          Text(book.title, fill: true)
          IconButton(
            use Small,
            icon: .x,
            label: "Remove ${book.title}",
            on click { books.remove_where(b => b.id == book.id) },
          )
        }
      }
    }
  }
}
```

![Two titles in a list, with the buttons "Add" and "Turn around" above](motion-list.png)

- With `.expand` the others make room bit by bit. There are also `.fade`, `.slide_up`, `.slide_down` and `.grow`.
- `animate` on the rows lets them move to their new places when the order changes. The `key` tells Mosaic which row is which.
- What is there at the start doesn't move. A new screen would otherwise be a storm of small motions.

A view that leaves can't be clicked any more, and if it comes back in the meantime, it turns around where it is.

In a list that appears as a whole, let each row wait a little longer than the one before it: `enter: .slide_up.after(30ms * index)`. `after` works on motions too, and `motion.settle.length` says how long one takes.

You can write your own way of coming in: `enter: Transition(opacity: 0%, scale: 0.9, rotate: -3deg, motion: spring(stiffness: 200.0, damping: 14.0))`. It says how the view looks *before* it is there. For a panel that comes in from the edge, write `Transition(offset_y: 100%)`: that is exactly its own height, whatever is in it. The less a spring is damped, the more it swings.

## From one place to another

If two views have the same `shared` name, and one goes when the other comes, it looks like one view that moves:

```mosaic
import std.ui.{Base}

export component App {
  state chosen = "Emma"

  Row(pad: space.xl, gap: space.lg) {
    for title in ["Emma", "Dune", "Kindred"] key title {
      Column(
        gap: space.xs,
        role: .tab,
        label: title,
        selected: title == chosen,
        cursor: .pointer,
        on click => chosen = title,
      ) {
        Text(title, font: font.label)
        Box(height: 2px) {
          if title == chosen {
            Box(background: color.accent, shared: "line", animate: motion.settle)
          }
        }
      }
    }
  }
}
```

![Three titles, the first one with a blue line below it](motion-shared.png)

The line slides from one title to the next, although each title has a line of its own.

## All the time

For something that never stops, repeat the way in: `enter: Transition(rotate: -360deg, motion: linear(1s), repeats: .forever)`. No code of the program runs for that, so it costs almost nothing. `Spinner` and `Skeleton` in the library are made like this. With `motion: steps(8, 800ms)` it jumps from place to place instead, like the hand of a clock.

## Less is more

Some people get dizzy from motion and have turned it off on their device. For them only `opacity` changes softly, nothing moves, and nothing repeats. You don't have to do anything for that.

For everybody else: what somebody does a hundred times a day should be `motion.quick` or not move at all.

---

[Screens](12-screens.md) · [Contents](README.md) · Next: [Tests](14-tests.md)
