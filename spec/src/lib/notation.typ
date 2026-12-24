// Inference rules, judgments, transitions and algorithms.

#import "theme.typ": *

#let _rule-name(name) = [#box(text(9pt, font: sans, weight: "semibold", fill: muted, smallcaps(name)))#label("rule:" + name)]

/// A link to an inference rule or transition.
#let rule(name) = context {
  if query(label("rule:" + name)).len() > 0 { link(label("rule:" + name), text(0.95em, fill: blue, smallcaps(name))) } else {
    [#metadata("rule `" + name + "`")<unresolved>#text(fill: red, smallcaps(name))]
  }
}

#let _side-by-side(items, width) = {
  // Premises next to each other, in as many rows as they need.
  let rows = ((),)
  for it in items {
    if rows.last().len() > 0 and measure((rows.last() + (it,)).join(h(1.9em))).width > width { rows.push(()) }
    rows.last().push(it)
  }
  stack(spacing: 0.75em, ..rows.map(row => row.join(h(1.9em))))
}

/// An inference rule: premises, then the conclusion.
#let infer(name: none, inline: false, ..parts) = {
  let parts = parts.pos()
  let conclusion = parts.last()
  let premises = parts.slice(0, -1)
  let drawn(width) = {
    let top = if premises.len() > 0 { _side-by-side(premises, width) }
    let long = calc.max(if top == none { 0pt } else { measure(top).width }, measure(conclusion).width) + 8pt
    stack(
      spacing: 0.5em,
      ..if top != none { (box(width: long, align(center, top)), std.line(length: long, stroke: 0.6pt + ink)) },
      box(width: long, align(center, conclusion)),
    )
  }
  let whole(width) = box(grid(
    columns: 2,
    column-gutter: 0.8em,
    align: (center + horizon, left + horizon),
    drawn(width), if name != none { _rule-name(name) },
  ))
  if inline { context whole(150mm) } else {
    block(width: 100%, above: 1.3em, below: 1.3em, breakable: false, layout(size => align(center, whole(size.width - 32mm))))
  }
}

/// Several small rules in the same line, as many as fit: `#rules(infer(inline: true, …), …)`.
#let rules(..items) = block(width: 100%, above: 1.3em, below: 1.3em, align(center, {
  set par(leading: 1.6em, justify: false)
  items.pos().join(h(2.4em, weak: true) + sym.zws)
}))

/// The form of a judgment and how it is read aloud.
#let judgment(form, reading) = block(
  width: 100%,
  above: 1.1em,
  below: 1.1em,
  breakable: false,
  grid(
    columns: (auto, 1fr),
    column-gutter: 1.2em,
    align: horizon,
    box(stroke: 0.6pt + faint, radius: 2pt, inset: (x: 8pt, y: 6pt), form), reading,
  ),
)

/// A transition: `#step($a$, $b$, name: "E-If", when: $c$)`.
#let step(before, after, name: none, when: none) = block(
  width: 100%,
  above: 0.95em,
  below: 0.95em,
  breakable: false,
  layout(size => {
    let core = [#before #h(0.45em) $-->$ #h(0.45em) #after]
    let condition = if when != none [#text(9.6pt, fill: muted)[if]#h(0.35em)#when]
    let label = if name != none { _rule-name(name) }
    let one-line = measure(core).width + measure(condition).width + measure(label).width + 40pt < size.width - 12pt
    pad(left: 1.2em, grid(
      columns: (1fr, auto),
      column-gutter: 1em,
      align: (left + horizon, right + horizon),
      if one-line or when == none { core + if when != none { h(1.4em) + condition } } else {
        stack(spacing: 0.65em, core, pad(left: 1.6em, condition))
      },
      label,
    ))
  }),
)

/// A named algorithm with numbered steps; write the steps as a `+` list, nested as needed.
#let algorithm(name, takes: none, gives: none, body) = block(
  width: 100%,
  above: 1.2em,
  below: 1.2em,
  stroke: (top: 0.8pt + tile.at(3), bottom: 0.5pt + line),
  inset: (y: 7pt),
  {
    set enum(numbering: "1.a.i.", full: false, spacing: 0.6em)
    // Stays on the page of the first step.
    block(sticky: true, below: 0.9em, {
      [#metadata(name)<algorithm-name>#text(weight: "semibold", fill: blue)[Algorithm.] #text(weight: "semibold", name)]
      if takes != none { [ #h(0.6em) #text(fill: muted)[Takes] #takes] }
      if gives != none { [ #h(0.6em) #text(fill: muted)[Gives] #gives] }
    })
    body
  },
)

// In formulas: `$conf(e, sigma)$`, `$code("if")$`, `$sem(e)$`, `$is_(e, "pure")$`.
#let code(it) = {
  let it = if type(it) == str { it } else { plain(it) }
  let shown = text(font: mono, size: 0.82em, features: (calt: 0), it)
  // Operators get the space that formulas give them.
  if it.match(regex("^([-+*/%&|^<>=!]+|\\?\\?|\\.\\.<?)$")) != none and it not in ("!", ">", "<") { math.class("binary", shown) } else { shown }
}
#let conf(..parts) = $lr(chevron.l #parts.pos().join($,$) chevron.r)$
#let sem(it) = $lr(bracket.stroked.l #it bracket.stroked.r)$
