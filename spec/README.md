# Mosaic language specification

The normative definition of Mosaic: grammar, types, layout and execution. It must agree with the interpreter; where they differ, one of them has a bug.
The design it restates is in [`docs/design`](../docs/design), and places where the design was silent are marked "Open" and listed at the end of the document.

```sh
make            # dist/index.pdf
make tables     # makes the tables in the appendices again after the library or the compiler changed
make check      # runs the grammar over the library, the examples and the text, checks the models, the tables and all references
```

This needs [Typst](https://typst.app) 0.14 or later, or Python with its package (`pip install typst`). `make check` always needs the package.

| Path | Content |
|---|---|
| `src/index.typ` | The document: cover, contents, chapters, appendices, index |
| `src/chapters/` | One file per chapter |
| `src/lib/spec.typ` | Notation for chapters. The top of the file explains every helper with an example |
| `src/lib/` | How it is done: page design, grammar, rules, collected lists |
| `check_grammar.py` | Reads the productions out of the chapters and runs them as a parser |
| `model/turns.py` | Chapter 14 and the tasks of chapter 15 as a small program, each algorithm one function |
| `model/check_turns.py` | Runs difficult programs and random ones on the model. `-v NAME` shows what one of them does, step by step |
| `model/layout.py` | Chapter 11 as a program: the boxes of a tree of views |
| `model/check_layout.py` | Compares it with the layout engine on random trees |
| `model/scenarios/` | The same programs in Mosaic, each with the lines that it must print. Every implementation has to pass them |
| `properties.py`, `diagnostics.py` | Make the tables of appendices B and C from the library, the crates and the design, in `src/generated/` (`make tables`) |
| `build.py` | Builds without the `typst` command, also single chapters (`--only 04`) and pictures of pages (`--png DIR`) |
| `assets/` | Fonts (Source Sans 3 and JetBrains Mono, both under the SIL Open Font License), banner, syntax highlighting |

## Writing

- Start a chapter with `#import "../lib/spec.typ": *` and give every section a label such as `<types-conversions>`.
- A rule about a wrong program is an `#error-rule`, with the code of its diagnostic. What stops a program is a `#stop-rule`. Appendices C and E are made from them.
- Mark programs as `mosaic` if the grammar must accept them, as `mosaic-error` if it must reject them, and as `mosaic-part` if neither should be checked.
- What an implementation may do as it likes is a `#choice`. Say what this one does in [`docs/design/choices.md`](../docs/design/choices.md), in a row for each.
- Where the design doesn't decide something, choose, write down the choice, and mark it with `#open`, which lists it at the end of the text. Once it is decided, the mark goes.
- Run `make check` before committing.
