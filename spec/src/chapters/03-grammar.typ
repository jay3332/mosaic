#import "../lib/spec.typ": *

= Grammar <grammar>

This chapter says which sequences of tokens are programs, and how they are read.
It uses the tokens of #sec("lexical"), and it is exact: a file belongs to the language only if it matches the production #nt("Module") as #sec("grammar-notation") describes.
Every error in this chapter is given before anything else about the program is checked.

== Reading the productions <grammar-notation>

A #term[production] has a name, `=`, and what the name stands for.
#nt("name") and the other names in lower-case letters are tokens from #sec("lexical"). A word or sign in quotes is the token with this text.

#table(
  columns: (auto, 1fr),
  table.header[Written][Matches],
  [`A B`], [`A`, then `B` from where `A` ended],
  [`A | B`], [`A` if it matches here, otherwise `B`. The first alternative that matches is taken, and later ones are not tried],
  [`A?`], [`A` if it matches here, otherwise nothing],
  [`A*`, `A+`], [`A` as many times as it matches; for `A+`, at least once],
  [`&A`, `!A`], [nothing, but only where `A` matches, or doesn't],
  [`( … )`], [a group],
  [`<mark>`], [nothing, but only under a condition on the surroundings, from the table below],
)

These rules make the grammar a parsing expression grammar.
At each place a production matches in one way or not at all, so no program has two readings.
Repetition and `?` take as much as they can, and never give any of it back.

#table(
  columns: (auto, 1fr),
  table.header[Mark][Condition],
  [`<same-line>`], [There is no line break between the previous token and the next one.],
  [`<joined>`], [As `<same-line>`; or the innermost open bracket is `(`, `[` or `${`.],
  [`<line-end>`], [There is a line break before the next token, or the file ends.],
  [`<touching>`], [Nothing at all stands between the previous token and the next one.],
  [`<after-name>`], [The previous token is a word, and the next one touches it.],
  [`<after-closing>`], [The previous token is `)`, `}` or the end of a string literal.],
  [`<value-follows>`], [The next token starts a value; see #sec("grammar-prefix").],
  [`<head>`], [Always true. Everything after it in the same group is a #t[head]. #Sec("grammar-braces") has more.],
  [`<children>`], [This place is not in a #t[head].],
)

#choice[A parser may work in any way that accepts the same files and gives the same readings. It may accept more only to give a better message; the file is an error all the same.]

== Line breaks <grammar-lines>

A line break has no meaning of its own.
It matters only where a production has one of the marks `<same-line>`, `<joined>` and `<line-end>`.
Three rules follow from the marks.

- A statement goes on over a line break if the next token can continue it. `.`, `?.`, `??`, `else` and every operator between two values do, except `-`.
- `-` at the start of a line begins a new statement, unless an open `(`, `[` or `${` surrounds it. No statement can begin there.
- `(` and `[` after a value, `{` after a component, the postfix `?`, an assignment sign, and the value of `return` must be on the same line as what comes before them.

```grammar
End         = ";" | <line-end> | &"}"
            | <after-closing> &(hard-keyword | upper-name | string | string-start
                | Provide | KeyView | Expect | Go)
```

#nt("End") is what must follow a statement: `;`, a line break, or the end of the block.
A statement that ends with `)`, `}` or a string may also be followed by another one on the same line, if that begins with a keyword, an upper-case name or a string.
The keyword can be a hard one, or the word that starts a `provide`, `key`, `expect` or `go` statement.

#example[Two statements, three views, and one statement.
```mosaic
func f() {
  let a = b
  -c
}

component Star {
  Row { Icon(.star) Text("Starred") "again" }
}

func g(items: List<int>) -> int {
  return items
    .filter(i => i > 0)
    .count
    + 1
}
```
In `f`, the second line is a statement of its own, which computes `-c` and has no effect.]

#error-rule("syntax.same_line")[A statement is followed by something on the same line that #nt("End") doesn't allow.]

```mosaic-error
func f() { a = 1 b = 2 }
```

Declarations need nothing between them, because each begins with a word that can't continue the one before it.

== Braces and heads <grammar-braces>

`{` starts either a block that belongs to `if`, `for` and the like, or the children of a component.
Two rules tell them apart without knowing what any name means.

+ Children follow only a component, that is, a path whose last name starts with an upper-case letter, with or without type arguments and arguments. The `{` is on the same line. A path that begins with `self` names no component: `self.Card` is a view that somebody gave, and has its children already.
+ In a #term[head], `{` never starts children. A head is what stands between `if`, `while`, `match`, `watch`, `when`, the `in` of `for` and of a quantifier, or the `=` of `provide`, and the `{` that opens the body. The guard of a match arm is one too.

Inside `( )`, `[ ]`, `{ }` or `${ }`, a place is no longer in the surrounding head.

#example[Here `Panel` has children in the first line and not in the second.
```mosaic
component Example {
  Column { Panel { "a" } }
  if kind == Panel { "a" }
  if (Panel { "a" }).visible { "b" }
}
```
]

#error-rule("syntax.children")[A `{` follows a call or a path whose last name starts with a lower-case letter, or which begins with `self`, where a statement could end.]
#error-rule("syntax.brace_line")[A line starts with `{` after a component without children.]

```mosaic-error
component Example { row { "a" } }
```

There are no blocks on their own: a statement can't start with `{`.

#error-rule("syntax.bare_block")[A statement starts with `{`.]

== Modules and items <grammar-modules>

```grammar
Module      = (";" | Item)*
Item        = Import | Annotation* (Test | Explore | App | "export"? Exported)
Exported    = Const | Func | IntrinsicType | TypeAlias | Struct | Enum | Trait
            | Extend | Component | Service | Context | Template | Theme | Layout
            | Draw | Gesture | Platform | Extern | Kernel

Import      = "import" <same-line> Path
                ("." "{" ImportName ("," ImportName)* ","? "}")?
ImportName  = name ("as" name)?
Path        = name ("." <same-line> name)*

Const       = "const" <same-line> name TypeNote? "=" Expr
Context     = "context" <same-line> name TypeNote ("=" Expr)?
TypeNote    = ":" <joined> Type
Default     = "=" Expr
```

A module is a list of items.
Statements and views can't stand at the top level.

#error-rule("syntax.misplaced")[A statement or a view is at the top level of a module, or a declaration is in a block. For `let` and `var` at the top level it is `syntax.keyword`, which suggests `const`.]
#error-rule("syntax.missing_value")[A constant, state, computed value or token has no `=` with a value, and isn't left open in a service.]
#error-rule("syntax.missing_type")[A property, a parameter of a function, a context, or a computed value of a type has no written type.]

== Annotations <grammar-annotations>

```grammar
Annotation  = "@" <touching> "allow"
                (<touching> "(" (AnnotationPart ("," AnnotationPart)* ","?)? ")")?
AnnotationPart = word ("." word)* | string
```

An annotation stands in front of a declaration, a member, a statement or a view, of a `///` text or behind it, and in front of `export` and `private`. `mosaic fmt` puts each on a line of its own.
What it says is the matter of #sec("declarations-annotations"), and so is what it takes. `allow` is a name everywhere else.

== Functions <grammar-functions>

```grammar
Func        = Modifier* "func" <same-line> (word Generics? | Sign) <same-line> Params
                Result? Needs? Body?
Sign        = "+" | "-" | "*" | "/" | "%" | "&" | "|" | "^" | "!"
Modifier    = ("async" | "static" | "const" | "mutating" | "pure" | "intrinsic")
                <same-line> &word
Private     = "private" <same-line> &word
Generics    = <same-line> "<" Generic ("," Generic)* ">"
Generic     = name (":" <joined> Type ("+" Type)*)?
Params      = "(" (Param ("," Param)* ","?)? ")"
Param       = "mutating"? name TypeNote Default?
Result      = "->" <joined> Type
Needs       = "needs" "{" (name ("," name)* ","?)? "}"
Body        = "=" Expr | Block
```

After `func` every word is a name, also a hard keyword.
Such a function can only be called after a `.`, as in `key.is(.enter)`.

A #nt("Sign") is the name of a function of a type, which an expression calls with the sign itself: `func +(other: Money) -> Money` is `a + b`. #Sec("declarations-signs") has the rules.

Modifiers may have any order. `const` is one only if `func` and a name follow, with nothing but other modifiers in front of it; otherwise it begins a constant. #Sec("statements-functions") says which of them go together, and which functions must have a body.

#nt("Private") stands in front of all modifiers and everything else that belongs to a member. #Sec("declarations-exports") says what it does.

#error-rule("syntax.modifier")[A modifier is written twice, or stands in front of `private`, or `static` or `mutating` stands in front of a function of a module.]
#error-rule("syntax.visibility")[`private`, or a word like it, stands where it has no meaning: in front of an item, a case of an enum, a member of a trait, of an `extend` with a trait or of a component, or a #nt("Consume"), #nt("Watch") or #nt("Mount") of a service.]
#error-rule("syntax.missing_body")[A function has no body, although it isn't `intrinsic` and isn't declared in a trait, a service or an extern block.]
#error-rule("syntax.local_function")[A `func` is declared in a block. A lambda bound with `let` does the same, unless the function changes variables that are declared outside of it.]

== Types that a program declares <grammar-types-declared>

```grammar
Struct      = "struct" <same-line> name Generics? "{"
                (";" | Annotation* (Field ","? | TypeMember))* "}"
Field       = Private? name TypeNote Default?
Enum        = "enum" <same-line> name Generics? TypeNote? "{"
                (";" | Annotation* (Case ","? | TypeMember))* "}"
Case        = "case" <same-line> name
                (<same-line> "(" (Payload ("," Payload)* ","?)? ")")?
                (<same-line> "=" "-"? number)?
Payload     = (name ":")? Type Default?
TypeMember  = Private? (Const | TypeComputed | Func)
TypeComputed = "intrinsic" <same-line> "computed" <same-line> name TypeNote
            | "computed" <same-line> name TypeNote "=" Expr
Trait       = "trait" <same-line> name TraitGenerics? (":" <joined> Type ("+" Type)*)? "{"
                (";" | Annotation* TraitMember)* "}"
TraitMember = Func | "const" name TypeNote ("=" Expr)?
            | "type" <same-line> name (":" <joined> Type ("+" Type)*)? ("=" Type)?
TraitGenerics = <same-line> "<" Generic ("=" Type)? ("," Generic ("=" Type)?)* ">"
Extend      = "extend" Generics? <same-line> Type (":" <joined> Type)? "{"
                (";" | Annotation* (TypeMember | GivenType))* "}"
GivenType   = "type" <same-line> name "=" Type
TypeAlias   = "type" <same-line> name Generics? "=" Type ("where" Expr)?
IntrinsicType = "intrinsic" <same-line> "type" <same-line> name Generics?
```

Fields, cases and members need nothing between them. A `,` can follow a field or a case, also the last one, but not another member. On one line `mosaic fmt` writes it between them: `enum Size { case small, case large }`.

#error-rule("syntax.separator")[A comma follows a member, a rule of a style or a statement, where a `;` or a new line belongs, or nothing stands in front of it.]

`intrinsic` marks what each target implements. Only the standard library may use it.

#error-rule("syntax.reserved")[`intrinsic` is used outside the standard library, or a hard keyword is used where a name is needed.]

== Written types <grammar-types>

```grammar
Type        = (FuncType | TupleType | NamedType) (<same-line> ("?" | "??") | <touching> "[" number "]")*
FuncType    = "async"? "(" (FuncPart ("," FuncPart)* ","?)? ")" "->" <joined> Type
FuncPart    = (name ":")? Type
TupleType   = "(" Type (("," Type)+ ","?)? ")"
NamedType   = Path TypeArgs?
TypeArgs    = <same-line> "<" TypeArg ("," TypeArg)* ">"
TypeArg     = name "=" Type | name ":" Type ("+" Type)* | Type
```

The names in a function type, as in `(row: int, column: int) -> string`, say what the values are for. They have no other meaning: a function with other names for its parameters has the same type.
`(T)` is the type `T`; parentheses only group. `()` is not a type.
A function type takes everything to its right, so `(int) -> int?` returns an optional, and `((int) -> int)?` is an optional function.
`T??` is an optional of an optional, though it is written with the token `??`.

#error-rule("syntax.type")[A type is needed, and what is there isn't one: `[int]`, `int | none`, `()`, or a tuple type with names for its parts.]

== Components and services <grammar-components>

```grammar
Component   = ("intrinsic" <same-line>)? "component" <same-line> name
                Generics? "{" Members "}"
Members     = (";" | Member (End | &Member) | !Member Stmt End)*
Member      = Annotation* (Property | Event | State | Computed | Consume | Watch
                | Mount | Semantics | Page | Spec | Func)
Property    = "property" <same-line> name TypeNote Default?
Event       = "event" <same-line> name "?"? <same-line> Params
State       = "state" <same-line> name TypeNote? "=" Expr
Computed    = ("async" <same-line>)? "computed" <same-line> name TypeNote? "=" Expr
Consume     = "consume" <same-line> name ("," name)*
Watch       = "watch" <value-follows> (<head> Guard) Needs?
                (Arrow | Block)
Mount       = "mount" Needs? Block
Semantics   = "semantics" <same-line> Args
Page        = "page" <same-line> Args

Service     = "service" <same-line> name ("for" Path)? "{"
                (";" | Annotation* ServiceMember)* "}"
ServiceMember = Private? (Property | State | Computed | Open | Func)
              | Consume | Watch | Mount
Open        = ("state" | "computed") <same-line> name TypeNote

Spec        = "spec" "{" (";" | Annotation* (Given | Assert | Budget))* "}"
Given       = "given" Expr
Assert      = "assert" Expr
Budget      = "budget" Expr ("on" Expr)?
```

Members and views can be mixed in any order.
What isn't a #nt("Member") is a statement, which #sec("views-blocks") limits to those that make views.

A service has no events, no semantics, no spec and no views, because it has no place on the screen.
A value is #nt("Open") only in a service without `for` that also has a function without a body, and an `intrinsic` one doesn't count (#sec("async-services")).

#error-rule("syntax.event")[An event is declared without parentheses.]
#error-rule("syntax.event_result")[An event is declared with a type for a result, as in `event step(k: Key) -> bool`. The type is ignored.]

== Style <grammar-style>

```grammar
Template    = "template" <same-line> name (<same-line> Params)?
                "for" Type StyleBlock
StyleBlock  = "{" (";" | Annotation* (Set | Use | When))* "}"
Set         = "set" <same-line> name "=" (Raw | Expr)
Use         = "use" <same-line> Path (<same-line> Args)?
When        = "when" <head> Expr StyleBlock

Theme       = "theme" <same-line> name (":" Path)? "{"
                (";" | Annotation* (Func | ThemeUse | TokenGroup))* "}"
TokenGroup  = name <same-line> "{" (";" | Annotation* Token ","?)* "}"
Token       = name TypeNote? "=" Expr
ThemeUse    = Use "for" Type
```

The tokens of a group need nothing between them, and a `,` can follow each: `space { sm = 8px, md = 16px }`. What a #nt("StyleBlock") holds is separated by `;` on one line, not by `,`: `when hovered { set opacity = 50%; set radius = 4px }`.

A token always stands in a group, and a group can't hold another one.

== Layouts, drawings, gestures and platform views <grammar-custom>

```grammar
Layout      = "layout" <same-line> name (<same-line> Params)? "{"
                (";" | Annotation* (Func | Spec))* "}"
Draw        = "draw" <same-line> name (<same-line> Params)? "{"
                (";" | Annotation* (Func | Spec))* "}"

Gesture     = "gesture" <same-line> name (<same-line> Params)? "{"
                (";" | Annotation* (Event | State | Computed | Consume | Func | Phase))* "}"
Phase       = "when" <same-line> name "{" (";" | Annotation* Handler)* "}"

Platform    = "platform" <same-line> name "{"
                (";" | Annotation* (Property | Event | PlatformImpl))* "}"
PlatformImpl = "impl" <same-line> name string
```

== Foreign code and kernels <grammar-foreign>

```grammar
Extern      = "extern" <same-line> name string ExternOption* "{"
                (";" | Annotation* (ExternType | ExternConst | ExternFunc | ExternEnum | Struct))* "}"
ExternOption = name (string | number | "true" | "false")
ExternType  = "type" <same-line> name ("=" string)? (<same-line> ("close" | "cancel") ":" name)*
ExternConst = "const" <same-line> name TypeNote
ExternEnum  = "enum" <same-line> name ("=" string)? "{" ForeignCase (","? ForeignCase)* ","? "}"
ForeignCase = "case" <same-line> name (<same-line> "=" string)?
ExternFunc  = Modifier* "func" <same-line> word <same-line> ExternParams (Result ExternGiven*)?
                Needs? ("=" string)?
ExternParams = "(" (ExternParam ("," ExternParam)* ","?)? ")"
ExternParam = "out" name ":" Type ExternGiven* | "keep" Param | Param
ExternGiven = <same-line> ("count" ":" Expr | "free" ":" string)

Kernel      = "kernel" <same-line> name <same-line> Params Result "{"
                (";" | Annotation* (Reference | Impl | Verify | Keep))* "}"
Reference   = "reference" Body
Impl        = "impl" <same-line> (name Body | "gpu")
Verify      = "verify" Expr (<same-line> "within" Expr)?
Keep        = "keep" "if" Expr
```

`close` and `cancel` stand at most once behind a type.
A kernel has exactly one `reference`, and at most one `verify`, one `keep` and one `impl` of each name. An `explore` has at most one `judge`.

#error-rule("syntax.duplicate")[A part that a declaration has at most once is given twice.]
#error-rule("syntax.extern")[A foreign function has a body other than its foreign name in quotes, or a foreign constant has a value.]

== Tests, exploration and apps <grammar-tests>

```grammar
Test        = "test" <same-line> string With? Block
Explore     = "explore" <same-line> Path "{" (";" | Annotation* (Vary | Judge))* "}"
Vary        = ("vary" | "across") Range "in" Expr
Judge       = "judge" Expr

App         = "app" <same-line> name "{"
                (";" | Annotation* (Setting | Targets | Route | Routes | AppProvide
                | Window | Handler))* "}"
Setting     = name "=" Expr
Targets     = "targets" "{" (name ("," name)* ","?)? "}"
Route       = "route" String "=>" Expr
Routes      = "for" Pattern "in" <head> Expr "{" (";" | Annotation* (Route | Routes))* "}"
AppProvide  = "provide" <same-line> Path "=" Expr
Window      = "window" <same-line> name (<same-line> Args)? Block
```

== Statements <grammar-statements>

```grammar
Block       = "{" (";" | Stmt End)* "}"
Stmt        = Annotation* (If | Match | Provide | KeyView | SimpleStmt)
SimpleStmt  = Let | Return | "break" | "continue" | While | For | Defer | Expect
            | Go | Raw | Assignment | Expr
Arrow       = "=>" (Block | SimpleStmt)

Let         = ("let" | "var") <same-line> Pattern TypeNote? "=" Expr ("else" Block)?
Return      = "return" (<same-line> Expr)?
While       = "while" <head> Conditions Block
For         = "for" Pattern "in" <head> Expr ("key" Expr)? Block
Provide     = "provide" <same-line> Path "=" <head> Expr Block
KeyView     = "key" <value-follows> <head> Expr Block
Defer       = "defer" (Block | SimpleStmt)
Expect      = "expect" <same-line> (&"(" | <value-follows>) Expr
Go          = "go" <same-line> name
Assignment  = Postfix <same-line> AssignSign Expr
AssignSign  = "=" | "+=" | "-=" | "*=" | "/=" | "%=" | "&=" | "|=" | "^="
            | "<<=" | ">" <touching> ">" <touching> "="
```

`if` and `match` at the start of a statement are the whole statement: an operator or a `.` after the last `}` doesn't continue them.
After `=>`, `=` and anywhere else they are operands like any other.

#example[In the first block, `.ok` is an expression of its own after the inner `if`, and so the value of the block. After `f(x)` it would be a member of the result.
```mosaic
func check(x: int, strict: bool) -> Result<void, string> = if strict {
  if x < 0 { return .error("negative") }
  .ok
} else { .ok }
```
]

#note[For the same reason, a statement that begins with `.` must be written differently after one that a `.` can continue, such as a call or an assignment: for example with `return`, or with the name of the type in front.]

An #nt("Arrow") has a block or one statement. `=> { … }` and `{ … }` mean the same where both are possible, after a handler, a match arm or `watch`; the formatter writes the second.
A block after `=>` is never a children block or a map.

#error-rule("syntax.assignment")[An assignment is used where a value is needed, as in `if a = b { … }` or `x = y = z`.]
#error-rule("syntax.binding")[A `let` or `var` has no value.]

== Expressions <grammar-expressions>

```grammar
Expr        = Lambda | Quantifier | Coalesce
Lambda      = "async"? LambdaParams Arrow
LambdaParams = name | "_" | "(" (LambdaParam ("," LambdaParam)* ","?)? ")"
LambdaParam = (name | "_") TypeNote?
Quantifier  = ("forall" | "exists") <same-line> name ("," name)* "in" <head> Expr
                ("where" Expr)? "{" Expr "}"

Coalesce    = Or ("??" Or)*
Or          = And ("||" And)*
And         = Comparison ("&&" Comparison)*
Comparison  = Range (CompareSign Range | "in" Range | "is" Pattern)?
CompareSign = "==" | "!=" | "<=" | "<" | ">" <touching> "=" | ">"
Range       = Bits ((".." | "..<") Bits)?
Bits        = BitXor ("|" BitXor)*
BitXor      = BitAnd ("^" BitAnd)*
BitAnd      = Shift ("&" Shift)*
Shift       = Sum (("<<" | ">" <touching> ">") Sum)*
Sum         = Product (("+" | <joined> "-") Product)*
Product     = Unary (("*" | "/" | "%") Unary)*
Unary       = !NegativeMember ("-" | "!") Unary | Await | Postfix
NegativeMember = "-" number ("." | "?.")
Await       = ("await" | "spawn") (Await | Operand (!LastTries Suffix)*) LastTries?
LastTries   = (<same-line> "?")+ !Suffix
```

From loosest to tightest:

#table(
  columns: (auto, auto, 1fr),
  table.header[Production][Operators][Several in a row],
  nt("Expr"), [`x => e`, `forall`, `exists`], [take everything to their right],
  nt("Coalesce"), [`??`], [from the left],
  nt("Or"), [`||`], [from the left],
  nt("And"), [`&&`], [from the left],
  nt("Comparison"), [`== != < > <= >= in is`], [an error],
  nt("Range"), [`..` #h(0.5em) `..<`], [an error],
  nt("Bits"), [`|`], [from the left],
  nt("BitXor"), [`^`], [from the left],
  nt("BitAnd"), [`&`], [from the left],
  nt("Shift"), [`<<` #h(0.5em) `>>`], [from the left],
  nt("Sum"), [`+` #h(0.5em) `-`], [from the left],
  nt("Product"), [`*` #h(0.5em) `/` #h(0.5em) `%`], [from the left],
  nt("Unary"), [`-` #h(0.5em) `!` #h(0.5em) `await` #h(0.5em) `spawn`], [from the right],
  nt("Postfix"), [`.a` #h(0.5em) `?.a` #h(0.5em) `f(x)` #h(0.5em) `a[i]` #h(0.5em) `e?`], [from the left],
)

"From the left" means that `a - b - c` is `(a - b) - c`.

#error-rule("syntax.chained")[Two comparisons or two ranges follow each other without parentheses, as in `a < b < c` or `a == b == c`.]

Some readings that follow from the productions:

#table(
  columns: (1fr, 1fr, 1.2fr),
  table.header[Written][Read as][Because],
  [`-x.abs()`], [`-(x.abs())`], [postfix binds tighter than prefix],
  [`!x is .done`], [`(!x) is .done`], [prefix binds tighter than `is`],
  [`x is .a | .b && y`], [`(x is (.a | .b)) && y`], [`is` takes a whole pattern],
  [`a ?? b || c`], [`a ?? (b || c)`], [`??` is the loosest operator],
  [`a & b == c`], [`(a & b) == c`], [bits bind tighter than comparisons],
  [`a | b & c`], [`a | (b & c)`], [`&` binds tighter than `^`, and that tighter than `|`],
  [`await f()?`], [`(await f())?`], [see below],
)

By the same rule `-5.abs()` would be −5, which nobody expects. So a `-` directly before a number that has a member is an error, and parentheses say what is meant: `(-5).abs()` or `-(5.abs())`.
Between two values, `-` is not a sign, and `x - 5.abs()` is right.

#error-rule("syntax.negative")[A number with a `-` in front that isn't between two values is followed by `.` or `?.`.]

```mosaic-error
const a = -5.abs()
```

A postfix `?` at the very end of what `await` or `spawn` applies to belongs to the result, not to the call.
A `?` that is followed by another suffix stays inside, so `await a()?[0]` waits for `(a()?)[0]`. In `await a()?.b()` there is no postfix `?`, but the token `?.`.

=== Operands and suffixes <grammar-operands>

```grammar
Postfix     = Operand Suffix*
Operand     = WithChildren | If | Match | Render | Literal | String | RawText
            | Collection | Grouped | Implied | name
Suffix      = "." <same-line> "reaches" <same-line> "(" Pattern ")"
            | ("." | "?.") <same-line> (word | index)
            | CallTypes? <same-line> Args
            | <same-line> "[" Expr "]"
            | <same-line> "?"

WithChildren = !"self" (lower-name "." <same-line>)* upper-name CallTypes? (<same-line> Args)?
                 <same-line> <children> Block
CallTypes   = <after-name> "<" Type ("," Type)* ">"

Implied     = "." <same-line> word
Grouped     = "(" Expr (("," Expr)+ ","?)? ")"
Collection  = "[" ":" "]" | "[" Entry ("," Entry)* ","? "]"
            | "[" (Expr ("," Expr)* ","?)? "]"
Entry       = Expr ":" Expr
Literal     = number | char | color | "true" | "false" | "none"
String      = string
            | string-start (string-text | string-name | "${" Expr "}")* string-end
RawText     = "raw" <value-follows> String
Render      = "render" <same-line> &name Postfix With? At?
With        = <same-line> "with" "{" (WithEntry ("," WithEntry)* ","?)? "}"
WithEntry   = name (":" Expr)?
At          = <same-line> "at" "(" Expr "," Expr ","? ")"
```

`(e)` is `e`, and `(a, b)` is a tuple. There is no tuple with one part and none without parts.
`self` is an ordinary #nt("name") in the grammar, except at the start of #nt("WithChildren"). #Sec("declarations-lookup") gives it its meaning.

*Generic calls.* `f<A, B>(x)` has type arguments only if `<` touches the name before it, everything up to `>` is a list of types, and `(` follows on the same line, or for a component also `{`.
Otherwise `<` compares.

#example[The first line passes two comparisons. The second is a call of `b` with type arguments, which is most likely a mistake.
```mosaic
f(b < c, d > (e))
f(b<c, d>(e))
```
]

*Constructors.* Structs, enum cases and components are made with the same syntax as a function call. Which one it is follows from what the name means.

#error-rule("syntax.type_args")[Type arguments are followed by something other than `(` or `{`, as in `List<int>.empty`.]
#error-rule("syntax.lambda")[A lambda follows an operator without parentheses, as in `a ?? x => b`, or its parameters aren't names.]
#error-rule("syntax.ternary")[A `?` has something behind it on its line that can begin a value, and a `:` after that, as in `[b? -1: 2]`: this is how other languages choose between two values. It is the suffix, and no error, if a `-` with a space behind it follows, as in `[b? - 1: 2]`, or if the `?` touches the value in front of it and either `(` or `[` touches the `?` or a `.` follows.]
#error-rule("syntax.map")[A collection in `[ ]` has both plain values and `key: value` pairs, or a list, a set or a map stands in `{ }`.]
#error-rule("syntax.none")[A word that other languages use for `none` is used without being declared: `null`, `nil`, `undefined`.]

=== If and match <grammar-if>

```grammar
If          = "if" <head> Conditions Block ("else" (If | Block))?
Conditions  = Condition ("," Condition)*
Condition   = "let" Pattern "=" Expr | Expr
Match       = "match" <head> Expr "{" (";" | Arm ","?)* "}"
Arm         = "case" <same-line> Pattern (<same-line> "if" <head> Guard)?
                (Arrow | Block)
Guard       = Quantifier | Coalesce
```

`else` belongs to the nearest `if` before it that has none.
Arms need nothing between them, because `case` can't continue one. A `,` can follow each, and on one line `mosaic fmt` writes it between them: `match n { case 0 => 1, case _ => 2 }`.

A #nt("Guard") isn't a lambda. This decides `case n if done => "a"`: the guard is `done`, and `=>` begins the value of the arm. What `watch` watches is one too, so in `watch size => twice = size * 2` the value is `size`.

#error-rule("syntax.arm")[A match has something other than `case` arms, or an arm has neither `=>` nor a block.]

=== Words that need a value after them <grammar-prefix>

`raw`, `bind`, `expect`, `watch`, `when`, and `key` at the start of a statement are names wherever no value follows them.
The mark `<value-follows>` holds when the next token is on the same line and is one of these:

- a word that isn't a hard keyword, or one of `true` `false` `none` `if` `match` `async` `await` `spawn`;
- a number, a character, a color, the start of a string, or `!`;
- `.`, `(` or `[`, with white space between it and the word;
- `-`, with white space before it and none after it.

#example[Three names and three keywords.
```mosaic
Box(width: raw(2), height: raw - 1, pad: raw.size)
Box(width: raw (2px), height: raw -1px, pad: raw .size)
```
]

At the start of a statement, `expect(a)` is an #nt("Expect") too, with or without a space.

== Arguments <grammar-arguments>

```grammar
Args        = "(" (Arg ("," Arg)* ","?)? ")"
Arg         = (name ":")? (Bind | Raw | Lent | Block) | name ":" Expr | Handler | Use | ArgWhen
            | Expr
Bind        = "bind" <value-follows> Postfix
Raw         = "raw" <value-follows> !(string | string-start) Expr
Lent        = "&" &word Expr
Handler     = "on" <same-line> name
                (&("," | ")") | (<same-line> "(" (HandlerParam ("," HandlerParam)* ","?)? ")")?
                HandlerIf? (Arrow | Block))
HandlerIf   = <same-line> "if" <head> HandlerCond ("," HandlerCond)*
HandlerCond = "let" Pattern "=" Guard | Guard
HandlerParam = (name | "_") (":" Type)?
ArgWhen     = "when" <value-follows> <head> Expr StyleBlock
```

A name before `:` is always the label of an argument, also `on`, `use` and `when`.
A #nt("Block") as an argument is a view block (#sec("components-properties")).
The condition after a handler's `if` is written as after any `if` (#sec("input-keys")). As in the guard of an arm, `=>` never makes a lambda of what is before it.
Only the parameters of a handler for `drop` have types (#sec("input-carry")), and those of other events have none (#code-ref("syntax.handler")).
A #nt("Handler") that is only a name, as in `DayCell(day: day, on open)`, passes the event on (#sec("components-events")).
`raw` directly before a string is a #nt("RawText"), also in an argument: in `title: raw "Mosaic " + version` it belongs to the string alone. Before anything else, it belongs to the whole argument.

#error-rule("syntax.handler")[An event is handled in another way than `on name => …` or `on name { … }`, such as `on click: f` or `onClick: f`. Or a parameter of a handler for something else than `drop` has a type. `on_click: f` is an argument with a name, which a struct or a function can have. It is this error in a use of a component that has no such property.]
As a statement, a #nt("Raw") is the value of a branch, as in `pad: if a { raw 1px } else { space.sm }`. #sec("style-literals") says what it means there.

#error-rule("syntax.mode")[`raw`, but not directly before a string, or `bind` stands inside a value, as in `pad: 1px + raw 2px`, or `raw` is in front of a statement that isn't the value of an argument or of `set`, nor that of a branch of one. It goes directly after the name of the argument or the `=` of `set`, or, if that value is an `if` or `match`, in front of the value of a branch.]
#error-rule("syntax.missing_comma")[Two arguments, parameters or elements have no comma between them.]

== Patterns <grammar-patterns>

```grammar
Pattern     = Alternative ("|" Alternative)*
Alternative = PatternValue ((".." | "..<") PatternValue)? | "_" | TuplePattern
            | CasePattern
PatternValue = "-"? number | string | char | color | "true" | "false" | "none"
TuplePattern = "(" Pattern ("," Pattern)* ","? ")"
CasePattern = ("." <same-line> word | name ("." <same-line> word)*)
                (<same-line> "(" (Pattern ("," Pattern)* ","?)? ")")?
```

`(p)` is the pattern `p`. A single #nt("name") without parentheses is a #nt("CasePattern") too; #sec("expressions-patterns") says when it is a new name and when it is a case.
A string in a pattern has no interpolation.
The parts of a payload are matched by position and have no labels.

#error-rule("syntax.pattern")[A pattern is needed, and what is there isn't one: a label in a payload, a string with interpolation, a call, or an operator.]

== Other errors <grammar-errors>

Where a file doesn't match the grammar and no other rule in this chapter applies, the error is one of these.

#error-rule("syntax.expected")[Something specific is missing, such as a name, a `{` or a value.]
#error-rule("syntax.unexpected")[A token has no place where it stands.]
#error-rule("syntax.unclosed")[The file, or the bracket around it, ends before a `(`, `[` or `{` is closed.]

#choice[A file with several mistakes gives at least one error. How many more are found, their messages, and which of the codes in this chapter is given where more than one fits, may differ. In place of `syntax.expected`, `syntax.unexpected` and `syntax.unclosed`, an implementation may give the code of a rule that is about something similar, such as `syntax.number` for `.5`. That the file is an error may not differ.]

== Limits <grammar-limits>

The #term[nesting depth] of a place is the number of these around it: brackets of every kind, operators, calls, members, indexes, lambdas, quantifiers, statements, arms of a `match`, `if`s in an `else`, and `?` and `->` in types.
An operator, a call, a member or an index in front of the place in the same expression counts as one around it. So `a + b + c` has a depth of 2 at `c`, and `a.b(c)` one of 3.

#limit("Nesting of expressions, blocks, types and patterns", "250")[An implementation accepts every file with a nesting depth of at most 250. It may reject any other.]
#error-rule("syntax.too_deep")[Something is nested more than 250 levels deep, and the implementation has no room for it.]
