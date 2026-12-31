#import "../lib/spec.typ": *

= Types <types>

Every expression has a type, and it is known before the program runs.
This chapter says which types there are, which values each of them has, when a value of one type fits where another is expected, and how types that aren't written are found.
#Sec("expressions") gives the type and the value of each kind of expression.

== Values and variables <types-values>

A #term[type] is a set of values, together with the operations on them.
A #term[value] is one of these, and nothing else is:

#table(
  columns: (auto, 1fr, 1fr),
  table.header[Kind][Types][Made of],
  [Plain], [`bool`, `char`, `string`, `Color`, numbers and dimensions], [nothing else],
  [Made of parts], [`T?`, tuples, `List`, `Set`, `Map`, structs and enums], [finitely many other values],
  [Functions], [`(A) -> R`, `async (A) -> R`], [code, and the values it has captured (#sec("expressions-lambdas"))],
  [Views], [`View`], [calls of components, not yet shown (#sec("views"))],
  [#term("handle")[Handles]], [`image`, tasks, instances of services, types of foreign code, `intrinsic type`s], [something outside of the language that can be passed on, but not looked into],
)

A value never changes. It has no identity: there are no references, so a program can't ask whether two values are the same object, and no value contains itself.

A #term[variable] holds a value and can be given another one. Variables are the names bound by `var`, the states of components and services, and `self` in a `mutating` function. Everything else that has a name keeps the value it got.

A #term[place] is a variable, or a path from one into a part of its value: `track`, `track.title`, `rows[2].0`. Changing a place means to give the variable a new value that differs from the old one in this part only.

Passing, returning, storing and assigning a value gives the same value to someone else. Nothing that happens to one variable afterwards has an effect on another.

#example[`b` still has two items, and `a[0]` is a new list in the variable `a`.
```mosaic
func copies() -> int {
  var a = [[1, 2], [3]]
  let b = a[0]
  a[0].push(9)
  return b.count
}
```]

#choice[Values may share memory, and be changed in place while nothing else uses them.]

*Equal and identical.* Two relations between values are used in this text.

- Two values are _equal_ if `==` gives `true` for them (#sec("expressions-equality")). `0.0` and `-0.0` are equal, NaN isn't equal to anything, and the order of a map doesn't matter.
- Two values of the same type are #term[identical] if they are made in the same way: numbers with the same value and the same sign, where NaN is identical to NaN; texts with the same characters; collections of the same length with identical parts in the same order; structs, tuples and cases with identical parts. An `image` is identical to one that is equal to it, and any other handle only to itself. A function or a view, and everything that contains one, is not identical to any value.

Everything in this text that happens when a value _changes_ or _differs_ from another goes by the second relation: a watched value that stays NaN doesn't change, and a map in another order does.

== Judgments <types-judgments>

An environment $Gamma$ holds what is known at a place in the program:

- the type of each name, and whether it is a variable,
- the type parameters in scope with their bounds,
- the facts that hold there (#sec("types-refinements")),
- the result type of the innermost function or lambda, and whether it is `async`.

$Gamma, x : T$ is $Gamma$ with the name $x$ of type $T$, which hides an earlier $x$.

#judgment($Gamma tack e => T$)[The expression $e$ has the type $T$ by itself.]
#judgment($Gamma tack e arrow.l.double T$)[The expression $e$ fits where the type $T$ is expected.]
#judgment($Gamma tack A arrow.r.squiggly B$)[Where a $B$ is expected, a value of type $A$ is converted without a word in the program (#sec("types-conversions")).]

The type that a place asks for is its #term[expected type]. A few kinds of expressions use it to find their own type; #sec("expressions") has a rule for each. All others are checked by one rule: find the type, then convert.

#infer(
  name: "T-Fit",
  $Gamma tack e => A$,
  $Gamma tack A arrow.r.squiggly B$,
  $Gamma tack e arrow.l.double B$,
)

In words: an expression fits an expected type if its own type can be converted to it. This rule applies only where no other rule for $e arrow.l.double B$ does.

$Gamma tack e : T$ is short for $e arrow.l.double T$ above the line and for $e => T$ below it.

#error-rule("type.mismatch")[An expression doesn't fit the type that its place expects.]
#error-rule("type.unknown")[The type of an expression can't be found: `[]`, `[:]`, `none` or a name with a `.` in front stands where no type is expected, or for a type parameter that nothing else determines; a parameter of a lambda has no type; a type parameter can't be inferred; or the name of several functions is used as a value, and more than one of them fits.]

These places have an expected type: an argument, if the type of its parameter is known; the value of anything with a written type; what is assigned; the value of `return` and of a body with `=`; a condition; and parts of expressions where #sec("expressions") says so.

Type names are looked up like other names (#sec("declarations-lookup")).

#error-rule("type.arguments")[A type that has type parameters is written without type arguments or with the wrong number of them, or one that has none is written with some.]
#error-rule("type.not_a_type")[A name is used as a type that isn't one, such as a trait or a component.]

A generic type can be written without type arguments directly before `.` and `(`, as in `Set.from(xs)` and `Pair(1, "a")`. They are inferred there.

== Numbers <types-numbers>

#table(
  columns: (auto, 1fr),
  table.header[Type][Values],
  [`int`], [the whole numbers from $-2^31$ to $2^31 - 1$, on every target],
  [`int8` `int16` `int64`], [the whole numbers from $-2^(n - 1)$ to $2^(n - 1) - 1$, for $n$ = 8, 16 and 64],
  [`uint8` `uint16` `uint32` `uint64`], [the whole numbers from 0 to $2^n - 1$],
  [`float`], [the values of IEEE 754 binary64],
  [`float32`], [the values of IEEE 754 binary32],
)

There is no other name for `int`. The two zeros of `float` are different values that are equal. All values that are not a number are one value here, called NaN; a program can't see their bits.

*Integer literals.* An integer literal takes the type that is expected.

#rules(
  infer(inline: true, name: "T-Int", $n in code("int")$, $Gamma tack n => code("int")$),
  infer(inline: true, name: "T-IntAs", $N "is a number type"$, $n in N$, $Gamma tack n arrow.l.double N$),
)

In words: an integer literal is an `int`, or a value of the expected number type if it has it. For `float` and `float32` it is the nearest value of the type, and always in range.
If a `T?` or a refinement type is expected, the literal takes the type below it and is then converted.
A `-` directly before the literal belongs to $n$ here, so `-2147483648` is an `int`, and `-1` isn't a `uint8`.

A literal with a fraction or an exponent is a `float`, or a `float32` where one is expected: the value from #sec("lexical-numbers"), rounded once more.

#error-rule("number.range")[An integer literal isn't in the range of its type, or the value of a number with a unit is too large.]

#example[
```mosaic
const ratio: float = 3
const bytes: List<uint8> = [0, 0x7f, 255]
const big: int64 = 9_000_000_000
```
```mosaic-part
const wrong = 9_000_000_000            // error number.range: an int
const wrong: uint8 = -1                // error number.range
```]

*`float` is the same everywhere.* Every operation gives the exact result rounded to the nearest value of the type, to the even one of two that are equally near. No operation is computed with more precision, two are never joined into one that rounds once, and values close to zero aren't replaced by zero. `x.multiply_add(y, z)` is one operation: the exact $x y + z$, rounded once. So nothing that a program computes with `float` can differ between targets.
An operation on `float32` gives the result of the same operation on binary64, rounded to binary32.

*Functions of numbers.* The library declares these as `intrinsic`. $x$ is the value before the dot. All others, such as `sin` and `pow`, are written in Mosaic.

#table(
  columns: (auto, auto, 1fr),
  table.header[Function][Result][Value],
  [`x.round()`], [`int`], [the nearest whole number; a half goes away from zero],
  [`x.floor()` `x.ceil()` `x.truncate()`], [`int`], [the nearest whole number that isn't above $x$, isn't below $x$, or isn't farther from zero],
  [`x.floored()`], [`float`], [$floor(x)$ as a `float`; NaN, infinities and `-0.0` stay],
  [`x.to_float32()`], [`float32`], [the nearest `float32`, of two the even one; NaN stays, and too large a number gives an infinity],
  [`x.sqrt()`], [`float`], [the square root, rounded like any operation; `-0.0` stays; NaN below zero],
  [`x.fixed(d)`], [`string`], [$x$ with exactly $d$ decimals, see below],
  [`x.rounded(to: d)`], [`float`], [the `float` nearest to the number that `x.fixed(d)` writes; NaN and infinities stay],
  [`int.from(x)` `int64.from(x)`], [`int?` `int64?`], [for a `float`: $x$ if it is a whole number in the range of the result; `-0.0` gives 0],
  [`I.from(n)`], [`I?`], [for every other integer type `I` and an `int64` $n$: $n$ if it is in the range of `I`],
  [`n.to_int()` `n.to_float()`], [`int?` `float`], [for an `int64`: $n$ if it is in the range of `int`, and the nearest `float`],
  [`n.to_int64()`], [`int64?`], [for a `uint64`: $n$ if it is in the range of `int64`],
  [`uint8.clamped(n)`], [`uint8`], [for an `int`: 0 below 0, 255 above 255, otherwise $n$],
  [`a.wrapping_add(b)` `_sub` `_mul`], [`I`], [for every integer type `I`: the number of `I` that differs from the exact result by a multiple of $2^n$, for a type with $n$ bits],
  [`I.wrapping(n)`], [`I`], [for every integer type `I` and an `int64` $n$: the number of `I` that differs from $n$ by a multiple of $2^w$, for a type with $w$ bits],
  [`n.to_bits()`], [`uint8` to `uint64`], [for a signed integer: the number without a sign that has the same bits in two's complement],
  [`I.from_bits(b)`], [`I`], [for a signed integer type `I`: the number for which `to_bits()` gives $b$],
  [`x.to_bits()`], [`uint64`, `uint32`], [for a `float` and a `float32`: its encoding in binary64 and binary32 of IEEE 754. For NaN it is always `0x7ff8000000000000` and `0x7fc00000`],
  [`F.from_bits(b)`], [`F`], [for `F` = `float` or `float32`: the number with this encoding. Every encoding of a NaN gives NaN],
  [`n.count_ones()`], [`int`], [for every integer: how many of its bits are 1],
  [`n.leading_zeros()` `n.trailing_zeros()`], [`int`], [for every integer: how many bits stand above the highest and below the lowest that is 1; for 0 all bits of its type],
  [`n.rotate_left(k)` `n.rotate_right(k)`], [`I`], [for every integer and an `int` $k$: each bit $k mod w$ places higher or lower, and those that leave come in at the other end],
  [`a.saturating_add(b)` `_sub`], [`I`], [for every integer type `I`: the exact result, or the nearest end of `I`],
  [`int.parse(s)` `int64.parse(s)`], [optional], [the number if $s$ is an optional `+` or `-` and then only digits `0` to `9`, at least one, and in range],
  [`int.parse(s, base: b)`], [`int?`], [the same with digits of the base $b$, a `NumberBase`, whose letters may be upper or lower case],
  [`n.text(base: b)`], [`string`], [for an `int`: the shortest text that `parse` reads as $n$ with this base, with lower case letters and without `+`],
  [`float.parse(s)`], [`float?`], [the nearest `float` if $s$ is an optional sign, digits with an optional `.` before, between or after them, and an optional `e` or `E` with an optional sign and digits; too large a number gives an infinity],
)

`NumberBase` is a refinement type (#sec("types-refinements")), an `int` from 2 to 36.

`x.fixed(d)` takes the exact value of $x$, rounds it to $d$ decimals with halves away from zero, and writes it with `.` and without an exponent. The result has no `-` if all its digits are 0. NaN and the infinities give the same text as in an interpolation (#sec("expressions-interpolation")).

#stop-rule("float.to_int")[`round`, `floor`, `ceil` or `truncate` is called on NaN, or the result isn't in the range of `int`.]
#stop-rule("float.digits")[`fixed` is called with a number of decimals below 0 or above 100.]

=== Calls of number types <types-number-calls>

The name of a type can be called with one argument to convert a number:

- `N(e)` for a number type `N` has the type `N`. The type of `e` must be one that converts to `N` without a word (#sec("types-conversions")), so nothing can be lost: `float(count)`, `int(byte)`, `int64(n)`. `float(e)` also takes a `uint32`, which always fits. It takes no `int64` and no `uint64`: `n.to_float()` says that digits can get lost.
- `px(e)`, `fr(e)` and `deg(e)` make a dimension of a value that fits `float`.

#error-rule("type.conversion")[A type is called with a value that it doesn't take, such as `int(1.5)`. The message names the functions that say how to round, or `from`.]

The other dimensions can't be called, because the unit would be a guess in `Duration(5)`. They are made by multiplication: `1ms * x`, `1x * part`.

== Dimensions <types-dimensions>

A dimension is a number with a unit that belongs to its type. Two dimensions never mix.

#table(
  columns: (auto, auto, auto, 1fr),
  table.header[Type][Stored as][In][Meaning],
  [`px`], [`float`], [`1px`], [a length on the screen (#sec("layout"))],
  [`fr`], [`float`], [`1fr`], [a share of free space],
  [`deg`], [`float`], [`1deg`], [an angle],
  [`Duration`], [`float`], [`1ms`], [a length of time],
  [`Ratio`], [`float`], [`1x`], [a part of something; `100%` and `1x` are the same value],
  [`ByteSize`], [`int64`], [bytes], [an amount of data],
)

In this table $D$ is any dimension and $d$, $d'$ are values of it. $n$ is an expression that fits `float`, and $r$ one of type `Ratio`.

#table(
  columns: (auto, auto, 1fr),
  table.header[Written][Type][Value],
  [$d #code("+") d'$ #h(0.6em) $d #code("-") d'$ #h(0.6em) $d #code("%") d'$ #h(0.6em) $#code("-") d$], [$D$], [the operation on the numbers],
  [$d #code("*") n$ #h(0.6em) $n #code("*") d$ #h(0.6em) $d #code("/") n$], [$D$], [the operation on the numbers],
  [$d #code("*") r$ #h(0.6em) $r #code("*") d$ #h(0.6em) $d #code("/") r$], [$D$], [the same, with the number of $r$],
  [$d #code("/") d'$], [`float`], [the quotient of the numbers],
  [$r #code("+") n$ #h(0.6em) $r #code("-") n$ #h(0.6em) $r #code("%") n$ #h(0.6em) $n #code("+") r$ #h(0.6em) …], [`float`], [the operation on the numbers],
  [$n #code("/") r$], [`float`], [the operation on the numbers],
  [`d == d'` #h(0.4em) `d < d'` #h(0.4em) …], [`bool`], [the comparison of the numbers],
)

A row further up wins over one further down, so $r #code("*") r'$ and $r #code("*") n$ are `Ratio`s, and $r #code("/") r'$ is a `float`.
Every other combination is an error: `44px + 2`, `2 / 1px`, `1px * 1px`, `1px + 1fr`.

A `ByteSize` counts whole bytes. `+`, `-`, `%` and unary `-` work and stop like those of `int64`. `*` and `/` with a number convert the count to `float`, compute, and round to the nearest whole number, halves away from zero. A quotient of two sizes is that of the two counts as `float`.

#stop-rule("int.overflow")[The result of `+`, `-`, `*`, `/` or unary `-` isn't in the range of an integer type, or that of a computation with a `ByteSize` isn't a number of bytes in the range of `int64`.]

*Lost rests.* `int / int` is a whole number: `2 / 3` is 0. Where a number with a fraction is needed, that is nearly always a mistake. So a quotient of integers isn't converted to `float`, `float32` or `Ratio`, and neither is a sum, a difference, a product or a negative of integers with such a quotient in it. `float(done) / float(count)` divides with a fraction, and `Ratio.of(done, count)` is the share. It is 0% where the quotient isn't a finite number, as for a `count` of 0. `float(i / columns)` says that the whole number is meant, and so does `float(if is_row { i / columns } else { i })` for what the branches of an `if` or a `match` give.
This is not about quotients of literals, which are computed exactly (`let half: float = 1 / 2`), and not about dimensions: `row_height * (i / columns)` is right.

#error-rule("type.whole_division")[A quotient of integers that has lost its rest, by itself or in a sum, a difference, a product or a negative of integers, is an operand beside a `float` or `float32`, or stands where a `float`, a `float32` or a `Ratio` is expected. A percentage such as `done * 100 / count` in place of a `Ratio` is #code-ref("type.mismatch").]
#error-rule("number.whole_share", severity: "warning")[The quotient of two values of an integer type, also after a conversion to `float`, is multiplied by the literal `1x` or `100%`.]

To get the number, divide by a unit: `length / 1min`. `min`, `max`, `clamp` and `abs` are functions of the library.

*Rounding.* `px`, `deg` and `Duration` have three functions that go to a multiple of a step $s$ of the same type, which is `1px`, `1deg` or `1s` if it isn't given. In this table $t$ is $|s|$, and $q$ is $d \/ t$, rounded like any quotient.

#table(
  columns: (auto, 1fr),
  table.header[Function][Value],
  [`d.floor(to: s)`], [$t dot.c floor(q)$],
  [`d.ceil(to: s)`], [$t dot.c ceil(q)$],
  [`d.rounded(to: s)`], [$t$ times the whole number nearest to $q$; a half goes away from zero],
)

If that is no finite number, as with a step of 0, the result is $d$.

#example[`50min.rounded(to: 15min)` is `45min`, and `(-1.5s).rounded()` is `-2s`. `clock_text()` drops what is left of a second, so a countdown shows `left.ceil().clock_text()`.]

*Angles.* `sin`, `cos` and `tan` are functions of a `deg`, and `asin`, `acos`, `atan` and `atan2` of a `float` give one: `1.0.atan2(-1.0)` is `135deg`.
`a.radians()` is the number of an angle in radians, and `deg.radians(x)` the angle with this number. A `float` also has `sin`, `cos` and `tan`, which take it as a number of radians.
Results are exact for `asin` and `acos` of 0, 0.5 and 1, for `atan` of 0 and 1, all with either sign, and for `atan2` along the axes and halfway between them.

== Several numbers in one value <types-vectors>

`float2`, `float3` and `float4` are structs of the library with the fields `x` and `y`, then `z`, then `w`, all of type `float`. They are for directions, for colors in numbers, and for shaders. Their names can't be given to anything else, like those of the number types.
`Point` is a struct with the fields `x` and `y` of type `px`. #Sec("expressions-arithmetic") says how `+`, `-`, `*` and `/` work on the four.

In this table $v$ and $v'$ are values of the same type out of `float2`, `float3` and `float4`.

#table(
  columns: (auto, auto, 1fr),
  table.header[Written][Type][Value],
  [`v.dot(v')`], [`float`], [the products of the fields with the same name, added from `x` on],
  [`v.length`], [`float`], [`v.dot(v).sqrt()`],
  [`v.normalized`], [that of $v$], [`v / v.length`, and $v$ itself if its length isn't above 0],
  [`v.mix(v', n)`], [that of $v$], [`v + (v' - v) * n`; without $n$ it is 0.5],
)

#example[
```mosaic
import std.num.{float2, float3}

func brightness(color: float3) -> float = color.dot(float3(0.2126, 0.7152, 0.0722))
func toward(from: float2, to: float2) -> float2 = (to - from).normalized
```]

== Text and colors <types-text>

A `char` is one Unicode scalar value, as #sec("lexical") says for "#t[character]".
A `string` is a finite sequence of characters. Its length and all positions in it count characters: `"é"` has the count 1 or 2, depending on whether the program has it as one character or as `e` with an accent after it.
Texts are never normalized or changed on the way. Two texts are equal if they have the same characters in the same order.

A text can't be indexed, because `s[i]` would suggest that it is as fast as for a list. Use `slice`, or `chars()`.

#table(
  columns: (auto, 1fr),
  table.header[Function of a `string` $s$][Value],
  [`s.count`], [the number of characters],
  [`s.chars()`, `string.from_chars(cs)`], [the characters as a list, and the text made of them],
  [`s.slice(a, b)`], [the characters from position $a$ up to but not including $b$. First, each of $a$ and $b$ below 0 becomes 0, and above the count becomes the count. Empty if then $a >= b$],
  [`s.has(p, at: i)`], [whether $p$ stands in $s$ at the position $i$; `false` if $i < 0$],
  [`s.index_of(p, from: i)`], [the least position $k >= max(i, 0)$ where $p$ stands in $s$, or `none`. The empty text stands at every position from 0 to the count],
  [`s.replace(p, with: q)`], [$s$ with $q$ in place of each $p$, found from the start without overlaps. An empty $p$ changes nothing],
  [`s.split(p)`], [the pieces between the places that `replace` would find, also empty ones, so at least one. An empty $p$ gives each character as a text, and nothing for an empty $s$],
  [`s.trim()`], [$s$ without the characters at both ends for which `is_space()` holds],
  [`s.upper()`, `s.lower()`], [the full default case conversion of Unicode, without a language: `"ß".upper()` is `"SS"`],
  [`s.graphemes()`], [the pieces between the boundaries of extended grapheme clusters],
  [`s.to_bytes()`, `string.from_bytes(b)`], [the UTF-8 encoding, and the text with this encoding, or `none` if there isn't one],
  [`b.base64()`, `b.hex()`], [bytes as Base64 by RFC 4648, section 4, with `=` at the end, and as two digits for each byte in lower case],
  [`Bytes.from_base64(s)`], [the bytes of a text in Base64, or `none`. It also reads `-` and `_` in place of `+` and `/`, and texts without `=`. It reads no white space, and ignores bits that are left over at the end],
  [`Bytes.from_hex(s)`], [the bytes of a text with two digits for each, in upper or lower case, or `none`],
  [`url.encode(s)`, `url.decode(s)`], [$s$ as a piece of an address, and the way back, see #sec("async-addresses")],
  [`list.join(p)`], [the texts of a list with $p$ between each two],
)

For a `char` $c$, `c.code` is its number, `char.from_code(n)` is the character with a number or `none`, `c.is_letter()` tells whether it has the Unicode property Alphabetic, and `c.is_space()` whether it has White_Space.

#choice[The Unicode version for these functions is the one used for names (#sec("lexical")).]

=== Texts for people <types-words>

`Words` is another name for `string`, and the same type everywhere. As the type that is expected of an expression (#sec("types-generics")), it also says that a literal is read by people. A #term[text for people] is a literal of which `Words` is expected, directly or in a part of a type such as `List<Words>`, and in which at least one letter stands outside of its holes.

A `Text` that has several children is one text for people. In it, each `Span` or `Link` is a #term[mark] with a number, counted from 1.

`raw "…"` (#nt("RawText")) is never a text for people.

`s.by(c)` is `s`. If `s` is a text for people, its translations can choose by $c$, whose type is `bool` or an enum without payloads.

#error-rule("language.by")[`by` stands after something else than a string in quotes, or its argument has another type.]

=== Colors <types-colors>

A `Color` has four channels from 0 to 255: red, green, blue and opacity. The first three are encoded as in sRGB, and not multiplied by the opacity.
Each computation below starts from these 32 bits and ends with rounding to them, so nothing finer is kept between two steps.

The formulas in this section are computed in binary64 exactly as written, products before sums and from left to right. $"clamp"(x)$ is $x$ if $0 < x < 1$, 1 if $x >= 1$, and 0 otherwise, also for NaN.

*To OKLab.* For a channel $c$, let $x = c \/ 255$. Its linear value is $x \/ 12.92$ if $x <= 0.04045$, and otherwise $"pow"_2.4 ((x + 0.055) \/ 1.055)$. From the linear values $R$, $G$ and $B$:

$ l &= "cbrt"(0.4122214708 R + 0.5363325363 G + 0.0514459929 B) \
  m &= "cbrt"(0.2119034982 R + 0.6806995451 G + 0.1073969566 B) \
  s &= "cbrt"(0.0883024619 R + 0.2817188376 G + 0.6299787005 B) \
  L &= 0.2104542553 l + 0.7936177850 m - 0.0040720468 s \
  a &= 1.9779984951 l - 2.4285922050 m + 0.4505937099 s \
  b &= 0.0259040371 l + 0.7827717662 m - 0.8086757660 s $

*From OKLab.*

$ l &= (L + 0.3963377774 a + 0.2158037573 b)^3 \
  m &= (L - 0.1055613458 a - 0.0638541728 b)^3 \
  s &= (L - 0.0894841775 a - 1.2914855480 b)^3 \
  R &= 4.0767416621 l - 3.3077115913 m + 0.2309699292 s \
  G &= -1.2684380046 l + 2.6097574011 m - 0.3413193965 s \
  B &= -0.0041960863 l - 0.7034186147 m + 1.7076147010 s $

A linear value $y$ becomes a channel like this: let $x = "clamp"(y)$, and $e = 12.92 x$ if $x <= 0.0031308$, otherwise $e = 1.055 "cbrt"(x sqrt(sqrt(x))) - 0.055$. The channel is $floor(255 e + 0.5)$. An opacity $alpha$ from 0 to 1 becomes $floor(255 "clamp"(alpha) + 0.5)$.

#algorithm("Two roots", takes: [a number from 0 to about 1])[
  + $"pow"_2.4 (y)$: let $q = y y$ and $r = 1$. Do this 12 times: let $f = r r r r$, then $r = r - (r f - q) \/ (5 f)$. The result is $q r$.
  + $"cbrt"(x)$ of 0 is 0. Otherwise let $k = 1$. While $x < 0.125$, multiply $x$ by 8 and halve $k$. While $x >= 1$, multiply $x$ by 0.125 and double $k$. Let $t = 0.395 + x (0.92 - 0.315 x)$. Do this 3 times: let $c = t t t$, then $t = t (c + 2 x) \/ (2 c + x)$. The result is $t k$.
]

#table(
  columns: (auto, 1fr),
  table.header[Function][Value],
  [`oklch(l, c, h, alpha)`], [the color with $L = "clamp"(l)$, $a = "clamp"(c) cos h$, $b = "clamp"(c) sin h$ and the opacity $alpha$, moved into sRGB as below. NaN or an infinity for $h$ counts as 0. $cos h$ is `deg(h).cos()`, and $sin h$ is `deg(h).sin()`],
  [`Color.from_channels(r, g, b, a)`], [these channels, each moved to the nearest end of 0 to 255],
  [`c.red` `c.green` `c.blue` `c.alpha`], [the channels],
  [`c.lightness` `c.chroma` `c.hue`], [$"clamp"(L)$, $sqrt(a a + b b)$, and `b.atan2(a) / 1deg`, plus 360 if that is below 0. If red, green and blue are equal, the last two are exactly 0],
  [`c.mix(d, t)`], [let $u = "clamp"(t)$. $c$ if $u = 0$, $d$ if $u = 1$. Otherwise let $p = (alpha_c \/ 255) (1 - u)$ and $q = (alpha_d \/ 255) u$. The opacity is $p + q$, and each of $L$, $a$, $b$ is $(x_c p + x_d q) \/ (p + q)$, moved into sRGB as below. If $p + q = 0$, the color is `#00000000`],
  [`c.covered(d)`], [$d$ painted over $c$. Let $q = alpha_d \/ 255$ and $p = (alpha_c \/ 255) (1 - q)$. The opacity is $p + q$, and each other channel, without decoding, $floor((x_d q + x_c p) \/ (p + q) + 0.5)$. If $p + q = 0$, the color is `#00000000`],
  [`c.contrast(d)`], [$(Y_1 + 0.05) \/ (Y_2 + 0.05)$, where $Y = 0.2126 R + 0.7152 G + 0.0722 B$ of the linear channels and $Y_1$ is the larger one. Opacity is ignored],
  [`c.hex()`], [`#rrggbb` in lower case, with two more digits if $c$ isn't opaque],
  [`Color.parse(s)`], [the color for `#rgb`, `#rrggbb` or `#rrggbbaa` in upper or lower case, otherwise `none`. A digit of `#rgb` counts twice],
)

#algorithm("Move a color into sRGB", takes: [$L$, $a$, $b$], gives: [linear channels])[
  + If the linear channels of $(L, a, b)$ are all from $-0.0001$ to $1.0001$, they are the result.
  + Let $"low" = 0$ and $"high" = 1$. Do this 24 times: let $k = ("low" + "high") \/ 2$; if the linear channels of $(L, k a, k b)$ are all in that range, let $"low" = k$, otherwise let $"high" = k$.
  + The result is the linear channels of $(L, "low" dot.c a, "low" dot.c b)$.
]

#example[`oklch(0.5, 0.4, 145.0)` has more color than sRGB can show. Its lightness and hue stay, and its chroma becomes the largest that fits.]

== Optionals and results <types-optionals>

`T?` has the value `none`, and one value for each value of `T`. `T??` is an optional of a `T?`: it has two different empty values, `none` and a present `none`.
`none` has the type `T?` wherever a `T?` is expected, and no type of its own.

#infer(name: "T-None", $Gamma tack code("none") arrow.l.double T#code("?")$)

There are several ways to get at the value: `if let` and `let … else` (#sec("expressions-conditions")), `??`, `?.` and `?` (#sec("expressions-operators")), `match`, and the functions `or`, `map` and `ok_or` of the library.

`x.map(f)` is `none` if $x$ is, and otherwise what $f$ gives for its value. If $f$ gives a `U?`, then so does `map`, and not a `U??`: `words.get(1).map(n => int.parse(n))` is an `int?`, which is `none` without a second word and also if that is no number.

Comparing with `none` doesn't change the type of a name:

#error-rule("type.optional")[A member of `T` is used on a `T?`, or a `T?` is given where a `T` is expected. The message suggests `?.`, `??` or `if let`.]

```mosaic-part
func shout(name: string?) -> string {
  if name != none { return name.upper() }          // error type.optional
  if let name = name { return name.upper() }       // right
  return ""
}
```

`Result<T, E>` is an ordinary enum of the library with the cases `ok(T)` and `error(E)`. Two things are special about it: postfix `?` (#sec("expressions-operators")), and that an `async computed` turns it into the cases of a `Load` (#sec("async-load")).

== Collections and tuples <types-collections>

A `List<T>` is a finite sequence of values of type `T`.
A `Set<T>` is a finite sequence of values without two of the same key. A `Map<K, V>` is a finite sequence of pairs $(k, v)$ without two of the same key.
Two values are _the same key_ if they are equal, or if they are NaN; for keys with parts this holds part by part. The types `K` and the `T` of a set must be `Hashable` (#sec("types-traits")).

#limit("Items of a list, set or map, and characters of a string", $2^31 - 1$)[A collection or text never has more, so that every count and position is an `int`.]
#stop-rule("list.too_long")[An operation would make a collection or a text with more than $2^31 - 1$ items or characters.]

*Order.* Sets and maps keep the order in which their keys were added.
+ Adding a key that isn't there puts it at the end.
+ Adding a key that is there leaves the first key and its position. In a map, the value is replaced.
+ Taking a key out leaves the others in their order. Adding it again puts it at the end.

This order is what `for`, `keys`, `values`, `to_list()` and `json.encode` follow.

#table(
  columns: (auto, 1fr),
  table.header[Written][Value],
  [`xs.count`], [the number of items, or of entries],
  [`xs[i]`], [for a list, the item at position $i$, counted from 0],
  [`xs[a..<b]`], [the items from $a$ up to but not including $b$, and with `..` also the one at $b$. Unlike `slice`, it stops with `panic` unless $0 <= a <= b <= "count"$ holds for $a$ and the end that isn't included],
  [`m[k]`], [for a map, the value for the key $k$ as a `V?`: `none` if there is none],
  [`xs.get(i)`], [the item at $i$ as a `T?`, `none` outside of $0 <= i < "count"$],
  [`xs.slice(a, b)`], [the items from $a$ up to but not including $b$, after both are moved into 0 to the count, as for texts],
  [`xs.concat(ys)`], [$x s dot.c y s$],
  [`List.filled(n, v)`], [$n$ times $v$; empty for $n <= 0$],
  [`xs.push(v)`], [puts $v$ at the end],
  [`xs.insert(v, at: i)`], [puts $v$ before the item at $i$; $i$ may be the count],
  [`xs.remove(at: i)`], [takes out the item at $i$ and gives it],
  [`xs.insert_all(ys, at: i)`], [puts the items of $y s$ before the item at $i$; $i$ may be the count],
  [`xs.remove(from: a, to: b)`], [takes out what `xs.slice(a, b)` gives],
  [`xs.chunked(n)`], [a list of lists with $n$ items each, in order, of which the last can have fewer; stops for $n < 1$],
  [`m.keys` `m.values`], [the keys and the values as lists, in order],
  [`m.remove(k)`], [takes out the entry for $k$ and gives its value, or `none`],
  [`Set.from(xs)`], [the set made by adding the items of a list from first to last],
  [`s.contains(v)`], [whether $v$ is in the set],
  [`s.insert(v)` `s.remove(v)`], [adds or takes out $v$; `true` if this changed the set],
  [`s.to_list()`], [the items as a list, in order],
  [`Map.from(ps)`], [the map made by adding the pairs of a list from first to last],
)

*Positions.* `i`, `a` and `b` in `xs[i]`, `xs[a..<b]`, `get`, `slice`, `insert(…, at: i)` and `remove(at: i)`, also in `s.slice(a, b)` for a text, can have any type of whole numbers (#sec("types-numbers")), without a conversion. A literal there is an `int`.
A number that no `int` holds is outside of every list, like any other that is too large or negative. A message about it may name the nearest `int`. All other counts and positions of the library are `int`s.

#stop-rule("list.index")[`xs[i]`, `insert` or `remove` is used with a position that the list doesn't have. For `insert` the count is allowed too.]

#error-rule("list.negative", severity: "warning")[A position is a negative literal, as in `xs[-1]`. No list and no text has it.]

The other functions of these types are written in Mosaic.

*Ranges.* `a..b` and `a..<b` on integers are lists: the whole numbers from $a$ to $b$ in order, without $b$ for `..<`. They are empty if $a > b$. After `in` they are something else: a test, or a loop that doesn't need a list (#sec("expressions-operators"), #sec("statements-loops")).

*Tuples.* A value of `(A, B)` is a pair of a value of `A` and one of `B`, and so on for more parts. Parts are read with `.0`, `.1` and so on. The parts of a tuple in a variable are places too.

#error-rule("type.tuple_index")[`.n` is used on a tuple with $n$ or fewer parts.]

== void and never <types-void>

`void` has a single value, which says nothing. It is the result of functions that don't give one. An expression of type `void` can stand only as a statement, and as the body, the last expression or the value after `return` of something whose result is `void`.

`never` has no values. An expression of this type never finishes: `panic("…")`, and a block that always leaves (#sec("statements-blocks")). It fits every type.

`Result<void, E>` is allowed, as for any type parameter. A part of a payload whose type is `void` is left out: `.ok` is the whole case, and `case ok => …` its pattern.

#error-rule("type.void")[An expression of type `void` is used as a value: it is bound to a name, passed as an argument, or an operand.]

== Function types <types-functions>

A value of `(A, B) -> R` can be called with an `A` and a `B`, and gives an `R`. A value of #box[`async (A) -> R`] gives its result later (#sec("async")).
Names and defaults of parameters aren't part of the type. A function value is called with positional arguments, exactly one for each parameter.

Function types are equal only if all their parts are. There is no conversion from `(A) -> R` to `(B) -> S`, whatever converts between the parts; `x => f(x)` does it.

A function type with the result `void`, and every `async` one, is a type of #term("action")[actions]: calling a value of it may have effects. Calling a value of any other function type has none (#sec("statements-purity")).
A type that isn't `async` and has a parameter of the type `Canvas` isn't a type of actions, also with the result `void`: such a function paints, and does nothing else.

== Structs <types-structs>

```mosaic
struct Track {
  id: int64
  title: string
  length: Duration = 0s
  const empty: Track = Track(id: 0, title: "")
  computed minutes: float = length / 1min
  mutating func rename(to: string) { title = to }
}
```

A value of a struct has one value for each field. The members of a struct, an enum or an `extend` are:

#table(
  columns: (auto, 1fr),
  table.header[Member][Meaning],
  [`name: T`], [a field (structs only). Its default is used where the field isn't given],
  [`const name = e`], [a constant of the type (#sec("declarations-constants")), read as `Track.empty`],
  [`computed name: T = e`], [a value computed from `self` each time it is read, `track.minutes`. `e` must be pure],
  [`func name(…)`], [a function of a value, `track.label()`. `self` is that value],
  [`mutating func name(…)`], [a function that gives its place a new value (#sec("statements-mutating"))],
  [`static func name(…)`], [a function of the type, `Track.demo()`. It has no `self`],
)

`const` and `static func` are used on the type, all others on a value. Each group has names of its own; within a group, a type has each name once (#sec("types-traits") has the one exception).

Computed values can't need each other in a circle for the same value, as in a component (#code-ref("computed.cycle")): `computed a = b` with `computed b = a`. Every use in the text counts, also one that is never reached. `self.next?.length` is another value, and no circle.

*Construction.* `Track(id: 1, title: "Intro")` is a call with the fields as parameters, in the order of their declarations, and has the type `Track`. Arguments follow the rules of #sec("expressions-calls").

*A changed copy.* `e.with(f: v, …)` is the value of `e` with the named fields replaced. Every argument is named after a field, and fits its type. Every struct has `with`.

#error-rule("type.duplicate_member")[Two members of a type in the same group have the same name, or a member is called `with`, `cases` or `name` where the type already has that built in.]
#error-rule("type.unknown_member")[A type has no member with the name that is used, or a member of a type is used on a value, or the other way round.]

#infer(
  name: "T-Field",
  $Gamma tack e => S$,
  $S "has a field or computed member" f : T$,
  $Gamma tack e#code(".")f => T$,
)

*Finite size.* Each type must have a value that can be written down.
#error-rule("type.infinite")[A struct needs a value of itself in every one of its values, or every case of an enum with cases does: directly, or through fields, tuples and payloads. Optionals, lists, sets, maps and functions end the search, because they can be empty.]

```mosaic-part
struct Node { value: int, next: Node }           // error type.infinite
struct Node { value: int, next: Node? = none }
```

== Enums <types-enums>

A value of an enum is one of its cases, with a value for each part of the payload.
A case with a payload is used like a function, one without like a constant: `Step.payment("4242")`, `Step.done`.

- `.payment("4242")` and `.done` are enough where the enum is expected (#sec("expressions-implied")).
- Parts of a payload may have names. They are the names of the parameters. Parts without a name are given by position.
- A part can have a default, as in `case heading(words: string, number: string = "")`. It is used where a value is made without this part, and may use what the default of a field may. A pattern in parentheses still has all parts.
- A case isn't a function value: `steps.map(Step.payment)` is an error, and #box[`steps.map(s => .payment(s))`] is right.
- Two cases can't have the same name. An enum without cases is allowed, and has no values.

If no case of an enum has a payload, the enum also has `E.cases`, the `List<E>` of its cases in the order of their declarations, and each value has `name`, the name of its case as a `string`.
Such an enum can't have a case or another member with the name `cases`.

*Numbers.* Cases without a payload can have whole numbers: #box[`enum Message: uint8 { case hello = 1, case bye = 2 }`]. The type behind the name of the enum is that of the numbers, and without it they are of the type `int`. It is an integer type, a name for one, or a refinement type of one, which all numbers must fit. Such an enum has two members more:

- `m.number` is the number of the case.
- `E.from(n)` takes an `int64`, and gives the case with this number as an `E?`, or `none` if there is none.

Nothing else about the enum changes. In JSON a case is its name, and a pattern names the case, not the number.

#error-rule("enum.number")[Some cases of an enum have a number and others don't, or there is a type for the numbers and no numbers, or one that isn't of whole numbers. Two cases have the same number. A case with a payload has one.]

== Generic types and inference <types-generics>

A struct, enum, function, component, alias, trait or `extend` can have type parameters: #box[`struct Pair<A, B>`]. In its declaration, a type parameter is a type of which only the bounds are known.

- `T` without a bound can be stored, passed and returned, and nothing else.
- `T: A + B` has the functions of the traits `A` and `B` (#sec("types-traits")).
- `Map<T, …>` and `Set<T>` in the signature of a declaration imply the bound `T: Hashable`.

Two generic types are equal if they are the same type with equal type arguments. Nothing converts between `List<int>` and `List<float>`.

Generic code means what the same code means with the type arguments in place of the parameters, but how its names and operators are read is decided once, in the declaration. So `a < b` for a `T: Comparable` is `a.compare(b) is .less` also if `T` is `float` in the end.

#limit("Nesting of type arguments", "40")[A program is an error if it needs a generic declaration with type arguments that are nested more than 40 levels deep.]
#error-rule("generic.infinite")[A generic function or type needs itself with ever larger type arguments, so that the limit is passed.]
#limit("Parts of a type", "2000")[A type has itself as a part, and the parts of its type arguments, of the parts of a tuple, and of the parameters and result of a function. What a struct or enum holds doesn't count.]
#error-rule("type.too_large")[An expression or a written type has more parts than the limit.]
#error-rule("generic.bound")[A type argument doesn't have a trait that the type parameter asks for.]

=== Finding type arguments <types-inference>

Type arguments that are written are used. Otherwise they are inferred from the call alone; what is done with the result later has no influence.

*Unification.* $P tilde.equiv A$ makes a type $P$ with unknowns equal to a type $A$: an unknown gets the type it meets, or must equal the one it already has. Two types with the same head and number of arguments are compared argument by argument. Anything else fails.

*Flexible arguments.* These have no type of their own, or take on another easily: integer literals and arithmetic made only of them, also with operators on bits, `none`, `[]`, `[:]`, and implied members such as `.done`. An `if`, a `match`, a tuple and a collection are flexible if all their branches or items are.

*Expressions without a type.* Some expressions have no type by themselves, so something else has to say it. They are flexible, too:

- `none`, `[]`, `[:]`, and implied members;
- a tuple with such a part, a list or set with only such items, a map with only such keys or only such values, and an `if` or `match` whose branches are all such expressions;
- the call of a generic function, struct or case by its name, as in `Input(held: [.left])`, if its result has a type parameter that isn't written and that nothing in the call says. An argument says the type parameters in the type of its parameter if it has a type by itself. A lambda says those in its written types, and those of its result once everything that it takes is known. A default says nothing. What follows from a trait counts as said. A case without a payload, as in `Opt.nothing`, is like a call without arguments.

What the type of its place says already doesn't count as missing: `.some(3)` has a type where an `Opt<A>` is expected, also if `A` is still unknown. So whether an expression has a type is known from how it is written, and from the heads of what it calls.

*What follows from a trait.* Let $X$ be a type parameter with the bound $B#code("<")Q_1, …, Q_k#code(">")$, where $X$ is known. If the type of $X$ has the trait $B$ with exactly one list of type arguments $A_1, …, A_k$, then $Q_1 tilde.equiv A_1, …, Q_k tilde.equiv A_k$. What an unknown gets in this way replaces what arguments or $E$ said about it, because no other type has the bound, and the arguments for it are checked against the new type. Only a written type argument stays. This is repeated until nothing changes, at most once for each type parameter.

#algorithm("Infer a call", takes: [a function with the type parameters $X_1 … X_n$, arguments, and perhaps an expected type $E$], gives: [types for $X_1 … X_n$ and the result type])[
  + Match the arguments to the parameters (#sec("expressions-calls")).
  + If $E$ is known, take away its `?` if the result type isn't an optional, and take the base of a refinement type. If the result type isn't just one of the $X_i$, and has the same head as $E$, unify the two. If that fails, forget what it found.
  + Go through the arguments from first to last, leaving out lambdas and flexible ones. Let $P$ be the type of the parameter, with what is known put in, and what follows from it by traits.
    + If $P$ has no unknowns, check $e arrow.l.double P$.
    + If $P$ is an unknown $X$, find $e => A$ and note $A$ for $X$. Float literals wait until all others are noted, and are flexible if those are `float32`s (#sec("types-join")).
    + If $P$ has an unknown that can follow from the trait of another type parameter, the argument waits with the flexible ones.
    + Otherwise find $e => A$. Unify $P$ and $A$. If $P$ is an optional and $A$ isn't, unify what is below the `?` instead. If $A$ is a refinement type and that fails, try its base.
  + For each $X$ with notes, $X$ is the join of the noted types (#sec("types-join")). Find what follows from traits.
  + If $E$ is known and the result type is one of the $X_i$, still unknown, then $X_i$ is what step 2 has left of $E$.
  + Go through the flexible arguments in the same way as in step 3, first through those that have a type by themselves. An unknown $X$ gets the type that the argument has by itself: `int` for a literal. Then take, again and again, the first of the others that has a type with what is known by now, and at the end those for which that never happens. Find what follows from traits. Those whose parameter names an unknown that can follow from the trait of another type parameter, such as `List<T.Item>`, come after all others, once what follows from the traits is found again.
  + Go through the lambdas from first to last. Every type of a parameter must be known by now, or written in the lambda. If the result type in $P$ is known, check the body against it. Otherwise find the type of the body (#sec("expressions-lambdas")) and unify. At the end, find what follows from traits.
  + If an unknown is left, or a check failed, the call is an error. Check the bounds.
  + The result is the result type with everything put in. It is converted to $E$ like any other type.
]

#example[
```mosaic
const a = max(1, 2.5)
const b: List<float> = [1, 2].map(x => x * 2)
const c = ["a", "b"].map(s => s.count)
const d = [3, 1].fold([0], (sum, x) => sum.concat([x]))
```
`a`: 2.5 gives `T` = `float`, and then the literal 1 is a `float`. `b`: the expected type gives `U` = `float`, and the `int` that the lambda returns is converted. `c`: the body of the lambda gives `U` = `int`. `d`: `[0]` is flexible, so `U` is found from it only after the others, `List<int>`.
```mosaic-part
const e = [3, 1].fold([], (sum, x) => sum.concat([x]))       // error type.unknown
```]

#example[
```mosaic
struct Input<A: Equatable> { held: List<A> = [] }
enum Move { case left, case right }
func count<A: Equatable>(first: A, inputs: List<Input<A>>) -> int = inputs.count
const n = count(Move.right, [Input(held: [.left]), Input()])
```
Nothing in `Input(held: [.left])` says what its `A` is, and nothing in `Input()`, so the list has no type by itself. It waits until `Move.right` has given `A` = `Move`, and is then checked against `List<Input<Move>>`.
```mosaic-part
const input = Input(held: [.left])                           // error type.unknown
```]

#example[
```mosaic
trait Puzzle<P> { func size() -> P }
struct Net { width: int }
extend Net: Puzzle<int> { func size() -> int = width }

func shown<P, S: Puzzle<P>>(of: S, text: (P) -> string) -> string = text(of.size())
func net() -> string = shown(Net(width: 5), n => "$n columns")
```
The argument gives `S` = `Net`. `Puzzle<int>` is the only `Puzzle` that `Net` has, so `P` is `int`, and the lambda takes an `int`.
]

What a trait says about its types is found in this way, too: with `S: Source<Item = T>`, `T` is what the type of `S` gives for `Item`. An argument whose parameter has the type `S.Item` never says what `S` is, because several types can give the same `Item`.

The type arguments of a generic struct, enum or component are found in the same way, with the fields, the payload or the properties as parameters, and so are those of a generic function that is used as a value, from the expected type.
A type that is written, as in `let g: Game<int, Net>`, lists all its type arguments.
For a function of a value, the type parameters of its type are known from the value before the dot.

=== Joining types <types-join>

Where several expressions make one value and no type is expected, their types are _joined_: branches of `if` and `match`, items of a collection, the `return`s of a lambda, and arguments for the same type parameter.

#algorithm("Join", takes: [the types of expressions, from first to last], gives: [one type])[
  + Leave out `never`, and set flexible expressions aside. If nothing is left, the first flexible expression that has a type by itself gives it.
  + If float literals such as `0.5` and `-1.5` are left, and at least one other expression, and all of the others are a `float32` or a `float32?`, set the literals aside as well.
  + If all types are the same, that is the join.
  + If they are the same after replacing refinement types by their bases, that is the join.
  + If some are optionals, join what is below one `?` of those with the others. The result is that with a `?`.
  + Otherwise there is no join.
  + Check each flexible expression against the join. If one of them is `none` and the join isn't an optional, the join gets a `?` first.
]

So `min(x, 0.5)` is a `float32` if `x` is one, as `x * 0.5` is. Nothing else is converted: `[1px, 50%]` has no type by itself, but fits a `List<Extent>`. `[count, 1.5]` has none either, if `count` is an `int`.

#error-rule("type.no_join")[Expressions that make one value have different types, and no type is expected.]

== Traits <types-traits>

A #term[trait] is a set of functions, constants and types that a type can have.

```mosaic
trait Shape {
  const sides: int
  func area() -> float
  func is_larger(than: Self) -> bool = area() > than.area()
}

struct Square { side: float }
extend Square: Shape {
  const sides = 4
  func area() -> float = side * side
}
```

- `Self` is the type that has the trait, and has the trait itself. A function with a body is a default, for types that don't write their own, and so is a constant with a value.
- `extend T: A { … }` gives the type `T` the trait `A`. It has every type of the trait that has no default, every constant that has no value there, and every function that has no body, with the same parameters, labels, result and `needs`, and nothing else. A sign that the type has already is left out (#sec("declarations-signs")). Its type parameters can't have bounds that those of the trait don't have.
- `extend<X: B> List<X>: A { … }` gives it to every such type whose arguments have the bounds.
- A constant has the type that the trait says, so the `extend` can leave it out. Its value is a constant expression, worked out for each type that it is used with. In a value that the trait gives, `Self` is that type.
- A trait isn't a type. It can stand only after `:` in a bound, an `extend` or another trait.
- The members of a trait are used like others: `square.area()`, and on types and type parameters `T.sides` for a constant and `T.zero()` for a `static` function.

*Traits above.* With `trait Ranked: Named`, a type can have `Ranked` only if it has `Named`, which is given apart. A type parameter with the bound `Ranked` has everything of `Named`, too. In `Ranked`, what comes from `Named` is used with `self.` or `Self.` in front.

*Who may.* An `extend T: A` must be in the package that declares `A` or the package that declares `T`. So no two packages can disagree.

#error-rule("trait.missing_member")[An `extend` with a trait lacks a type, a constant or a function of the trait, or has one with another type or signature, or one that the trait doesn't have.]
#error-rule("trait.foreign")[A package gives a type a trait, and neither is its own.]
#error-rule("trait.overlap")[Two `extend`s give the same trait, with the same type arguments of its own, to the same type, or could for some type arguments. No type is a part of itself, so `extend<A> P<A, A>: T` and `extend<A> P<A, List<A>>: T` never do.]
#error-rule("generic.missing")[A type is used where a trait is needed that it doesn't have.]

#error-rule("trait.cycle")[A trait asks for itself, by a trait above it or a bound of one of its types, or what is given for a type of a trait needs itself.]

*Added functions.* `extend T { … }` adds members to a type of any package. They can have the kinds of members that structs have, except fields and cases.
#Sec("declarations-extend") says where they can be seen.
A type may have two functions with the same name if two `extend` blocks have added them and no call fits both: the numbers of arguments that they take don't overlap, or a parameter without a default in one has a label that the other doesn't have. Such a function is always called with that label: a call without it is #code-ref("call.arguments"), also where the other function doesn't fit. So a function that is added somewhere else can make a call an error, but it never changes which function is called.

=== Types that belong to a trait <types-of-traits>

`type X` in a trait asks for a type, and `type X: B` for one that has the trait `B`. Every `extend` with the trait says what it is, with `type X = U`.

```mosaic
/// Something that gives one item after the other.
trait Source {
  type Item
  mutating func next() -> Item?
}

struct Countdown { from: int }
extend Countdown: Source {
  type Item = int
  mutating func next() -> int? {
    if from == 0 { return none }
    from -= 1
    return from + 1
  }
}

func collect<S: Source>(from: S) -> List<S.Item> {
  var source = from
  var all: List<S.Item> = []
  while let item = source.next() { all.push(item) }
  return all
}
```

- `T.X` is a type if `T` is a type parameter, `Self`, a type without type arguments or another `U.Y`, and exactly one trait of `T` has a type `X`. If `T` is a known type, `T.X` is what its `extend` gives. If a bound of `T` says `X = U`, it is `U`. Otherwise it is only the same type as itself, and has the traits that the trait and the bounds of `T` ask for.
- `X` alone stands for `Self.X` in the trait and in an `extend` with it. In the `U` of `type X = U`, names mean what they mean outside of the block, and the name of a trait in a bound is never that of a type.
- In a bound, `<S: Source<Item = int>>` asks for a certain type, and `<S: Source<Item: Hashable>>` for one with a trait. They stand behind the type arguments of the trait, if it has any.
- A trait that has different operands for the same type has a type for each: with `T: Multiply<float> + Multiply<Rate>`, where `Multiply` has an `Output`, `T.Output` would be two types. A name in the bound tells them apart: `Multiply<Rate, Output = R>`.

*Defaults.* `type X = U` in a trait says what `X` is in an `extend` that doesn't, and `trait A<P = U>` what its type parameter is where the trait stands without it. In such a `U`, `Self` is the type that has the trait, and the type parameters and types in front of it can be named.
A default says nothing about others: the functions of the trait, and code with a type parameter that has it, only know that `T.X` is a type.

```mosaic
trait Parted<By = Self> {
  type Output = Self
  func /(by: By) -> Output
}

extend Duration: Parted<float> {}
extend Duration: Parted { type Output = float }
func halved<T: Parted<float>>(x: T) -> T.Output = x / 2.0
```

A type of a trait has no type parameters.

#error-rule("trait.parameter", severity: "warning")[A trait has a type parameter, and a constant or a function that isn't a sign. A type can have such a trait only once, so the type parameter follows from the type.]
#error-rule("trait.unclear_type")[`T.X` is written, and two traits of `T` have a type `X` that aren't known to be the same.]

=== Built-in traits <types-built-in-traits>

These types have the trait without an `extend`:

#table(
  columns: (auto, 1fr, 1.3fr),
  table.header[Trait][Gives][Types],
  [`Equatable`], [`==` and `!=`], [all except functions, `View` and handles; `image` has it too. Types with parts have it if all parts do],
  [`Hashable`], [use as a key, and `hash()`], [the same types],
  [`Codable`], [`json.encode` and `json.decode`], [`bool`, numbers, dimensions, `char`, `string`, `Color`; optionals, tuples, lists, sets, structs and enums with such parts; maps with such values whose keys are strings, integers, or enums without payloads],
  [`Comparable`], [`<` and `compare`], [numbers, dimensions, `char`, `string`, `bool`; tuples whose parts have it],
  [`Describable`], [use in an interpolation], [numbers, dimensions, `char`, `string`, `bool`],
)

A struct with a private field is `Codable` only if its module says so (#sec("declarations-private")). Apart from that, `Equatable`, `Hashable` and `Codable` can't be given with `extend`, because they always mean the same. `Comparable` and `Describable` can, for structs and enums.
The library itself writes some of the rows above as `extend`s, for example `extend int: Comparable`. That can't be observed: a second one for the same type is the error #code-ref("trait.overlap") in either case.
For the types in the table, `compare` agrees with `<` of #sec("expressions-operators"). For `float`, `float32` and dimensions it also orders NaN: it is equal to itself and greater than everything else. `false` is less than `true`.
A type with type parameters, such as `Pair<A, B>`, has a trait of the first three if it has it for its arguments. A map whose keys have the type of a type parameter isn't `Codable`, whatever bounds the parameter has, because it can stand for a type that isn't among the keys above. A refinement type has every trait of its base, except those with functions that give or change a `Self`, and may have its own `Describable`. Where such a trait is needed, its values count as values of the base, and so do the items of a list on which a function is called: `percents.sum()` is an `int`.

*Signs.* The module `std.num` has a trait for each of four signs, for generic code that asks for them, and one for sums. A type has them when an `extend` says so. As with every trait, that `extend` leaves out a sign that the type has (#sec("declarations-signs")). For the types of the library, the traits say what #sec("expressions-operators") says about two values of this type, about a dimension or a vector and a `float`, and about a dimension and a `Ratio`.

#table(
  columns: (auto, 1fr),
  table.header[Trait][What it asks of a type $T$],
  [`Add`], [`func +(other: Self) -> Self`],
  [`Subtract`], [`func -(other: Self) -> Self`],
  [`Multiply<By = Self>`], [`func *(by: By) -> Output`, with `type Output = Self`],
  [`Divide<By = Self>`], [`func /(by: By) -> Output`, with `type Output = Self`],
  [`Summable`], [`Add`, and `const zero: Self`, the sum of nothing],
)

```mosaic
import std.num.{Add, Multiply, Subtract}

struct Velocity {
  x: float
  y: float
  func +(other: Velocity) -> Velocity = Velocity(x + other.x, y + other.y)
}
extend Velocity: Add {}

/// `by` is the part of the way from `a` to `b`.
func mixed<T: Add + Subtract + Multiply<float, Output = T>>(a: T, b: T, by: float) -> T = a + (b - a) * by
```

`extend T: Comparable` should describe a total order that agrees with `==`. Nothing checks this. `sorted_with` and the others give the result that their source defines, whatever `compare` does.

*Numbers for keys.* `x.hash()` gives an `int` for a value of every type that is `Hashable`. Values that are the same key have the same number. All implementations give the same one. In what follows, numbers are taken modulo $2^32$ and the result as an `int` with these bits, `^` is the exclusive or of the bits, $m(x)$ is the last step of MurmurHash3 with 32 bits, and $j(a, b)$ is $a$ with its bits rotated left by 5, `^` $b$, times 2654435761:
- an integer with at most 32 bits: $m$ of the value; one with 64 bits: $j(m(l), m(h))$ for its low half $l$ and its high half $h$; `bool`: as 1 or 0; `char`: as its number;
- `float` and `float32`: 0 for 0 and -0, otherwise that of the integer that `to_bits()` gives; a dimension: that of the `float` that `x / u` gives, where $u$ is `1px`, `1fr`, `1deg`, `1ms`, `100%` or `1kb`;
- `string`: $m$ of the FNV-1a number with 32 bits of its bytes in UTF-8;
- `Color`: $j(j(r, g), j(b, a))$ of its channels;
- an optional: 1 for `none`, otherwise $j(2, h)$ with the number $h$ of the value in it;
- a list, a tuple and a struct: $n$, the number of items, parts or fields, and then for each in order $a := j(a, h)$ with its number $h$; an enum: the same, beginning with the position of its case, from 0;
- a set: $j(n, s)$ with the number of items $n$ and the sum $s$ of their numbers; a map: the same with $j(k, v)$ for each entry;
- a refinement type: as its base; an `Image`: 0.

*Bytes.* The trait `Binary` of `std.binary` holds for what takes the same number of bytes for every value, and `encode(v, order: o)` gives these bytes:
- an integer: as many as its type has bits, divided by 8, in two's complement; `float` and `float32`: the bits that `to_bits()` gives. With the order `.little` the lowest byte comes first, with `.big` the highest;
- `bool`: one byte, 1 for `true` and 0 for `false`;
- an enum with numbers: its `number`;
- a tuple with at least one part, and a struct with at least one field and none that is `private`: its parts or fields, in the order of the declaration, with nothing between them;
- `T[n]` with an $n$ above 0, of such a type: its items in order.

A type of which a value would take more than 2147483647 bytes doesn't have it. No other type has it either, also no other refinement type, and no `extend` outside of the standard library can give it to one: that is the error #code-ref("trait.overlap"). `decode<T>(b, order: o)` gives `ok` with the value for which `encode` gives $b$, and an `error` if there is none. The numbers of the bytes of a NaN are the exception: all of them give NaN.
#error-rule("binary.type")[A type without a fixed size in bytes, or with one above 2147483647, is used where a type parameter needs `Binary`. That a type made from type parameters is too large may be reported where the program is built.]

*JSON.* `json.encode(v)` gives this text, and `json.decode<T>(s)` reads it:

#table(
  columns: (auto, 1fr),
  table.header[Type][JSON],
  [`bool`, integers, floats], [`true` or `false`; the number as in an interpolation. `encode` writes NaN and infinities as `null`, which `decode` doesn't take for a number],
  [`Duration`, `px`, `fr`, `deg`, `Ratio`, `ByteSize`], [the number that is stored: milliseconds, and `0.5` for `50%`],
  [`char`, `string`, `Color`], [a string; for a color the one that `hex()` gives],
  [`T?`], [`null`, or the value. A present `none` in a `T??` is `null` as well, so it is read as `none`],
  [tuples, lists, sets], [an array],
  [maps], [an object with the keys as strings, in order],
  [`Instant`, `Date`, `Time`], [a string: `"2026-12-25T09:30:00.250Z"`, `"2026-12-25"` and `"09:30:00"`, as `iso` gives them. `decode` takes every text that `parse` takes, see below],
  [`json.Json`], [the value that it stands for: `null` for `.null`, a number for `.number`, and so on],
  [`json.Rest`], [an object with the entries of its map, in order. As the type of a field of a struct it is something else, see below],
  [structs], [an object with the fields in the order of their declarations. One that is `none` is left out, unless it has a default other than `none`: then it is `null`, because reading gives the default for what isn't there],
  [an enum without payloads], [the name of the case, as a string],
  [another enum], [the name of the case as a string if it has no payload. Otherwise an object with one entry: its key is the name of the case; its value is the part, if there is one without a name, and otherwise an object with the names of the parts, or their positions `"0"`, `"1"`, … ],
)

*What a struct doesn't know.* When a field of a struct has the type `json.Rest`, and isn't optional or anything else around it, it has no entry of its own in the object. `decode` puts every entry into it whose key is the name of no other field, and `encode` writes its entries into the same object, after those of the fields:
- The keys are in the order of the text. Of several entries with the same key the last one counts, at the place of the first.
- The field is never missing, with or without a default, and is empty if there is nothing for it. Its name isn't a name in the object: an entry with the key `rest` goes into a field `rest` like any other.
- An entry whose key is the name of another field isn't written, also if that field is `none` and left out.
- `names` changes the names of the fields before they are compared, and never the keys in a `Rest`.

#error-rule("json.two_rests")[A type that is `Codable` where that is needed, or that a file is read as, has a struct in it of which two fields have the type `json.Rest`.]

In a generic function, where a field has the type of a type parameter, that can't be seen. The first field with the type `json.Rest` gets the entries then, and the others are objects with names of their own.

Without `pretty` there is no white space outside of strings. With `pretty`, each entry stands on a line of its own, indented by two spaces for each level, with one space after `:`; empty arrays and objects are `[]` and `{}`.
In strings, `"`, `\` and the characters below U+0020 are escaped: as `\"`, `\\`, `\n`, `\r`, `\t`, and `\u00xx` for the others. Everything else is written as it is.

`json.fields_of<T>()` gives the names that the entries of a struct can have, in the order of its fields, with those that are left out because they are `none`, and without a field of the type `json.Rest`. For a type that isn't written by its fields the list is empty.

*Names in JSON.* `encode` and `decode` have a parameter `names`, which says how the names of fields, cases and parts of cases are written. `.same` is the default. The keys of maps are values and stay as they are, except the cases of an enum, which are names there too. The names in `path` are those of the text.

A `_` of a name counts if the character before it is there and is no `_`, and the one after it is a letter from `a` to `z`, in upper or lower case, or a digit.

- `.camel`: a `_` that counts is left out, and the letter after it is written in upper case. `tag_list` is `tagList`, `line_2` is `line2`, and `_id` stays `_id`.
- `.pascal`: the same, and the first character of the name is in upper case too if it is a letter from `a` to `z`: `TagList`.
- `.kebab`: a `_` that counts is written as `-`: `tag-list`.

Two fields of a struct, two cases of an enum or two parts of a case can have the same name afterwards, as `line_2` and `line2` have with `.camel`. Then nobody could tell them apart when the text is read.

#error-rule("json.same_name")[The value of a call of `encode` or `decode` has a type in it of which two fields, two cases or two parts of a case get the same name in JSON from `names`. If `names` isn't written as one of its four values, any of these counts.]

#choice[In a generic function, where the type isn't known, `encode` writes both, and which of them `decode` gives to which field is open.]

A type of one's own has no other text in JSON than this. Where one is needed, a function turns the value into a `Json`, and another one reads it from there.

*Moments in JSON.* `Instant.parse` takes a day, then `T`, `t` or a space, a time of day, and the distance to UTC. All have the digits that are shown here, with nothing before, between or after them, and a value that no calendar or clock has is `none`:

- A day is `2026-12-25`. For years before 0 and after 9999, the year has a sign and six digits, `+012026-12-25`. `-000000` isn't a year.
- A time of day is `09:30` or `09:30:00`, and the seconds may be followed by `.` and any number of digits, of which the first three count. An `Instant` may have the second `60`, which is the same as the next one.
- The distance is `Z`, `z`, or a sign and `02:00`, `0200` or `02`. A text without one isn't an `Instant`, because nobody could say which moment it is.

An `Instant` is written in UTC with three decimals. Parts of a millisecond are left out, downwards. `Date.parse` takes a day from the year -9999 to 9999, and `Time.parse` a time of day, whose decimals don't count.

`decode` accepts any text that is JSON by RFC 8259, with these rules:
- An entry that the struct doesn't have is ignored, unless a field has the type `json.Rest`. Of several entries with the same key only the last one counts. The values of the others can be anything that is JSON. The keys of a map are the same if the values read from them are (#sec("types-collections")).
- A missing entry gives the default of the field or of the part of a case, or `none` for an optional without one. Otherwise it is an error.
- `null` for a `Json?` is `.null`, and only a missing entry can be `none`, so `encode` always leaves out a `none` there. For every other optional `null` is `none`, whatever its default is.
- A number for an integer type must be whole and in range, however it is written: `1e3` and `5.0` are read.
- A string with an unpaired surrogate, a value of another kind, a case that doesn't exist, a value outside of a refinement type, and text after the end are errors.

#limit("Arrays and objects inside each other in JSON", "1000")[A text with more is an error for `decode`. `encode` of a value that would need more stops the program with `program.too_deep`.]

An error gives the first problem in the order of the text. `path` leads there, with a `.` between keys and positions: `items.3.price`. The wording of `message` isn't fixed.

#choice[The text in `JsonError.message`.]

== Refinement types <types-refinements>

`type Percent = int where self >= 0 && self <= 100` is a new type, whose values are those of the base type for which the condition holds. `self` in the condition is the value.

- The condition is pure, has the type `bool`, and may use constants and functions, but doesn't print. If it stops, the value isn't in the type.
- The base may be any type, also another refinement type. A refinement type can't have type parameters.
- Everything that works on the base works on the refinement type, and the result has the type that it has for the base: `p + 1` is an `int`.
- `Percent.from(e)` has the type `Percent?`. `e` fits the base; the result is `none` if the condition doesn't hold, also if it stops.
- If the condition is a range of numbers with constant ends that belong to it, and some value fits, `Percent.clamp(e)` has the type `Percent` and is the value in the range that is nearest to `e`. For NaN it is the upper end if there is one, and otherwise the lower one.

A value goes from the base to the refinement type without a word where the condition is _proved_, as below. A constant expression proves it by its value.

#error-rule("refine.unproved")[A value goes into a refinement type, and its condition doesn't follow from what is known there. The message suggests `from`, `clamp`, or an `if` with the condition.]

At a foreign boundary and in `json.decode` the condition is tested while the program runs.

=== What is known <types-facts>

A #term[fact] is a condition that holds whenever a place in the program is reached. The facts at a place are these:

+ Inside the first block of `if c`, the arm after a guard `c`, the body of `while c`, and to the right of `c &&`: `c`. In the `else` block, to the right of `c ||`, and after an `if c { … }` whose block always leaves: `!c`. `a && b` gives both facts, `!(a || b)` both negations.
+ After `let x = e`: `x == e`, if `e` is pure. For a `var` or a state, the same after an assignment.
+ For a name whose type is a refinement type: its condition. For the parts of a refined value: the same with the part.
+ In `for i in a..b`: `i >= a` and `i <= b`; with `..<`, `i < b`. In `for (i, x) in xs.enumerated()`: `i >= 0` and `i < xs.count`. Here `a`, `b` and `xs` have the values from before the loop.
+ In a branch chosen by `is` or a pattern with literals or ranges: what the pattern says about the numbers in it.
+ `xs.count >= 0` for every list, set, map and text.

A fact that mentions a variable ends where the variable is assigned, where a mutating function is called on it, and at the start of the body of a loop or quantifier that does either. If the variable is a state, it also ends at every call that has effects, and at `await`, and at the start of the body of a loop with one of these. It ends as well where the code of a handler or lambda begins, because that runs later: two handlers can run for one press, and the first can change what the second finds. A view sees a parameter of the function around it as a state that this function sets, and so do the handlers in it. For a field, this counts only for the field: `stock.sold += 1` ends the facts that mention `stock` as a whole, `stock.sold`, or a part of that, and those that mention `stock.left` still hold. An assignment to an item, and a mutating function, change the whole list, map or value that they are called on. Only the count of a list can still be known then (#sec("types-fixed")). What a `defer` does, it does at the end of its block. The parts of an expression count one after the other as they are written, arguments too: in `n > 0 && take(&n) > 1`, the second part ends the fact of the first, and in `f(xs.pop(), xs.count)`, a fact about `xs` holds in the first argument and not in the second. An assignment such as `t[t[0]] = 1` gives no fact, because it can change its own position.

=== What follows <types-entailment>

A condition is proved if it follows from the facts in linear arithmetic, with whole numbers for integers and real numbers for the others. In detail, the condition and the facts are read like this:

- `&&`, `||`, `!`, comparisons, `==` on `bool`, and `if` with branches of a number type or `bool` have their meaning.
- `+`, `-`, unary `-`, `*` by a constant, `/` and `%` by a constant other than 0, `min`, `max`, `clamp`, `abs` on integers have their exact meaning. Because these stop when a result is out of range, the result is also known to be in the range of its type.
- Names bound by `let` stand for their expressions as long as nothing in these has changed.
- A comparison of a `float` or a dimension with a constant has its meaning for numbers and is `false` for NaN. Computations with constants alone give what they give in the program, so 0 and -0 are told apart. `min`, `max` and `clamp` on them have theirs. Every other computation with them gives an unknown value.
- Any other pure expression is an unknown value of its type. The same expression with the same operands, where no variable in it has been assigned in between, is the same unknown. The same expression means the same functions, not only the same names. The call of a function value may read every state, so it is the same unknown only as long as no state may have changed. Each call of a foreign function that isn't `pure` is another unknown.

This question can always be decided, so all implementations accept the same programs.

Of the stops, only those of the linear arithmetic above count: where one of its results can be out of range, the condition isn't proved. Whether any other expression in the condition can stop isn't asked, because it is an unknown value.

#example[
```mosaic
type Start = List<int> where self[0] > 0 || self.count == 0

func start(xs: List<int>) -> Start {
  if xs.count == 0 { return xs }
  return [1]
}
```
Here `[]` becomes a `Start`, although `self[0]` stops for it. `Start.from([])` is `none` nevertheless, because it evaluates the condition.]

#example[
```mosaic
import std.num.{clamp}

type Percent = int where self >= 0 && self <= 100

func half(p: Percent) -> Percent = p / 2
func percent(part: int, whole: int) -> Percent = clamp(part * 100 / whole, 0, 100)
func first(xs: List<int>) -> Percent {
  if xs.is_empty || xs[0] < 0 || xs[0] > 100 { return 0 }
  return xs[0]
}
```
```mosaic-part
func next(p: Percent) -> Percent = p + 1                      // error, for 100
func area(a: Percent, b: Percent) -> Percent = a * b / 100    // error, not linear
```]

What is true for another reason, for example by a product of two variables or the body of a function, isn't proved. It needs `from`, `clamp` or an `if`.

=== Lists of a fixed length <types-fixed>

`T[n]` is the refinement type `List<T> where self.count == n`, the same one wherever it is written with the same `T` and `n`. In `T[m][n]`, `m` lists have `n` items each.

- `n` is written as a whole number from 0 to 2147483647. `T` mentions no type parameter.
- For the question whether a condition follows, the `count` of a list is known by how it is made, for every list and also where no type has a length:
  - of a list literal, the number of its items; of `List.filled(k, x)`, `max(k, 0)`,
  - of `xs.map(f)`, `xs.reversed()`, `xs.sorted()`, `xs.sorted(by: f)` and `xs.enumerated()`, `xs.count`,
  - of `xs.concat(ys)`, the sum of both; of `xs.zip(ys)`, the lesser one,
  - of `xs[a..<b]`, `b - a`; of `xs.take(n)`, `xs.drop(n)` and `xs.slice(a, b)`, what is left between the positions after they are moved into 0 to `xs.count`,
  - of `a..<b`, `max(b - a, 0)`, and of `a..b` one more before the `max`, for integers with at most 32 bits,
  - of an `if` with an `else`, and of a `match` with at most 8 arms and no guard, that of the branch that is chosen. If a branch always leaves, nothing is known.
  Counts are added and subtracted here without stopping.
- After a change in its place, the `count` of a list is known from what was known about it before: it is the same after `xs[i] = e`, after a change of a part of `xs[i]`, after `xs[a..<b] = ys` and after `xs.swap(i, j)`, one more after `push` and `insert`, one less after `remove(at: i)`, one less but not below 0 after `pop`, and `ys.count` more after `append(ys)` and `insert_all(ys, at: i)`. After every other mutating function, and at the start of a loop that changes the list, nothing is known about it.
- In a place, `xs[i] = e`, `xs[i] += e` and changes of a part of `xs[i]` are allowed, and so is `xs.swap(i, j)`, although `xs` has a refinement type: they keep the count. This holds for `T[n]` itself, and not for a type that has another condition on top of it.

#error-rule("type.fixed")[The number isn't a whole number in this range, or the type of the items mentions a type parameter.]

#error-rule("list.outside")[In `xs[i]`, `i` is written as a number, the type of `xs` says how many items it has, and there is none at `i`.]

#example[
```mosaic
struct Matrix { at: float32[16] }

func identity() -> Matrix {
  var out = Matrix(at: List.filled(16, 0.0))
  for i in 0..<4 { out.at[i * 5] = 1.0 }
  return out
}
```
```mosaic-part
func last(m: Matrix) -> float32 = m.at[16]    // error list.outside
```]

== Type aliases <types-aliases>

`type Handler = (Track) -> void` gives a type a second name. Both are the same type everywhere. An alias can have type parameters: `type Pairs<T> = List<(T, T)>`.

The alias of a struct makes values like the struct, with its own type parameters, and the fields have the types that they have in the type it stands for. Everything else that is written after its name and a `.` is that of the type itself.

#example[
```mosaic
struct Pair<A, B> { a: A, b: B }
type Swap<A, B> = Pair<B, A>
type Both<T> = Pair<T, T>
const a: Pair<float, string> = Swap<string, float>(1, "a")
const b = Both(1, 2.5)
const c = Both(1, "a")    // error type.mismatch
```]

#error-rule("type.alias_cycle")[An alias or the base of a refinement type is defined by itself, directly or through others.]

== Implicit conversions <types-conversions>

$Gamma tack A arrow.r.squiggly B$ is decided by the first of these steps that applies. Each step looks at the types only, except for the proof in step 4.

#algorithm("Convert", takes: [a value of type $A$ and an expected type $B$], gives: [a value of type $B$, or an error])[
  + If $A = B$, the value stays.
  + If $A$ is `never`, there is no value to convert.
  + If $B$ is $U#code("?")$: convert to $U$. The result is that value, present.
  + If $B$ is a refinement type that isn't among the bases of $A$: convert to the base of $B$. The condition must be proved for the result.
  + If $A$ is a refinement type: convert the same value from the base of $A$.
  + If $A$ and $B$ are in the table below, convert as it says.
  + Otherwise it is the error #code-ref("type.mismatch").
]

#table(
  columns: (auto, auto, 1fr),
  table.header[From][To][Result],
  [an integer type], [one whose range contains it], [the same number],
  [`int`, `int8` `int16` `uint8` `uint16`], [`float`], [the same number],
  [`int8` `int16` `uint8` `uint16`], [`float32`], [the same number],
  [`float32`], [`float`], [the same number],
  [`Ratio`], [`float`], [its number: `50%` is 0.5],
  [`px` #h(0.4em) `Ratio` #h(0.4em) `fr`], [`Extent`], [`.length(v)` #h(0.4em) `.part(v)` #h(0.4em) `.weight(v)`],
  [`int`, `List<Extent>`], [`Tracks`], [`.count(v)` #h(0.4em) `.list(v)`],
  [`int`], [`ColumnSpan`], [`.count(v)`],
  [`px`], [`Insets`, `Corners`], [`.all(v)`],
  [`px` #h(0.4em) `Ratio`], [`Offset`], [`Offset(length: v)` #h(0.4em) `Offset(part: v)`],
  [`Color`], [`Paint`, `Border`], [`.solid(v)` #h(0.4em) `Border(v)`, which is 1px wide],
  [`Motion`], [`Motions`], [`Motions(v)`, the same for all parts],
  [`bool`], [`Tristate`], [`.on` or `.off`],
  [`bool?`], [`Tristate`], [`.on` or `.off`, and `.unset` for `none`],
  [`bool`], [`fr`], [`1fr` or `0fr`],
  [`string`], [`Label`, `View`], [`.text(v)` #h(0.4em) `Text(v)`],
)

A call of a component already has the type `View`.
At most one row of the table is used for a value, so an `int` doesn't become a `float` and then something else.
Only the value itself is converted, not what is inside it: a `List<int>` never becomes a `List<float>`, and an `int?` never a `float?`. A literal with several items is checked item by item, so `[1, 2]` can be a `List<float>`.

A `uint32`, `int64` or `uint64` doesn't become a `float` by itself. #Sec("types-number-calls") says how it is done.

*Operands aren't converted.* An operator expects no type for its operands, apart from what #sec("expressions-operators") says about literals. `count * 1.5` with an `int` is an error; `float(count) * 1.5` is right. `1.5px * count` is right, because a dimension is multiplied by a `float`, which an `int` fits.
