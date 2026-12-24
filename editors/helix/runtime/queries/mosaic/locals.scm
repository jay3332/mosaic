; Parameters keep their color where they are used.

[
  (block)
  (component_declaration)
  (event_declaration)
  (event_handler)
  (function_declaration)
  (kernel_declaration)
  (lambda)
  (layout_declaration)
  (template_declaration)
] @local.scope

(parameter
  name: (identifier) @local.definition.variable.parameter)

(lambda
  parameter: (identifier) @local.definition.variable.parameter)

(lambda_parameter
  name: (identifier) @local.definition.variable.parameter)

(handler_parameters
  (identifier) @local.definition.variable.parameter)

(identifier) @local.reference
