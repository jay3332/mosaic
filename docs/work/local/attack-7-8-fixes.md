# Corrections for chapters 7 and 8: what ends the compiler, and a fix that breaks a right program
Status: working
Updated: 2026-12-25 14:42 UTC
Paths: `crates/mosaic_check/src/comps/rules`, `src/comps/services`, `src/body/names.rs`, `src/body/mod.rs`, `tests/cases`, and this report

The three findings of [`attack-7-8.md`](attack-7-8.md) that the board asked for first. The others follow on `local/attack-7-8-fixes-2` and further branches.

## Done

| Finding | What was wrong | Now |
| --- | --- | --- |
| 7-8.1 | A function of a component that shows itself, as a tree does, let `mosaic check` run until its stack was full. The finding named the rule for accessible names (`labels.rs`). The same endless walk was in the rules for keys (`keys.rs`), for content that can be too small (`floors.rs`) and for services (`services/mod.rs`), and the default of a property that shows its own component did it too | Each of these walks goes into a function or a default once. What the second visit would find is what the first one is finding |
| 7-8.6 | A function with type parameters of its own, in a component with some, got those of the component in their place. The program was refused, or it ran with the wrong type | A call gives the function the type parameters of its component only, and finds its own ones from the arguments |
| 7-8.8 | A function of a library that needs a context counted its hidden parameter as a use of a second definition at the same place. So `mosaic fix` renamed or removed what another module still used | The hidden parameter has no definition and no reference |

Cases, each failed before: `components.txt` "functions and defaults that show themselves", `views.txt` "a loop over views of functions that show each other", `floors.txt` "content of a function that shows itself", `services.txt` "a service behind functions and defaults that show themselves", `generics.txt` "functions of components and services with type parameters of their own" and "… that are given the wrong type parameter", `names.txt` "functions of a library that need a context".

`keys.rs` belongs to another task by now. I was in the middle of it, and it is the same correction, so it is here.

## How it was tested

## Questions
None.

## For others
**`attack-9-10`**, two sentences for findings that are theirs now:

- 7-8.18, 10-style.typ after "Its expressions see the parameters, the properties of the component by their names, tokens, and names of the module.": "The name of a property has the value that it has without this template: that of an argument of the call, otherwise that of a template before it, otherwise the default. What the same template sets doesn't count."
- 7-8.52, 14-execution.typ, the row about `consume` of a context: "What the provider's expression gave last. It is set when the provider's views are updated." And 08-components.typ, where `provide` for a context is described: "At the first `provide` for this context, the value is what its expression gave when these views were updated last."

**`attack`** (`local/attack-fix-syntax`), what I had prepared for the parser before these findings went there:

- 7-8.32: one function `declare_names(pattern)`, called where a `let`, a `for` and a condition have their pattern, and another one for an arm of `match` that leaves a word at its top to the checker, because that can be a case. The rule can't be asked for behind `as` in an import: names of `extern` blocks have any form there, and only the checker knows what a name is.
- 7-8.82: the parser remembers names that it accepted elsewhere, those of `extern` blocks and imports. `naming.case` has no fix for a word that is one of these, or that is written in a second wrong form in the same file. It leaves out words behind `.` and labels when it looks for upper case.
- 7-8.75: one function for the `=` of `provide`, in components and in `app`: `:=` as for other names, a type followed by `=` gets the certain fix that removes it, and `: {` gets one message.
- 7-8.81: `consume a.size` gets one message, "a service or context is consumed by its name alone", with the note "If it is in another module: `import a.{size}`, then `consume size`.", and keeps the last name, so that nothing follows from it.
- 7-8.69, after 07-declarations.typ's table of forms: "`_` at the beginning doesn't count here. A name from a script without upper-case letters fits both rows."
- 7-8.70, `name.duplicate`: leave out "or pattern".
- 7-8.77, chapter 6, a second limit: "Instances inside each other: at least 200", and the message "too many calls or components inside each other" in `go_deeper` (`crates/mosaic_interp/src/exec.rs`).

**Whoever has `rules/endless.rs`**: a component whose default always shows itself gets no `component.endless`. It ends at run time with `program.too_deep`: `component Own { property content: View = Own(); Row { content } }`.
