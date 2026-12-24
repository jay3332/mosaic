(function_declaration
  body: (_) @function.inside) @function.around

(kernel_declaration) @function.around

(lambda
  body: (_) @function.inside) @function.around

(event_handler
  body: (_) @function.inside) @function.around

(test_declaration
  body: (_) @test.inside) @test.around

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

(arguments
  ((_) @parameter.inside
    .
    ","? @parameter.around) @parameter.around)

(parameters
  ((parameter) @parameter.inside
    .
    ","? @parameter.around) @parameter.around)

(list
  (_) @entry.around)

(tuple
  (_) @entry.around)

(enum_case) @entry.around

(field_declaration) @entry.around

(match_arm
  body: (_) @entry.inside) @entry.around

[
  (block_comment)
  (doc_comment)
  (line_comment)
  (module_doc_comment)
] @comment.inside

(line_comment)+ @comment.around

(doc_comment)+ @comment.around

(block_comment) @comment.around
