// Productions, written as text and shown with every name linked to where it is defined.

#import "theme.typ": *

// The same pieces as in `spec/src/lib/grammar.typ`.
#let _piece = regex("\"(?:\\\\.|[^\"\\\\])*\"|\\[(?:\\\\.|[^\\]\\\\])*\\]|<[a-z-]+>|\\? [^?]+ \\?|[A-Za-z][A-Za-z0-9-]*|\\s+|.")

#let _defined() = query(<grammar-name>).map(m => m.value)

/// `#nt("Expr")`: a link to a production in running text.
#let nt(name) = context if name in _defined() { to("grammar:" + name, class: "production", html.code(name)) } else {
  missing(html.code(name))
}

/// A block of productions. `mark` makes this the place that links lead to. Without it, this is the summary in the appendix: its
/// links stay in the summary, and the name of each production leads back to the text that explains it.
///
/// `|`, `*` and the other signs have no element of their own, so they have the color of the block.
#let grammar-text(source, mark: true) = context {
  let known = _defined()
  let place = if mark { "grammar:" } else { "summary:" }
  let piece(s, first) = {
    let c = s.first()
    let long = s.len() > 1
    if first and c.match(regex("[A-Za-z]")) != none {
      if mark [#metadata(s)<grammar-name>#html.dfn(id: place + s, s)] else { html.dfn(id: place + s, to("grammar:" + s, s)) }
    } else if c == "\"" or (c == "[" and long) { html.span(class: "terminal", s) } else if c == "<" and long {
      html.span(class: "mark", s)
    } else if c == "?" and long { html.span(class: "words", s) } else if c.match(regex("[A-Za-z]")) != none {
      if s in known { to(place + s, s) } else { missing(s) }
    } else { s }
  }
  let lines = source.trim("\n", at: end).split("\n")
  html.pre(class: "grammar", html.code(
    lines.map(l => l.matches(_piece).enumerate().map(((i, m)) => piece(m.text, i == 0)).join()).join("\n"),
  ))
}

#let grammar-block(source, kind) = [#metadata((kind: kind, text: source))<grammar-block>#grammar-text(source)]
