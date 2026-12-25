// What is collected from the whole text: appendices and the index.

#import "theme.typ": *
#import "grammar.typ": grammar-text
#import "blocks.typ": *

/// All productions of a kind, in order.
#let all-productions(kind) = context {
  for m in query(<grammar-block>).filter(m => m.value.kind == kind) { grammar-text(m.value.text, mark: false) }
}

#let _by-code(tag) = {
  let codes = (:)
  for m in query(tag) {
    codes.insert(m.value.code, codes.at(m.value.code, default: ()) + (m,))
  }
  codes.pairs().sorted(key: p => p.at(0))
}

/// The numbers of the sections where the rules of one code stand, each once, as links to the rules themselves.
#let _places(tag, code, found) = {
  let shown = (:)
  for (i, m) in found.enumerate() {
    let number = number-at(m.location())
    if number not in shown { shown.insert(number, rule-id(tag, code, i)) }
  }
  shown.pairs().map(((number, id)) => to(id, class: "number", number))
}

#let _codes(tag, header, cell) = context {
  let codes = _by-code(tag)
  if codes.len() == 0 { return }
  table(
    columns: 3,
    table.header(..header),
    ..for (code, found) in codes {
      (cell(code, found), found.map(m => (m.value.body, m)).map(((body, m)) => {
        if m.value.at("severity", default: "error") != "error" { html.strong(class: "label")[Warning:] + [ ] }
        body
      }).join(parbreak()), _places(tag, code, found).join([, ]))
    },
  )
}

/// Appendix C. `site/lib/spec.mjs` makes the code of each row its id.
#let all-errors() = _codes(<error-rule>, ([Code], [Given when], [Section]), (code, found) => html.code(
  class: found.first().value.severity,
  code,
))

/// Appendix E.
#let all-stops() = _codes(<stop-rule>, ([Code], [Stops when], [Section]), (code, _) => html.code(class: "stop", code))

/// Appendix D.
#let all-limits() = context {
  let found = query(<limit>)
  if found.len() == 0 { return }
  table(
    columns: 4,
    table.header[What][Limit][Rule][Section],
    ..for m in found {
      let place = to("limit:" + lower(plain(m.value.what)), class: "number", number-at(m.location()))
      (marked(m.value.what), m.value.value, m.value.body, place)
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
  let section(loc) = str(query(selector(heading).before(loc)).last().label)
  table(
    columns: 5,
    table.header[Property][Of][Type][Default][Section],
    ..for r in rows.sorted(key: r => r.key) {
      let place = to(section(r.loc), class: "number", number-at(r.loc))
      (cell(r.row.at(0)), r.owner, cell(r.row.at(1)), cell(r.row.at(2)), place)
    },
  )
}

/// Open points in order.
#let all-open() = context {
  let found = query(<open-point>)
  if found.len() == 0 { return [There are none.] }
  table(
    columns: 2,
    table.header[Section][Choice made here],
    ..for (i, m) in found.enumerate() {
      (to("open:" + str(i + 1), class: "number", number-at(m.location())), m.value)
    },
  )
}

/// The index: terms, productions and codes, each with the numbers of its sections in place of pages.
#let whole-index() = {
  let part(title, entries) = {
    heading(level: 2, numbering: none, outlined: false, title)
    html.ul(class: "index", entries.map(it => html.li(it)).join())
  }
  // The whole entry is the link, so that there is more to hit with a finger.
  let single(id, name, loc) = to(id, name + [ ] + html.span(class: "number", number-at(loc)))
  context {
    part([Terms], query(<term>)
      .sorted(key: m => m.value.key)
      .map(m => single("term:" + m.value.key, m.value.key, m.location())))
    part([Productions], query(<grammar-name>)
      .sorted(key: m => lower(m.value))
      .map(m => single("grammar:" + m.value, html.code(m.value), m.location())))
    let codes(tag) = _by-code(tag).map(((code, found)) => (code, tag, found))
    part([Codes], (codes(<error-rule>) + codes(<stop-rule>)).sorted(key: it => it.at(0)).map(((code, tag, found)) => {
      to("code:" + code, html.code(code)) + [ ] + _places(tag, code, found).join([, ])
    }))
  }
}
