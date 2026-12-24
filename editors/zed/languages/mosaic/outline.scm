; What the outline and the search for symbols show.

[
  (doc_comment)
  (module_doc_comment)
] @annotation

(component_declaration
  (modifiers)? @context
  "component" @context
  name: (_) @name) @item

(struct_declaration
  (modifiers)? @context
  "struct" @context
  name: (_) @name) @item

(enum_declaration
  (modifiers)? @context
  "enum" @context
  name: (_) @name) @item

(trait_declaration
  (modifiers)? @context
  "trait" @context
  name: (_) @name) @item

(type_declaration
  (modifiers)? @context
  "type" @context
  name: (_) @name) @item

(template_declaration
  (modifiers)? @context
  "template" @context
  name: (_) @name) @item

(theme_declaration
  (modifiers)? @context
  "theme" @context
  name: (_) @name) @item

(service_declaration
  (modifiers)? @context
  "service" @context
  name: (_) @name) @item

(layout_declaration
  (modifiers)? @context
  "layout" @context
  name: (_) @name) @item

(draw_declaration
  (modifiers)? @context
  "draw" @context
  name: (_) @name) @item

(gesture_declaration
  (modifiers)? @context
  "gesture" @context
  name: (_) @name) @item

(platform_declaration
  (modifiers)? @context
  "platform" @context
  name: (_) @name) @item

(kernel_declaration
  (modifiers)? @context
  "kernel" @context
  name: (_) @name) @item

(app_declaration
  (modifiers)? @context
  "app" @context
  name: (_) @name) @item

(const_declaration
  (modifiers)? @context
  "const" @context
  name: (_) @name) @item

(context_declaration
  (modifiers)? @context
  "context" @context
  name: (_) @name) @item

(function_declaration
  (modifiers)? @context
  "func" @context
  name: (_) @name
  parameters: (parameters
    "(" @context
    ")" @context)) @item

(extend_declaration
  "extend" @context
  type: (_) @name) @item

(enum_case
  "case" @context
  name: (_) @name) @item

(property_declaration
  "property" @context
  name: (_) @name) @item

(event_declaration
  "event" @context
  name: (_) @name) @item

(state_declaration
  "state" @context
  name: (_) @name) @item

(computed_declaration
  "computed" @context
  name: (_) @name) @item

(test_declaration
  "test" @context
  name: (_) @name) @item
