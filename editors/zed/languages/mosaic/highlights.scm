; Made from tree-sitter-mosaic/queries/highlights.scm by scripts/port-queries.mjs.

; Names

(identifier) @variable

(type_identifier) @type

; Only built-in types are written in lower case.
((type_identifier) @type.builtin
  (#match? @type.builtin "^[a-z]"))

(self) @variable.special

(wildcard) @variable.special

(member_expression
  property: (identifier) @property)

(member_expression
  property: (type_identifier) @type)

(implied_member
  name: (_) @constant @variant)

(case_pattern
  name: (_) @constant @variant)

(case_pattern
  .
  name: (type_identifier) @constructor)

; A name alone is a case if there is one with that name, which is what it nearly always is for.
(match_arm
  pattern: (identifier) @constant @variant)

(or_pattern
  (identifier) @constant @variant)

(enum_case
  name: (_) @constant @variant)

(payload_part
  name: (identifier) @property)

; Calls

(call_expression
  function: (identifier) @function)

(call_expression
  function: (member_expression
    property: (identifier) @function))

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
  path: (identifier) @variable)

(scoped_identifier
  scope: (identifier) @variable)

(scoped_type
  scope: (identifier) @variable)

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
  name: (_) @property)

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
  platform: (identifier) @variable)

(app_targets
  (identifier) @variable)

(extern_declaration
  language: (identifier) @variable)

(extern_option
  name: (identifier) @property)

(kernel_impl
  target: (identifier) @variable)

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

(character) @string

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
] @keyword

[
  "app"
  "extern"
  "explore"
  "test"
] @keyword

[
  "func"
  "kernel"
] @keyword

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
] @keyword

(modifiers) @keyword

[
  "async"
  "await"
  "spawn"
] @keyword

[
  "in"
  "is"
] @keyword

[
  "case"
  "else"
  "if"
  "match"
  "when"
] @keyword

[
  "for"
  "while"
  (break_statement)
  (continue_statement)
] @keyword

"return" @keyword

"import" @keyword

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
  "." @constant @variant)

(case_pattern
  .
  "." @constant @variant)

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
] @comment.doc

; Annotations

(annotation
  ["@" "allow"] @attribute)

(warning_name) @constant
