#import "../lib/spec.typ": *

#let words(..it) = it.pos().map(raw).join(h(0.75em))

= Lexical structure <lexical>

This chapter turns the bytes of a file into a list of tokens.
Only #sec("grammar") uses the tokens; nothing in this chapter depends on what a name means.

== Source text <lexical-source>

A program is written in files whose names end in `.mos` or `.mosaic`, which mean the same. Each file is one #term[module].

A file is a sequence of bytes that must be valid UTF-8.
It is read as a sequence of #term("character")[characters]. In this text a character is always a Unicode scalar value: a number from 0 to 10FFFF in base 16, without D800 to DFFF.
If the first character is U+FEFF, the byte order mark, it is left out.

#error-rule("syntax.encoding")[The bytes aren't valid UTF-8. The place is the first byte that can't be read, and no other error is given for the file.]
#error-rule("syntax.file_size")[The file has 2#super[32] bytes or more.]
#limit("Size of a file", "4 GiB − 1 byte")[An implementation accepts files of up to 2#super[32] − 1 bytes, as far as its memory allows.]

No character is changed or normalized.
Two names are the same exactly if they have the same characters in the same order: `é` as one character and `é` as a letter with an accent after it are two names, and so are a name with a Latin `a` and one with a Cyrillic letter that looks the same.
A name stays as it is written, because the tables that would change it grow with each version of Unicode. Where one looks like another, there is a warning.

#error-rule("syntax.character", severity: "warning")[A name isn't in the composed form of Unicode, Normalization Form C. Or it has Latin letters and also Cyrillic or Greek ones, and each of these looks like a Latin one. Or it has a character that nobody sees, such as U+200D, and that doesn't join two letters of a script that needs it.]
#choice[An implementation may use any version of Unicode for these warnings, and decides which letters look like Latin ones. A letter that it doesn't know gives none.]

== Reading characters <lexical-notation>

Productions in this chapter have the notation of #sec("grammar-notation"), but match characters instead of tokens.
Nothing is skipped between the parts of a production.
In addition, `"…"` matches these characters one after the other, where `\"` is a quotation mark and `\\` a backslash.
`[…]` matches one character of a set: `a-z` in it is a range, and `\n`, `\r`, `\t`, `\\` stand for a line feed, a carriage return, a tab and a backslash. `? … ?` says in words what is matched.

A file is read from its start to its end. At each place:

+ If #nt("space") matches, what it matched is skipped.
+ Otherwise, if the previous token is `.` or `?.` and touches this place, and #nt("index") matches, that is the next token.
+ Otherwise #nt("token") must match, and what it matched is the next token.

```lexical
token         = word | "_" | number | char | color | string | interpolated | symbol
space         = [ \t]+ | line-break | line-comment | block-comment
line-break    = [\n] | [\r] [\n]

xid-start     = ? a character with the Unicode property XID_Start ?
xid-continue  = ? a character with the Unicode property XID_Continue ?
upper         = ? a character with the Unicode property Uppercase ?
any-character = ? any character ?
```

#error-rule("syntax.character")[Neither #nt("space") nor #nt("token") matches, and no other rule in this chapter applies. Examples are `@`, a `$` outside a string, a backslash, a no-break space, and a carriage return without a line feed after it.]

#choice[The Unicode properties are those of version 16.0 or a later one. Later versions only add letters.]

Every token knows whether a #nt("line-break") stands between it and the token before it, and whether it touches that token, which means that nothing stands between them.
A line break inside a block comment counts, and so does the start of the file. A line break inside a string literal does not.

== Comments <lexical-comments>

```lexical
line-comment  = "//" (!line-break any-character)*
block-comment = "/*" (block-comment | !"*/" any-character)* "*/"
```

Block comments nest, so a piece of code that has comments can itself be put in one.
Text that turns the direction of what is shown has to turn it back before the comment ends; #sec("lexical-direction") says how.

A line comment can't hold a carriage return, U+0085, U+2028 or U+2029: some editors begin a new line there, and show the rest of the comment as code. The carriage return of a #nt("line-break") isn't a part of the comment.

#error-rule("syntax.character")[A line comment holds a carriage return, U+0085, U+2028 or U+2029.]

#error-rule("syntax.unclosed_comment")[A block comment isn't closed before the end of the file.]
#error-rule("syntax.comment")[A line comment starts with `#`, as in other languages.]

A #term("documentation comment")[documentation comment] is a line comment that starts with `///` but not with `////`, and before which only white space stands on its line, or a `{`.
All documentation comments between a token and the next one belong to the declaration that starts there: an item, a member, a field, a case, a token of a theme, or a function.
Its documentation is their text in order, joined by line breaks, where the text of a comment is what follows `///` without one space at its start and without white space at its end.
A documentation comment before anything else has no effect.

A comment that starts with `//!` documents the module. It must stand before the first token of the file.

#error-rule("syntax.module_doc")[A comment that starts with `//!` stands after the first token.]

Comments have no other effect on a program.

== Words <lexical-words>

```lexical
word          = xid-start xid-continue* | "_" xid-continue+
name          = !(hard-keyword !xid-continue) word
upper-name    = &upper name
lower-name    = !upper name
hard-keyword  = "let" | "var" | "func" | "return" | "if" | "else" | "match" | "case"
              | "for" | "in" | "while" | "break" | "continue" | "import" | "export"
              | "struct" | "enum" | "trait" | "extend" | "const" | "true" | "false"
              | "none" | "async" | "await" | "defer" | "is" | "spawn"
```

A word is a letter or `_` with letters, digits and `_` after it, in any script. `_` alone is not a word.

A word is one token. #nt("name"), #nt("upper-name") and #nt("lower-name") are the words that match these productions, and #nt("hard-keyword") lists the 28 #term("hard keyword")[hard keywords].
A name that starts with `_` is a #nt("lower-name"). So is one from a script without upper-case letters.

*Contextual keywords* have a meaning only where #sec("grammar") names them, and are names everywhere else.
Where a word could be read as a keyword and as a name, the productions in #sec("grammar") say which one is tried first.

#table(
  columns: (auto, 1fr),
  table.header[Where][Contextual keywords],
  [Items], words("component", "service", "context", "template", "theme", "layout", "draw", "gesture", "platform", "extern", "kernel", "test", "explore", "app", "type"),
  [Members], words("property", "event", "state", "computed", "consume", "watch", "mount", "semantics", "page", "spec", "given", "assert", "budget"),
  [Members and functions], words("private", "static", "mutating", "pure", "intrinsic", "needs"),
  [Statements], words("provide", "expect", "go", "key"),
  [Expressions], words("forall", "exists", "where", "render", "with", "at"),
  [Arguments and style], words("on", "use", "when", "set", "bind", "raw"),
  [Foreign code and kernels], words("out", "keep", "close", "cancel", "reference", "impl", "verify"),
  [Imports, exploration and apps], words("as", "vary", "across", "judge", "targets", "route", "window"),
)

#example[Contextual keywords as names.
```mosaic
import std.ui.{Button}

component Player {
  state state = "idle"
  computed key = state.count
  Button(on click => state = "on", when: key > 2) { state }
}
```
]

== Numbers <lexical-numbers>

```lexical
number        = (hexadecimal | binary) !(xid-continue | "%")
              | decimal (unit | !xid-continue)
index         = [0-9]+
decimal       = !("0x" | "0b" xid-continue) digits ("." digits)? ([eE] [+\-]? digits)?
digits        = [0-9] ("_"? [0-9])*
hexadecimal   = "0x" hex-digit ("_"? hex-digit)*
hex-digit     = [0-9a-fA-F]
binary        = "0b" [01] ("_"? [01])*
unit          = "%"
              | ("px" | "fr" | "deg" | "ms" | "min" | "s" | "h" | "x" | "b" | "kb" | "mb" | "gb")
                  !xid-continue
```

A number starts with a digit; `.5` isn't one. A `.` belongs to a number only if a digit follows it, so `2.abs()` calls a function of `2`, and `1..5` is a range.
`_` can stand between two digits and nowhere else, and doesn't change the value.
A sign is not part of a number.

#error-rule("syntax.number")[A number has a `_` that isn't between two digits, `0x` without a digit of its base after it, `0b` in front of another letter or digit than `0` and `1`, a unit after a number in base 16 or 2, or a value that is too large; or a number with `b`, `kb`, `mb` or `gb` doesn't give a whole number of bytes.]
#error-rule("syntax.unit")[A word that isn't a unit touches the end of a number, as in `1.5em`.]

*Integers.* A number without fraction, exponent and unit is an integer literal. Its value is exact.
It must be less than 2#super[64]. #Sec("types-numbers") gives its type and says when it is out of range for that.
A `-` directly before an integer literal takes part in that check, so `-2147483648` is an `int`.

*Other numbers.* A number with a fraction or an exponent and without a unit is a `float`. Its value is the binary64 number closest to what is written; if two are equally close, the one whose last bit is 0. It must be finite.

*Units.* A unit makes the number a value of another type.
A number without fraction and exponent must be less than 2#super[64] also in front of a unit: `99999999999999999999px` is the error `syntax.number`, and `1e20px` says the same on purpose.
The number is first read as a `float`, also if it is written as an integer. Then one operation in binary64 gives the value. Bytes are counted exactly.

#table(
  columns: (auto, auto, 1fr, auto),
  table.header[Unit][Type][Value][Example],
  [`px` `fr` `deg`], [`px` `fr` `deg`], [the number], [`16px`],
  [`ms`], [`Duration`], [the number, in milliseconds], [`300ms`],
  [`s` `min` `h`], [`Duration`], [the number × 1000, × 60 000, × 3 600 000], [`1.5s` is `1500ms`],
  [`%`], [`Ratio`], [the number ÷ 100], [`50%` is 0.5],
  [`x`], [`Ratio`], [the number], [`1.2x` is 1.2],
  [`b`], [`ByteSize`], [the number, in bytes; it must be whole], [`1b`],
  [`kb` `mb` `gb`], [`ByteSize`], [the number × 1000, × 1 000 000, × 1 000 000 000, in bytes; it must be whole], [`4kb` is 4000 bytes],
)

A number of bytes that isn't whole, such as `0.0001kb`, is the error `syntax.number`. One outside the range of `int64` is `number.range`.
The value of a number with another unit must be finite, too. Otherwise it is the error `number.range`.

*`0b`.* In front of a letter, a digit or `_` it begins a number in base 2. In front of anything else it is zero bytes.

*The sign `%`.* Directly after a number `%` is always the unit, and a number in base 16 or 2 has none: `0xff%16` is an error, and `0xff % 16` is 15. Everywhere else it is the operator.

#table(
  columns: (auto, 1fr),
  table.header[Written][Tokens],
  [`10 % 3`], [`10`, `%`, `3`: the remainder],
  [`10%`], [the ratio 0.1],
  [`10% 3`, `10%3`], [the ratio `10%`, then `3`: an error in #sec("grammar")],
  [`a%3`], [`a`, `%`, `3`: the remainder],
  [`10px%3px`], [`10px`, `%`, `3px`: the remainder, because the `%` follows a unit],
)

*Positions in tuples.* After `.` or `?.`, touching it, digits are an #nt("index"), without `_`, fraction, exponent or unit. This makes `pair.0.1` the second part of the first part of `pair`.

== Characters <lexical-characters>

```lexical
char          = "'" (escape | !['\\\n\r] any-character) "'"
escape        = "\\" ([nrt\\"'0$] | "u{" hex-digit+ "}")
```

A character literal holds exactly one character or one escape, and has the type `char`.

#table(
  columns: (auto, 1fr, auto, 1fr),
  table.header[Escape][Character][Escape][Character],
  [`\n`], [line feed, U+000A], [`\"`], [`"`],
  [`\r`], [carriage return, U+000D], [`\'`], [`'`],
  [`\t`], [tab, U+0009], [`\$`], [`$`],
  [`\\`], [`\`], [`\0`], [U+0000],
  [`\u{…}`], [the character with this number in base 16], [], [],
)

`\u{…}` has one to six digits, and the number must be that of a #t[character].

#error-rule("syntax.escape")[A backslash in a character or string isn't followed by one of these, or `\u{…}` doesn't name a character.]
#error-rule("syntax.quotes")[Between two `'` stands nothing, or more than one character. Or text is written in other quotation marks, such as backticks.]

== Strings <lexical-strings>

```lexical
string        = raw-string | "\"\"\"" long-text? "\"\"\"" | !"\"\"\"" "\"" short-text? "\""
interpolated  = "\"\"\"" (long-text | string-name | "${" inside* "}")* "\"\"\""
              | "\"" (short-text | string-name | "${" inside* "}")* "\""
inside        = "{" inside* "}" | space | !"}" token
string-start  = "\"\"\"" | "\""
string-end    = "\"\"\"" | "\""
string-text   = long-text | short-text
string-name   = "$" !(hard-keyword !xid-continue) word
long-text     = (escape | plain-dollar | !("\"\"\"" | [\\$]) any-character)+
short-text    = (escape | plain-dollar | ![\"\\$\n\r] any-character)+
plain-dollar  = "$" !(xid-start | "_" | "{")
raw-string    = ? marks, text and the same marks, as described below ?
```

A string literal stands between `"` and `"` on one line, or between `"""` and `"""` on any number of lines.
A literal between `"` and `"` that contains no interpolation is one token, #nt("string"). One with interpolation is several: #nt("string-start"), then for each part a #nt("string-text"), a #nt("string-name"), or `${` with the tokens inside and `}`, then #nt("string-end").

#error-rule("syntax.unclosed_string")[A string isn't closed: a literal that starts with `"` before the end of its line, one that starts with `"""` before the end of the file, one with `#` before its closing marks, or the `${` of an interpolation before the end of its string.]

=== Raw strings <lexical-raw>

In a #term("raw string")[raw string] nothing is special: a backslash and a `$` stand for themselves, and it has no interpolations.
A #nt("raw-string") is

+ one or more `#`, and right after them `"""` or, if that isn't there, `"`;
+ the text: as few characters as possible, without a line feed or carriage return if it started with `"`;
+ the same quotes, and right after them as many `#`.

So the text can hold any `"` that isn't followed by that many `#`, and one more `#` on both sides lets it hold everything.
It is a string literal wherever one can stand.

#example[Four strings: `\d+ "quoted" $5`, `a "# b`, the empty text, and `{` and `}` on lines of their own with a line between them.
```mosaic
let a = #"\d+ "quoted" $5"#
let b = ##"a "# b"##
let c = #""#
let d = #"""
  {
    "path": "C:\new"
  }"""#
```
]

=== Interpolation <lexical-interpolation>

In a string, `$` starts an #term[interpolation] if a letter, `_` or `{` follows it. Any other `$` is plain text, as in `"$5"`.

- `$name` takes one name, as long as possible. `"$track.title"` is the value of `track`, then `.title`.
- `${…}` takes one expression, which can contain strings with interpolations of their own.

#error-rule("syntax.interpolation")[`$` is followed by a hard keyword or by `_` alone, `${…}` is empty, or a string has an interpolation where only plain text can stand.]

Everything between the quotes of a `"…"` literal is on one line, also what is inside `${…}`.
A `"` inside `${…}` starts a string of its own and doesn't end the outer one.

#error-rule("syntax.interpolation", severity: "warning")[A string contains `{name}` without `$`, and the module uses the same name somewhere. This is most likely a mistake.]
#error-rule("syntax.interpolation", severity: "warning")[Behind `$name` stands a member of the value, as in `"$price.text()"`: a field or computed value with a `.` in front of it, or a function with `(…)` behind it. For a `string`, a field or computed value counts only in a literal with white space, and not if `/`, `-`, `:`, `@` or a `.` with a letter or digit follows, because `"$file.count"` can be a name. `${name}.text()` is the same text, and gets no warning.]

#example[The value of this string, with `n` = 2, is `2 tracks ($3 each)`.
```mosaic
"$n ${if n == 1 { "track" } else { "tracks" }} ($3 each)"
```
]

=== Strings on several lines <lexical-multiline>

The text of a `"""` literal that contains a line break, also of a raw one, is changed before escapes are read, so that it can be indented like the code around it.
A literal without a line break is taken as it is.

#algorithm("Removing indentation", takes: [what is between the quotes], gives: [it, moved to the left])[
  + Replace each carriage return with a line feed after it by the line feed.
  + If only spaces and tabs stand between the opening quotes and the first line feed, remove them and that line feed. The text now starts with a line; otherwise its first piece, up to the first line feed, is left alone from here on.
  + Take each line that follows, up to its line feed or the end of the literal. Its _indentation_ is the longest run of spaces and tabs at its start.
  + A line is _blank_ if it ends with a line feed and nothing but its indentation comes before that. The last line, in front of the closing quotes, is never blank.
  + The _common indentation_ is the longest text that the indentation of every line that isn't blank starts with. A tab and a space are different characters here.
  + Remove the common indentation from each line that isn't blank, and everything but the line feed from each blank line.
]

An interpolation counts as text that isn't white space, and a line feed inside `${…}` doesn't start a line of the literal.
The line feed before the closing quotes stays part of the value.
To avoid it, close the string at the end of its last line.

#example[Two literals and their values.
```mosaic
let a = """
  Dear $name,

    welcome.
  """
let b = """
    one
  two"""
```
`a` is `"Dear …,\n\n  welcome.\n"`, and `b` is `"  one\ntwo"`.]

=== The value of a string <lexical-string-value>

The value is made after indentation is removed: escapes are replaced by the characters they stand for, and interpolations by the text that #sec("expressions-interpolation") gives.
White space that an escape stands for is never removed.
A raw string has neither escapes nor interpolations, so its value is its text.
A line break in a literal is always the one character U+000A, whatever the file uses.

=== The direction of text <lexical-direction>

The characters U+202A, U+202B, U+202D and U+202E turn the direction in which the text after them is shown until the next U+202C, and U+2066, U+2067 and U+2068 until the next U+2069.
Text in a comment or string that turns the direction of what is shown must turn it back before it ends, so that the code after it is shown as it is read: each of these characters needs its own U+202C or U+2069, nested like brackets.
A block comment is one text, also over several lines. In a string with interpolations each #nt("string-text") is a text of its own, because code stands between them, and so is a character literal.
An escape such as `\u{2067}` turns nothing in the source.

#error-rule("syntax.character")[A comment, a string without interpolations, a #nt("string-text") or a character literal turns the direction of the text and not back.]
#error-rule("syntax.character", severity: "warning")[One of them holds U+202A to U+202E or U+2066 to U+2069, and that isn't the error above.]

== Colors <lexical-colors>

```lexical
color         = "#" hex-pair hex-pair hex-pair hex-pair? !xid-continue
hex-pair      = hex-digit hex-digit
```

The pairs are red, green, blue and opacity, from 0 to 255 in base 16. Without the last one the color is opaque. Upper and lower case mean the same.

#error-rule("syntax.color")[`#` is followed by letters or digits that aren't six or eight digits in base 16. Short forms such as `#fff` don't exist.]

== Symbols <lexical-symbols>

```lexical
symbol        = "..<" | "<<=" | ".." | "?." | "??" | "=>" | "==" | "!=" | "<=" | "<<" | "->"
              | "+=" | "-=" | "*=" | "/=" | "%=" | "&=" | "|=" | "^=" | "&&" | "||" | "(" | ")" | "{"
              | "}" | "[" | "]" | "," | ";" | ":" | "." | "?" | "=" | "!" | "<"
              | ">" | "+" | "-" | "*" | "/" | "%" | "&" | "|" | "^" | "@"
```

The longest symbol that fits is taken, because the alternatives are in that order.

`>=`, `>>` and `>>=` are not tokens. They are two or three tokens that touch, which #sec("grammar-expressions") reads as one operator.
This lets `List<List<int>>` and `let a: List<int>= []` end their type arguments.

#error-rule("syntax.operator")[An operator of another language is used, such as `===`, `...`, `++` or `and`.]
#error-rule("syntax.attribute")[`@` or `#[` starts an attribute of another language, or a space stands behind the `@` or the name of an annotation (#sec("grammar-annotations")).]
