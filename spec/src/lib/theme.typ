// Colors, fonts and the page design. Chapters don't need anything from here directly.

#let ink = rgb("#1c1e26")
#let muted = rgb("#6b7080")
#let faint = rgb("#a3a8b5")
#let line = rgb("#dfe2e9")
#let paper = rgb("#f6f7fa")

// From the banner, darkened where they are used for text.
#let blue = rgb("#4a4dc4")
#let cyan = rgb("#0b7f98")
#let purple = rgb("#8a4f9f")
#let green = rgb("#2f7f4d")
#let red = rgb("#b3363e")
#let amber = rgb("#9a6200")
#let tile = (rgb("#2bc0de"), rgb("#bb69c0"), rgb("#52b871"), rgb("#585ade"), rgb("#9a63c5"))

#let sans = ("Source Sans 3",)
#let mono = ("JetBrains Mono", "DejaVu Sans Mono")

#let code-size = 8.3pt

/// Text of a content value, for keys and labels.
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

/// The number of a heading at a location: `4.2`, or `A.1` in an appendix.
#let number-at(loc) = {
  let counts = counter(heading).at(loc)
  if query(heading.where(level: 1, supplement: [Appendix]).before(loc)).len() > 0 { numbering("A.1", ..counts) } else {
    numbering("1.1", ..counts)
  }
}

/// A line of tiles, as in the banner.
#let tiles(width: 5pt, gap: 1.6pt) = box(stack(dir: ltr, spacing: gap, ..tile.map(c => rect(
  width: width,
  height: width,
  radius: 1.2pt,
  fill: c,
  stroke: none,
))))

#let running-head() = context {
  let here-page = here().page()
  let all = query(heading.where(level: 1))
  // No head on pages where a chapter starts.
  if all.any(h => h.location().page() == here-page) { return }
  let before = all.filter(h => h.location().page() < here-page)
  if before.len() == 0 { return }
  let chapter = before.last()
  let sections = query(heading.where(level: 2)).filter(h => (
    h.location().page() <= here-page and h.location().page() >= chapter.location().page()
  ))
  // The section that the page starts with, or the first one on it.
  let earlier = sections.filter(h => {
    let place = h.location().position()
    place.page < here-page or place.y < 36mm
  })
  let section = if earlier.len() > 0 { earlier.last() } else if sections.len() > 0 { sections.first() }
  set text(8.5pt, fill: muted)
  let named(it) = {
    if it.numbering != none {
      text(weight: "semibold", number-at(it.location()))
      h(0.6em)
    }
    it.body
  }
  grid(
    columns: (1fr, auto),
    align: (left, right),
    named(chapter), if section != none { named(section) },
  )
  v(-5pt)
  std.line(length: 100%, stroke: 0.4pt + line)
}

#let running-foot() = context {
  set text(8.5pt, fill: muted)
  grid(
    columns: (1fr, auto),
    [Mosaic language specification], text(weight: "semibold", counter(page).display()),
  )
}

#let cover(title, version, status) = page(
  margin: 0pt,
  header: none,
  footer: none,
  {
    // The banner has a margin of its own.
    pad(left: 22mm, right: 26mm, top: 28mm, image("/assets/banner.svg", width: 100%))
    pad(x: 28mm, top: 20mm, {
      text(33pt, weight: "bold", title)
      v(-3mm)
      text(15pt, fill: muted, status)
      v(12mm)
      set text(10.5pt)
      grid(
        columns: (28mm, 1fr),
        row-gutter: 3.2mm,
        text(fill: muted)[Version], version,
        text(fill: muted)[Project], link("https://github.com/jay3332/mosaic"),
      )
    })
  },
)

/// The whole document: page, text, headings, code and tables.
#let page-design(body) = {
  set document(title: "Mosaic language specification", author: "The Mosaic project")
  set page(
    paper: "a4",
    margin: (left: 30mm, right: 24mm, top: 27mm, bottom: 24mm),
    header: running-head(),
    footer: running-foot(),
    header-ascent: 9mm,
  )
  set text(font: sans, size: 10.3pt, fill: ink, lang: "en", hyphenate: false)
  set par(leading: 0.62em, spacing: 0.95em, linebreaks: "optimized")
  set list(marker: text(fill: faint)[•], indent: 0.2em, body-indent: 0.55em, spacing: 0.62em)
  set enum(indent: 0.2em, body-indent: 0.55em, spacing: 0.62em)
  show link: it => if type(it.dest) == str { text(fill: blue, it) } else { it }

  // Headings. The number hangs in the margin.
  set heading(numbering: "1.1", supplement: [Section])
  show heading: it => {
    let sizes = (24pt, 14.5pt, 11.5pt, 10.3pt)
    let above = (0pt, 2.1em, 1.7em, 1.4em)
    let below = (9mm, 0.85em, 0.8em, 0.7em)
    let level = calc.min(it.level, 4) - 1
    if level == 0 { pagebreak(weak: true) }
    let number = if it.numbering != none { number-at(it.location()) }
    set text(sizes.at(level), weight: if level == 0 { "bold" } else { "semibold" }, hyphenate: false)
    set par(leading: 0.45em, justify: false)
    block(above: above.at(level), below: below.at(level), sticky: true, {
      if level == 0 {
        v(6mm)
        if number != none {
          text(11pt, weight: "semibold", fill: muted, if it.supplement == [Appendix] { [Appendix ] } else { [Chapter ] } + number)
          v(1mm)
        }
        it.body
        v(-2mm)
        tiles()
      } else {
        if number != none {
          place(dx: -20mm, box(width: 17mm, align(right, text(fill: faint, weight: "semibold", number))))
        }
        it.body
      }
    })
  }

  // Code.
  show raw: set text(font: mono, features: (calt: 0))
  // Typst makes raw text 0.8 times as large as the text around it.
  show raw.where(block: false): set text(1.08em, fill: rgb("#30333f"))
  show raw.where(block: false): it => if it.text.len() < 24 and " " not in it.text { box(it) } else { it }
  show raw.where(block: true): it => {
    set text(code-size)
    set par(leading: 0.6em, justify: false)
    block(width: 100%, fill: paper, radius: 3pt, inset: (x: 9pt, y: 8pt), above: 1em, below: 1em, it)
  }

  // Tables.
  set table(
    stroke: (_, y) => (bottom: 0.5pt + line, top: if y == 0 { 0.5pt + line }),
    inset: (x: 5pt, y: 4.2pt),
    align: left + top,
  )
  show table: set text(9.3pt)
  show table: set par(leading: 0.52em, justify: false)
  show table.cell.where(y: 0): set text(weight: "semibold")
  show table: it => block(above: 1.1em, below: 1.2em, it)

  show math.equation: set text(font: "New Computer Modern Math")
  show math.equation.where(block: true): set block(above: 1.1em, below: 1.1em)

  // A short table stays on one page.
  show table: it => layout(size => {
    if measure(width: size.width, it).height < 55mm { block(breakable: false, it) } else { it }
  })

  show outline.entry: it => {
    let top = it.level == 1
    let target = it.element.location()
    set text(9.6pt, weight: if top { "semibold" } else { "regular" })
    block(above: if top { 1.3em } else { 0.6em }, below: 0.6em, sticky: top, link(target, grid(
      columns: (8mm, 1fr, auto),
      column-gutter: 1mm,
      if it.element.numbering != none { text(fill: if top { ink } else { muted }, number-at(target)) },
      it.element.body,
      text(fill: if top { ink } else { muted }, weight: "regular", it.page()),
    )))
  }
  body
}
