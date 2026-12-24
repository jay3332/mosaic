// The notation of the specification for the web.
//
// The chapters in `spec/src/chapters` use the notation that `spec/src/lib/spec.typ` explains, and that one is made for paper.
// `site/lib/spec.mjs` compiles a copy of the chapters with the files of this folder in place of `spec/src/lib`. So every helper that a
// chapter uses has to be here under the same name and with the same arguments. A new one that is missing stops the build of the site.
//
// The files have the names of those that they replace. They write elements with classes and nothing about looks: that is the matter of
// the style sheet. What a page needs besides, such as addresses, comes from `site/lib/spec.mjs`.

#import "theme.typ": columns, cover, h, outline, page-design, plain
#import "grammar.typ": grammar-block, nt
#import "blocks.typ": Sec, choice, code-ref, error-rule, example, limit, note, open, props, sec, stop-rule, t, term
#import "notation.typ": algorithm, code, conf, infer, judgment, rule, rules, sem, step
#import "lists.typ": all-errors, all-limits, all-open, all-productions, all-props, all-stops, whole-index

/// The template, used once in `index.typ`.
#let specification(body) = {
  show: page-design
  show raw.where(block: true, lang: "grammar"): it => grammar-block(it.text, "grammar")
  show raw.where(block: true, lang: "lexical"): it => grammar-block(it.text, "lexical")
  body
}
