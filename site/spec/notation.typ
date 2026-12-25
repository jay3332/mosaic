// Inference rules, judgments, transitions and algorithms. Formulas are MathML, so that they can be selected and read aloud.

#import "theme.typ": *

/// A link to an inference rule or transition.
#let rule(name) = context if query(<rule-name>).any(m => m.value == name) { to("rule:" + name, class: "rule", name) } else {
  missing(name)
}

/// A figure whose caption is its name, which is also a link to it.
#let _named(class, name, body) = {
  let attrs = (class: class)
  if name != none { attrs.insert("id", "rule:" + name) }
  html.elem("figure", attrs: attrs, {
    body
    if name != none { [#metadata(name)<rule-name>#html.figcaption(to("rule:" + name, name))] }
  })
}

#let _group(class, body) = html.elem("mrow", attrs: (class: class), body)

/// An inference rule: premises, then the conclusion. It is a fraction, as in mathematics. Every premise is a group of its own, so
/// that the style sheet can put them below each other where there is no room. `inline` doesn't matter here.
#let infer(name: none, inline: false, ..parts) = {
  let parts = parts.pos()
  let conclusion = parts.last()
  let premises = parts.slice(0, -1)
  let space = html.elem("mspace", attrs: (width: "2em"))
  _named("inference", name, math.equation(block: true, if premises.len() == 0 { conclusion } else {
    math.frac(_group("premises", premises.map(it => _group("premise", it)).join(space)), conclusion)
  }))
}

/// Several small rules in the same line, as many as fit.
#let rules(..items) = html.div(class: "inferences", items.pos().join())

/// The form of a judgment and how it is read aloud.
#let judgment(form, reading) = html.figure(class: "judgment", html.div(class: "form", form) + html.figcaption(reading))

/// A transition: `#step($a$, $b$, name: "E-If", when: $c$)`. Its parts are formulas of their own, so that a line can end between them.
#let step(before, after, name: none, when: none) = _named("transition", name, html.div({
  html.span(class: "before", before)
  [ ]
  html.span(class: "after", $-->$ + [ ] + after)
  if when != none { [ ] + html.span(class: "when", [if ] + when) }
}))

/// A named algorithm with numbered steps; write the steps as a `+` list, nested as needed.
#let algorithm(name, takes: none, gives: none, body) = html.figure(class: "algorithm", id: "algorithm:" + lower(plain(name)), {
  let part(word, it) = if it != none { html.div(html.dt(word) + html.dd(it)) }
  html.figcaption(html.span(class: "label")[Algorithm] + [ ] + html.strong(name))
  if takes != none or gives != none { html.dl(part([Takes], takes) + part([Gives], gives)) }
  body
})

// In formulas: `$conf(e, sigma)$`, `$code("if")$`, `$sem(e)$`, `$is_(e, "pure")$`.
//
// The sign in front is one that no text has. Typst drops what an element has around it, but keeps the space around a text, so
// program text stays a text here, and `site/lib/spec.mjs` makes `<code>` of what the sign marks.
#let code(it) = {
  let it = if type(it) == str { it } else { plain(it) }
  let shown = text("\u{E000}" + it)
  // Operators get the space that formulas give them.
  if it.match(regex("^([-+*/%&|^<>=!]+|\\?\\?|\\.\\.<?)$")) != none and it not in ("!", ">", "<") { math.class("binary", shown) } else { shown }
}
#let conf(..parts) = $lr(chevron.l #parts.pos().join($,$) chevron.r)$
#let sem(it) = $lr(bracket.stroked.l #it bracket.stroked.r)$
