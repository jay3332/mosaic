// The document itself: headings, code, tables and formulas as elements of a page. `site/spec/spec.typ` says what this folder is.

/// Text of a content value, for keys and ids.
#let plain(it) = {
  if it == none { return "" }
  if type(it) == str { return it }
  if it.has("text") { return plain(it.text) }
  if it.has("children") { return it.children.map(plain).join("") }
  if it.has("body") { return plain(it.body) }
  if it == [ ] { return " " }
  if it.func() == smartquote { return "'" }
  ""
}

/// Whether a chapter counts with letters.
#let is-appendix(loc) = query(heading.where(level: 1, supplement: [Appendix]).before(loc)).len() > 0

/// The number of a heading at a location: `4.2`, or `A.1` in an appendix.
#let number-at(loc) = numbering(if is-appendix(loc) { "A.1" } else { "1.1" }, ..counter(heading).at(loc))

/// A link inside of the document. The names of ids have a kind in front, such as `term:cell`; `site/lib/spec.mjs` makes ids and
/// addresses of them, because only it knows on which page something ends up.
#let to(id, body, class: none, title: none) = {
  let attrs = (href: "#" + id)
  if class != none { attrs.insert("class", class) }
  if title != none { attrs.insert("title", title) }
  html.elem("a", attrs: attrs, body)
}

/// Something that the text refers to and that isn't there. It is shown, and `site/lib/spec.mjs` gives a warning.
#let missing(what) = html.span(class: "missing", what)

// The site has a cover and a list of contents of its own.
#let cover(..args) = none
#let outline(..args) = none
// Columns are for the style sheet to make.
#let columns(..args) = args.pos().last()
// Space in a line. It has to be a character, so that it also counts as space where the text is copied or read aloud.
#let h(..args) = sym.space.en

/// Rules for what Typst and the chapters make without the helpers.
#let page-design(body) = {
  set document(title: "Mosaic language specification")
  set text(lang: "en")
  set heading(numbering: "1.1", supplement: [Section])

  show heading: it => {
    // "Contents" is the only heading of this kind. The site has a list of its own.
    if it.level == 1 and not it.outlined { return }
    let id = if it.has("label") { str(it.label) } else { lower(plain(it.body)) }
    let number = if it.numbering != none { number-at(it.location()) }
    // On paper, "Chapter" and "Appendix" stand above the title.
    let word = if it.level > 1 { none } else if it.supplement == [Appendix] [Appendix ] else [Chapter ]
    html.elem("h" + str(it.level), attrs: (id: id), {
      if number != none { html.span(class: "number", word + number) + [ ] }
      it.body
    })
  }

  // Code. The generator of the site colors it, so only the language goes along. `data-kind` keeps what the specification says
  // about a program: whether the grammar must accept it, must reject it, or isn't asked.
  show raw.where(block: true): it => {
    let kind = if it.lang != none and it.lang.starts-with("mosaic") { (data-kind: it.lang) } else { (:) }
    let language = if it.lang == none { "text" } else if kind.len() > 0 { "mosaic" } else { it.lang }
    html.elem("pre", attrs: kind, html.code(class: "language-" + language, it.text))
  }
  // A short piece of code stays in one piece. A long one may be divided between two lines, or it would be wider than a phone.
  show raw.where(block: false): it => if it.text.clusters().len() < 24 { html.code(it.text) } else { html.code(class: "long", it.text) }
  show box: it => html.span(class: "whole", it.body)
  // Typst drops the weight of a text in HTML.
  show text.where(weight: "semibold"): it => html.strong(it)

  // What can be wider than a phone scrolls by itself.
  show table: it => html.div(class: "scroll", it)
  show math.equation.where(block: true): it => html.div(class: "scroll", it)
  body
}
