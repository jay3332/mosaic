; Scopes

[
  (source_file)
  (block)
  (component_body)
  (component_declaration)
  (declaration_body)
  (draw_declaration)
  (enum_declaration)
  (event_handler)
  (extend_declaration)
  (for_statement)
  (function_declaration)
  (gesture_declaration)
  (if_expression)
  (kernel_declaration)
  (lambda)
  (layout_declaration)
  (match_arm)
  (quantifier)
  (struct_declaration)
  (template_declaration)
  (trait_declaration)
  (type_declaration)
  (while_statement)
] @local.scope

; The name of an event is known around it, its parameters are not.
(event_declaration
  (parameters) @local.scope)

; Definitions

(import_declaration
  path: (identifier) @local.definition .)

(import_name
  name: (_) @local.definition .)

(import_name
  alias: (_) @local.definition)

[
  (component_declaration
    name: (_) @local.definition)
  (computed_declaration
    name: (_) @local.definition)
  (const_declaration
    name: (_) @local.definition)
  (consume_declaration
    (identifier) @local.definition)
  (context_declaration
    name: (_) @local.definition)
  (draw_declaration
    name: (_) @local.definition)
  (enum_declaration
    name: (_) @local.definition)
  (event_declaration
    name: (_) @local.definition)
  (field_declaration
    name: (_) @local.definition)
  (function_declaration
    name: (_) @local.definition)
  (gesture_declaration
    name: (_) @local.definition)
  (kernel_declaration
    name: (_) @local.definition)
  (layout_declaration
    name: (_) @local.definition)
  (platform_declaration
    name: (_) @local.definition)
  (property_declaration
    name: (_) @local.definition)
  (service_declaration
    name: (_) @local.definition)
  (state_declaration
    name: (_) @local.definition)
  (struct_declaration
    name: (_) @local.definition)
  (template_declaration
    name: (_) @local.definition)
  (theme_declaration
    name: (_) @local.definition)
  (trait_declaration
    name: (_) @local.definition)
  (type_declaration
    name: (_) @local.definition)
  (type_parameter
    name: (_) @local.definition)
]

; Parameters

[
  (handler_parameters
    (identifier) @local.definition)
  (lambda
    parameter: (identifier) @local.definition)
  (lambda_parameter
    name: (identifier) @local.definition)
  (parameter
    name: (_) @local.definition)
]

; Names in patterns

[
  (for_statement
    pattern: (identifier) @local.definition)
  (let_condition
    pattern: (identifier) @local.definition)
  (let_statement
    pattern: (identifier) @local.definition)
  (match_arm
    pattern: (identifier) @local.definition)
  (pattern_arguments
    (identifier) @local.definition)
  (quantifier
    name: (identifier) @local.definition)
  (tuple_pattern
    (identifier) @local.definition)
]

; References

[
  (identifier)
  (type_identifier)
] @local.reference
