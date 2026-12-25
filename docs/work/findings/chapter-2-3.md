# Chapters 2 and 3, lexical structure and grammar: where the program does something else

Two readers compared chapters 2 and 3 of the specification with the checker and the interpreter, one of them sentence by sentence, the other one with programs that try to break it. A third one tried to refute each finding, joined those that say the same, and refuted 19. **What stands here is what was left: 62 findings.** The programs ran with `6cefacd0`. On 25 December 2026 each program ran once more through `check`, `fix` and `tree` of `de9f80a0`, the shared branch of 13:27 UTC, and all 62 behave as described. Of the 19 entries under *Refuted*, eight are true on the shared branch and corrected on `local/look-syntax`, which changes the same files, two are corrected on the shared branch by now, four were known, and five aren't mistakes.

*Serious* means that a program is accepted and computes something wrong, that the compiler dies, or that a right program is broken by its own fix. No correction was tried, so how many lines one takes is an estimate. Names such as `b/m2` are programs in [`chapter-2-3-programs.txt`](chapter-2-3-programs.txt). Line numbers are those of `dcc1c2a2`, unless a sentence says otherwise.

| | Serious | Normal | Small |
| --- | --- | --- | --- |
| `mosaic_syntax` | 14 | 15 | 12 |
| `spec` | 0 | 0 | 7 |
| `mosaic_check` | 1 | 1 | 3 |
| `editors` | 0 | 1 | 4 |
| `docs` | 0 | 0 | 3 |
| `mosaic_ir` | 0 | 0 | 1 |

## Serious

### 2-3.1 A letter outside of ASCII at the end of a file ends `mosaic check`

`mosaic_check`. crates/mosaic_check/src/primitives.rs:302-303, crates/mosaic_check/src/body/stmt.rs:403-407 and :455

02-lexical.typ:92: a word can have letters of any script. Two places take the last byte of a declaration for its `}`

```mosaic
layout 名
```

**Happens.** `mosaic check` ends with exit code 3: "mosaic itself is broken: end byte index 9 is not a char boundary", at mosaic_check/src/primitives.rs:303. The same with `draw A(a: int = 名` at the end of the file (mine/cut7). `let x = a else {` with `print(名` below it at the end of the file ends it at body/stmt.rs:455 (b/b04). The file has to end inside of a declaration, right after a letter outside of ASCII, so this comes while somebody types. 1,200 programs that were cut off after one of their words showed no other place.

**Should.** An error about what is missing, as for `layout a`. The code is wrong.

**Correction.** Both take `span.end - 1` for the place of the `}`, but a block that isn't closed has none. One helper gives the place in front of the `}` if the text ends with one, and the end of the text otherwise. About 6 lines, and both programs as tests.

### 2-3.2 A function called `fn` can't be called in front of a `{`, and the certain fix breaks the program

`mosaic_syntax`. crates/mosaic_syntax/src/parser/foreign/expr.rs:559 (`at_function_literal`), asked at :272

03-grammar.typ:99-100, Braces and heads: "In a head, `{` never starts children", and 02-lexical.typ:94: `fn` is a name

```mosaic
func f(fn: (int) -> bool) -> int {
  if fn(1) { return 1 }
  return 0
}
```

**Happens.** "error[syntax.lambda]: a function without a name is written `(x) => …`" with the certain fix `if (1) => { return 1 }`, and after it "expected `{`, but the line ends". The same for a parameter or a function called `fun`, `function`, `def` or `lambda`, and in every head: `while fn(1) {`, `if let x = xs.first, fn(x) {`, `&& !fn(3) {` and the guard `case a if fn(a) =>` (mine/fn1), `for x in fun(3) {` and `match function(1) {` (mine/fn2), `watch lambda(n) {` (mine/fn3). `fn` is a usual name for such a parameter.

**Should.** Accepted: a function is called, and the `{` begins the body. The code is wrong, and `mosaic fix` breaks right programs here.

**Correction.** In line 559 a `{` counts only outside of a head (`!self.ctx.head`), and `->` and `=>` only outside of a guard (`!self.ctx.guard`). In parentheses inside of a head the context is a new one already (mine/fn4 is right). About 4 lines, with the forms above in tests/grammar/right.txt.

### 2-3.3 `range`, `Some`, `None`, `assert` and `use` can't be names everywhere, and a certain fix changes what a right program computes

`mosaic_syntax`. crates/mosaic_syntax/src/parser/foreign/loops.rs:269-280 (`python_names` looks only for the name after `func`, `{` and `,`), crates/mosaic_syntax/src/parser/foreign/expr.rs:246, :250, :256, :257, :276, crates/mosaic_syntax/src/parser/stmt.rs:407-408, crates/mosaic_syntax/src/parser/foreign/uses.rs:14-36

02-lexical.typ:94-97: every word that isn't a hard keyword is a name. More words with the mistake of 4.20

```mosaic
func f(range: (int) -> List<int>) -> int {
  var sum = 0
  for x in range(3) { sum += x }
  return sum
}
component App { Text("${f(n => [n, n])}") }
```

**Happens.** "error[syntax.range]: a range is written `a..<b`" with the certain fix `for x in 0..<3`. After it there are no problems, and the program shows 3 in place of 6. The same with `let range = …` in a component (mine/v14a). A `func range` or `func enumerate` of the file is known to the parser, a parameter and a `let` aren't. These words are missing in 4.20, too: `Some(1)` for a struct `Some` (certain fix `1`, b/b16), components `None` and `True` without parentheses (mine/none1, mine/true1), `move || jump` (certain fix `() => jump`, b/b19), `for p in new key p.id` with a list `new` (mine/new1), an own `assert(…)` as a statement of a test (certain fix `expect`, a/a31), and `use?` as a value (an error without a fix, mine/vuse). The formatter does it as well: it joins `raise` and `.count` from the next line to `raise.count`, which is refused then (mine/raise).

**Should.** Accepted, and 6. The file declares the word, so its use means this declaration. The code is wrong, and `mosaic fix` changes what a right program computes.

**Correction.** The one pass over the tokens that 4.20 asks for (which words does this file declare or import?) also takes parameters, `let`, `var` and components, and these places ask it, too. `python_names` isn't needed any more then. About 15 lines more than for 4.20.

### 2-3.4 The certain fix for `indirect case` adds a case that nobody wrote

`mosaic_syntax`. crates/mosaic_syntax/src/parser/foreign/types.rs:44-55 (`missing_case_word`)

03-grammar.typ:187, Enum: the certain fix of `syntax.case` for `indirect case` from Swift

```mosaic
enum Tree {
  case leaf
  indirect case node(Tree)
}
```

**Happens.** The certain fix writes `case indirect case node(Tree)`, and then there are no problems: the enum has a third case `indirect` that nobody wrote. `val inward` in an enum becomes `case val case inward` (mine/v42a).

**Should.** The fix removes `indirect`, because every enum can contain itself here. A word in front of `case` or of another name on the same line is no case. The code is wrong.

**Correction.** If `case` follows on the same line, the fix removes the word. If another name follows, it writes `case` in its place. About 8 lines.

### 2-3.5 The certain fix for `?:` changes what the line means

`mosaic_syntax`. crates/mosaic_syntax/src/parser/expr.rs:408-418 (`elvis`), called at :212

03-grammar.typ:416-427, order of the operators: the certain fix `??` for `?:` from Kotlin

```mosaic
func f(flag: bool?) -> bool = flag ?: false && false
component App { Text("${f(true)}") }
```

**Happens.** The certain fix writes `flag ?? false && false`, and then there are no problems. It shows `true`, because `??` is the loosest operator here. In Kotlin `?:` binds tighter than comparisons, `&&` and `||`, so the line means `(flag ?: false) && false` there, which is `false`.

**Should.** A certain fix keeps what the line means. The code is wrong.

**Correction.** If a comparison, `in`, `is`, `&&` or `||` follows the value on the right, the fix writes `(flag ?? false) && false` and is only likely: in PHP the same line means `flag ?? (false && false)`. About 8 lines.

### 2-3.6 The certain fix for a text in backticks removes its indentation

`mosaic_syntax`. crates/mosaic_syntax/src/lexer/strings.rs:313-338 (`report_backtick`)

02-lexical.typ, Removing indentation: the certain fix for a text in backticks over several lines

```mosaic
const a = `one
    two`
component App { Text(a) }
```

**Happens.** The certain fix writes `"""` at both ends, and then there are no problems. But `"""` removes the indentation that the lines have in common, so the text is `one`, a line break and `two`. In JavaScript and Go the four spaces belong to the text.

**Should.** With a line break in it, the fix isn't certain, because it changes the text. The code is wrong.

**Correction.** `FixStatus::Likely` if there is a line break between the quotes. 3 lines. The branch `local/look-syntax` does this for `'''` already.

### 2-3.7 The certain fix for `f"$x and {x}"` puts a value in place of `$x`, too

`mosaic_syntax`. crates/mosaic_syntax/src/parser/foreign/expr.rs:405-450 (`string_prefix`) and :490-536 (`python_braces`), crates/mosaic_syntax/src/lexer/strings.rs:785-825 (`single_quotes`)

02-lexical.typ:257-260, Interpolation: the certain fix for strings with `f` from Python

```mosaic
const x = 5
component App { Text(f"$x and {x}") }
```

**Happens.** The certain fix writes `"$x and ${x}"`, and then there are no problems. It shows `5 and 5`, and Python shows `$x and 5`. With single quotes two certain fixes follow each other: `f'Hello {name}'` becomes `'Hello ${name}'` and then `"Hello \${name}"`, which shows `Hello ${name}`, with warnings only (b/b07).

**Should.** `"\$x and ${x}"` and `"Hello ${name}"`. The code is wrong.

**Correction.** `python_braces` writes a `\` in front of a `$` outside of the braces if a letter or `_` follows it. `string_prefix` changes the single quotes in the same fix, so that the other fix never sees the new `${`. About 15 lines.

### 2-3.8 The certain fixes for `padding: 8px 16px` show a part of the line as a text

`mosaic_syntax`. crates/mosaic_syntax/src/parser/foreign/block.rs:193-210

03-grammar.typ:551, Arg: the certain fix of `syntax.argument` for a line from a style sheet with several values

```mosaic
component App {
  Column {
    padding: 8px 16px
    Text("a")
  }
}
```

**Happens.** Three certain fixes follow each other: `padding: 8px` moves into the parentheses, `padding` becomes `pad`, and the `16px` that is left becomes the text `"${16px}"`. The program is accepted then, with a warning about the distance only, and shows the text `16px` above the `a`. `border: 1px solid red` becomes `Column(border: 1px)` with `solid red` below it (mine/x14), and `style { padding: 8px 16px; … }` becomes `style(padding: 8px, …) { 16px;  }` (b/b31).

**Should.** No fix that takes a part of the line. The message can say that `pad` takes one distance or `insets(…)`. The code is wrong.

**Correction.** The fix is not certain, and doesn't move anything, if something is left on the line behind the value. About 5 lines, with the first program as a test of `mosaic fix`.

### 2-3.9 The certain fix for `_Row { … }` takes the `Row` of the library

`mosaic_syntax`. crates/mosaic_syntax/src/parser/postfix.rs:314-347 (`odd_children`), crates/mosaic_syntax/src/parser/naming.rs:72-89 (`to_upper` drops every `_`)

02-lexical.typ:95: "A name that starts with `_` is a lower-name", with 03-grammar.typ:99: children follow an upper-case name

```mosaic
component _Row {
  property content: View
  Column { content }
}
component App {
  _Row { Text("a") }
}
```

**Happens.** "only names in UpperCamelCase take children, so `{` can't follow `_Row`" with the certain fix `Row { Text("a") }`. That is the `Row` of the library: there are no problems then, and the own component isn't used any more. `component _Row` itself gets no message, and `_Row()` works (mine/z16). Programs in Dart have many such names. For `名 { … }` the proposal is "write `名`", the same name again (a/a18).

**Should.** A message where the component is declared: with this name it can never have children. No certain fix may choose another component. The code is wrong.

**Correction.** Report `naming.case` at the declaration of a component whose name is no upper-name. In `odd_children` the fix is certain only if the file doesn't declare the name as it is written, and there is none if the name stays the same. About 12 lines.

### 2-3.10 Tokens called `and`, `or`, `ms` or `kb` are refused behind another one on the same line, and the certain fix breaks them

`mosaic_syntax`. crates/mosaic_syntax/src/parser/expr.rs:159-164 (`and`, `or`), crates/mosaic_syntax/src/parser/foreign/suffix.rs:163-176 (`unit_apart`)

03-grammar.typ:280: "Tokens may share a line". Tokens called `and`, `or`, `ms` or `kb`

```mosaic
theme Mine {
  space { b = 8px  and = 3px }
  time { a = 1 ms = 2ms }
}
```

**Happens.** "`and` is written `&&`" with the certain fix `b = 8px  && = 3px`, and "a unit stands right after its number" with the certain fix `a = 1ms = 2ms`. Both lead into new errors. The same for the fields in `struct Limits { kb: int = 1 mb: int = 2 }`, if fields need no comma (see the finding on language.md:138). Rare.

**Should.** Accepted, as the chapter says. The code is wrong.

**Correction.** The word is no operator and no unit if `=` or `:` follows it. About 4 lines.

### 2-3.11 `let mut: int = 1` is refused, and the certain fix breaks it

`mosaic_syntax`. crates/mosaic_syntax/src/parser/stmt.rs:559

03-grammar.typ:353, Let: a variable called `mut` with a type

```mosaic
func f() -> int {
  let mut: int = 1
  return mut + 1
}
```

**Happens.** "`let mut` is written `var`" with the certain fix `var: int = 1`, and then two errors. The same for `var mut: int = 1` (b/b20). `let mut = 1` is right.

**Should.** Accepted: `mut` is a name. The code is wrong.

**Correction.** `!matches!(self.nth(1), T::Eq | T::Colon)` in place of `self.nth(1) != T::Eq`. 1 line.

### 2-3.12 A block that begins with a variable called `val`, `mut`, `auto` or `private` is refused, and the certain fix breaks it

`mosaic_syntax`. crates/mosaic_syntax/src/parser/foreign/stmt.rs:41-46, crates/mosaic_syntax/src/parser/items.rs:112

02-lexical.typ:97 and 03-grammar.typ, Statements: a statement that begins with a variable called `val`, `mut`, `auto` or `private`

```mosaic
func f(val: int, xs: List<int>, c: bool) -> bool {
  return if c { val in xs } else { false }
}
```

**Happens.** "`val` is written `let`" with the certain fix `{ let in xs }`, and then two errors. The same for `mut in xs` (mine/mut1) and `auto is 3` (mine/x10). `private in xs` gets the certain fix `{ in xs }` (mine/private1). Rare.

**Should.** Accepted: a comparison is the value of the block. The code is wrong.

**Correction.** `in` and `is` go on with a value, so they don't count as the word that follows. 2 lines.

### 2-3.13 `line: List<int>= [1]` is refused in a theme, and the certain fix breaks it

`mosaic_syntax`. crates/mosaic_syntax/src/parser/types.rs:567-571 (`scan_type_args` knows `>`, but not `>=`), crates/mosaic_syntax/src/parser/style.rs:368-375 (`typed_token`)

03-grammar.typ:276, Token (`name TypeNote? "=" Expr`): a type that ends with `>` right in front of the `=`

```mosaic
theme Dark {
  chart { line: List<int>= [1, 2] }
}
```

**Happens.** "tokens are written `name = value`" with the certain fix `line = List<int>= [1, 2]`, and then "comparisons can't be chained". `const a: List<int>= [1, 2]` and `let b: List<int>= [1]` are right (mine/x2). Rare.

**Should.** Accepted, as everywhere else. The code is wrong.

**Correction.** `scan_type_args` ends at `>=`, too, and says so to `typed_token`. About 4 lines.

### 2-3.14 `x ? .0` is read as a number, and the certain fix breaks it

`mosaic_syntax`. crates/mosaic_syntax/src/lexer/numbers.rs:190-194 (`after_operand`)

02-lexical.typ:183, Positions in tuples, with 03-grammar.typ:468 (`?` as a suffix)

```mosaic
func f(x: (int, int)?) -> int? = x ? .0
```

**Happens.** "a number needs a digit before the point" with the certain fix `x ? 0.0`, which is an error as well. `x?.0` and `x? .0` are right. Rare.

**Should.** By the chapter the digits after a `.` are an index, and the grammar of the specification accepts the line. The code is wrong.

**Correction.** With a space on both sides of the `?`, `.0` is a number only if a `:` follows on the line, as in `c ? .5 : 1` from C. About 5 lines.

### 2-3.15 `[b? -1: 2]` is read as a choice, and the certain fix breaks it

`mosaic_syntax`. crates/mosaic_syntax/src/parser/postfix.rs:412-431 (`at_ternary`), spec/src/chapters/03-grammar.typ:468

03-grammar.typ:478, Entry, with :468 (`?` as a suffix): a key such as `b? -1`

```mosaic
func f(b: int?) -> Map<int, int>? = [b? -1: 2]
```

**Happens.** "a choice between two values is written `if c { a } else { b }`" with the certain fix `[if b { -1 } else { 2 }]`, and then two errors. `[b? - 1: 2]` is read as a map (mine/map1). Rare.

**Should.** By the productions this is a map with the key `b? - 1`. But `c ? -1 : 2` is usual in most other languages, and nobody writes such a key without the second space. So the parser reads it in the better way and the chapter is wrong. The fix still can't be certain inside of `[ ]`.

**Correction.** Sentence for the chapter: "A `?` with a `-` behind it that touches what follows, and a `:` after that, is the error `syntax.ternary`." And `FixStatus::Likely` directly inside of `[ ]`. About 3 lines.

## Normal

### 2-3.16 The certain fix for a function inside of a function loses its defaults

`mosaic_syntax`. crates/mosaic_syntax/src/parser/foreign/stmt.rs:460-472

03-grammar.typ:179, `syntax.local_function`: "A lambda bound with `let` does the same"

```mosaic
func f(n: int) -> int {
  func add(a: int, by: int = 1) -> int { return a + by }
  return add(n)
}
```

**Happens.** The certain fix writes `let add = (a: int, by: int) => { … }`. The default is gone without a word, and `add(n)` is an error then. A parameter without a type becomes `(a: )` (mine/v32b). `func one() -> int? = none` becomes `() => none`, and nothing says which type this `none` has (mine/v32c).

**Should.** A lambda has no defaults and doesn't say the type of its result, so here it doesn't do the same. The fix isn't certain then. The code is wrong.

**Correction.** Likely if a parameter has a default or no type, or if the body is `none`, `[]`, `.a` or another value without a type of its own. The note names the default. About 8 lines.

### 2-3.17 The certain fix for `onPressed: () { … }` gives three errors

`mosaic_syntax`. crates/mosaic_syntax/src/parser/args.rs:437-475 (`foreign_handler_from`) and :578-581 (every other value)

03-grammar.typ:554, Handler: the certain fix of `syntax.handler` for functions from Dart and Java and for texts from Vue

```mosaic
component App {
  state n = 0
  Button("a $n", onPressed: () { n += 1 })
}
```

**Happens.** The certain fix writes `on click => () { n += 1 }`, and then there are three errors. The same for `onChanged: (v) { … }` (mine/v33c) and `onClick: () -> { … }` (mine/v33d). `@click="n += 1"` becomes `on click => "n += 1"`: this is accepted with a warning, and a click does nothing (mine/v33e).

**Should.** `on click { n += 1 }`. The code is wrong.

**Correction.** If `{` or `->` follows the closing parenthesis, read the value as `function_literal` does it in parser/foreign/expr.rs:571, only without a word in front. A text as the value gets no certain fix. About 20 lines.

### 2-3.18 The certain fix for a tag writes `aria-label:`, which is no name

`mosaic_syntax`. crates/mosaic_syntax/src/parser/jsx.rs:384 (`to_snake` keeps the `-`)

03-grammar.typ:551, Arg: the certain fix of `syntax.jsx` for attributes such as `aria-label`

```mosaic
component App {
  <Button aria-label="Close" onClick={() => print("x")}>x</Button>
}
```

**Happens.** The certain fix writes `Button(aria-label: "Close", …)`, and then "`:` doesn't belong here". The same for `data-id` (mine/x3).

**Should.** No certain fix with something that is no name. The code is wrong.

**Correction.** `self.simple = false` for a name with `-` or `:`, as for `style` in line 374. `aria-label` can become `label`. 3 lines.

### 2-3.19 Four certain fixes lead into the next error: `return () -> 3`, `final x: int`, `for …: {` and a group of tokens

`mosaic_syntax`. crates/mosaic_syntax/src/parser/foreign/expr.rs:153 (`return ()`), crates/mosaic_syntax/src/parser/foreign/stmt.rs:580 (`final x: int` and the group), crates/mosaic_syntax/src/parser/foreign/block.rs:395-423 (`:` in front of `{`)

03-grammar.typ:353-356 and :390, statements and lambdas: four certain fixes that lead into the next error

```mosaic
func f() -> (() -> int) {
  return () -> 3
}
```

**Happens.** The certain fix writes `return -> 3`. `final x: int = 1` becomes `final let x: int = 1` (mine/v35c). `for x in xs: { … }` becomes `for x in xs { { … } }` (mine/v35e). In a theme, a group with its `{` on the next line becomes `let accent: Color = …` (mine/v35f).

**Should.** `return () => 3`, `let x: int = 1`, `for x in xs { … }`, and in the theme the `{` moves up. The code is wrong.

**Correction.** Behind `return ()`, look for `->` first. A word in front of the name is replaced, and not kept. A `:` with `{` behind it is only removed. A group of tokens gets the message of `syntax.brace_line`. About 4 lines each.

### 2-3.20 `(a: int)->a` is read as an access to a member

`mosaic_syntax`. crates/mosaic_syntax/src/parser/postfix.rs:61-64 and :601-604 (`at_pointer_access`)

03-grammar.typ:390, LambdaParams: `->` from other languages that touches the `)`

```mosaic
const add = (a: int, b: int)->a + b
```

**Happens.** "members are read with `.`, not `->`" with the certain fix `(a: int, b: int).a + b`, and two more errors. With spaces around the `->` it is read as a function and gets the right fix (mine/x5).

**Should.** The same as with spaces. The code is wrong.

**Correction.** No access to a member behind a `)` whose parentheses hold a name with a `:`. About 6 lines.

### 2-3.21 The certain fix `void` takes two texts away

`mosaic_syntax`. crates/mosaic_syntax/src/parser/types.rs:283-302 (`parts.len()` is 0 after an error, too)

03-grammar.typ:223, `syntax.type`: "the type of nothing is `void`, not `()`"

```mosaic
struct Box { align: ("start" | "end") }
```

**Happens.** This message comes with the certain fix `align: void`, which takes both texts away. The parentheses aren't empty: what is in them couldn't be read.

**Should.** Only the error at `"start"`, best with the proposal to declare an `enum`. The code is wrong.

**Correction.** Only if the `)` stands right behind the `(`. 1 line.

### 2-3.22 The certain fixes for `if let x: int = n` destroy the condition

`mosaic_syntax`. crates/mosaic_syntax/src/parser/condition.rs:50-64, crates/mosaic_syntax/src/parser/stmt.rs:15-16 (the `:` is read as the beginning of a block from Python)

03-grammar.typ:514, Condition (`"let" Pattern "=" Expr`): a type in `if let`

```mosaic
func f(n: int?) {
  if let x: int = n { print("$x") }
}
```

**Happens.** "a body goes between `{` and `}`" and "expected `=`, but found `:`". The certain fixes write `if let x = x { int = n { print("$x") } }`. No message says that a type can't stand here.

**Should.** One error at `: int`: the type is clear from the value. The fix removes it. The code is wrong.

**Correction.** At a `:` behind the pattern, if a type and then `=` follow (`scan_type`), report it and go on behind the type. About 12 lines.

### 2-3.23 The certain fixes for a class from Kotlin destroy it if it has a body

`mosaic_syntax`. crates/mosaic_syntax/src/parser/foreign/decl.rs:595-634, and on the shared branch also :100-133

03-grammar.typ:184, Struct: a class from Kotlin with its fields in parentheses and a body

```mosaic
class Box(val width: int) {
  fun twice(): int = width * 2
}
```

**Happens.** The certain fixes make `func Box(width: int) -> class { let twice = () => width * 2 }` of it. On the branch `local/look-syntax` (786a2711d) they make `struct Box { width: int } { func twice() -> int = width * 2 }`, and then "expected a new line after this declaration". The same there for `data class` (mine/v40a) and for `struct Box(width: int) { … }` (mine/v40c).

**Should.** One pair of braces with the field and the function in it. The code is wrong.

**Correction.** If a `{` follows the closing parenthesis on the same line, the fix puts the fields behind this `{` and removes the parentheses. About 12 lines, after taking in `local/look-syntax`.

### 2-3.24 The certain fix for `case else` writes `case case _`

`mosaic_syntax`. crates/mosaic_syntax/src/parser/foreign/arm.rs:13-31 (`arm_without_case`) and :127-150 (`odd_arm_separator`)

03-grammar.typ:516, Arm: `case else`, and a pattern with a type

```mosaic
func f(n: int) -> string = match n {
  case 0 => "none"
  case else => "some"
}
```

**Happens.** The certain fix writes `case case _ => "some"`. For `case n: int => "some"` it writes `case n => int => "some"` (mine/v43a).

**Should.** `case _ => "some"` and `case n => "some"`. The code is wrong.

**Correction.** Behind a `case` the fix writes only `_`. At a `:` behind a pattern, if a type and then `=>` follow, the fix removes the type. About 10 lines.

### 2-3.25 The certain fix for a body from Python ends the block at a line that is wrong itself

`mosaic_syntax`. crates/mosaic_syntax/src/parser/foreign/block.rs:404-412 (`in_colon_block` ends at the first word that wasn't read), :414-423 (`colon_closes`), :342-350 (`at_python_body` knows only words such as `return`)

03-grammar.typ:48-53, line breaks: bodies from Python with a line that is wrong itself

```mosaic
def greet(name: str, loud: bool):
  if loud:
    print "HEY"
  print("Hello, $name")
```

**Happens.** The certain fix ends the block behind the word `print`: `print`, a line break, `} "HEY"`. The program is accepted then, with two warnings, and `HEY` is a text that nothing uses. The same with `del a` (mine/v47c). A body on the line of the `:` becomes `func greet(name: str) -> print("Hello, $name")` (mine/v47a).

**Should.** The block ends where the indentation ends, and with an error inside of it the fix isn't certain. The code is wrong.

**Correction.** Read on to the end of the line first, then look at the indentation of the next one. Likely in place of certain if a message came from inside of the block. `at_python_body` is also true for a name with `(` behind it. About 15 lines.

### 2-3.26 The certain fixes for `range(n ?? 3)` and `enumerate(a ?? [])` forget the parentheses

`mosaic_syntax`. crates/mosaic_syntax/src/parser/foreign/loops.rs:330 and :342

03-grammar.typ:416-427, order of the operators: the certain fixes of `range(…)` and `enumerate(…)` from Python

```mosaic
func f(n: int?) {
  for i in range(n ?? 3) { print("$i") }
}
```

**Happens.** The certain fix writes `0..<n ?? 3`, which means `(0..<n) ?? 3`, and then "a range of `int?` has no list of values". `enumerate(a ?? [])` becomes `a ?? [].enumerated()` (mine/v13b).

**Should.** `0..<(n ?? 3)` and `(a ?? []).enumerated()`. The code is wrong.

**Correction.** Parentheses around a value whose operator is looser than the new one. The parser has the expression, so it can ask. About 6 lines.

### 2-3.27 The certain fix for `@State private var count = 0` keeps `private var`

`mosaic_syntax`. crates/mosaic_syntax/src/parser/foreign/view.rs:418 (asks for `T::Ident`, but `private` has a kind of its own)

03-grammar.typ, State: `@State private var` from Swift

```mosaic
component Counter {
  @State private var count = 0
  Text("$count")
}
```

**Happens.** The certain fix writes `state private var count = 0`, and then "`state` needs a value: `private = …`". This is how a state is usually written in SwiftUI. Without `private` the fix is right (mine/x7). The test `swiftui view` in tests/golden/mistakes.txt:495 expects the wrong message.

**Should.** `state count = 0`. The code is wrong.

**Correction.** `self.nth(n).is_name()` in place of `self.nth(n) == T::Ident`. 1 line, and the text of the test.

### 2-3.28 `constexpr`, `concept` and `catch` become the nearest keyword, as a certain fix

`mosaic_syntax`. crates/mosaic_syntax/src/parser/foreign/mod.rs:72-88 (`misspelled`)

02-lexical.typ:97, contextual keywords: words of other languages that are taken for typing mistakes

```mosaic
constexpr limit = 10
```

**Happens.** "`constexpr` is written `context`", as a certain fix. `concept Shape { … }` becomes `context Shape { … }` (mine/v33a), and `catch e { }` becomes `match e { }` (mine/v33b).

**Should.** `const`, `trait`, and for `catch` a sentence about `Result`. These words have a meaning of their own in other languages, so the nearest keyword is never a certain fix for them. The code is wrong.

**Correction.** The three words go into the tables for declarations and statements, and `misspelled` is certain only for a difference of one letter. About 8 lines.

### 2-3.29 `case 1:` above `case 2:` from C loses the first case

`mosaic_syntax`. crates/mosaic_syntax/src/parser/foreign/arm.rs:127-150 (`odd_arm_separator`)

03-grammar.typ:516, Arm: two `case` one after the other, as in C

```mosaic
func f(a: int) -> int {
  switch (a) {
    case 1:
    case 2:
      return 1;
    default:
      return 0;
  }
}
```

**Happens.** The proposal is `case 1 { }` and `case 2 { return 1 }`: nothing happens for 1 then. With everything on one line the certain fix is `case 1 => case 2 { return 1 }`, which is an error (mine/v38a).

**Should.** `case 1 | 2 { return 1 }`, because in C both cases share the statements. The code is wrong.

**Correction.** If `case` or `default` follows the sign, join the patterns with `|` and go on with the next one. About 15 lines.

### 2-3.30 `while --i > 0` never ends, and nothing says that `--i` is `i`

`mosaic_syntax`. crates/mosaic_syntax/src/parser/expr.rs:440-469 (`unary`), spec/src/chapters/03-grammar.typ:426 and :447

03-grammar.typ:426, Unary: two signs in a row, as in `--i`

```mosaic
func f() -> int {
  var i = 5
  while --i > 0 { print("$i") }
  return i
}
```

**Happens.** No problems, and the loop never ends, because `--i` is `-(-i)`, which is `i`. `return --i` and `xs[--i]` are accepted without a word, too (mine/y2, mine/y3). On a line of its own `--i` gets a warning that nothing uses the value (mine/v9e). For `++i` the branch `local/look-syntax` has an own message since 4a41a8355.

**Should.** By the chapter the program is right. But whoever writes `--i` wants to count down, so the chapter is wrong.

**Correction.** Sentence after line 448: "Two `-` that touch each other in front of a value are the error `syntax.operator`, because `--x` counts down in other languages. `-(-x)` says it." In `unary` about 10 lines. The formatter writes `- -x` as `--x` and has to write parentheses there.

### 2-3.31 `case True` from Python matches every value

`mosaic_check`. crates/mosaic_check/src/body/pattern.rs:403-410 (`as_binding`, `bind`); in expressions crates/mosaic_syntax/src/parser/foreign/expr.rs:246-255

03-grammar.typ, Patterns: `True` and `False` from Python are names in a pattern

```mosaic
func f(a: bool) -> int = match a { case True => 1  case False => 0 }
component App { Text("${f(false)}") }
```

**Happens.** Accepted with two warnings (nothing uses the name `True`, and no value gets to the second arm), and it shows 1 for `false`. The certain fix is `case _ => 1`. `if a is True` gets the proposal `if let True = a` (b/b40).

**Should.** "`True` is written `true`", as for `True` in an expression. The code is wrong.

**Correction.** In a pattern `True`, `False` and `None` are read as in an expression, unless a case of the value has this name. About 8 lines.

### 2-3.32 The grammar for tree-sitter refuses names such as `größe`

`editors`. editors/tree-sitter-mosaic/src/scanner.c:31-33 (`is_name_start`)

02-lexical.typ:92, letters of any script: the grammar for tree-sitter

```mosaic
func größe() -> int = 1
```

**Happens.** tree-sitter gives an ERROR at `größe`, and also at `a.über()` (ed/umlaut3). `const über = 1` is right (ed/umlaut2). The compiler accepts all three.

**Should.** No error. The grammar for the editors is wrong.

**Correction.** `iswalpha` knows these letters only if the program has set a locale. Take every character above 0x7F for a letter: the scanner only has to know where a word goes on. 1 line, and one of the names in test/corpus.

## Small

### 2-3.33 02-lexical.typ:94, hard keywords as parameters of a lambda

`mosaic_syntax`. crates/mosaic_syntax/src/parser/lambda.rs:22 (`at_lambda` asks `is_name`)

```mosaic
const twice = (in: int) => in * 2
```

**Happens.** Four errors. The first is "`()` is not a value; an expression is missing", and none says that `in` is a keyword. For `func f(in: int)` the message is right: "`in` is a keyword and can't be a name" (mine/x6).

**Should.** The same message as for a function. The code is wrong.

**Correction.** `at_lambda` also takes a hard keyword in front of `:`, `,` or `)`, and the parameter reports `syntax.reserved`. About 5 lines.

### 2-3.34 03-grammar.typ:421, ranges: three dots behind or in front of a type, and two more signs with another meaning elsewhere

`mosaic_syntax`. crates/mosaic_syntax/src/lexer/mod.rs:329-353 (`odd_range`), crates/mosaic_syntax/src/lexer/strings.rs:785-825 (`single_quotes`), crates/mosaic_syntax/src/lexer/numbers.rs:209-229 (`leading_dot`)

```mosaic
func sum(numbers: int...) -> int = numbers.sum()
```

**Happens.** "ranges that include their end are written `..`, not `...`" with the certain fix `int..`, and then another error. The same for `...int` (mine/v44c). The label `'rows:` in front of a loop from Rust gets the certain fix `"rows:` (mine/v44a), and `${price:.2f}` becomes `${price:0.2}` (mine/v44b).

**Should.** `numbers: List<int>`; that loops have no labels; and the message for formats that `f"…"` has (`x.fixed(2)`). The code is wrong.

**Correction.** `..` is a fix only if a value stands on both sides. `'` with a name and `:` behind it is a label. A `:` inside of `${…}` ends the value. About 25 lines for all three.

### 2-3.35 03-grammar.typ:353, Let: `val (a, b) = …` from Kotlin and `auto (a, b) = …`

`mosaic_syntax`. crates/mosaic_syntax/src/parser/foreign/stmt.rs:41-46

```mosaic
func pair() -> (int, int) = (1, 2)
func sum() -> int {
  val (a, b) = pair()
  return a + b
}
```

**Happens.** Three times "there is no name", for `val`, `a` and `b`. `val a = 1` has the message "`val` is written `let`". The same with `auto` (mine/v45a).

**Should.** The message for `val a`, with its fix. The code is wrong.

**Correction.** A `(` counts as well if `=` follows the closing one. About 4 lines.

### 2-3.36 03-grammar.typ:178, `syntax.missing_body`: a type for the result without `->`, as in Go

`mosaic_syntax`. crates/mosaic_syntax/src/parser/func.rs:263-275 (`need_body`)

```mosaic
func double(n: int) int { return n * 2 }
```

**Happens.** "`double` needs a body: `= expression` or `{ … }`", at the word `int`. The body is there.

**Should.** "the result type follows `->`" with a fix, as for `func double(n: int): int {`. The code is wrong.

**Correction.** Before this message: if a type and then `{` or `=` follow on the same line (`scan_type`), report the missing `->` and go on behind it. About 10 lines.

### 2-3.37 03-grammar.typ, Generics: `<T extends Show>` from TypeScript and Java

`mosaic_syntax`. crates/mosaic_syntax/src/parser/types.rs:170-189 (`generics`)

```mosaic
func f<T extends Show>(a: T) -> string = "$a"
```

**Happens.** "this `<` is never closed" with the proposal `func f<T> extends Show>(a: T)`.

**Should.** "what a type parameter must be able to do follows `:`" with the fix `<T: Show>`. The code is wrong.

**Correction.** Read `extends` and `implements` behind the name like a `:`, with a message. About 8 lines.

### 2-3.38 03-grammar.typ:186, Field: a field with a value and without a type

`mosaic_syntax`. crates/mosaic_syntax/src/parser/data.rs:36-42

```mosaic
struct A {
  x = 1
}
```

**Happens.** "expected a field, a function or `}`, but found `x`". Nothing says what is missing.

**Should.** As for a property: "a property needs its type: `x: T`" with the proposal `: int`. The code is wrong.

**Correction.** A name in front of `=` is a field without its type: `syntax.missing_type`, with the type of a literal as the proposal. About 8 lines.

### 2-3.39 02-lexical.typ:126-144 and 03-grammar.typ: forms from other languages without a message of their own

`mosaic_syntax`. crates/mosaic_syntax/src/lexer/numbers.rs:304-305 (`bad_suffix`), crates/mosaic_syntax/src/parser/foreign/suffix.rs:163 (`unit_apart`), crates/mosaic_syntax/src/parser/foreign/stmt.rs:35-117 (`foreign_stmt`)

```mosaic
const a = 0XFF
```

**Happens.** "`XFF` is not a unit". Nothing says that `0x` has a small letter. The same for `0B101` (mine/v39a) and `0o17` (mine/v39b). `1,000` and `-10 px` say "expected a new line after this declaration" (mine/v39c, mine/v39d), although `10 px` has a fix. `a <> b` gets the proposal `a < && > b` (mine/v39e). `unless a {` gives three errors, and one proposes `A {` (mine/v39f). `let { y, x } = p` and `if (n < 2) return n;` say only what was expected (mine/v39g, mine/v39h).

**Should.** A message that knows the form, as for `===` and `elif`. The program is refused rightly each time.

**Correction.** 5 to 10 lines for each, in the tables that are there.

### 2-3.40 02-lexical.typ:264: "Everything between the quotes of a `"…"` literal is on one line, also what is inside `${…}`"

`mosaic_syntax`. crates/mosaic_syntax/src/lexer/strings.rs:98-165 (`string_body`)

```mosaic
const a = "${"""x
  y"""} b"
```

**Happens.** No problems: the text inside of the hole goes over two lines. A line break in the code of the hole is refused (mine/lines2), one in a block comment isn't (mine/lines3).

**Should.** The same error in all three. The code is wrong.

**Correction.** At a line break in a `"""` or in a comment, ask whether a `"…"` is open around it, as raw strings do with `is_in_line`. About 5 lines, and the program in tests/grammar/wrong.txt.

### 2-3.41 03-grammar.typ:392, Quantifier, with 02-lexical.typ:98: a value called `exists` in front of another declaration

`mosaic_syntax`. crates/mosaic_syntax/src/parser/expr.rs:71-78

```mosaic
service both { computed a = exists computed b = 1 }
```

**Happens.** "expected `in`, but found `b`": the word is read as a quantifier, because a name follows it. Rare.

**Should.** Two `computed`: no `in` and no `,` follows `exists computed`, so the production of the quantifier doesn't fit. The code is wrong.

**Correction.** If the word behind `exists` or `forall` can begin a declaration, ask for `in` or `,` after it, as it is done for `key` in line 75. About 5 lines.

### 2-3.42 02-lexical.typ:129-130 and :140: `_` "can stand between two digits and nowhere else"

`mosaic_syntax`. crates/mosaic_syntax/src/lexer/numbers.rs:274-279 (`check_digits` takes `e` for a digit in base 10, too)

```mosaic
const a = 1_e3
```

**Happens.** No problems, and the value is 1000. The same for `1_E5` and `1.5_e3` (mine/num1). Every other wrong place in mine/num1 is refused.

**Should.** The error `syntax.number`. The code is wrong.

**Correction.** `is_ascii_hexdigit` only if the number begins with `0x`, otherwise `is_ascii_digit`. 3 lines, and `1_e3` in tests/golden/mistakes.txt.

### 2-3.43 02-lexical.typ:150-153, Units: a value that is too large only with its unit

`mosaic_check`. crates/mosaic_check/src/body/expr.rs:369 (`as_float * one`), spec/src/chapters/02-lexical.typ:153

```mosaic
component App { Text("${1e308min}") }
```

**Happens.** No problems, and it shows `Infinityms`. `1e309` is refused: "too large for any number type".

**Should.** An error. The chapter says "It must be finite" only for a number without a unit, so a sentence is missing, and the code is wrong with it.

**Correction.** Sentence after line 153: "The value with its unit must be finite, too. Otherwise it is the error `number.range`." In `number` about 4 lines.

### 2-3.44 03-grammar.typ:512, If: a condition called `app` on the line after the `if`

`mosaic_syntax`. crates/mosaic_syntax/src/parser/expr.rs:56 (`at_declaration`)

```mosaic
component App {
  property app: bool = true
  if
    app { Text("a") }
}
```

**Happens.** "expected an expression after `if`, but the line ends", and the proposal `App {`. The same after `while` and after the `in` of a `for`. Other names are read rightly there. Rare.

**Should.** Accepted: in a head no declaration can begin. The code is wrong.

**Correction.** Not in a head: `T::App if next.kind == T::LBrace && !self.ctx.head`. 1 line.

### 2-3.45 03-grammar.typ:63-64: which statement can follow on the same line

`mosaic_syntax`. crates/mosaic_syntax/src/parser/stmt.rs:259

```mosaic
func f() { }
func expect() { }
func g() {
  f() expect()
}
```

**Happens.** No problems. The grammar of the specification refuses it: `expect()` has no value, so it calls the function `expect` and is not "the word that starts a … statement". Rare.

**Should.** "expected an operator or a new line". The code is wrong.

**Correction.** `expect` with `()` behind it is a name. 2 lines.

### 2-3.46 The message of `const.stops` for a whole number that is too large after a `-`

`mosaic_ir`. crates/mosaic_ir/src/opt/evaluate.rs:317 (without a reason it is `Why::Outside`), crates/mosaic_ir/src/opt/eval/ops.rs:78-83

```mosaic
const a = -(-2147483647 - 1)
```

**Happens.** "the constant `a` can't be computed, because an index isn't in its list". There is no list. When the program runs, the message is right: "the result is too large for its type" (mine/z41). `(-2147483648).abs()` has the same wrong reason (mine/neg1).

**Should.** The reason that the running program gives. The code is wrong.

**Correction.** The minus and `abs` note their reason before they stop, as the other operations do. About 3 lines.

### 2-3.47 03-grammar.typ:598-603, Limits: "accepts every file with a nesting depth of at most 256, and rejects any other"

`spec`. spec/src/chapters/03-grammar.typ:600-602, crates/mosaic_syntax/src/parser/mod.rs:39 (`MAX_DEPTH`), :355 (`deeper`), :379 (`wrap`)

```mosaic
// python3 -c 'print("const a = " + " + ".join(["1"] * 257))'
const a = 1 + 1 + 1 + 1 // and so on, 256 signs
```

**Happens.** 256 `+` in a row are refused with `syntax.too_deep`, although nothing is nested. Accepted are at most: 255 `+`, `&&`, `??` or members in a row; 255 parentheses, lists, signs, `?` in a type or `${…}` inside of each other; 254 pairs of `[0]` in a row and 254 lambdas; 253 `else if` and patterns; 127 calls, in a row (`1.abs().abs()`) or inside of each other; 127 times `1 + (1 + …)`; 126 components; 85 times `f(1 + f(1 + …))`. The alternatives of a pattern have no limit. For a chain the message stands on the line after the program. `local/look-syntax` gives the same numbers.

**Should.** The chapter counts brackets, signs, lambdas, quantifiers, `else if` and `?` in types. The parser also counts operators, calls, members and indexes, because it needs the stack for them. The chapter is wrong: nobody can write an implementation or a program to a limit that counts in another way.

**Correction.** In line 600 also "and each operator, call, member and index that stands before the place in the same expression". In line 602: "An implementation accepts every file with a nesting depth of at most 250 and rejects every file with one over 256. Between them it may do either." By this way of counting, all numbers above lie between 252 and 255.

### 2-3.48 03-grammar.typ:553 and :562, `raw` in front of a string

`spec`. spec/src/chapters/03-grammar.typ:553, editors/tree-sitter-mosaic/grammar.js:718

```mosaic
component App {
  state version = "1"
  Text(raw "Mosaic " + version)
}
```

**Happens.** The program reads `(raw "Mosaic ") + version`, as line 562 says. By the productions `Arg` tries `Raw` first, and `Raw` takes the whole expression. The grammar for tree-sitter follows the production. `Set` (:269) and the statement `Raw` (:350) have the same question.

**Should.** The sentence is the better one: only the text is raw, and not what is added to it. The production is wrong, and the chapter calls the grammar exact.

**Correction.** `Raw = "raw" !(string | string-start) <value-follows> Expr`, and the same in `raw_expression` of tree-sitter.

### 2-3.49 02-lexical.typ:171: "Directly after a decimal number `%` is always the unit. Everywhere else it is the operator"

`spec`. spec/src/chapters/02-lexical.typ:126 and :171

```mosaic
const a = 0xff%16
```

**Happens.** "`0xff%` is not a hexadecimal number", and a second error at `16`. The same for `0b11%2`.

**Should.** By this sentence the `%` is the operator here, because `0xff` isn't decimal. language.md:63 says "A `%` directly after a number literal is always a ratio", so the error is right and the chapter is wrong.

**Correction.** "Directly after a number `%` is always the unit, and a number in base 16 or 2 has none: `0xff%16` is an error, and `0xff % 16` is 15." And in the production of `number`: `hexadecimal !(xid-continue | "%") | binary !(xid-continue | "%") | …`.

### 2-3.50 03-grammar.typ:486 (At), :238 (Watch) and :466 (Args): three productions that refuse what is right

`spec`. spec/src/chapters/03-grammar.typ:486, :238-239, :465-468

```mosaic
component App { Button("a", on click { }) }
test "size" {
  let b = render App() at (100px, 100px,)
  expect b.has(.button, "a")
}
```

**Happens.** The parser accepts all three, and the grammar of the specification refuses them. `At` has no comma behind the second number. In `watch a => A { }` (b/b43) the mark `<head>` holds for the whole rest of the production, so also behind the `=>`. In a spec `s.reaches(.failed(_))` is right by 16-specs.typ:157, but arguments are expressions, and `_` is none (mine/f6).

**Should.** The parser is right each time. The productions are wrong, and line 6 calls them exact.

**Correction.** `At = <same-line> "at" "(" Expr "," Expr ","? ")"`. `Watch = "watch" <value-follows> (<head> Guard) Needs? (Arrow | Block)`. And a suffix for specs: `"." "reaches" "(" Pattern ")"`.

### 2-3.51 03-grammar.typ:331, Explore: how often `judge` can stand

`spec`. spec/src/chapters/03-grammar.typ:331, crates/mosaic_syntax/src/parser/system.rs:329-333

```mosaic
component Box {
  property a: int
  Text("$a")
}
explore Box {
  vary a in [1, 2]
  judge contrast
  judge balance
}
```

**Happens.** "`judge` is given twice" (`syntax.duplicate`). The production allows any number, and no sentence says that there is at most one.

**Should.** The error is right, because one `judge` joins all of them with `&&`. A sentence is missing.

**Correction.** A sentence as the one for kernels in line 322: "An `explore` has at most one `judge`."

### 2-3.52 03-grammar.typ:592-596, codes for something that their rule doesn't name

`spec`. spec/src/chapters/03-grammar.typ:596

```mosaic
const a = .5
```

**Happens.** `syntax.number`, though the rule of this code (02-lexical.typ:143) doesn't name a number that begins with a point. By line 592 on, the code would be `syntax.expected`. In the same way `10 px` is `syntax.unit`, whose rule names only what touches the number, and `Some(1)` is `syntax.none`.

**Should.** The codes and messages are good. The chapter is wrong where it says which code comes.

**Correction.** One sentence is easier than to complete all rules: "In place of `syntax.expected`, `syntax.unexpected` and `syntax.unclosed`, an implementation may give the code of a rule that is about something similar."

### 2-3.53 03-grammar.typ:377, note: "a statement that begins with `.` after anything but `if`, `match`, `for`, `while` or `provide` must be written differently"

`spec`. spec/src/chapters/03-grammar.typ:377

```mosaic
func check(x: int?, strict: bool) -> Result<int, string> = if strict {
  let a = x else { return .error("none") }
  .ok(a)
} else { .ok(0) }
```

**Happens.** No problems, and the grammar of the specification accepts it, too: after `let … else { … }` the `.ok(a)` is a statement of its own. By the productions the same holds after `defer { … }`, `go a` and `break`.

**Should.** The program is right, and the note says too much.

**Correction.** "For the same reason, a statement that begins with `.` must be written differently after one that a `.` can continue, such as a call or an assignment, for example with `return`, …"

### 2-3.54 language.md:780 and 19-tests.typ:99: `with` and `at` of a `render` in either order

`docs`. docs/design/language.md:780, spec/src/chapters/19-tests.typ:99, crates/mosaic_syntax/src/parser/primary.rs:843-855

```mosaic
component App { Button("a", on click { }) }
test "size" {
  let b = render App() at (100px, 100px) with { }
  expect b.has(.button, "a")
}
```

**Happens.** "in a `render`, `with` comes before `at`", with a certain fix that changes the order. The production (03-grammar.typ:483) has this one order, and tests/golden/mistakes.txt:2013 tests the message. Both sentences say that either order is right.

**Should.** One order is enough where the fix is certain. 4e9fe9314 chose it on purpose. The sentence in language.md came ten minutes later, with the words "as the parser does", and described the parser from before. Both sentences are wrong.

**Correction.** language.md: "`with` comes before `at`." 19-tests.typ: "`with` lists services and contexts, and stands before `at`."

### 2-3.55 language.md:138 against 03-grammar.typ:201: fields on one line without a comma

`docs`. docs/design/language.md:138, spec/src/chapters/03-grammar.typ:201

```mosaic
struct A { a: int b: int = 1 }
```

**Happens.** No problems, and the formatter writes the comma. The chapter says "Fields, cases and members need nothing between them", language.md says "Fields on one line are separated by commas".

**Should.** It is clear without the comma what is meant, and `mosaic fmt` adds it. So the sentence in language.md should follow the parser and the chapter.

**Correction.** "Fields on one line need nothing between them, and the formatter writes a comma." Whoever wants the comma to be needed changes parser/data.rs in place of this, with a certain fix: about 6 lines, and the sentence in the chapter.

### 2-3.56 language.md:36-37: "Case matters to the parser in exactly one place"

`docs`. docs/design/language.md:36-37

```mosaic
component App {
  Row { Text("a") Text("b") }
}
```

**Happens.** There is a second place: a statement can follow on the same line if it begins with an upper-case name (language.md:73-75 and 03-grammar.typ:63). Here the second `Text` does.

**Should.** The program is right. The sentence is wrong.

**Correction.** "Case matters to the parser in two places: a name starting with an upper-case letter may be followed by a children block, and may begin a second statement on a line."

### 2-3.57 `mosaic explain syntax.brace_line` and `mosaic explain naming.case`

`mosaic_check`. crates/mosaic_check/src/codes/syntax.rs:80, crates/mosaic_check/src/codes/items.rs:268, crates/mosaic_syntax/src/codes.rs:7 and :39, docs/design/language.md:35-36

```mosaic
func sign(n: int) -> int
{
  if n < 0
  {
    return -1
  }
  return 1
}
```

**Happens.** The explanation says "`{` stands on the same line as what it belongs to". This program has no problems: the rule holds only for the children of a component (03-grammar.typ:115). The explanation of `naming.case` leaves out layouts, drawings, gestures, apps and windows, whose names begin with an upper-case letter, too.

**Should.** The program is right by the chapter. The two texts are wrong.

**Correction.** "The `{` of a children block stands on the same line as the component." And the whole list for the names. Five sentences.

### 2-3.58 02-lexical.typ, `syntax.encoding`: a module of a package that isn't UTF-8

`mosaic_check`. crates/mosaic_check/src/package/load.rs:196-209 and :381 (`remove_file`)

```mosaic
// src/app.mos of the package mine/pkg. src/c.mos has a byte FF in the name of a constant.
import c.{x}

const y = x

component App { Text("$y") }
```

**Happens.** The error at the byte in `c.mos` is right. But each file that imports from it says "there is no module `c`", and one of them gets the proposal "import `d`".

**Should.** Only the first error, because the module is there. The code is wrong.

**Correction.** Keep the module, empty and marked as broken, so that imports from it report nothing. About 10 lines.

### 2-3.59 Colors in TextMate: `type` and `service` as names

`editors`. editors/textmate/build.mjs:372 and :379

```mosaic
component A {
  for type in types { Text(type.name) }
  if type is .bank { Text("a") }
  for service in services { Text(service.name) }
}
```

**Happens.** `type` in the first two lines and `service` in the third have the color of a word that begins a declaration. In the second line the text `"a"` has no color of its own.

**Should.** They are names here, because `in` and `is` follow. The other contextual words are right.

**Correction.** `${NOT_INFIX}` behind the spaces, as in line 26. 2 lines.

### 2-3.60 The grammar for tree-sitter refuses right forms

`editors`. editors/tree-sitter-mosaic/grammar.js:204-209 (`field_declaration`) and :712-716 (`named_argument`), and the rules of the other forms

```mosaic
extern js "x" { struct Phase { Night: int } }
```

**Happens.** An ERROR at `Night`. The same or something missing for a label such as `ALLOWED_TAGS:` (ed/foreign2), `component 名` (ed/comp1), a `;` right behind a `{` (ed/app1, ed/start1), `test """a"""` (ed/test1), a comment behind `property` (ed/comment1), `watch state needs { … }` (ed/watch1) and `defer return` (ed/defer1).

**Should.** The parser of the compiler takes all of them, so the colors shouldn't end there.

**Correction.** A field and a label can also be a `type_identifier`. About 2 lines for each form, with the programs in test/corpus.

### 2-3.61 03-grammar.typ:444, "`await f()?` is `(await f())?`": the grammar for tree-sitter

`editors`. editors/tree-sitter-mosaic/grammar.js:680 (`try_expression`) and :790 (`await_expression`)

```mosaic
async func g() -> int? {
  let a = await f()?
  return a
}
```

**Happens.** The tree is `await (f()?)`.

**Should.** `(await f())?`, as the table of the chapter and the parser have it.

**Correction.** `await` takes a call or a member without the `?`, and `try_expression` takes an `await_expression`. About 5 lines.

### 2-3.62 Colors: a character with a quote inside of `${…}`, `private` and `as`

`editors`. editors/textmate/build.mjs:37-40, editors/prism/mosaic.js:58-64 and :31, editors/highlightjs/mosaic.js:28, editors/tree-sitter-mosaic/src/scanner.c:150-175, editors/tree-sitter-mosaic/queries/highlights.scm

```mosaic
const a = "x ${b.split('"')} y" // c
```

**Happens.** TextMate and Prism end the string at the `"` in the character, so the rest of the line has wrong colors. tree-sitter says that a `'` is missing. highlight.js is right. Prism also makes this mistake with `'}'` and with a `}` in a comment (ed/quote3, ed/quote4). Two smaller things: tree-sitter gives `private` in front of a field or a state no color (a/a26), and Prism and highlight.js color `as` as a keyword, also where it is a name (ed/as1).

**Should.** The string goes on up to its last quote, as the lexer reads it.

**Correction.** One more part for the code in a hole: a character, `'(?:[^'\\]|\\.)*'`. About 3 lines for each of the three. `"private"` goes into the list of the query, and `as` only counts in an import.

## Refuted

So that nobody looks for them again:

- b01, `self.width` in a `draw` ends the compiler (mosaic_check, sizes.rs:282): True on the shared branch, but corrected by 30f4c00de on local/review-2, which is in local/join since 79a432840. What `self.width` should mean there is a question in the report of that branch.
- b02, `where T: { }` behind a function ends the compiler (parser/foreign/func.rs:108): True on the shared branch, corrected on local/look-syntax by a4c266bdf. It ran: two errors with a place.
- b05, certain fixes that take comments away (fields in parentheses, properties in parentheses, a choice over several lines, a loop from C, a `{` on the next line): True on the shared branch, corrected on local/look-syntax by acc9646d3 for all fixes at once: a fix that would remove a comment is only likely. Six programs ran, among them mine/v5a and mine/v5b.
- b06, `n - 1 if n > 0 else 0` becomes `n - if n > 0 { 1 } else { 0 }`: True on the shared branch, where a right line of Python computes something else after the fix. Corrected on local/look-syntax by b28748737 and 5fb2efac8: four programs ran, and all give what Python gives.
- b08, `|x: int| double(x)` loses the call in its fix: True on the shared branch, corrected on local/look-syntax by 8d6bcfa14. mine/v8a and two others ran.
- b09 and b10, `++i` loses its effect in the fix, and `let a = b++` goes on with the next line: True on the shared branch, also in `while ++i < 5`, `return ++i` and `a[++i] = 5`, where the program is accepted after the fix. Corrected on local/look-syntax by 4a41a8355: `x += 1` as a statement of its own, and no certain fix elsewhere. What is left is `--i`, which is confirmed.
- b49, `“say "hi"”` gets a certain fix that ends the string too early: Corrected on local/look-syntax by 786a2711d: the fix is only likely if a `"` stands between the quotes.
- The first program of a35, `try int.parse(text) * 2` becomes `int.parse(text) * 2?`: Corrected on local/look-syntax by 24d1928dd: only likely. The other four programs are confirmed.
- a41, `get label(): string {` in a class becomes `label: get(): string {`, and `method add()` in a component: Corrected on local/look-syntax by 786a2711d: no fix any more. What is left is that the message for `get label()` doesn't name `computed`.
- a04 and b28, `9007199254740.993gb` is one byte away from what is written: Known: docs/work/review.md:47. Corrected on local/review-2 (f6c5217b3), which is in local/join since 79a432840: bytes are counted exactly.
- b27, `9007199254740993b` as a text is another number: Known: 4.45 in findings/chapter-4.md.
- b48, a list of 40 lists inside of each other in `${…}`: Known: 4.54 in findings/chapter-4.md.
- b32, `for i := 0; i < n; i++ {` from Go: The same cause as 4.23 in findings/chapter-4.md: a `:` is taken for the beginning of a block from Python. On local/look-syntax no certain fix is left.
- b37, `${a ?: 1}` inside of a string: Right on the shared branch: one error with the fix `??`. mine/v37a is right as well.
- b23, and the words `switch`, `try`, `null`, `nil`, `raise`, `throw`, `guard`, `foreach`, `elif`, `not`, `and` and `or` in a06, a07, a08, b15 and b18: Known: 4.20 in findings/chapter-4.md, with the same reason. Words that it doesn't name are confirmed.
- The part of a07 about names called `when` and `watch`: `twice(when .type)`, `when -1`, `watch .type`: 03-grammar.typ:530-536 decides it: a space in front of `.`, `(` or `[`, or a `-` that touches what follows, makes the word the keyword. The parser does the same (mine/when1, mine/watch1).
- The part of a31 about an own function called `pub`: Right on the shared branch: `pub(1)` calls it (mine/pub1).
- The part of a02 and b25 about blocks and about the path of a drawing: 255 `if` in a function are 256 brackets, and 127 `match` with their arms are 255, so these two are exactly what the chapter says. A path is no chain of calls: `move_to` changes the path, so each call is a statement of its own.
- The second half of b46: `self` is in the list of contextual keywords in language.md, but not in chapter 2: On purpose: 03-grammar.typ says that `self` is an ordinary name in the grammar, and that chapter 7 gives it its meaning. The two lists don't lead to different programs.

## Sentences that hold, but that no test would notice if they broke

- Certain fixes keep what a program means: a table of short programs from other languages with what they show there. After `mosaic fix`, each one shows the same or still has an error. This would have found `?:`, the text in backticks, `f"$x"`, `padding: 8px 16px`, `indirect case`, and on the shared branch the choice from Python and `++i`. The tests of today compare only the text of the first fix.
- mine/tests.txt has 88 programs of one line each, right and wrong ones, for tests/grammar/right.txt and wrong.txt. The first reader found no test that has them: a line break at nearly every `<same-line>` of chapter 3, parts of productions that no right program uses more than once, single conditions of productions. Among them are also a form feed and a vertical tab as white space, a name such as `Élan` in front of children, and a line break in a block comment that separates two statements: the second reader broke these three rules in a copy, and all tests of mosaic_syntax passed. Today the parser and the grammar of the specification give the right answer for all 88.
- Nesting (03-grammar.typ:602): the largest number that must be accepted and the smallest that must be refused, for each kind that the section names, and for chains of operators, members and calls. `the_limit` in tests/nesting.rs tries only parentheses, 128 and 512 of them. The second reader set the limit to 200, and all tests passed.
- The order of the operators (03-grammar.typ:416-427): a loop over all pairs that compares the tree with the table. With `|`, `^`, `&` and the ranges exchanged, all tests of mosaic_syntax passed. The smallest programs are `const a = 1..b | c` and `const a = b & c..<d`.
- Trees for golden/trees.txt, because a wrong reading gives no error there: `f<A, B>(x)` beside `f <A>(x)`; `match a { case _ => b }` with `.c` on the next line as two statements; `render A()` with `at (1px, 1px)` on the next line as two statements; `raw - 1` beside `raw -1px`; an index behind a string, a character, a color, a constant and `a.if`; `x? ?.0`; `50%==b` and `10px%3px`; an empty pair of type arguments isn't there.
- Every word in the tables of parser/foreign as a name: declare it, use it at every place where a name can stand, and ask the parser and the grammar of the specification for the same answer. The second reader's script does this for 343 words in 102,214 programs in 4 seconds and finds 24 words. `mosaic_fuzz` can't find all of them, because `BY_WORDS` in crates/mosaic_fuzz/src/compare/syntax.rs:84 leaves out `syntax.operator` and `syntax.number` as a whole. For the same reason it can't find `1_e3`.
- Every beginning of a program through the checker, and not only through the parser: `every_prefix` in tests/mutations.rs takes the blocks of language.md and only parses them. With the programs of tests/golden/mistakes.txt, cut off after each word and with `é` or `名` as the last word, it finds three of the four programs that ended the compiler.
- Certain fixes keep the comments: one comment between any two tokens of the programs in tests/golden/mistakes.txt and certain.txt, then each certain fix, then count the comments. The parser looks for this itself on local/look-syntax, and the test would keep it so.
- Documentation comments (02-lexical.typ, Documentation): `//// no` gives no documentation, also between two lines with `///`, and from `///   a` only one space is removed. With `////` read as documentation, all tests of mosaic_syntax passed.
- The contextual keywords: compare the list in language.md, section 2, the table in chapter 2 and `is_contextual` in token.rs. Today only `self` differs, and that is on purpose.
- Names are compared as they are written: `é` as one character and as `e` with an accent behind it are two names. One program in crates/mosaic_check/tests/cases/names.txt that declares one and uses the other.
- Removing indentation: an empty line with more white space than the others have in common, one with tabs, and a raw text over several lines in a file with CR LF, whose line breaks must be U+000A. Unit tests in crates/mosaic_syntax/src/lexer/text.rs.
- A unit behind an exponent, with the values: `1e3px` is `1000px`, and `1.5e-3s` is `1.5ms`. No test has one.
