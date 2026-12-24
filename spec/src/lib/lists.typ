// What is collected from the whole text: appendices and the index.

#import "theme.typ": *
#import "grammar.typ": grammar-text
#import "blocks.typ": *

#let _page-number(loc) = numbering(if loc.page-numbering() == none { "1" } else { loc.page-numbering() }, ..counter(page).at(loc))

#let _page(loc) = link(loc, text(fill: muted, _page-number(loc)))

#let _where(loc) = link(loc, text(fill: blue, number-at(loc)))

/// The sections of several places, each once.
#let _places(found) = {
  let shown = ()
  for m in found {
    let number = number-at(m.location())
    if number not in shown.map(p => p.at(0)) { shown.push((number, m.location())) }
  }
  shown.map(p => _where(p.at(1))).join([, ])
}

#let _code(it, color) = text(font: mono, size: 0.86em, fill: color, it)

/// All productions of a kind, in order.
#let all-productions(kind) = context {
  for m in query(<grammar-block>).filter(m => m.value.kind == kind) {
    block(above: 0.9em, below: 0.9em, grammar-text(m.value.text, mark: false))
  }
}

#let _by-code(tag) = {
  let codes = (:)
  for m in query(tag) {
    codes.insert(m.value.code, codes.at(m.value.code, default: ()) + (m,))
  }
  codes.pairs().sorted(key: p => p.at(0))
}

/// Appendix C.
#let all-errors() = context {
  let codes = _by-code(<error-rule>)
  table(
    columns: (auto, 1fr, auto),
    table.header[Code][Given when][Section],
    ..for (code, found) in codes {
      (
        _code(code, if found.first().value.severity == "error" { red } else { amber }),
        for (i, m) in found.enumerate() {
          if i > 0 { parbreak() }
          if m.value.severity != "error" { text(fill: amber)[Warning: ] }
          m.value.body
        },
        _places(found),
      )
    },
  )
}

/// Appendix E.
#let all-stops() = context {
  let codes = _by-code(<stop-rule>)
  if codes.len() == 0 { return }
  table(
    columns: (auto, 1fr, auto),
    table.header[Code][Stops when][Section],
    ..for (code, found) in codes {
      (
        _code(code, purple),
        found.map(m => m.value.body).join(parbreak()),
        _places(found),
      )
    },
  )
}

/// Appendix D.
#let all-limits() = context {
  let found = query(<limit>)
  if found.len() == 0 { return }
  table(
    columns: (1fr, auto, 2fr, auto),
    table.header[What][Limit][Rule][Section],
    ..for m in found {
      let what = m.value.what
      (if type(what) == str { eval(what, mode: "markup") } else { what }, m.value.value, m.value.body, _where(m.location()))
    },
  )
}

/// Appendix B: every property of every table made with `#props`.
#let all-props() = context {
  let rows = ()
  for m in query(<prop-rows>) {
    for row in m.value.rows { rows.push((key: plain(row.at(0)), owner: m.value.owner, row: row, loc: m.location())) }
  }
  if rows.len() == 0 { return }
  let cell(it) = if type(it) == str { raw(it) } else { it }
  table(
    columns: (auto, auto, 1fr, auto, auto),
    table.header[Property][Of][Type][Default][Section],
    ..for r in rows.sorted(key: r => r.key) {
      (cell(r.row.at(0)), r.owner, cell(r.row.at(1)), cell(r.row.at(2)), _where(r.loc))
    },
  )
}

/// Open points in order.
#let all-open() = context {
  let found = query(<open-point>)
  if found.len() == 0 { return [There are none.] }
  table(
    columns: (auto, 1fr),
    table.header[Section][Choice made here],
    ..for m in found { (_where(m.location()), m.value) },
  )
}

/// The index: terms, productions and codes, in three columns.
#let whole-index() = {
  set text(9pt)
  set par(leading: 0.5em, justify: false)
  let part(title, entries) = {
    heading(level: 2, numbering: none, outlined: false, title)
    for (name, pages) in entries {
      block(above: 0.46em, below: 0.46em, grid(columns: (1fr, auto), column-gutter: 0.6em, name, pages))
    }
  }
  columns(3, gutter: 6mm, context {
    part([Terms], query(<term>).sorted(key: m => m.value.key).map(m => (m.value.key, _page(m.location()))))
    part([Productions], query(<grammar-name>)
      .sorted(key: m => lower(m.value))
      .map(m => (text(font: mono, 0.86em, m.value), _page(m.location()))))
    part([Codes], (_by-code(<error-rule>) + _by-code(<stop-rule>)).sorted(key: p => p.at(0)).map(((code, found)) => {
      let pages = found.map(m => m.location()).fold((), (seen, l) => if l.page() in seen.map(o => o.page()) { seen } else { seen + (l,) })
      (text(font: mono, 0.8em, code), pages.map(_page).join([, ]))
    }))
  })
}
