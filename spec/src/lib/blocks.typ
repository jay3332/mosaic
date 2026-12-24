// Pieces of text with a meaning: terms, references, examples, notes, errors, stops, limits, choices, open points.

#import "theme.typ": *

#let _key-and-text(args) = {
  let args = args.pos()
  if args.len() == 1 { (lower(plain(args.at(0))), args.at(0)) } else { (lower(args.at(0)), args.at(1)) }
}

/// A term where it is defined.
#let term(..args) = {
  let (key, body) = _key-and-text(args)
  [#metadata((key: key, text: body))<term>#box(width: 0pt)#label("term:" + key)#text(weight: "semibold", style: "italic", body)]
}

/// A term where it is used, linked to its definition.
#let t(..args) = {
  let (key, body) = _key-and-text(args)
  context {
    let target = label("term:" + key)
    if query(target).len() > 0 {
      link(target, underline(stroke: (paint: faint, thickness: 0.5pt, dash: "densely-dotted"), offset: 2pt, body))
    } else {
      [#metadata("term `" + key + "`")<unresolved>#text(fill: red, body)]
    }
  }
}

/// A reference to a chapter, section or appendix by its label, which may not exist yet.
#let sec(name, capital: false) = context {
  let found = query(label(name))
  if found.len() > 0 {
    let it = found.first()
    let word = if it.supplement == [Appendix] { "appendix" } else if it.level == 1 { "chapter" } else { "section" }
    if capital { word = upper(word.first()) + word.slice(1) }
    link(it.location(), text(fill: blue, [#word~#number-at(it.location())]))
  } else {
    [#metadata("section `" + name + "`")<unresolved>#text(fill: red)[section ⟨#name⟩]]
  }
}

/// The same at the start of a sentence.
#let Sec(name) = sec(name, capital: true)

#let _box(name, color, body, fill, breakable) = block(
  breakable: breakable,
  width: 100%,
  inset: (left: 9pt, right: if fill == none { 0pt } else { 8pt }, y: if fill == none { 1.5pt } else { 6pt }),
  stroke: (left: 1.6pt + color),
  fill: fill,
  above: 1.1em,
  below: 1.1em,
  {
    set block(above: 0.75em, below: 0.75em)
    set par(spacing: 0.7em)
    text(size: 9.6pt, {
      text(weight: "semibold", fill: color.darken(25%), name)
      h(0.55em)
      body
    })
  },
)

// Stays on one page unless it is long.
#let _aside(name, color, body, fill: none) = layout(size => {
  let whole = _box(name, color, body, fill, false)
  if measure(width: size.width, whole).height < 120mm { whole } else { _box(name, color, body, fill, true) }
})

/// Informative text.
#let note(body) = _aside([Note], faint, body)
/// An informative example.
#let example(body) = _aside([Example], tile.at(0), body)
/// What an implementation may choose.
#let choice(body) = _aside([Implementation choice], tile.at(2), body)

/// A place where the design left something open. Takes text with markup in quotes, or content.
#let open(body) = {
  let body = if type(body) == str { eval(body, mode: "markup") } else { body }
  [#metadata(body)<open-point>#_aside([Open], rgb("#e0a100"), body, fill: rgb("#fff9e8"))]
}

#let _rule(word, color, code, tag, value, body) = block(
  width: 100%,
  breakable: false,
  above: 0.95em,
  below: 0.95em,
  inset: (left: 9pt),
  stroke: (left: 1.6pt + color.lighten(30%)),
  [#metadata(value)#label(tag)#text(8.6pt, weight: "semibold", fill: color, word)#h(0.45em)#text(
      font: mono,
      size: 0.84em,
      fill: color,
      code,
    )#h(0.6em)#body],
)

/// A program that is wrong, with the code of its diagnostic.
#let error-rule(code, severity: "error", body) = _rule(
  if severity == "error" { "Error" } else { "Warning" },
  if severity == "error" { red } else { amber },
  code,
  "error-rule",
  (code: code, severity: severity, body: body),
  body,
)

/// What stops a running program.
#let stop-rule(code, body) = _rule("Stops", purple, code, "stop-rule", (code: code, body: body), body)

/// A link to the first rule with this code.
#let code-ref(code) = context {
  let found = (query(<error-rule>) + query(<stop-rule>)).filter(m => m.value.code == code)
  let shown = text(font: mono, 0.86em, code)
  if found.len() > 0 { link(found.first().location(), text(fill: red, shown)) } else {
    [#metadata("code `" + code + "`")<unresolved>#text(fill: red, shown)]
  }
}

/// A limit that every implementation has. The body is the sentence that states it.
#let limit(what, value, body) = _rule("Limit", green, value, "limit", (what: what, value: value, body: body), body)

/// A table of properties, collected into appendix B: rows of name, type, default and meaning.
#let props(owner, ..rows) = {
  let rows = rows.pos()
  [#metadata((owner: owner, rows: rows))<prop-rows>]
  let cell(it) = if type(it) == str { raw(it) } else { it }
  table(
    columns: (auto, auto, auto, 1fr),
    table.header[Property][Type][Default][Meaning],
    ..rows.map(row => row.map(cell)).flatten(),
  )
}
