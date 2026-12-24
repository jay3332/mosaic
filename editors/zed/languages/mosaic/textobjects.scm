(function_declaration) @function.around

(function_declaration
  body: (block
    "{"
    _* @function.inside
    "}"))

(kernel_declaration) @function.around

(event_handler) @function.around

(event_handler
  body: (block
    "{"
    _* @function.inside
    "}"))

(test_declaration) @function.around

(test_declaration
  body: (block
    "{"
    _* @function.inside
    "}"))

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
] @class.around

(_
  body: [
    (component_body)
    (declaration_body)
    (enum_body)
    (struct_body)
    (style_block)
    (theme_body)
  ] @class.inside)

(line_comment)+ @comment.around

(doc_comment)+ @comment.around

(block_comment) @comment.around
