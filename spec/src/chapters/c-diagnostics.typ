#import "../lib/spec.typ": *
#import "../generated/codes.typ": other-codes

= Diagnostics <appendix-diagnostics>

Every code that this text names, with the rules that give it.
An error means that the program isn't valid; a warning doesn't.

== Codes with a rule <appendix-diagnostics-rules>

#all-errors()

== Other codes <appendix-diagnostics-others>

These codes are in use, but no rule of this text needs them. Most are given for programs that the grammar rejects anyway, when the mistake is a habit from another language, and say what to write instead.
An implementation may give the code #code-ref("syntax.expected") in their place, or codes of its own.
The table is made from the source of the reference implementation and the design by `spec/diagnostics.py`.

#table(
  columns: (auto, 1fr),
  table.header[Code][The right form],
  ..for (code, warning, meaning) in other-codes {
    (raw(code), if warning [Warning: #meaning] else { meaning })
  }
)
