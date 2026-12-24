#import "../lib/spec.typ": *

= Introduction <introduction>

Mosaic is a language for user interfaces.
A program describes what is on the screen as a function of its state, and what happens when someone uses it.
The same program runs on the web, on desktops and phones, and in a terminal.

== Scope <introduction-scope>

This text defines the language: which programs are valid, what they mean, how they are laid out on the screen, and how they run.
It is meant to be enough to write a second implementation that behaves like the first.

It defines the parts of the standard library that the language depends on: the types of literals, the built-in views, the universal arguments, the built-in events and services, and the operations marked `intrinsic`.
Everything else in the library is written in Mosaic, and its source is its definition.

It doesn't define commands, editors, the wording of messages, the formatter, or how fast anything is.

It describes version 0.1. Before version 1.0 any version may change anything.

== Conformance <introduction-conformance>

An #term[implementation] is anything that checks or runs Mosaic programs. A #term[program] is a package with its dependencies and the standard library.

A program is #term[valid] if no rule in this text makes it an error. An implementation conforms to this text if it does all of the following.

+ It accepts every valid program within the limits of #sec("appendix-limits").
+ It rejects every other program with at least one #t[error], and doesn't run it.
+ It runs valid programs so that their #t[observable behavior] is what this text says.
+ It documents what it chose where this text gives a choice.

A #term[diagnostic] is a message about a program. It has a code, such as `type.mismatch`, a severity, and a place in the source. The code has a stable meaning, given in #sec("appendix-diagnostics").

- An #term[error] makes the program not valid.
- A #term[warning] doesn't. An implementation must give the warnings that this text names, and may let its users turn them off or into errors.

An implementation may add diagnostics with codes of its own. An added one can't be an error in a valid program.

A program that runs may #term[stop]. It then ends with a code, a message and the place in the source that caused it. A program can't catch a stop. #Sec("appendix-stops") lists everything that stops a program.

=== Observable behavior <introduction-behavior>

The #term[observable behavior] of a program is the sequence of these things, in order:

- each frame: the views on the screen with their properties, places and sizes, and what assistive technology is told;
- each call of an operation of a built-in service or a foreign function that isn't `pure`, with its arguments;
- the stop, if there is one, with its code, message and place.

It depends only on the program and on what comes from outside: the events, the time at which each arrives, the size and settings of the window, and the answers of services and foreign functions.
With the same input from outside, a program behaves the same each time, in every conforming implementation, at every setting of `optimize`.
#Sec("apps-fidelity") says how far frames may differ between targets.

There is no undefined behavior. Whatever a valid program does is defined here, is a choice that this text names, or happens inside foreign code.
Foreign code can do anything that its platform allows. #Sec("interop-checks") says what is checked when it returns.

=== What an implementation may choose <introduction-choices>

A choice that an implementation has is always marked like this:

#choice[The text here says what may differ.]

Everything else is fixed. The time and memory that a program takes are never fixed, except that a budget in a spec can measure them.

== The interpreter and this text <introduction-interpreter>

The project has an interpreter, which is written to be simple rather than fast.
*The interpreter and this text must agree.* Each describes the same language, one as a program and one in words and rules.

Compilers and other backends are tested against the interpreter: the same program with the same input must have the same #t[observable behavior].

If the interpreter does something else than this text says, that is a defect, and the tests of the project decide which one is wrong. Both are then changed until they agree again. Until that happens, a program that depends on the difference has no defined meaning.

A question that this text leaves open by mistake is a defect too. Where the design of the language was silent and this text had to choose, it says so:

#block(inset: (left: 9pt, right: 8pt, y: 6pt), stroke: (left: 1.6pt + rgb("#e0a100")), fill: rgb("#fff9e8"), width: 100%, text(9.6pt)[*Open* #h(0.3em) What the design left out, and what was chosen here.])

The choice is normative like the rest of the text. All of them are listed at the end.

== The rules behind the language <introduction-rules>

#note[The language follows nine rules. They explain why it is as it is, and they are how to choose where something is missing.

+ Every claim is code. Specs, budgets and tests are typed expressions, never prose.
+ Every fast thing has a simple definition that it is checked against.
+ Local edits have local effects. Only the owner writes a state, everything attached to a view is written inside its parentheses, and nothing styles a view from elsewhere.
+ There are no hidden inputs. Time, randomness, files, network and shared state are declared.
+ Foreign code can be wrong without breaking a proof.
+ There is one behavior everywhere.
+ Only a person can weaken a spec.
+ There is one way to write each thing.
+ It looks familiar: close to Swift and to TypeScript with JSX.]

== How to read this text <introduction-reading>

Everything is normative, except headings and what is marked as a #text(weight: "semibold")[note] or an #text(weight: "semibold")[example]. Programs in the text are examples, also where no mark says so.

"Must" states what is required, "may" what is allowed, and "can't" what is impossible or forbidden. "Is an error" means that a program where it happens isn't valid. "Stops" means that it stops a running program.

A word in _*this style*_ is defined where it stands. In other places it is underlined with dots and leads back there.

The chapters go from the outside in. #Sec("lexical") and #sec("grammar") say what a program looks like.
Chapters 4 to 7 define the language without views: types, expressions, statements and declarations.
Chapters 8 to 13 define components, and what one sees and touches. Chapters 14 and 15 define how programs run.
The rest covers specs, kernels, foreign code, tests and apps. The appendices collect what is spread over the chapters.

== Notation <introduction-notation>

*Grammar.* #Sec("grammar-notation") explains the notation for productions.

*Programs.* `code` in a sentence or formula is program text. In formulas, letters such as $e$, $T$ and $x$ stand for any expression, type and name.

*Numbers.* Unless a type is named, arithmetic in this text is exact arithmetic with real numbers. $floor(x)$ is the largest integer that isn't above $x$. Where a rule speaks of `float` or binary64, each operation gives the exact result rounded as IEEE 754 says, to the nearest number, and to the even one of two that are equally near.

*Sequences and maps.* $[a, b, c]$ is a sequence, $[]$ is the empty one, and $s dot.c t$ is $s$ followed by $t$. The length is $|s|$. The first position is 0. For a map $m$, $m(k)$ is the value for the key $k$, $op("dom") m$ is the set of its keys, and $m[k |-> v]$ is $m$ with $v$ for $k$ and nothing else changed.

*Judgments.* A judgment is a statement that rules can establish. Its form is given in a box where it is introduced:

#judgment($Gamma tack e : T$)[In the environment $Gamma$, which gives the types of names, the expression $e$ has the type $T$.]

*Inference rules.* If everything above the line holds, then so does what is below it. The name of the rule stands to its right.
A judgment holds only if a finite number of rules establishes it.

#infer(
  name: "T-Not",
  $Gamma tack e : code("bool")$,
  $Gamma tack code("!") e : code("bool")$,
)

In words: `!e` has the type `bool` if `e` does.

*Transitions.* A machine is described by its configurations, in angle brackets, and by the steps between them. A condition for a step stands behind "if". Where no step is possible and the configuration isn't a final one, that is a defect of this text.

#step($conf(code("true") code("&&") e, sigma)$, $conf(e, sigma)$, name: "E-And")

In words: when the left side of `&&` is `true`, what remains is the right side, and the state $sigma$ stays as it is.

These two rules only show the notation. The real ones are in #sec("types") and #sec("expressions").

*Algorithms.* An algorithm is a list of numbered steps, done in order. An implementation may do anything that has the same result.

*Diagnostics and stops.* A rule about a wrong program names the code of its diagnostic, like the ones in #sec("lexical").

*Tables.* A table is normative like the text around it.
