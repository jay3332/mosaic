; For Neovim. Helix and Zed have their own dialects: see ../helix and ../zed.

[
  (app_declaration)
  (arguments)
  (block)
  (component_body)
  (declaration_body)
  (enum_body)
  (explore_declaration)
  (extern_declaration)
  (gesture_state)
  (handler_parameters)
  (import_list)
  (kernel_declaration)
  (lambda_parameters)
  (list)
  (map)
  (match_body)
  (needs_clause)
  (parameters)
  (parenthesized_expression)
  (pattern_arguments)
  (payload)
  (quantifier)
  (spec_block)
  (struct_body)
  (style_block)
  (theme_body)
  (tuple)
  (tuple_pattern)
  (tuple_type)
  (type_arguments)
  (type_parameters)
  (with_clause)
] @indent.begin

; `.name()` and operators at the start of a line that continues the one above.
[
  (binary_expression)
  (member_expression)
] @indent.begin

[
  ")"
  "]"
  "}"
] @indent.branch @indent.end

(multiline_string) @indent.auto

[
  (block_comment)
  (doc_comment)
  (line_comment)
  (module_doc_comment)
] @indent.ignore
