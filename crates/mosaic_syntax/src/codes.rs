//! Every code of the diagnostics made here, for `mosaic explain` and the documentation.

/// Codes with what they mean and how the right form looks, sorted.
pub const CODES: &[(&str, &str)] = &[
    (
        "annotation.place",
        "An annotation such as `@allow(code, \"why\")` stands in front of a declaration, a member, a statement or a view, and not of an import.",
    ),
    (
        "naming.case",
        "Types, traits, components, themes, templates, layouts, drawings, gestures, platform views, apps, windows and services that are made with a call are named in UpperCamelCase, everything else in snake_case.",
    ),
    (
        "operator.shape",
        "A function with a sign as its name belongs to a type. What stands before the sign is `self`, and what stands behind it is the only parameter: `func +(other: Money) -> Money`.",
    ),
    (
        "operator.sign",
        "A type can define `+`, `-`, `*`, `/`, `%`, `&`, `|`, `^` and `!`. `+=` follows from `+`, `==` compares the parts, and `<` comes from `Comparable`.",
    ),
    (
        "syntax.argument",
        "Arguments and handlers stand between the parentheses of a view, `Row(gap: 8px, on click => f()) { … }`, as `name: value`.",
    ),
    (
        "syntax.arm",
        "Each arm of a `match` is written `case p => value` or `case p { … }`, and the one for everything else starts with `case _`.",
    ),
    (
        "syntax.assignment",
        "`=` assigns and is a statement of its own; conditions compare with `==`.",
    ),
    (
        "syntax.attribute",
        "The only annotation is `@allow(code, \"why\")`, without spaces before its name and its `(`. Members of a component start with their own words, not with `@State`.",
    ),
    (
        "syntax.bare_block",
        "A `{ … }` belongs to something in front of it, such as `if` or a component.",
    ),
    (
        "syntax.binding",
        "A `let` or `var` gets its value at once: `let name = value`.",
    ),
    (
        "syntax.block_value",
        "A block is not a value. `if` and `match` are, and `run(() => { … })` runs several statements for one.",
    ),
    (
        "syntax.brace_line",
        "The `{` of the children of a component stands on the same line as the component.",
    ),
    (
        "syntax.case",
        "An enum lists its cases as `case name` or `case name(T)`, one after each `case`.",
    ),
    (
        "syntax.chained",
        "Comparisons and ranges don't chain; `a < b < c` is written `a < b && b < c`.",
    ),
    (
        "syntax.character",
        "The character has no meaning in Mosaic outside of strings and comments, or makes the program look like another \
         one.",
    ),
    (
        "syntax.children",
        "Only names in UpperCamelCase take children in braces.",
    ),
    (
        "syntax.colon_block",
        "A body goes between `{` and `}`. Indentation and `:` don't start one.",
    ),
    (
        "syntax.colon_equals",
        "Tokens, styles and settings are given with `=`: `accent = #336699`, `set color = text`, `title = \"Notes\"`.",
    ),
    (
        "syntax.color",
        "Colors have 6 or 8 digits, `#rrggbb` or `#rrggbbaa`.",
    ),
    ("syntax.comment", "Comments are `// …` and `/* … */`."),
    (
        "syntax.component",
        "A view is `component Name { … }` with its `property`s, `state` and one root view between the braces. Nothing is returned.",
    ),
    (
        "syntax.comprehension",
        "Lists are made from others with `xs.map(x => …)` and `xs.filter(x => …)`.",
    ),
    (
        "syntax.conformance",
        "A trait is implemented apart from the type, `extend Track: Describable { … }`, one trait each.",
    ),
    (
        "syntax.declaration",
        "Values are declared with `let` or `var` in functions, and with `property`, `state` or `computed` in components, one name each.",
    ),
    ("syntax.duplicate", "This may be given only once."),
    ("syntax.encoding", "A source file is text in UTF-8."),
    (
        "syntax.escape",
        "Escapes are `\\n \\r \\t \\\\ \\\" \\' \\0 \\$ \\u{…}`. In `#\"…\"#` nothing is special.",
    ),
    (
        "syntax.event",
        "An event is declared as `event name(value: T)`, always with parentheses.",
    ),
    (
        "syntax.event_result",
        "An event has no result. Whoever listens answers with a property.",
    ),
    (
        "syntax.expected",
        "Something is missing here, or something else stands in its place.",
    ),
    (
        "syntax.extern",
        "Foreign code is declared in `extern c \"header.h\" link \"name\" { … }` with signatures only.",
    ),
    ("syntax.file_size", "A source file may have up to 4 GB."),
    (
        "syntax.for",
        "A loop is written `for x in xs { … }`, and counts with `for i in 0..<n { … }`.",
    ),
    (
        "syntax.for_colon",
        "What a template or service is for follows `for`: `template Primary for Button`, `service Fake for payments`.",
    ),
    (
        "syntax.handler",
        "Handlers are written `on click => statement` or `on change(value) { … }`.",
    ),
    (
        "syntax.import",
        "Imports are written `import folder.file.{Name, Other as Alias}` or `import module`.",
    ),
    (
        "syntax.interpolation",
        "Strings interpolate `$name` and `${expression}`.",
    ),
    (
        "syntax.jsx",
        "Views are written `Name(argument: value) { … }`, not as tags.",
    ),
    (
        "syntax.keyword",
        "The keyword of another language; the message names the one of Mosaic.",
    ),
    (
        "syntax.lambda",
        "A function without a name is written `x => e`, `(a, b) => e` or `x => { … }`.",
    ),
    (
        "syntax.local_function",
        "Functions are declared at the top level or in a type, component or service; inside a function, `let f = x => …` names one.",
    ),
    (
        "syntax.map",
        "Maps are written `[key: value]`, and structs are made with `Name(field: value)`.",
    ),
    (
        "syntax.markdown",
        "A `.mos` file holds only code, without the fence around a block of Markdown.",
    ),
    (
        "syntax.misplaced",
        "This is correct somewhere else; the message says where it belongs.",
    ),
    (
        "syntax.missing_body",
        "A function has a body, `= expression` or `{ … }`, unless it is `intrinsic`, foreign or asked for by a trait or service.",
    ),
    (
        "syntax.missing_comma",
        "What is between parentheses or brackets is separated by commas, also over several lines.",
    ),
    (
        "syntax.missing_type",
        "Properties, parameters, fields and contexts are always written with their type: `name: T`.",
    ),
    (
        "syntax.missing_value",
        "This declaration needs a value: `name = …`.",
    ),
    (
        "syntax.mode",
        "`raw` and `bind` stand in front of a whole value: `value: bind query`, `pad: raw 7px`.",
    ),
    (
        "syntax.modifier",
        "This modifier has no meaning here, or not twice.",
    ),
    (
        "syntax.module_doc",
        "`//!` describes the file and stands before everything else in it.",
    ),
    (
        "syntax.negative",
        "`-5.abs()` could mean `(-5).abs()` or `-(5.abs())`, so one of them is written.",
    ),
    (
        "syntax.none",
        "A missing value is `none`. An optional holds its value directly, without `Some`.",
    ),
    (
        "syntax.number",
        "Numbers are written like `1_000`, `0xff`, `0b10`, `1.5` and `2e3`, and must fit their type.",
    ),
    (
        "syntax.operator",
        "The operator of another language; the message names the one of Mosaic.",
    ),
    (
        "syntax.parameter",
        "Parameters are written `name: T` or `name: T = default`, and arguments `name: value`.",
    ),
    ("syntax.parens", "Conditions need no parentheses."),
    (
        "syntax.pattern",
        "Patterns are literals, ranges, `_`, `none`, names, `.case(a, b)`, `(a, b)` and `a | b`.",
    ),
    (
        "syntax.payload",
        "What a case holds stands in parentheses: `case failed(error: E)`.",
    ),
    (
        "syntax.quotes",
        "Strings stand in `\"`, over several lines in `\"\"\"`, without a prefix. `'` is for a single character.",
    ),
    (
        "syntax.range",
        "Ranges are written `0..<n`, without the end, and `1..n`, with it.",
    ),
    (
        "syntax.reference",
        "There are no pointers or references; values are passed as they are. `&` only lends a variable to a `mutating` parameter.",
    ),
    (
        "syntax.reserved",
        "The word has a meaning in Mosaic and can't be used as this name.",
    ),
    (
        "syntax.same_line",
        "Statements are separated by a new line or `;`.",
    ),
    (
        "syntax.separator",
        "Commas separate the parts of a list, such as arguments, fields and cases, and `;` or new lines separate statements.",
    ),
    (
        "syntax.set",
        "Styles set a property with `set name = value`.",
    ),
    (
        "syntax.spread",
        "There is no `...`. Lists are joined with `a.concat(b)`, and `a.with(name: value)` changes parts of a struct.",
    ),
    (
        "syntax.struct",
        "A type with fields is `struct Name { field: T }`.",
    ),
    (
        "syntax.ternary",
        "A choice between two values is written `if c { a } else { b }`.",
    ),
    (
        "syntax.too_deep",
        "Code may be nested up to 250 levels deep.",
    ),
    (
        "syntax.try",
        "There are no exceptions. Functions that can fail return a `Result`, and postfix `?` passes the error on.",
    ),
    (
        "syntax.type",
        "Types are written `int`, `List<T>`, `Map<K, V>`, `T?`, `(A, B)` and `(A) -> R`.",
    ),
    (
        "syntax.type_args",
        "The arguments of a type stand in `<…>`.",
    ),
    ("syntax.unclosed", "The bracket has no partner."),
    (
        "syntax.unclosed_comment",
        "A `/*` needs a `*/`, also when it is inside another comment.",
    ),
    (
        "syntax.unclosed_string",
        "A string in `\"` ends on its line; `\"\"\"` holds several lines.",
    ),
    ("syntax.unexpected", "This doesn't belong here."),
    (
        "syntax.unit",
        "The units are `px fr deg ms s min h % x b kb mb gb`, right after the number.",
    ),
    (
        "syntax.unwrap",
        "There is no `!` after a value; `if let`, `??` and `?` deal with `none`.",
    ),
    (
        "syntax.visibility",
        "Items are private to their file unless they have `export`, and members are as visible as their type unless they have `private`.",
    ),
    (
        "syntax.watch",
        "Several values are watched together as `watch (a, b) { … }`.",
    ),
];

/// What `code` means.
pub fn explain(code: &str) -> Option<&'static str> {
    let at = CODES.binary_search_by_key(&code, |(c, _)| c).ok()?;
    Some(CODES[at].1)
}
