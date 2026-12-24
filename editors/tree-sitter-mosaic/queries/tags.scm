; Documentation

(
  (doc_comment
    (doc_content) @doc)*
  .
  (component_declaration
    name: (_) @name) @definition.class
  (#strip! @doc "^[ \t]?")
  (#select-adjacent! @doc @definition.class))

(
  (doc_comment
    (doc_content) @doc)*
  .
  (function_declaration
    name: (_) @name) @definition.function
  (#strip! @doc "^[ \t]?")
  (#select-adjacent! @doc @definition.function))

(struct_declaration
  name: (_) @name) @definition.class

(enum_declaration
  name: (_) @name) @definition.class

(enum_case
  name: (_) @name) @definition.constant

(trait_declaration
  name: (_) @name) @definition.interface

(type_declaration
  name: (_) @name) @definition.type

(template_declaration
  name: (_) @name) @definition.class

(theme_declaration
  name: (_) @name) @definition.class

(service_declaration
  name: (_) @name) @definition.class

(layout_declaration
  name: (_) @name) @definition.class

(draw_declaration
  name: (_) @name) @definition.class

(gesture_declaration
  name: (_) @name) @definition.class

(platform_declaration
  name: (_) @name) @definition.class

(app_declaration
  name: (_) @name) @definition.module

(kernel_declaration
  name: (_) @name) @definition.function

(const_declaration
  name: (_) @name) @definition.constant

(context_declaration
  name: (_) @name) @definition.constant

(event_declaration
  name: (_) @name) @definition.method

; References

(call_expression
  function: (identifier) @name) @reference.call

(call_expression
  function: (type_identifier) @name) @reference.class

(call_expression
  function: (member_expression
    property: (_) @name)) @reference.call

(use_clause
  name: (type_identifier) @name) @reference.class

(extend_declaration
  trait: (type_identifier) @name) @reference.implementation

(service_declaration
  service: (_) @name) @reference.implementation
