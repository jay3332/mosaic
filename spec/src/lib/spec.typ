// Everything a chapter needs. Start each chapter with
//
//     #import "../lib/spec.typ": *
//
// # Structure
//
// A chapter is one level-1 heading with a label, then sections. Labels are the chapter's name, then the section's:
//
//     = Types <types>
//     == Implicit conversions <types-conversions>
//
// `#sec("types-conversions")` refers to it: "section 4.15"; `#Sec(…)` is for the start of a sentence. Both also work before the
// label exists: the text is then red, and `python3 spec/build.py --check` lists it. Everything is normative except headings,
// `#note` and `#example`.
//
// In Typst a `;` directly after `#sec("…")`, `#t[…]` and the like disappears. Write a full stop, or `\;`.
//
// # Terms
//
//     A #term[turn] is one run of the program.                defines "turn"; the index finds it
//     A #term("cell")[cell, or slot,] holds a value.          defines "cell", with other words shown
//     Each #t[turn] ends. All #t("turn")[turns] end.          links back to the definition
//
// Don't define a term inside a rule, limit or open point: those are repeated in the appendices.
//
// # Grammar
//
//     ```grammar
//     WhileStmt = "while" <head> Conditions Block
//     ```
//
// A code block marked `grammar` (productions over tokens) or `lexical` (over characters, chapter 2 only). Each production
// starts at the left edge, and more lines of it are indented; up to 84 characters fit on a line. Names link to their
// definitions, and appendix A and the index are made from these blocks. `spec/check_grammar.py` runs them. `#nt("WhileStmt")` is a link in running text.
//
// # Programs
//
//     ```mosaic          is checked: a module, or a part of a component or function, that the grammar must accept
//     ```mosaic-error    is checked: the grammar must reject it
//     ```mosaic-part     is not checked: a fragment, or a program that is wrong for another reason than its syntax
//
// Up to 86 characters fit on a line, 83 in an example.
//
//     #example[Two rows. ```mosaic … ```]                     informative
//     #note[Why it is so.]                                    informative
//
// # Rules about programs
//
//     #error-rule("type.mismatch")[The type of an argument doesn't fit its parameter.]        → appendix C and the index
//     #error-rule("style.literal", severity: "warning")[A literal where a token belongs.]
//     #stop-rule("turn.endless")[A turn needs more than 100 rounds.]                          → appendix E and the index
//     #limit("rounds in a turn", "100")[A turn has at most 100 rounds.]                       → appendix D
//     #code-ref("type.mismatch")                                                              a link to the first rule with that code
//     #choice[An implementation may cache the result.]
//     #open("The design doesn't say what `4kb` is. Here `1kb` is 1000 bytes.")                → the list of open points
//
// # Judgments and inference rules
//
//     #judgment($Gamma tack e : T$)[In the environment $Gamma$, the expression $e$ has type $T$.]
//
//     #infer(name: "T-And",
//       $Gamma tack a : code("bool")$, $Gamma tack b : code("bool")$,
//       $Gamma tack a code("&&") b : code("bool")$)
//
// The last part is the conclusion. `#rules(infer(inline: true, …), infer(inline: true, …))` puts small ones next to each
// other. `#rule("T-And")` is a link to one.
//
// In formulas, `code("…")` is program text, `conf(e, sigma)` a configuration in angle brackets and `sem(e)` the meaning of
// `e` in double brackets. A space around `code("…")` is kept, so an optional type is `$T#code("?")$`, and a list is
// `$#code("List<")T#code(">")$`.
//
// # Transitions
//
//     #step($conf(code("if true") b, sigma)$, $conf(b, sigma)$, name: "E-If", when: $b != code("none")$)
//
// # Algorithms
//
//     #algorithm("Widths of a row", takes: [a width $w$], gives: [a width for each child])[
//       + Start each child at its base.
//       + If the sum is below $w$:
//         + share the rest.
//     ]
//
// # Tables
//
// `#table(columns: (auto, 1fr), table.header[A][B], …)` has the look of the document. Properties go into appendix B with
//
//     #props("Row", ("gap", "px", "0px", [Space between children.]), ("align", "Align", ".center", [Placement across.]))

#import "theme.typ": blue, cyan, faint, green, ink, line, muted, page-design, cover, paper, plain, purple, red, tiles
#import "grammar.typ": grammar-block, nt
#import "blocks.typ": Sec, choice, code-ref, error-rule, example, limit, note, open, props, sec, stop-rule, t, term
#import "notation.typ": algorithm, code, conf, infer, judgment, rule, rules, sem, step
#import "lists.typ": all-errors, all-limits, all-open, all-productions, all-props, all-stops, whole-index

/// The template, used once in `index.typ`.
#let specification(body) = {
  show: page-design
  // `--input plain=true` leaves out the highlighting, for when the syntax file is broken.
  set raw(syntaxes: if sys.inputs.at("plain", default: "false") == "true" { () } else { "/assets/mosaic.sublime-syntax" })
  show raw.where(block: true, lang: "grammar"): it => grammar-block(it.text, "grammar")
  show raw.where(block: true, lang: "lexical"): it => grammar-block(it.text, "lexical")
  show raw.where(block: true, lang: "mosaic-part"): it => raw(it.text, lang: "mosaic", block: true)
  show raw.where(block: true, lang: "mosaic-error"): it => block(
    width: 100%,
    stroke: (left: 1.6pt + red.lighten(30%)),
    raw(it.text, lang: "mosaic", block: true),
  )
  body
}
