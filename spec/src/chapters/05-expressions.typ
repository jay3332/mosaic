#import "../lib/spec.typ": *

= Constants, expressions and patterns <expressions>

This chapter gives the type and the value of every expression and pattern, the order of evaluation, and everything in an expression that stops the program.
The judgments and the conversions are those of #sec("types").

== Constant expressions <expressions-constants>

A #term[constant expression] is what stands after `=` in a `const`, or anything else that #sec("types-refinements") evaluates while compiling.
It has the same value as anywhere else. It must be pure and can't use `print`. It can use other constants and pure functions, but no foreign ones.

Constants are evaluated while compiling, also those that nothing uses, with three exceptions:

- A constant that needs a foreign function is evaluated at its first use while the program runs, and only once.
- An implementation may give up on an evaluation after 2 million calls and rounds of loops. The constant is then evaluated at its first use too.
- A constant of a type with type parameters whose value depends on them has a value for each type, and that is evaluated when the program uses it.

#error-rule("const.stops")[A constant expression, or a call of a `const` function (#sec("expressions-const-calls")), that is evaluated while compiling stops, for example by an overflow or by `panic`.]
#error-rule("const.not_pure")[A constant expression or the body of a `const` function has an effect, or uses a state, a property, a service, a context, or `print`. For a token of a theme it is `token.no_theme`.]
#error-rule("const.cycle")[A constant needs its own value: its expression, a function that this calls, the default of an argument that this leaves out, or the condition of a refinement type for which `from` tests a value, mentions it directly or through others. The compiler follows every use in the text, also one that would never run.]
#error-rule("const.too_much", severity: "warning")[A constant, or a call of a `const` function that would be evaluated while compiling, needs more work than an implementation does for one constant expression, so it is evaluated when the program gets there. There is one warning for each constant, and one for each function that is called.]

```mosaic-part
const size = 40_000
const area = size * size           // error const.stops: overflow
const a: int = b + 1               // error const.cycle
const b: int = a - 1
```

#limit("Work in a constant expression", "2 million")[An implementation evaluates every constant expression that needs at most 2 million calls and rounds of loops while compiling, and reports it if it stops.]

=== Files of the package <expressions-files>

`asset(path)` is a picture that comes with the program, `asset.text(path)` the text of a file, `asset.bytes(path)` its bytes, and `asset.names(path)` a list with the files in a folder and in those below it.
The compiler reads them, so it has to know every path that can come out of `path`. It takes all values that the names in it can have:

- A constant has its value.
- A name that `let`, a computed value or a pattern gives a value has that of the expression there, for all values of the names in that.
- A name that a `for` gives a value has that of each item.
- A parameter has the value that each call of the function in the program gives it.
- Anything else isn't known: state, properties, consumed names, tokens, parameters of handlers, and the result of a function with effects.

Conditions don't count: a path in an `if`, an arm of a `match` or a loop is read for all these values, whether the program gets there or not.

What the parameters of a lambda are depends on what is done with it. There the compiler evaluates the innermost expression around the lambda whose value holds no function, and takes the paths that come up. It does the same around a `var` that changes, and with the call of a function that calls itself. What is done there with the contents of files can need any amount of work, as long as no path and no condition or loop around one depends on it.

`asset.value<T>(path)` is the value that `json.decode<T>` gives for the data in a JSON or TOML file, where an `image` is the path of a picture seen from that file. `T` holds no type parameter. If the path is computed, it can depend on the values of other files.

`markdown.files<T>(folder, at: f)` is a list with the files of a folder and of those below it that end with `.md`, sorted like `asset.names`. `T` is what stands in the head of each, between two lines `---` at its top, and holds no type parameter. A value without quotes there is what `T` wants: a number, a boolean or a text. In what follows the head, a link to another file of the folder leads to what `f` makes of its name, and it is a warning, `asset.missing`, if the package has no file at the path of a picture or of a link that ends with `.md`.

#error-rule("markdown.html", severity: "warning")[A text that `markdown.files` reads has HTML outside of code: a name that HTML has, between `<` and `>`, or a comment `<!--`. `Markdown` shows it as the text that it is.]
#error-rule("markdown.unknown", severity: "warning")[A text that `markdown.files` reads has a tag, `::name` or `:::name`, whose name is no literal of the program and none of the five that `markdown.notes` shows.]

#limit("Paths of one call", "200,000 combinations, 2 million rounds")[An implementation finds the paths of a call for up to 200,000 combinations of the values that the names in it can have, if the evaluations for all of them together need at most 2 million calls and rounds of loops.]

#error-rule("asset.constant")[The path of a file isn't known while compiling, or an implementation may give up on finding it.]

```mosaic-part
const names = asset.names("photos")
const photos: List<image> = names.map(name => asset("photos/$name"))
func in_folder(name: string) -> image = asset("photos/$name")

component Page {
  state chosen = "cat.png"
  Column {
    for name in names { Image(asset("photos/$name"), label: name) }
    Image(in_folder("cat.png"), label: "A cat")
    Image(in_folder(chosen), label: "Chosen")       // error asset.constant
  }
}
```

=== Calls that are computed while compiling <expressions-const-calls>

A function with the modifier `const` asks for its calls to be constant expressions wherever they can. This holds for a call that names it directly, outside of a constant, if

- every argument, also the value in front of the dot, is made only of literals, constants, operators, lambdas and calls without effects, and none of them needs something from around the call: a variable, a parameter, a property, a state, a context, a service, a token, or `await`, `?` or `return`;
- no type in it depends on a type parameter of the code around it.

Such a call is evaluated while compiling and only once, as if a constant with it stood in its place. If it stops, that is an error where the call stands, also in code that would never run. A call that isn't like this runs when the program gets there, and so does one that takes more work than a constant may, or whose value is too large to be written into the program.
The value is the same in all cases.

A `const` function must have a body that a constant expression could use: without effects, `needs`, `print` and tokens. It is a function of a module, a theme or a type, and neither `async` nor `mutating`.
It can open files of the package. Their paths are found first, for all calls of the function, also for those that run.

```mosaic-part
const func share(of: int) -> int = 100 / of

func a() -> int = share(3)         // 33 is in the program
func b() -> int = share(0)         // error const.stops: divides by zero
func c(n: int) -> int = share(n)   // runs, and stops for 0
```

#choice[How large a value may be to be written into the program.]

== Order of evaluation <expressions-order>

$sigma$ is the state: the value of each variable, and everything outside of the program.

#judgment($sigma tack e arrow.b.double v tack.l sigma'$)[In the state $sigma$, the expression $e$ has the value $v$, and leaves the state $sigma'$ behind.]

Where $sigma'$ is left out, it is $sigma$.

*From left to right.* The operands of an expression are evaluated completely, one after the other, in the order in which they are written, each in the state that the one before it left. Then the operation itself is done.

#infer(
  name: "E-Operands",
  $sigma_0 tack e_1 arrow.b.double v_1 tack.l sigma_1$,
  $...$,
  $sigma_(n-1) tack e_n arrow.b.double v_n tack.l sigma_n$,
  $"op"(v_1, ..., v_n) = v$,
  $sigma_0 tack "op"(e_1, ..., e_n) arrow.b.double v tack.l sigma_n$,
)

This covers both sides of an operator, the value before a `.`, `(` or `[` and what follows it, the items of a collection, and the parts of a string.
If an operand stops, leaves or waits, the ones after it aren't evaluated.

These evaluate only some of their operands:

#table(
  columns: (auto, 1fr),
  table.header[Expression][Evaluates],
  [`a && b`], [`a`; and `b` only if `a` is `true`],
  [`a || b`], [`a`; and `b` only if `a` is `false`],
  [`a ?? b`], [`a`; and `b` only if `a` is `none`],
  [`a?.m…`], [`a`; and the rest of the chain, with its arguments, only if `a` isn't `none`],
  [`if`, `match`], [conditions, patterns and guards until one decides, then one branch],
  [`x => e`], [nothing],
  [`forall`, `exists`], [items until one decides the result],
)

There is no other rule about when something happens. A pure expression that isn't needed may be left out only if it can't stop the program.

#example[Prints `a`, `b`, `c`, and then stops because of the index.
```mosaic
func loud(name: string, value: int) -> int {
  print(name)
  return value
}
func f() -> int = [loud("a", 1), loud("b", 2)][loud("c", 2)]
```]

== Literals and collections <expressions-literals>

Literals have the values given in #sec("lexical"). Their types are:

#table(
  columns: (auto, auto, 1fr),
  table.header[Literal][Type][Where another type is expected],
  [`42`, `-42`], [`int`], [any number type that has it (#sec("types-numbers"))],
  [`1.5`], [`float`], [`float32`],
  [`16px`, `50%`, …], [the type of the unit], [],
  [`true` `false`], [`bool`], [],
  [`'a'`, `"a"`, `#2bc0de`], [`char`, `string`, `Color`], [],
  [`none`], [none by itself], [every `T?`],
)

*Tuples.* `(a, b)` has the type `(A, B)` made of the types of its parts. Where a tuple type with the same number of parts is expected, each part is checked against its part of that type.

*Lists and sets.* `[a, b, c]` is a list of its items, in order. Where a `Set<T>` is expected, it is the set made by adding them in order.

#rules(
  infer(inline: true, name: "T-List", $Gamma tack e_i : T "for all" i$, $Gamma tack #code("[") e_1 #code(",") ... #code(",") e_n #code("]") arrow.l.double #code("List<")T#code(">")$),
  infer(inline: true, name: "T-Set", $Gamma tack e_i : T "for all" i$, $Gamma tack #code("[") e_1 #code(",") ... #code(",") e_n #code("]") arrow.l.double #code("Set<")T#code(">")$),
)

If no list or set is expected, the type is the list of the join of the types of the items (#sec("types-join")).

*Maps.* `[k: v, …]` is a map made by adding the pairs in order: first $k_1$ is evaluated, then $v_1$, then $k_2$, and so on. `[:]` is the empty map. The types are found as for lists, for keys and values separately.

#error-rule("map.duplicate_key", severity: "warning")[A map has two literals as keys that are the same key. The later value counts.]

== Names and members <expressions-names>

*Names.* What a name stands for is decided by #sec("declarations-lookup"). A name of a value has the type that it was declared with, and its value is the one that it has at this moment.

#infer(name: "T-Name", $x : T in Gamma$, $Gamma tack x => T$)

The name of a theme is a value of the type `Theme` (#sec("style-parts")).

A function that is named without being called is a function value (#sec("types-functions")). This works for functions of a module and functions of a component or service, for `value.function`, which keeps the value that `value` has now, and for `Type.function`. A function with `needs` is the same as a lambda that calls it, so it finds the value that the context has when it runs. It doesn't work for a generic function whose type arguments don't follow from the expected type, or for cases, types, components and `mutating` functions.

#error-rule("name.not_a_value")[A name is used as a value that isn't one: a type, a module, a component without `( )`, a trait, a template, a gesture, a group of tokens, an implementation of a service, or a case with a payload. Or a component, a service or a constant calls an implementation of a service that it doesn't provide (#sec("async-provide")).]

*Members.* `e.m` is found by these steps, where $T$ is the type of `e`:

#algorithm("Find a member", takes: [a type $T$ and a name $m$], gives: [a member or an error])[
  + If $T$ has a member $m$ for values — a field, a part of a tuple, a computed value, a function, or one that is built in — and it can be seen here (#sec("declarations-extend")), this is it.
  + If $T$ is a type parameter, look for $m$ in the traits of its bounds. If two of them have it, that is an error.
  + If $T$ is a refinement type, look in its base. If $T$ is `Ratio`, look in `float`.
  + Otherwise it is the error #code-ref("type.unknown_member"), or #code-ref("type.optional") if $T$ is an optional and what is below its `?` has $m$.
]

`T.m` with the name of a type finds constants, static functions and cases in the same way.
`module.m` is the exported item `m` of an imported module.

A field and a function never have the same name in one type, so `t.f(x)` has one meaning: it calls the member `f`, which is a function of `t` or a value that is a function.

=== Implied members <expressions-implied>

`.m` is a member of the type that is expected. `.m(…)` calls it, and more can follow: `.slide_up.after(30ms)`.

#algorithm("Resolve an implied member", takes: [`.m` with what follows it, and an expected type $B$], gives: [an expression])[
  + Take away every `?` from the end of $B$. What is left is $U$.
  + If the type $U$ has a case, constant or static function $m$, then `.m` is $U$`.m`. If it hasn't and $U$ is a refinement type, use its base for $U$ and repeat this step.
  + The whole chain is then checked like $U$`.m…` against $B$, with conversions.
]

The members of other types that convert to $B$ aren't considered. Where a `Paint` is expected, `.clear` is `Paint.clear`, and `.white` is an error, though a `Color` would fit.

#error-rule("type.unknown_implied")[The expected type has no member with the name after the `.`. The message lists similar names.]

#example[
```mosaic
import std.drawing.{Point}
import std.input.{Direction}
import std.style.{Extent}

const start: Point? = .zero
const shape: Extent = .length(20px)
func is_vertical(way: Direction) -> bool = way in [.up, .down]
```
```mosaic-part
func is_vertical(way: Direction) -> bool =
  [.up, .down].contains(way)                               // error type.unknown
```
In the second function, `.up` has no expected type, because `contains` is looked for in the type of the list first.]

== Calls and arguments <expressions-calls>

A call `f(…)` calls a function, a function value, a member, a case or a type. #Sec("components-properties") has the rules for components, which differ slightly.

#algorithm("Match arguments to parameters", takes: [parameters $p_1 … p_n$ and arguments], gives: [an argument or default for each parameter])[
  + The arguments without a name belong to the first parameters, in order.
  + Each argument with a name belongs to the parameter with this name.
  + Each parameter that is left gets its default.
]

#error-rule("call.arguments")[There are too many arguments, a parameter gets two of them, a parameter without a default gets none, or a label is missing without which another function with the same name could be meant (#sec("types-traits")).]
#error-rule("call.unknown_name")[No parameter has the name of an argument.]
#error-rule("call.order")[An argument without a name follows one with a name.]
#error-rule("call.not_callable")[Something is called that isn't a function, a case, a type or a component.]
#error-rule("call.unnamed", severity: "warning")[A call has two or more arguments, and one without a name is the literal `true` or `false`, also in parentheses, for a parameter that is declared as `bool` or `bool?`. There is one warning for each call.]
#error-rule("call.swapped", severity: "warning")[Two or more arguments without a name _lie crosswise_: each of them carries the name of the parameter of another one, in a ring, and would also fit that parameter. There is one warning for each call.]

An argument _carries a name_ if it is one, or ends in the name of a member, also in parentheses and behind `?.`: `height`, `size.height` and `sizes[0]?.height` all carry `height`.
In a ring of two, each has the name of the other's parameter: `area(height, width)` for `func area(width: int, height: int)`.

Both warnings are given only in the package that is built, and only if nothing is wrong with the arguments. Neither is given for a call of a component, or if an argument without a name from the first of these on can't get one, because its parameter has none, as in a case without labels.

`call.unnamed` isn't given for a _row of a table_: a call of a struct or a case that is itself an item of a list or a value of a map that is written out, and calls of structs and cases among its arguments. The declaration is the head of the table.

`call.swapped` isn't given where it is meant:
- in the body of the function that is called, and in the body or an `extend` of the type that is made;
- for a call directly behind the `=>` of a lambda that turns its own parameters, which stand in the order of the function: `(a, b) => order(b, a)`;
- if the same body also calls the function with the same arguments for the parameters whose names they carry.

#example[
```mosaic
func save(name: string, overwrite: bool) -> string = if overwrite { name } else { "new $name" }
func area(width: int, height: int) -> string = "$width by $height"

func notes() -> string = save("notes", overwrite: true)
func turned(width: int, height: int) -> string = area(width: height, height: width)
```
```mosaic-part
func notes() -> string = save("notes", true)                                      // warning call.unnamed
func turned(width: int, height: int) -> string = area(height, width)              // warning call.swapped
```]

#infer(
  name: "T-Call",
  $f #code("(") p_1 #code(":") T_1 #code(",") ... #code(",") p_n #code(":") T_n #code(")") #code("->") R$,
  $"arguments match"$,
  $Gamma tack e_i arrow.l.double T_i "for each given" p_i$,
  $Gamma tack f#code("(") e_1 #code(",") ... #code(")") => R$,
)

In words: a call has the result type of the function if every argument fits its parameter. For a generic function, #sec("types-inference") finds the types first.

*Evaluation.* First the value before the `.`, or the function value that is called. Then the arguments, in the order in which they are written, whatever the order of the parameters. Then the defaults that are needed, in the order of the parameters. Then the body.

*Defaults.* The default of a parameter or a field is evaluated anew for each call that needs it. It is an expression of the module where it is written, and sees only names of that module: no other parameters, no fields and no `self`. It must be pure. Like the body of a function it can use tokens, which then have the values that they have for the caller.

#error-rule("call.default")[A default uses a parameter, a field or `self`.]

Defaults of properties of components can use more. #Sec("components-properties") defines them.

A function whose result is `never` doesn't return. What follows it in the same block is never reached.

== Operators <expressions-operators>

=== Arithmetic <expressions-arithmetic>

`+`, `-`, `*`, `/` and `%` work on two values of the same number type, and on dimensions as #sec("types-dimensions") says.
`-e` works on dimensions and on the number types that have negative numbers, so not on a `uint8`.

#rules(
  infer(inline: true, name: "T-Arith", $N "is a number type"$, $Gamma tack a => N$, $Gamma tack b => N$, $Gamma tack a plus.o b => N$),
  infer(inline: true, name: "T-Neg", $N "is a number type with negative numbers, or a dimension"$, $Gamma tack a => N$, $Gamma tack code("-") a => N$),
)

Here $plus.o$ is any of the five operators, and a refinement type counts as its base.

*Literals as operands.* An operand made only of integer literals, or of a float literal next to a `float32`, takes on a type. `&`, `|`, `^` and `!` count like the five operators here (#sec("expressions-bits")). `<<` and `>>` do too, if their left side is made only of integer literals: that side takes on the type.

#algorithm("Types of the operands of a binary operator", takes: [$a plus.o b$ and perhaps an expected type $E$], gives: [types for $a$ and $b$])[
  + If neither $a$ nor $b$ is flexible (#sec("types-inference")), find both by themselves.
  + If one is flexible, find the type $T$ of the other. Check the flexible one against $T$ if $T$ is a number type. If $T$ is a dimension, check it against `float`.
  + If both are flexible, check both against $E$ without its `?` and refinement if this is a number type, and otherwise against `int`. With an operator on bits, only an integer type counts.
]

#example[
```mosaic
const half: float = 1 / 2                                  // 0.5
const third = 1 / 3                                        // 0, an int
func share(n: int, all: int) -> float = float(n) / float(all) * 100
func next(n: int64) -> int64 = n + 1
```
```mosaic-part
func share(n: int, all: int) -> float = n / all * 1.5      // error type.operator
const wide = 44px + 2                                      // error type.operator
```]

*Integers.* `+`, `-`, `*` and unary `-` give the exact result.
`a / b` is the exact quotient without its fraction, so it is rounded toward zero. `a % b` is $a - b dot.c (a "/" b)$, so it has the sign of $a$ or is 0.

#table(
  columns: (auto, auto, auto, auto, auto, 1fr),
  table.header[][`7`, `2`][`-7`, `2`][`7`, `-2`][`-7`, `-2`][`-2147483648`, `-1`],
  [`a / b`], [`3`], [`-3`], [`-3`], [`3`], [stops: #code-ref("int.overflow")],
  [`a % b`], [`1`], [`-1`], [`1`], [`-1`], [`0`],
)

#stop-rule("int.divide_by_zero")[An integer is divided by 0 with `/` or `%`, or a `ByteSize` with `%`.]

A result out of range stops with #code-ref("int.overflow"). This is so for each single operation, also if a later one would bring the number back into range, and in every build.

*Floats.* `+`, `-`, `*` and `/` are those of IEEE 754. Nothing stops: `1.0 / 0.0` is an infinity and `0.0 / 0.0` NaN. A result that is too large for a `float`, so that it is rounded to $2^1024$ or more, is an infinity with its sign.
`a % b` is $a - n b$ computed exactly, where $n$ is $a \/ b$ without its fraction. It has the sign of $a$, also if it is zero. It is NaN if $a$ is infinite or $b$ is 0, and $a$ if only $b$ is infinite.
The rules for `float32` and dimensions are in #sec("types-numbers") and #sec("types-dimensions").

*Texts.* `a + b` of two texts is the text with the characters of `a` and then those of `b`. No other type is turned into a text: `"n = " + n` is an error, and `"n = $n"` is right.

#infer(name: "T-Join", $Gamma tack a => code("string")$, $Gamma tack b => code("string")$, $Gamma tack a code("+") b => code("string")$)

#error-rule("type.operator")[An operator is used with types that it doesn't work on. For a text next to something else the message suggests an interpolation, for two lists `concat`, and for an `int` next to a `float` `float(…)`.]

*Several numbers.* `Point`, `float2`, `float3` and `float4` (#sec("types-vectors")) have operators that work on their fields one by one. $V$ is one of these types, and $n$ an expression that fits `float`, as for dimensions.

#table(
  columns: (auto, auto, 1fr),
  table.header[Written][Type][Value],
  [$v #code("+") v'$ #h(0.6em) $v #code("-") v'$ #h(0.6em) $#code("-") v$], [$V$], [each field is the operation on this field of the operands],
  [$v #code("*") n$ #h(0.6em) $n #code("*") v$ #h(0.6em) $v #code("/") n$], [$V$], [each field is the operation on this field of $v$ and $n$],
  [$v #code("*") v'$], [$V$], [as for `+`, if $V$ isn't `Point`],
)

Both operands are evaluated once, the left one first. An integer literal beside a $v$ is a `float`.

#example[
```mosaic
import std.drawing.{Point}
import std.num.{float3}

func middle(a: Point, b: Point) -> Point = (a + b) * 0.5
func lit(color: float3, light: float3) -> float3 = color * light + 0.1 * color
```
```mosaic-part
func area(a: Point, b: Point) -> Point = a * b             // error type.operator
func moved(a: Point) -> Point = a + 4px                    // error type.operator
```]

*Types of a program.* A struct, an enum or a type parameter has the operators that are declared for it (#sec("declarations-signs")). For `a + b`, and in the same way for `-`, `*`, `/`, `%`, `&`, `|` and `^`, let $A$ and $B$ be the types of the operands, each found by itself, where a refinement type counts as its base:

+ If a rule above, or in #sec("expressions-bits"), has the operator for $A$ and $B$, it is that.
+ Otherwise it calls the function of $A$ with this sign whose parameter is a $B$. If there is none, $B$ is a number type or `Ratio`, and exactly one function has a number type as its parameter that $B$ can be converted to, it calls that one.
+ Otherwise, if $A$ is a number type or `Ratio` and the operator is `*` or `+`, it is the previous rule with $A$ and $B$ exchanged: $n #code("*") v$ means $v #code("*") n$. $n$ is still evaluated first.
+ Otherwise it is #code-ref("type.operator").

`-a` and `!a` call the function of the type of `a` with this sign and without a parameter. For a type parameter, the functions are those of its bounds.
The operands are evaluated once, the left one first, and then the function is called. The type that is expected of the whole plays no part.

A literal without a unit beside such a type has the number type that a function of the other side with this sign takes, if one does. A literal with a fraction is a `float`, or a `float32` if that is what the function takes. A name such as `.append` belongs to the type of the other side. No literal becomes a value of a declared type.

#example[
```mosaic
struct Meters {
  number: float
  func +(other: Meters) -> Meters = Meters(number + other.number)
  func *(by: float) -> Meters = Meters(number * by)
}
func far(a: Meters) -> Meters = a + 2 * a
```
```mosaic-part
func area(a: Meters) -> Meters = a * a                    // error type.operator
func more(a: Meters) -> Meters = a + 2                    // error type.operator
```]

=== Bits and shifts <expressions-bits>

`&`, `|` and `^` combine two integers of the same type bit by bit, in two's complement. `!a` on an integer flips all its bits.
`a << n` and `a >> n` take an `int` as $n$ and give the type of `a`. `<<` moves the bits up, puts zeros below, and drops what goes beyond the width, so it never overflows. `>>` moves them down; at the top it repeats the sign for signed types and puts zeros for the others.

#stop-rule("int.shift")[An integer is shifted by a negative number of bits, or by at least as many as its type has.]
#error-rule("int.shift")[The number of bits is written there as a number, with or without a `-`, and would stop the program each time.]

=== Equality <expressions-equality>

`a == b` and `a != b` give a `bool`. `a != b` is always `!(a == b)`.

#infer(
  name: "T-Eq",
  $"the join of" a "and" b "is" T$,
  $T : #code("Equatable")$,
  $Gamma tack a code("==") b => code("bool")$,
)

In words: the two sides must have a common type, and its values must be comparable. The join (#sec("types-join")) lets an `int?` meet an `int`, and a refinement type its base. Also, a `Ratio` may meet a `float`. If one side is a flexible expression, the type of the other is expected for it: `step == .done`, `.done == step`, `n == 3`, `input == Input(held: [.left])`. The left side is still evaluated first. A list, a map or a tuple that is written out takes on the type of the other side in the same way, if that is a list or a set, a map, or a tuple with as many parts, or an optional one of these. If both sides are written out and not flexible, this is the type of the left one.

#table(
  columns: (auto, 1fr),
  table.header[Type][Equal if],
  [numbers, dimensions], [the numbers are equal. `0.0 == -0.0`, and NaN isn't equal to anything, not even itself],
  [`bool` `char` `string` `Color`], [they are the same],
  [`T?`], [both are `none`, or both have equal values],
  [tuples, structs], [all parts are equal],
  [enums], [the cases are the same, and all parts of the payload are equal],
  [`List`], [the counts are the same, and the items at each position are equal],
  [`Set`, `Map`], [they have the same keys, and for a map equal values for each. The order doesn't matter],
  [`image`], [both come from the same address, from files with equal bytes, or from equal pixels or identical numbers in rows of the same width],
)

`e == none` and `e != none` work for every optional, also if the values below can't be compared.

#error-rule("type.not_equatable")[`==` or `!=` is used on functions, views, handles, or something that contains them.]

=== Order <expressions-comparison>

`<`, `<=`, `>` and `>=` need two sides with a common type, like `==`, that is `Comparable` (#sec("types-built-in-traits")).

- Numbers and dimensions are compared as numbers. Every one of the four gives `false` if a side is NaN.
- Characters are compared by their numbers, and texts by the first character that differs; a text that is the start of another one is less. This isn't the order of a dictionary.
- `false < true`.
- For every other type, and for a type parameter, `a < b` means `a.compare(b) is .less`, `a > b` means `a.compare(b) is .greater`, `a <= b` means `!(a.compare(b) is .greater)`, and `a >= b` means `!(a.compare(b) is .less)`. Tuples compare by the first part for which `compare` doesn't give `.equal`.

#note[`max(x, y)` of the library is generic, so it uses `compare`, which puts NaN above all numbers. `max(0.0, x)` is NaN if `x` is, and `clamp(x, 0.0, 1.0)` is then 1.]

#error-rule("type.not_comparable")[`<` or one of the others is used on values of a type that isn't `Comparable`.]

=== Logic <expressions-logic>

`!a`, `a && b` and `a || b` work on `bool`s only. `&&` and `||` evaluate the right side only if the left one doesn't decide. Nothing else counts as true or false.

#rules(
  infer(inline: true, name: "T-And", $Gamma tack a : code("bool")$, $Gamma, a tack b : code("bool")$, $Gamma tack a code("&&") b : code("bool")$),
  infer(inline: true, name: "T-Or", $Gamma tack a : code("bool")$, $Gamma, #code("!")a tack b : code("bool")$, $Gamma tack a code("||") b : code("bool")$),
)

$Gamma, a$ is $Gamma$ with the fact that $a$ is true (#sec("types-facts")).

=== Working with optionals <expressions-optionals>

*`a ?? b`* is the value in `a`, or `b` if `a` is `none`.

#rules(
  infer(inline: true, name: "T-Or-Else", $Gamma tack a => T#code("?")$, $Gamma tack b arrow.l.double T$, $Gamma tack a code("??") b => T$),
  infer(inline: true, name: "T-Or-Maybe", $Gamma tack a => T#code("?")$, $Gamma tack b arrow.l.double T#code("?")$, $Gamma tack a code("??") b => T#code("?")$),
)

The first rule is tried first. The second one is for a `b` that is an optional itself.

*`a?.m`* is `none` if `a` is, and otherwise the member `m` of the value in `a`. Everything that follows in the same chain of `.`, `( )` and `[ ]` belongs to it: in `a?.b.c(x)[0]`, nothing after `?.` is evaluated if `a` is `none`. The chain ends at a postfix `?` or at any other operator, and parentheses around it end it too.

If the rest of the chain has the type $U$, the whole has the type $U#code("?")$; but if $U$ is an optional already, just $U$, and if it is `void`, then `void`.

`a?.m = e` and a call `a?.f(x)` of a mutating function change the value in `a` (#sec("statements-assignment")).

*`e?`* takes the value out, or leaves the function. Let $R$ be the result type of the innermost function or lambda around it.

#table(
  columns: (auto, auto, 1fr),
  table.header[Type of `e`][Type of `e?`][If there is no value],
  [$T#code("?")$], [$T$], [returns `none`. $R$ must be an optional],
  [$#code("Result<")T#code(",") E#code(">")$], [$T$], [returns `.error(x)` with the error `x`. $R$ must be a `Result<S, F>`, where $F$ is $E$],
  [the same], [$T$], [returns `.error(.c(x))`, if $F$ isn't $E$ but an enum with exactly one case `c` whose payload is a single part of type $E$],
)

It leaves in the same way as `return` (#sec("statements-leaving")), so `defer`s run. If $R$ is a refinement type, this is about its base, and what is returned must be proved to fit, as at a `return` (#code-ref("refine.unproved")).

#error-rule("try.type")[Postfix `?` is used on something that is neither an optional nor a `Result`, or where the innermost function or lambda can't return what is missing.]
#error-rule("type.not_optional")[`??` or `?.` is used on something that can't be `none`.]

#example[
```mosaic
import std.http.{HttpError}
import std.json
import std.json.{JsonError}

enum LoadError { case http(HttpError), case format(JsonError) }

async func load(url: string) -> Result<List<int>, LoadError> needs { http } {
  let answer = await http.get(url)?
  let list = json.decode<List<int>>(answer.text)?
  return .ok(list)
}
```
The first `?` returns `.error(.http(e))`, and the second one `.error(.format(e))`.]

=== Membership and tests <expressions-membership>

*`x in s`* gives a `bool`. `x` is evaluated first.

#table(
  columns: (auto, 1fr),
  table.header[`s`][True if],
  [`a..b`, `a..<b`], [`a <= x && x <= b`, or with `..<`, `a <= x && x < b`. The three have a common type that is `Comparable`; `a` and `b` are both evaluated, and no list is made],
  [`List<T>`], [an item is equal to `x`; `T` is `Equatable`],
  [`Set<T>`], [`x` is the same key as an item],
  [`Map<K, V>`], [there is an entry for the key `x`],
)

`x` is checked against the type of the items, so `.done in steps` works. For texts there is `contains`.

*`e is p`* tells whether the value of `e` matches the pattern `p` (#sec("expressions-patterns")). The pattern can't bind names, because nothing could use them.

#error-rule("match.binds_nothing")[A word in a pattern after `is` isn't a case, so it would be bound. The message suggests `if let`.]

=== Ranges <expressions-ranges>

`a..b` contains both ends, `a..<b` not the last one. Outside of `in`, `for` and patterns, both sides have the same integer type `I`, and the range is a `List<I>` (#sec("types-collections")).
`1..0` is empty, and `n..n` has one item. `a..b` is right up to the greatest integer: `for i in 2147483646..2147483647` runs twice.

#error-rule("type.range")[A range of something other than integers is used as a list.]

=== Indexes <expressions-index>

#rules(
  infer(inline: true, name: "T-Index", $Gamma tack a => #code("List<")T#code(">")$, $Gamma tack i : code("int")$, $Gamma tack a#code("[")i#code("]") => T$),
  infer(inline: true, name: "T-Key", $Gamma tack a => #code("Map<")K#code(",") V#code(">")$, $Gamma tack k : K$, $Gamma tack a#code("[")k#code("]") => V#code("?")$),
)

An index outside of $0 <= i < "count"$ stops with #code-ref("list.index"), and a negative one doesn't count from the end. A missing key gives `none`. Nothing else can be indexed.

=== Quantifiers <expressions-quantifiers>

`forall x in xs where c { p }` is `true` if `p` is for every item of the list `xs` for which `c` is. `exists` is `true` if `p` is for at least one of them. So for an empty list, the first is `true` and the second `false`.
With several names, each stands for any item, and every combination counts, also the same item twice. They are tried in order, the last name fastest, until the result is known.
`xs` has a `List` or a `Set` type, `c` and `p` are pure and have the type `bool`. #Sec("specs-meaning") says what they mean about views and states.

=== Other operators <expressions-others>

`await e` and `spawn e` are in #sec("async-tasks"), `raw` and `bind` in #sec("views-arguments") and #sec("components-bind"), and `render` in #sec("tests").

== Lambdas <expressions-lambdas>

A lambda is a function without a name. Its value is a function value.

#infer(
  name: "T-Lambda",
  $Gamma, x_1 : A_1, ..., x_n : A_n tack b : R$,
  $Gamma tack #code("(") x_1 #code(",") ... #code(",") x_n #code(") =>") b arrow.l.double #code("(") A_1 #code(",") ... #code(",") A_n #code(") ->") R$,
)

In words: a lambda fits a function type if its body gives the result type when the parameters have the types of the function type.

- It has exactly as many parameters as the type. `_` stands for one that isn't used.
- If the type has one parameter, which is a tuple, the lambda can have one parameter for each part of it instead: `xs.enumerated().map((i, x) => "$i: $x")` means `xs.enumerated().map(pair => { let (i, x) = pair; return "$i: $x" })`.
- A type that is written at a parameter must be the same as the one that is expected.
- If no function type is expected, every parameter needs a written type, and the result type is found from the body.
- After `=>`, an expression is the result. A block gives its result with `return`, like the body of a function. If the result type is `View`, a block is a view block (#sec("views-blocks")).
- If the result type is known to be `void`, the body can have any type, and its value is dropped: `() => count += 1` and `() => list.pop()` both fit `() -> void`.
- If no result type is known, it is that of the expression after `=>`, or the join of the types after `return` in the block, or `void` if it has none. If the body has a postfix `?` on an optional, outside of inner lambdas, and this type isn't an optional, it becomes one. It also does if the result type is an optional of something that isn't known, so `x => x` fits a `(int) -> K?` with `K` = `int`. For `void`, this `?` is the error `try.type`.
- `async` in front makes an `async` function value. A lambda fits an `async` type only with it, and other types only without. There is one short form: where an `async` type is expected, a lambda without `async` whose body is a call of an async function, as in `i => load(i)`, means `async i => await load(i)`.

#error-rule("type.parameters")[A lambda has another number of parameters than the function type that is expected, and than the parts of the one tuple that this function gets.]

*What a lambda captures.* When a lambda is evaluated, it keeps the value that each `let`, `var`, parameter and `self` of a value type has at this moment, if its body mentions the name. Later assignments to the variable don't change that copy, and the body can't assign to it. A `let` among views isn't kept: it is a cell (#sec("execution-cells")), and the body reads what the views were updated with last before it runs.
Members of the component or service around it aren't captured. The body reads and writes them as they are when it runs.

#error-rule("lambda.captured")[The body of a lambda assigns to a `var` or to `self` from outside, or calls a mutating function on it.]
#error-rule("lambda.stale", severity: "warning")[A lambda that isn't used at once mentions a `var` from outside, and an assignment to it stands later in the text.]

A lambda is _used at once_ if it is an argument of a call, and all of these hold. Every other lambda can be kept.

- The parameter is declared with a function type, before type arguments are put in.
- The function that is called is pure (#sec("statements-purity")). If it is `async`, `await` stands before the call.
- Nothing that is left after the call can hold the lambda: neither the result type nor, for a `mutating` function, the type of the value that it is called on contains a function type or `View`.

So the code of the function doesn't matter, only its head. `sizes.map(n => n * group.count)` uses its lambda at once. `jobs.push(() => n)`, `toasts.show("Gone", run: () => add(n))` and `let f = () => n` can keep it.

#example[
```mosaic
func both() -> (int, int) {
  var n = 1
  let get = () => n
  n = 2
  return (get(), n)
}
```
The result is `(1, 2)`, and the second line of the body gives the warning.]

== Conditions <expressions-conditions>

`if` and `while` have a list of conditions, separated by commas. Each is an expression of type `bool`, or `let p = e`. They are tested from left to right until one fails. If none does, the first block runs.

`let p = e` holds if the value of `e` matches the pattern `p`. The names that `p` binds can be used in the conditions after it and in the first block, but not after `else`.
If `e` is an optional, its value is opened first, as in a `match`: `if let track = selected` holds if there is a value, and `track` is that value.

#infer(
  name: "T-If-Let",
  $Gamma tack e => T$,
  $p : T tack.l Delta$,
  $Gamma, Delta tack a : R$,
  $Gamma tack b : R$,
  $Gamma tack #code("if let") p #code("=") e #code("{") a #code("} else {") b #code("}") : R$,
)

In words: the names from the pattern, $Delta$, are known in the first block only. The judgment for patterns is in #sec("expressions-patterns").

#error-rule("match.always")[The pattern of an `if let`, `while let` or `let … else` matches every value, so there is nothing to test. The same goes for a condition that follows `let p = e` after `&&`: it is a part of `e`, and a comma is meant.]

*The value of an `if`.* With `else`, an `if` has the value of the block that runs (#sec("statements-blocks")).

- If a type is expected, both blocks are checked against it. So `.auto` can stand in one branch and `20px` in the other where an `Extent` is expected.
- Otherwise the type is the join of the types of the blocks. If there is no join, and the value isn't used, it is `void`.
- An `if` without `else` has the type `void`, whatever its block is.

#error-rule("type.missing_else")[An `if` without `else` is used where a value is needed.]

== Match <expressions-match>

`match e { case p if g => a … }` evaluates `e` once. Then it goes through the arms from first to last. The first arm whose pattern matches and whose guard, if it has one, is `true`, is taken, and the value of the `match` is that of its body.
The names of the pattern can be used in the guard and the body. The type of a `match` is found as for `if`, from all arms.

After `=>`, an expression is the value. A block gives the value of its last expression, not that of a `return`.

If the type of `e` is an optional $T#code("?")$, the match _opens_ it: `none` matches `none`, `_` matches everything, and every other pattern is for the value inside, with the type $T$. This is only so for the pattern of the arm as a whole and the alternatives in it, not for patterns inside of it.
If `e` is just a name, and nothing can be assigned to it, then behind an arm for `none` without a guard the same name stands for the value inside, with the type $T$, in guards and bodies. This holds for parameters, names of `let` and of patterns, a `computed`, and a property that has no event for its changes, but not for a `var` or `state`.

#example[
```mosaic
func label(count: int?) -> string = match count {
  case none => "Unknown"
  case 0 => "Empty"
  case 1..9 => "A few"
  case n if n < 0 => "Impossible"
  case n => "$n"
}
func title(name: string?) -> string = match name {
  case none => "No name"
  case "" => "Empty"
  case _ => name.upper()                // `name` is a `string` here
}
```
`n` is an `int`.]

#error-rule("match.missing")[A value of the type of `e` exists that no arm without a guard matches. The message lists such values: `case failed(_)`.]
#error-rule("match.unreachable", severity: "warning")[Every value that an arm, or one alternative of it, matches is matched by an arm without a guard before it.]

=== Which matches are complete <expressions-complete>

Both rules are decided by one question: given the patterns of some arms, is there a value that a further pattern matches and none of them does?

The _constructors_ of a type say how its values are made:

#table(
  columns: (auto, 1fr),
  table.header[Type][Constructors],
  [enum], [its cases, each with the parts of its payload],
  [`never`], [none],
  [`T?`], [`none`; and a present value, with one part of type $T$],
  [`bool`], [`true`, `false`],
  [tuple], [one, with its parts],
  [integers, `char`], [The numbers of the type are cut into pieces at the ends of all ranges and at all literals in the patterns of this column. Each piece is a constructor without parts],
  [`float`, dimensions], [The same with all real numbers, and one more constructor for NaN],
  [`string`, `Color`], [each literal in this column, and one for all others],
  [other types], [one, without parts, which only `_` and names match],
)

A struct has one constructor that no pattern can look into. A refinement type has those of its base, without regard to the condition.

#algorithm("Useful", takes: [a table $P$ of patterns with $n$ columns, and a row $q$ of $n$ patterns], gives: [whether some value matches $q$ and no row of $P$])[
  + If $n = 0$: yes if $P$ has no rows, otherwise no.
  + If the first pattern of $q$ is `a | b`: yes if it is so with $a$ or with $b$ in its place. Replace each row of $P$ that begins with alternatives by one row for each.
  + For each constructor $c$ of the type of the first column that the first pattern of $q$ matches (for `_` and names, each one there is):
    + Take the rows of $P$ whose first pattern matches $c$. In each, replace the first pattern by the patterns for the parts of $c$; for `_` and names, by one `_` for each part.
    + Do the same with $q$.
    + If the result is useful, the answer is yes.
  + The answer is no.
]

- A `match` is complete if the row `_` isn't useful for the table of its arms without guards.
- An arm is reached if its pattern is useful for the table of the arms without guards before it.
- `never` and an enum without cases have no constructors, so a `match` on them is complete without arms. For the same reason a `Load<T, never>` needs no arm for `failed`.

This takes a finite number of steps, because patterns are finite and only pieces that occur in patterns are looked at.

#choice[An implementation may use any algorithm with the same answers. Which missing values it lists, and how many, may differ.]

== Patterns <expressions-patterns>

#judgment($p : T tack.l Delta$)[The pattern $p$ can be used for values of type $T$, and binds the names in $Delta$ with their types.]

#table(
  columns: (auto, auto, 1fr, auto),
  table.header[Pattern][For the type][Matches][Binds],
  [`_`], [any], [every value], [nothing],
  [`x`, a name], [any], [every value], [$x : T$],
  [a literal], [that of the literal, checked against $T$], [values equal to it], [nothing],
  [`a..b`, `a..<b`], [integers, `float`, dimensions, `char`], [values from $a$ to $b$, or without $b$], [nothing],
  [`none`], [$U#code("?")$], [`none`], [nothing],
  [any other pattern for $U$], [$U#code("?")$], [a present value that it matches], [what it binds],
  [`.c`, `E.c`, or `c` where it is a case], [an enum $E$ with the case $c$], [this case, with any payload], [nothing],
  [`.c(p, …)`], [the same], [this case, if every part matches its pattern], [what they bind],
  [`(p, q)`], [a tuple with as many parts], [if every part matches], [what they bind],
  [`p | q`], [one that both are for], [what `p` or `q` matches], [see below],
)

Rows are tried from top to bottom, except that a word is a case where the next rule says so.

*Is a word a case?* A word `x` without a dot, with or without parts in parentheses, stands for a case only in two _case places_:

- the pattern of an arm of a `match` as a whole, and the alternatives in it,
- the pattern after `is` as a whole, and the alternatives in it.

There, `x` is a case if $T$, without its `?`, is an enum that has a case `x`. If the enum has none, `x` is an error in an arm, and a name after `is`.
Everywhere else a word is a new name: after `let`, `var` and `for`, in conditions, in a tuple and in the parts of a case. A case has its dot there: `if let .failed(e) = load`, `case failed(.timeout)`, `case (.idle, _)`.
A new name never stands for a case, a constant or a variable with this name. So a case that is added to an enum doesn't change what a name in another place means.

#error-rule("match.missing_dot")[A case stands without its dot outside of the case places, where nothing else can be meant: it has parts in parentheses, it stands inside of the pattern after `is`, or it is one of several alternatives with different words.]
#error-rule("match.new_name", severity: "warning")[A pattern that needn't match every value binds a name, and the enum it is for has a case with this name. Patterns of `for`, and of `let` and `var` without `else`, always match, so nothing is said about them.]
#error-rule("match.constant", severity: "warning")[A pattern that needn't match every value binds a name that nothing uses, and there is a constant with this name whose type is that of the value.]
#error-rule("match.unknown_case")[A pattern names a case that the enum doesn't have. This includes a single word at the top of an arm for an enum, so that a misspelled case can't match everything. `_` matches the rest.]
#error-rule("match.pattern_type")[A pattern can't match any value of the type: a literal of another type, a tuple with another number of parts, a case for something that isn't an enum, or a range of something without an order.]
#error-rule("match.payload")[A case is given another number of patterns than it has parts. `case failed` without parentheses is right for any number.]

*Alternatives.* All alternatives of `p | q` bind the same names, with the same types.

#error-rule("match.alternatives")[The alternatives of a pattern bind different names, or the same name with different types.]
#error-rule("match.duplicate_name")[A pattern binds the same name twice.]

*Patterns that always match.* In `let p = e` and `for p in e` the pattern must match every value of the type: `_`, a name, or a tuple of such patterns, or a case of an enum with only this case.

#error-rule("match.refutable")[The pattern of a `let` without `else`, or of a `for`, doesn't match every value.]

*Evaluation.* Matching has no effects and can't stop the program. The parts of a tuple or payload are tested from left to right.

== Interpolation <expressions-interpolation>

A string with interpolations is evaluated from left to right. Each `$name` and `${e}` is replaced by the text of its value. The type of the value must be `Describable`; `string` itself is, and stands for itself.

#table(
  columns: (auto, 1fr),
  table.header[Type][Text],
  [integers], [the digits, with `-` in front of negative ones],
  [`float`], [as below],
  [`float32`], [as below, but with the digits for which $0.d times 10^n$ is nearer to $|x|$ than to any other `float32`: `0.1`],
  [`px` `fr` `deg`], [the number as for `float`, then the unit: `16px`],
  [`Duration`], [the number of milliseconds as for `float`, then `ms`: `1500ms`],
  [`Ratio`], [as below, then `%`],
  [`ByteSize`], [the number of bytes, then `b`: `4000b`],
  [`bool`], [`true` or `false`],
  [`char`, `string`], [the character or text itself],
  [a refinement type], [that of its base, unless it is `Describable` itself],
  [structs and enums with `Describable`], [what `describe()` gives],
)

*A `float`.* NaN is `NaN`, the infinities are `Infinity` and `-Infinity`, and both zeros are `0`. Otherwise, let $d$ be the shortest sequence of decimal digits, and $n$ the whole number, for which $0.d times 10^n$, read as a literal, is $|x|$; of several with the same length, the one nearest to $|x|$, and of two that are as near, the one whose last digit is even. Let $k$ be the number of digits. The text is `-` if $x < 0$, and then:

#table(
  columns: (auto, 1fr, auto),
  table.header[If][Text][Example],
  [$k <= n <= 21$], [the digits, then $n - k$ zeros], [`1200`],
  [$0 < n <= 21$], [the digits with a `.` after the first $n$], [`12.5`],
  [$-6 < n <= 0$], [`0.`, then $-n$ zeros, then the digits], [`0.05`],
  [otherwise], [the first digit; a `.` and the other digits if there are any; `e`; `+` or `-`; and $|n - 1|$], [`1.5e+21`, `1e-7`],
)

This is the same as in JavaScript. For a `Ratio`, $n$ is raised by 2 before the text is made, so 0.07 is always `7%`, and never `7.000000000000001%`.

#error-rule("type.not_describable")[The type of an interpolated value has no text: optionals, lists, functions, and structs and enums without `Describable`. For an optional, the message suggests `??`.]

#example[
```mosaic
struct Money { cents: int }
extend Money: Describable {
  func describe() -> string = "${cents / 100}.${(cents % 100).padded(2)}"
}
const text = "Total: ${Money(1205)}, ${1.5 * 2} and ${1h}"
```
`text` is `Total: 12.05, 3 and 3600000ms`.]

#note[A `Duration` is always in milliseconds here. Programs that show one to people use `clock_text()` or write it themselves.]
