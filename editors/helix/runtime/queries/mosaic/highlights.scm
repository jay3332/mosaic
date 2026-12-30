; Made from tree-sitter-mosaic/queries/highlights.scm by scripts/port-queries.mjs.

; Names

(identifier) @variable

(type_identifier) @type

; Only built-in types are written in lower case.
((type_identifier) @type.builtin
  (#match? @type.builtin "^[a-z]"))

(self) @variable.builtin

(wildcard) @comment.unused

(member_expression
  property: (identifier) @variable.other.member)

(member_expression
  property: (type_identifier) @type)

(implied_member
  name: (_) @type.enum.variant)

(case_pattern
  name: (_) @type.enum.variant)

(case_pattern
  .
  name: (type_identifier) @constructor)

; A name alone is a case if there is one with that name, which is what it nearly always is for.
(match_arm
  pattern: (identifier) @type.enum.variant)

(or_pattern
  (identifier) @type.enum.variant)

(enum_case
  name: (_) @type.enum.variant)

(payload_part
  name: (identifier) @variable.other.member)

; Calls

(call_expression
  function: (identifier) @function)

(call_expression
  function: (member_expression
    property: (identifier) @function.method))

(call_expression
  function: (type_identifier) @constructor)

(call_expression
  function: (member_expression
    property: (type_identifier) @constructor))

(render_expression
  view: (type_identifier) @constructor)

(named_argument
  name: (_) @variable.other.member)

(event_handler
  event: (identifier) @function)

(use_clause
  name: (type_identifier) @constructor)

(use_clause
  name: (scoped_identifier
    name: (type_identifier) @constructor))

; Declarations

(import_declaration
  path: (identifier) @namespace)

(scoped_identifier
  scope: (identifier) @namespace)

(scoped_type
  scope: (identifier) @namespace)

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
  name: (_) @variable.other.member)

(property_declaration
  name: (identifier) @variable.other.member)

(computed_declaration
  name: (identifier) @variable.other.member)

(state_declaration
  name: (identifier) @variable.other.member)

(context_declaration
  name: (identifier) @variable.other.member)

(event_declaration
  name: (identifier) @function)

(set_rule
  name: (identifier) @variable.other.member)

(token_group
  name: (identifier) @variable.other.member)

(token_declaration
  name: (identifier) @variable.other.member)

(app_setting
  name: (identifier) @variable.other.member)

(with_entry
  name: (identifier) @variable.other.member)

(gesture_state
  name: (identifier) @label)

(go_statement
  state: (identifier) @label)

(platform_impl
  platform: (identifier) @namespace)

(app_targets
  (identifier) @namespace)

(extern_declaration
  language: (identifier) @namespace)

(extern_option
  name: (identifier) @variable.other.member)

(kernel_impl
  target: (identifier) @namespace)

; Literals

[
  (integer)
  (float)
] @constant.numeric

(unit) @type

(boolean) @constant.builtin.boolean

(none) @constant.builtin

(color) @string.special

(string) @string

(multiline_string) @string

(character) @constant.character

(escape_sequence) @constant.character.escape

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
] @keyword.storage.type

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
] @keyword.storage.modifier

(modifiers) @keyword.storage.modifier

[
  "async"
  "await"
  "spawn"
] @keyword.control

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
] @keyword.control.conditional

[
  "for"
  "while"
  (break_statement)
  (continue_statement)
] @keyword.control.repeat

"return" @keyword.control.return

"import" @keyword.control.import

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
  "." @type.enum.variant)

(case_pattern
  .
  "." @type.enum.variant)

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
] @comment.line.documentation

; Annotations

(annotation
  ["@" "allow"] @attribute)

(warning_name) @constant
