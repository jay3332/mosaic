// Productions, written as text and shown with every name linked to where it is defined.

#import "theme.typ": *

#let _piece = regex("\"(?:\\\\.|[^\"\\\\])*\"|\\[(?:\\\\.|[^\\]\\\\])*\\]|<[a-z-]+>|\\? [^?]+ \\?|[A-Za-z][A-Za-z0-9-]*|\\s+|.")

#let _defined() = query(<grammar-name>).map(m => m.value)

/// One link to a production, or red text when there is none.
#let _name(name, known) = if name in known {
  link(label("grammar:" + name), text(fill: blue, name))
} else { text(fill: red, name) }

/// `#nt("Expr")`: a link to a production in running text.
#let nt(name) = context text(font: mono, 0.86em, _name(name, _defined()))

/// A block of productions. `mark` makes this the place that links lead to.
#let grammar-text(source, mark: true) = context {
  let known = _defined()
  let line-of(line) = {
    let first = true
    for m in line.matches(_piece) {
      let s = m.text
      let c = s.first()
      if first and c.match(regex("[A-Za-z]")) != none {
        if mark { [#metadata(s)<grammar-name>#box(text(weight: "bold", fill: ink, s))#label("grammar:" + s)] } else {
          link(label("grammar:" + s), text(weight: "bold", fill: ink, s))
        }
      } else if c == "\"" { text(fill: green, s) } else if c == "[" and s.len() > 1 { text(fill: green, s) } else if c == "<" and s.len() > 1 {
        text(fill: purple, style: "italic", s)
      } else if c == "?" and s.len() > 1 { text(fill: muted, style: "italic", s) } else if c.match(regex("[A-Za-z]")) != none {
        _name(s, known)
      } else if c.match(regex("\\s")) != none { if s.len() > 1 { box(width: s.len() * 0.6em) } else { s } } else { text(fill: muted, s) }
      first = false
    }
  }
  set text(font: mono, size: code-size, features: (calt: 0))
  set par(leading: 0.62em, spacing: 0.62em, justify: false)
  // A line that is too long goes on below its first alternative.
  let hang(line) = {
    let sign = line.match(regex("^[A-Za-z0-9-]*\\s*[=|] "))
    if sign == none { 0pt } else { sign.end * 0.6em }
  }
  // A production stays on one page.
  let production = ()
  let show-it(lines) = if lines.len() > 0 {
    block(above: 0.62em, below: 0.62em, breakable: false, lines.map(l => par(hanging-indent: hang(l), line-of(l))).join())
  }
  for line in source.trim("\n", at: end).split("\n") {
    if line.trim() == "" or line.first() != " " {
      show-it(production)
      production = ()
    }
    if line.trim() == "" { v(0.7em, weak: false) } else { production.push(line) }
  }
  show-it(production)
}

#let grammar-block(source, kind) = [
  #metadata((kind: kind, text: source))<grammar-block>
  #block(
    width: 100%,
    inset: (left: 9pt, y: 5pt),
    stroke: (left: 1.6pt + tile.at(3).lighten(45%)),
    above: 1.1em,
    below: 1.1em,
    // Short ones aren't split between pages.
    breakable: source.split("\n").len() > 22,
    grammar-text(source),
  )
]
