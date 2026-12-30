; Later patterns win over earlier ones.
;
; The highlights of the other editors are made from this file: see scripts/port-queries.mjs.

; Names

(identifier) @variable

(type_identifier) @type

; Only built-in types are written in lower case.
((type_identifier) @type.builtin
  (#match? @type.builtin "^[a-z]"))

(self) @variable.builtin

(wildcard) @character.special

(member_expression
  property: (identifier) @variable.member)

(member_expression
  property: (type_identifier) @type)

(implied_member
  name: (_) @constant)

(case_pattern
  name: (_) @constant)

(case_pattern
  .
  name: (type_identifier) @constructor)

; A name alone is a case if there is one with that name, which is what it nearly always is for.
(match_arm
  pattern: (identifier) @constant)

(or_pattern
  (identifier) @constant)

(enum_case
  name: (_) @constant)

(payload_part
  name: (identifier) @variable.member)

; Calls

(call_expression
  function: (identifier) @function.call)

(call_expression
  function: (member_expression
    property: (identifier) @function.method.call))

(call_expression
  function: (type_identifier) @constructor)

(call_expression
  function: (member_expression
    property: (type_identifier) @constructor))

(render_expression
  view: (type_identifier) @constructor)

(named_argument
  name: (_) @property)

(event_handler
  event: (identifier) @function)

(use_clause
  name: (type_identifier) @constructor)

(use_clause
  name: (scoped_identifier
    name: (type_identifier) @constructor))

; Declarations

(import_declaration
  path: (identifier) @module)

(scoped_identifier
  scope: (identifier) @module)

(scoped_type
  scope: (identifier) @module)

(import_name
  name: (identifier) @variable)

(function_declaration
  name: (_) @function)

(kernel_declaration
  name: (identifier) @function)

(parameter
  name: (_) @variable.parameter)

(lambda_parameter
  name: (identifier) @variable.parameter)

(named_type
  name: (identifier) @variable.parameter)

(lambda
  parameter: (identifier) @variable.parameter)

(handler_parameters
  (identifier) @variable.parameter)

(const_declaration
  name: (_) @constant)

(field_declaration
  name: (_) @variable.member)

(property_declaration
  name: (identifier) @property)

(computed_declaration
  name: (identifier) @property)

(state_declaration
  name: (identifier) @property)

(context_declaration
  name: (identifier) @property)

(event_declaration
  name: (identifier) @function)

(set_rule
  name: (identifier) @property)

(token_group
  name: (identifier) @property)

(token_declaration
  name: (identifier) @property)

(app_setting
  name: (identifier) @property)

(with_entry
  name: (identifier) @property)

(gesture_state
  name: (identifier) @label)

(go_statement
  state: (identifier) @label)

(platform_impl
  platform: (identifier) @module)

(app_targets
  (identifier) @module)

(extern_declaration
  language: (identifier) @module)

(extern_option
  name: (identifier) @property)

(kernel_impl
  target: (identifier) @module)

; Literals

[
  (integer)
  (float)
] @number

(unit) @type

(boolean) @boolean

(none) @constant.builtin

(color) @string.special

(string) @string

(multiline_string) @string

(character) @character

(escape_sequence) @string.escape

(interpolation) @embedded

(interpolation
  [
    "$"
    "${"
    "}"
  ] @punctuation.special)

; Keywords

[
  "component"
  "context"
  "draw"
  "enum"
  "extend"
  "gesture"
  "layout"
  "platform"
  "service"
  "struct"
  "template"
  "theme"
  "trait"
  "type"
] @keyword.type

[
  "app"
  "extern"
  "explore"
  "test"
] @keyword

[
  "func"
  "kernel"
] @keyword.function

[
  "computed"
  "const"
  "consume"
  "event"
  "let"
  "mount"
  "page"
  "property"
  "semantics"
  "state"
  "var"
  "watch"
] @keyword

[
  "across"
  "as"
  "assert"
  "at"
  "budget"
  "cancel"
  "close"
  "count"
  "defer"
  "exists"
  "expect"
  "forall"
  "free"
  "given"
  "go"
  "impl"
  "judge"
  "keep"
  "key"
  "needs"
  "on"
  "out"
  "provide"
  "reference"
  "render"
  "route"
  "set"
  "spec"
  "targets"
  "use"
  "vary"
  "verify"
  "where"
  "window"
  "with"
] @keyword

[
  "bind"
  "private"
  "raw"
] @keyword.modifier

(modifiers) @keyword.modifier

[
  "async"
  "await"
  "spawn"
] @keyword.coroutine

[
  "in"
  "is"
] @keyword.operator

[
  "case"
  "else"
  "if"
  "match"
  "when"
] @keyword.conditional

[
  "for"
  "while"
  (break_statement)
  (continue_statement)
] @keyword.repeat

"return" @keyword.return

"import" @keyword.import

; Punctuation

[
  "!"
  "!="
  "%"
  "%="
  "&="
  "|="
  "^="
  "<<="
  ">>="
  "&"
  "&&"
  "*"
  "*="
  "+"
  "+="
  "-"
  "-="
  "->"
  ".."
  "..<"
  "/"
  "/="
  "<<"
  "<="
  "="
  "=="
  "=>"
  ">="
  ">>"
  "??"
  "^"
  "|"
  "||"
] @operator

(try_expression
  "?" @operator)

(optional_type
  "?" @operator)

(event_declaration
  "?" @operator)

(binary_expression
  operator: [
    "<"
    ">"
  ] @operator)

[
  "("
  ")"
  "["
  "]"
  "{"
  "}"
] @punctuation.bracket

(type_arguments
  [
    "<"
    ">"
  ] @punctuation.bracket)

(type_parameters
  [
    "<"
    ">"
  ] @punctuation.bracket)

[
  ","
  "."
  ":"
  ";"
  "?."
] @punctuation.delimiter

(implied_member
  "." @constant)

(case_pattern
  .
  "." @constant)

(interpolation
  "}" @punctuation.special)

; Comments

[
  (line_comment)
  (block_comment)
] @comment

[
  (doc_comment)
  (module_doc_comment)
] @comment.documentation

; Annotations

(annotation
  ["@" "allow"] @attribute)

(warning_name) @constant
