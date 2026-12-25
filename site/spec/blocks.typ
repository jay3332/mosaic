// Pieces of text with a meaning: terms, references, examples, notes, errors, stops, limits, choices, open points.

#import "theme.typ": *

#let _key-and-text(args) = {
  let args = args.pos()
  if args.len() == 1 { (lower(plain(args.at(0))), args.at(0)) } else { (lower(args.at(0)), args.at(1)) }
}

/// A term where it is defined.
#let term(..args) = {
  let (key, body) = _key-and-text(args)
  [#metadata((key: key, text: body))<term>#html.dfn(id: "term:" + key, body)]
}

/// A term where it is used, linked to its definition.
#let t(..args) = {
  let (key, body) = _key-and-text(args)
  context if query(<term>).any(m => m.value.key == key) { to("term:" + key, class: "term", body) } else { missing(body) }
}

/// A reference to a chapter, section or appendix by its label. The title of the section shows when one points at it.
#let sec(name, capital: false) = context {
  let found = query(label(name))
  if found.len() > 0 {
    let it = found.first()
    let word = if it.supplement == [Appendix] { "appendix" } else if it.level == 1 { "chapter" } else { "section" }
    if capital { word = upper(word.first()) + word.slice(1) }
    to(name, class: "section", title: plain(it.body), [#word~#number-at(it.location())])
  } else { missing[section ⟨#name⟩] }
}

/// The same at the start of a sentence.
#let Sec(name) = sec(name, capital: true)

// An `aside` is informative, a `div` isn't. The role keeps the many asides out of the list of landmarks of a page.
#let _aside(class, name, body) = html.aside(class: class, role: "note", html.p(class: "label", name) + body)

/// Informative text.
#let note(body) = _aside("note", [Note], body)
/// An informative example.
#let example(body) = _aside("example", [Example], body)
/// What an implementation may choose.
#let choice(body) = html.div(class: "choice", html.p(class: "label")[Implementation choice] + body)

/// A place where the design left something open. Takes text with markup in quotes, or content.
#let open(body) = {
  let body = if type(body) == str { eval(body, mode: "markup") } else { body }
  [#metadata(body)<open-point>#context {
    let nth = query(selector(<open-point>).before(here())).len()
    html.div(class: "open", id: "open:" + str(nth), html.p(class: "label")[Open] + body)
  }]
}

/// Where the rule of a code stands that is the one with the number `index` in the text. The first one has the plain name.
#let rule-id(tag, code, index) = str(tag) + ":" + code + if index > 0 { "-" + str(index + 1) }

// A list with one entry. `site/lib/spec.mjs` joins those that follow each other.
#let _rule(class, id, word, what, body) = html.dl(class: "rules", html.div(class: class, id: id, {
  html.dt(html.span(class: "label", word) + [ ] + what)
  html.dd(body)
}))

#let _coded(tag, class, word, value) = [#metadata(value)#tag#context {
  let index = query(selector(tag).before(here())).filter(m => m.value.code == value.code).len() - 1
  _rule(class, rule-id(tag, value.code, index), word, to("code:" + value.code, html.code(value.code)), value.body)
}]

/// A program that is wrong, with the code of its diagnostic.
#let error-rule(code, severity: "error", body) = _coded(
  <error-rule>,
  severity,
  if severity == "error" [Error] else [Warning],
  (code: code, severity: severity, body: body),
)

/// What stops a running program.
#let stop-rule(code, body) = _coded(<stop-rule>, "stop", [Stops], (code: code, body: body))

/// A link to the first rule with this code.
#let code-ref(code) = context {
  let tag = (<error-rule>, <stop-rule>).find(tag => query(tag).any(m => m.value.code == code))
  if tag != none { to(rule-id(tag, code, 0), class: "code", html.code(code)) } else { missing(html.code(code)) }
}

/// The text of a name that is content or, in quotes, markup.
#let marked(what) = if type(what) == str { eval(what, mode: "markup") } else { what }

/// A limit that every implementation has. The body is the sentence that states it.
#let limit(what, value, body) = {
  [#metadata((what: what, value: value, body: body))<limit>]
  _rule("limit", "limit:" + lower(plain(what)), [Limit], html.span(class: "value", value), body)
}

/// A table of properties, collected into appendix B: rows of name, type, default and meaning.
#let props(owner, ..rows) = {
  let rows = rows.pos()
  [#metadata((owner: owner, rows: rows))<prop-rows>]
  let cell(it) = if type(it) == str { raw(it) } else { it }
  table(
    columns: 4,
    table.header[Property][Type][Default][Meaning],
    ..rows.map(row => row.map(cell)).flatten(),
  )
}
