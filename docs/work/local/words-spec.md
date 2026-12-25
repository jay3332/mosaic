# Proposal for the specification: texts in several languages

From [`words`](words.md). It describes what the checker does. The first part goes into chapter 4 after *Text and colors*, the second into chapter 7 after *Constants*, with `language` in the table of `mosaic.toml`:
``[`language`], [`"en"`], [the language that the texts of the package are written in (#sec("declarations-languages"))],``

`spec/diagnostics.py` finds the ten codes in these rules then, instead of listing them as "only in the design".

```typst
=== Texts for people <types-words>

`Words` is another name for `string`, and the same type everywhere. As the type that is expected of an expression (#sec("types-generics")), it also says that a literal is read by people. A #term[text for people] is a literal of which `Words` is expected, directly or in a part of a type such as `List<Words>`, and in which at least one letter stands outside of its holes.

A `Text` that has several children is one text for people. In it, each `Span` or `Link` is a #term[mark] with a number, counted from 1.

`raw "…"` (#nt("RawText")) is never a text for people.

`s.by(c)` is `s`. If `s` is a text for people, its translations can choose by $c$, whose type is `bool` or an enum without payloads.

#error-rule("language.by")[`by` stands after something else than a string in quotes, or its argument has another type.]

== Languages <declarations-languages>

A package speaks the language that `language` in its `mosaic.toml` names, and each one for which there is a file `languages/<tag>.toml` next to `mosaic.toml`. `<tag>` is a language tag of BCP 47 without extensions.

#error-rule("language.unknown")[CLDR has no data for the language of a file, or for the one that `language` names.]

Such a file is a TOML file. Each key is a text for people as the program writes it, where spaces inside of `${…}` don't count and marks are written `<1>…</1>`. The key of a table at the top that is written with a header is the name of a component, function, type, service or constant, and what stands in the table counts only for texts inside of its declaration. There, the empty key stands for the text that has the name of the table.

A #term[translation] is a string with holes and marks of its key, or a table of forms. An empty string, and a table without entries, is no translation.

*What is shown.* A text for people is evaluated in a language $l$: the one of `locale` where it is evaluated. Its holes are evaluated first, once and in their order, also those that the translation leaves out. The translation is the first one that is found
+ in the file of $l$, or without one in that of the nearest language above it, first in the table of the innermost declaration around the text and then at the top,
+ in the files of the languages above that one in the same way (`es-MX`, `es-419`, `es`).
Without one, the text is shown as the program has it.

*Forms.* The keys of a table of forms are whole numbers, categories of CLDR's plural rules (`zero`, `one`, `two`, `few`, `many`, `other`), and names of the cases of what `by` gives, or `true` and `false`. The number that chooses is the only hole with a number, or the one that the table names: `{ "$done" = { one = …, other = … } }`. A hole has a number if it is an `int`, or an `int` or `float` with `text()` or `compact()`. Forms can stand in forms.

The entry for exactly this number is taken, if there is one. Otherwise it is the one for its category in $l$, by the digits that the text shows: "1.0" isn't "1". Otherwise it is `other`. Of the cases of an enum, `other` is taken for those that have no entry.

#error-rule("language.form")[A form that the language doesn't have; no form for a category that whole numbers up to 1000 have in the language, or, for a number with digits after the point or a short one, that such numbers have; forms for a hole without a number; or a translation without forms where the text has them in the language of the program and this language has more than one.]
#error-rule("language.hole")[A hole that the key doesn't have. It is a warning if a hole is left out, except in a form for only one number.]
#error-rule("language.mark")[A mark that the key doesn't have, that stands twice or in another one, or that isn't closed. It is a warning if one is left out.]

#error-rule("language.missing", severity: "warning")[A text for people without a translation, once for each language with a file.]
#error-rule("language.unused", severity: "warning")[A key that no text of the program has.]
#error-rule("language.plain", severity: "warning")[A literal that is given to a `Words` on a way through a `string`, so that it isn't translated.]
#error-rule("language.pieces", severity: "warning")[Several texts for people are put together: with `+`, in a hole, or as a `Text` whose parts depend on a condition.]
#error-rule("language.number", severity: "warning")[A hole of a text for people has a `float`, `Date`, `Time`, `Instant` or `Duration` without a function that writes it in the language.]

The warnings are only given for a package with `language` or with a file for a language.
```
