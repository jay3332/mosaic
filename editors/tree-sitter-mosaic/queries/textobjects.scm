; Functions

(function_declaration) @function.outer

(function_declaration
  body: (_) @function.inner)

(kernel_declaration) @function.outer

(lambda) @function.outer

(lambda
  body: (_) @function.inner)

(event_handler) @function.outer

(event_handler
  body: (_) @function.inner)

(test_declaration) @function.outer

(test_declaration
  body: (_) @function.inner)

; Components, types and everything else with a body

[
  (app_declaration)
  (component_declaration)
  (draw_declaration)
  (enum_declaration)
  (extend_declaration)
  (gesture_declaration)
  (layout_declaration)
  (platform_declaration)
  (service_declaration)
  (struct_declaration)
  (template_declaration)
  (theme_declaration)
  (trait_declaration)
] @class.outer

(_
  body: [
    (component_body)
    (declaration_body)
    (enum_body)
    (struct_body)
    (style_block)
    (theme_body)
  ] @class.inner)

; Calls

(call_expression) @call.outer

(call_expression
  children: (block) @call.inner)

(call_expression
  arguments: (arguments
    .
    "("
    _+ @call.inner
    ")"))

; Arguments and parameters

(arguments
  "," @parameter.outer
  .
  (_) @parameter.inner @parameter.outer)

(arguments
  .
  (_) @parameter.inner @parameter.outer
  .
  ","? @parameter.outer)

(parameters
  "," @parameter.outer
  .
  (parameter) @parameter.inner @parameter.outer)

(parameters
  .
  (parameter) @parameter.inner @parameter.outer
  .
  ","? @parameter.outer)

; Control flow

(if_expression) @conditional.outer

(if_expression
  consequence: (block) @conditional.inner)

(match_expression) @conditional.outer

(match_expression
  body: (match_body) @conditional.inner)

[
  (for_statement)
  (while_statement)
] @loop.outer

(for_statement
  body: (block) @loop.inner)

(while_statement
  body: (block) @loop.inner)

; Statements, assignments, numbers and comments

(block) @block.outer

(block
  "{"
  .
  _+ @block.inner
  .
  "}")

(_
  value: (_) @assignment.rhs) @assignment.outer

(assignment
  target: (_) @assignment.lhs)

(return_statement) @return.outer

(return_statement
  value: (_) @return.inner)

[
  (integer)
  (float)
  (quantity)
] @number.inner

[
  (block_comment)
  (line_comment)
] @comment.outer

(doc_comment)+ @comment.outer
