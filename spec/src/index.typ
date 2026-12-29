#import "lib/spec.typ": *

// `--input only=04` compiles one chapter by the start of its file's name.
#let only = sys.inputs.at("only", default: none)

#let chapters = (
  "01-introduction",
  "02-lexical",
  "03-grammar",
  "04-types",
  "05-expressions",
  "06-statements",
  "07-declarations",
  "08-components",
  "09-views",
  "10-style",
  "11-layout",
  "12-text",
  "13-input",
  "14-execution",
  "15-async",
  "16-specs",
  "17-kernels",
  "18-interop",
  "19-tests",
  "20-apps",
  "21-space",
)

#let appendices = ("a-grammar", "b-properties", "c-diagnostics", "d-limits", "e-stops")

#show: specification

#let wanted(name) = only == none or name.starts-with(only)

#if only == none {
  cover([Mosaic language \ specification], [0.1, working draft], [The language, its layout and its execution, stated exactly])
  counter(page).update(1)
  heading(level: 1, numbering: none, outlined: false)[Contents]
  columns(2, gutter: 10mm, outline(title: none, depth: 2))
}

#for (i, name) in chapters.enumerate() {
  if wanted(name) {
    counter(heading).update(i)
    include "chapters/" + name + ".typ"
  }
}

#{
  set heading(supplement: [Appendix])
  for (i, name) in appendices.enumerate() {
    if wanted(name) {
      counter(heading).update(i)
      include "chapters/" + name + ".typ"
    }
  }
}

#if only == none {
  // Only while there are questions that nobody has decided.
  context if query(<open-point>).len() > 0 {
    heading(level: 1, numbering: none)[Open points]
    all-open()
  }

  heading(level: 1, numbering: none)[Index]
  whole-index()
}
