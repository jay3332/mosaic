/**
 * @file Mosaic grammar for tree-sitter
 * @license MIT
 *
 * The language is defined in docs/design/language.md. Three things shape this grammar:
 *
 * - A statement ends at a line break when the next token can't continue it. The scanner decides, with
 *   `_line_break`, which is only valid where a statement may end.
 * - Most keywords are contextual: they are names wherever the grammar doesn't expect them. Where both may stand, the
 *   scanner looks at what follows: `state n = 0` is a declaration, `state.count` starts with a name.
 * - `{` after `Upper` or `Upper(…)` holds children, except in the head of `if`, `for`, `match` and the like, where
 *   it starts the body. Both readings meet only there, and `PREC.head` prefers the body.
 */

/// <reference types="tree-sitter-cli/dsl" />
// @ts-check

const PREC = {
  children: -2,
  word: -1,
  head: 0,
  name: 1,
  coalesce: 1,
  or: 2,
  and: 3,
  compare: 4,
  range: 5,
  bit_or: 6,
  bit_xor: 7,
  bit_and: 8,
  shift: 9,
  add: 10,
  multiply: 11,
  unary: 12,
  try: 13,
  wait: 14,
  postfix: 15,
  pattern: 16,
};

const HARD_KEYWORDS = [
  'let', 'var', 'func', 'return', 'if', 'else', 'match', 'case', 'for', 'in', 'while', 'break', 'continue',
  'import', 'export', 'struct', 'enum', 'trait', 'extend', 'const', 'true', 'false', 'none', 'async', 'await',
  'defer', 'is', 'spawn',
];

/**
 * Contextual keywords that can start something in the same place as a name. The scanner knows them too: it produces
 * `_word_name` when what follows shows that the word is a name.
 */
const LEADING_WORDS = [
  'component', 'template', 'theme', 'context', 'service', 'layout', 'draw', 'gesture', 'platform', 'extern', 'kernel',
  'test', 'explore', 'app', 'type',
  'property', 'event', 'state', 'computed', 'consume', 'watch',
  'private', 'static', 'mutating', 'pure', 'intrinsic',
  'render', 'raw', 'bind', 'forall', 'exists', 'go', 'expect', 'provide', 'key', 'on', 'use', 'when',
];

/** Contextual keywords that start a member of a component, and are names in every expression. */
const MEMBER_WORDS = ['mount', 'page', 'semantics', 'spec'];

/** @param {string[]} words */
const names = ($, ...words) => words.map(w => prec.left(PREC.word, alias(w, $.identifier)));

export default grammar({
  name: 'mosaic',

  word: $ => $.identifier,

  externals: $ => [
    $._line_break,
    $._string_text,
    $._multiline_string_text,
    $._raw_string,
    $._raw_multiline_string,
    $._interpolation_open,
    $._block_comment_rest,
    $._doc_text,
    $._type_arguments_open,
    $._word_name,
    $._member_name,
    $._recovering,
  ],

  extras: $ => [/\s/, $.line_comment, $.block_comment, $.doc_comment, $.module_doc_comment],

  // The scanner says where the leading words are names. Reserving them keeps a declaration intact when the line before
  // it is half-typed.
  reserved: { global: _ => [...HARD_KEYWORDS, ...LEADING_WORDS] },

  supertypes: $ => [$.declaration, $.member, $.statement, $.expression, $.pattern, $.type],

  inline: $ => [$._name, $._lower_name, $._any_name, $._path, $._new_type, $._operand, $._waiting],

  conflicts: $ => [
    // `(a, b)` is a tuple, or the parameters of a lambda when `=>` follows.
    [$._plain_expression, $.lambda_parameter],
    // `(int, string)` is a tuple, or what a function takes when `->` follows.
    [$.tuple_type, $._function_type_parameters],
  ],

  rules: {
    // Declarations and members come first. Statements are allowed too, so that snippets in documentation parse.
    source_file: $ => lines($, choice($.declaration, $.member, $.statement)),

    /** `@allow(layout.overflow, "why")`, in front of what `lines` has. */
    annotation: $ => seq(
      '@',
      token.immediate('allow'),
      token.immediate('('),
      commaSep(choice($.warning_name, $.string)),
      ')',
    ),
    warning_name: _ => /[a-z_]+(\.[a-z_]+)*/,

    // Names

    identifier: _ => /[\p{XID_Start}_&&[^\p{Lu}]]\p{XID_Continue}*/,
    type_identifier: _ => /\p{Lu}\p{XID_Continue}*/,

    /** A name in an expression. */
    _name: $ => choice($._lower_name, ...names($, ...MEMBER_WORDS)),

    _lower_name: $ => choice($.identifier, alias($._word_name, $.identifier)),
    _any_name: $ => choice($._lower_name, $.type_identifier),

    /** `icons.play`, `Primary` */
    _path: $ => choice($._any_name, $.scoped_identifier),
    scoped_identifier: $ => seq(field('scope', $._path), '.', field('name', $._any_name)),

    // Declarations

    // Many scripts have no capital letters, and the library has structs with a small one: `float2`.
    _new_type: $ => choice($.type_identifier, alias($.identifier, $.type_identifier)),

    declaration: $ => choice(
      $.import_declaration,
      $.const_declaration,
      $.function_declaration,
      $.struct_declaration,
      $.enum_declaration,
      $.type_declaration,
      $.trait_declaration,
      $.extend_declaration,
      $.component_declaration,
      $.template_declaration,
      $.theme_declaration,
      $.context_declaration,
      $.service_declaration,
      $.layout_declaration,
      $.draw_declaration,
      $.gesture_declaration,
      $.platform_declaration,
      $.extern_declaration,
      $.kernel_declaration,
      $.test_declaration,
      $.explore_declaration,
      $.app_declaration,
    ),

    modifiers: _ => repeat1(prec(PREC.name, choice('export', 'private', 'async', 'static', 'mutating', 'pure', 'intrinsic'))),

    import_declaration: $ => prec.right(seq(
      'import',
      field('path', $._any_name),
      repeat(seq('.', field('path', $._any_name))),
      optional(seq('.', field('names', $.import_list))),
    )),
    import_list: $ => seq('{', commaSep($.import_name), '}'),
    import_name: $ => seq(field('name', $._any_name), optional(seq('as', field('alias', $._any_name)))),

    const_declaration: $ => seq(
      optional($.modifiers),
      'const',
      field('name', $._any_name),
      optional($._type_annotation),
      optional($._initializer),
    ),

    function_declaration: $ => seq(
      optional($.modifiers),
      optional('const'),
      'func',
      field('name', choice(alias($._member_name, $.identifier), $.type_identifier, $.operator_name)),
      optional(field('type_parameters', $.type_parameters)),
      field('parameters', $.parameters),
      choice(
        seq(
          optional(seq('->', field('return_type', $.type))),
          optional($.needs_clause),
          optional(choice(seq('=', field('body', $.expression)), field('body', $.block))),
        ),
        // A foreign one has no code, only a name in the other language.
        seq(
          '->',
          field('return_type', $.type),
          $._memory,
          optional($.needs_clause),
          optional(seq('=', field('body', $.expression))),
        ),
      ),
    ),
    /** `count: size free: "pack_free"`: what a foreign function says about memory that it gives. */
    _memory: $ => repeat1(choice(
      seq('count', ':', field('count', $._amount)),
      seq('free', ':', field('free', $.string)),
    )),
    /** No lambda, because the `=` behind it would be an assignment in there. */
    _amount: $ => choice($._plain_expression, alias($._amount_math, $.binary_expression)),
    _amount_math: $ => choice(...[
      { strength: PREC.add, operators: ['+', '-'] },
      { strength: PREC.multiply, operators: ['*', '/', '%'] },
    ].map(({ strength, operators }) => prec.left(strength, seq(
      field('left', $._amount),
      field('operator', choice(...operators)),
      field('right', $._amount),
    )))),
    /** The sign of `func +(other: Money) -> Money`. */
    operator_name: _ => /[-+*\/%&|^!]/,
    parameters: $ => seq('(', commaSep($.parameter), ')'),
    parameter: $ => seq(
      optional(choice('out', 'keep', 'mutating')),
      field('name', choice($._any_name, alias(choice('out', 'keep'), $.identifier))),
      $._type_annotation,
      optional(choice($._memory, seq('=', field('default', $.expression)))),
    ),
    needs_clause: $ => seq('needs', '{', commaSep($._lower_name), '}'),

    type_parameters: $ => seq('<', commaSep1($.type_parameter), '>'),
    type_parameter: $ => seq(
      field('name', $.type_identifier),
      optional($._bounds),
      optional(seq('=', field('default', $.type))),
    ),
    _bounds: $ => seq(':', field('bound', $.type), repeat(seq('+', field('bound', $.type)))),

    struct_declaration: $ => seq(
      optional($.modifiers),
      'struct',
      field('name', $._new_type),
      optional(field('type_parameters', $.type_parameters)),
      field('body', $.struct_body),
    ),
    struct_body: $ => seq(
      '{',
      lines($, choice($.field_declaration, $._type_member), ','),
      '}',
    ),
    field_declaration: $ => seq(
      optional('private'),
      // Foreign structs have some with a capital letter.
      field('name', $._any_name),
      $._type_annotation,
      optional(seq('=', field('default', $.expression))),
    ),
    _type_member: $ => choice($.const_declaration, $.computed_declaration, $.function_declaration),

    enum_declaration: $ => seq(
      optional($.modifiers),
      'enum',
      field('name', $._new_type),
      optional(field('type_parameters', $.type_parameters)),
      optional(choice(
        seq(':', field('number_type', $.type)),
        // In a block for C, the type there.
        seq('=', field('foreign', $.string)),
      )),
      field('body', $.enum_body),
    ),
    enum_body: $ => seq(
      '{',
      lines($, choice($.enum_case, $._type_member), ','),
      '}',
    ),
    enum_case: $ => seq(
      'case',
      field('name', $._any_name),
      optional(field('payload', $.payload)),
      optional($._initializer),
    ),
    payload: $ => seq('(', commaSep($.payload_part), ')'),
    payload_part: $ => seq(
      optional(seq(field('name', $._lower_name), ':')),
      field('type', $.type),
      optional($._initializer),
    ),

    type_declaration: $ => prec.right(seq(
      optional($.modifiers),
      'type',
      field('name', $._type_name),
      optional(field('type_parameters', $.type_parameters)),
      optional(seq('=', choice(field('type', $.type), field('foreign', $.string)))),
      optional(choice(
        seq('where', field('condition', $.expression)),
        seq('close', optional(':'), field('close', $._any_name), optional(seq('cancel', ':', field('cancel', $._any_name)))),
        seq('cancel', ':', field('cancel', $._any_name), optional(seq('close', ':', field('close', $._any_name)))),
      )),
    )),

    trait_declaration: $ => seq(
      optional($.modifiers),
      'trait',
      field('name', $._new_type),
      optional(field('type_parameters', $.type_parameters)),
      optional($._bounds),
      field('body', $.declaration_body),
    ),
    extend_declaration: $ => seq(
      optional($.modifiers),
      'extend',
      optional(field('type_parameters', $.type_parameters)),
      field('type', $.type),
      optional(seq(':', field('trait', $.type))),
      field('body', $.declaration_body),
    ),
    /** `type Item: Hashable` in a trait, `type Item = int` in an `extend`, and `type Output = Self` in both. */
    associated_type: $ => prec.right(seq(
      'type',
      field('name', $._new_type),
      optional($._bounds),
      optional(seq('=', field('type', $.type))),
    )),
    /** What `trait`, `extend`, `layout` and `draw` hold. */
    declaration_body: $ => seq(
      '{',
      lines($, choice($._type_member, $.associated_type, $.spec_block)),
      '}',
    ),

    context_declaration: $ => seq(
      optional($.modifiers),
      'context',
      field('name', $._lower_name),
      optional($._type_annotation),
      optional($._initializer),
    ),

    test_declaration: $ => seq(
      'test',
      field('name', choice($.string, $.multiline_string)),
      optional($.with_clause),
      field('body', $.block),
    ),

    // Components and what is like them

    component_declaration: $ => seq(
      optional($.modifiers),
      'component',
      field('name', $._new_type),
      optional(field('type_parameters', $.type_parameters)),
      field('body', $.component_body),
    ),
    component_body: $ => seq(
      '{',
      lines($, choice($.member, $.function_declaration, $.statement)),
      '}',
    ),

    service_declaration: $ => seq(
      optional($.modifiers),
      'service',
      field('name', $._any_name),
      optional(seq('for', field('service', $._path))),
      field('body', $.component_body),
    ),

    member: $ => choice(
      $.property_declaration,
      $.event_declaration,
      $.state_declaration,
      $.computed_declaration,
      $.consume_declaration,
      $.watch_declaration,
      $.mount_declaration,
      $.semantics_declaration,
      $.page_declaration,
      $.spec_block,
      $.gesture_state,
      $.platform_impl,
    ),

    property_declaration: $ => seq(
      optional('private'),
      'property',
      field('name', $._lower_name),
      $._type_annotation,
      optional(seq('=', field('default', $.expression))),
    ),
    event_declaration: $ => prec.right(seq(
      'event',
      field('name', $._lower_name),
      optional('?'),
      optional(field('parameters', $.parameters)),
    )),
    state_declaration: $ => seq(
      optional('private'),
      'state',
      field('name', $._lower_name),
      optional($._type_annotation),
      optional($._initializer),
    ),
    computed_declaration: $ => seq(
      optional($.modifiers),
      'computed',
      field('name', $._lower_name),
      optional($._type_annotation),
      optional($._initializer),
    ),
    consume_declaration: $ => seq('consume', commaSep1NoTrailing($._lower_name)),
    watch_declaration: $ => prec.right(seq(
      'watch',
      field('value', $.expression),
      optional($.needs_clause),
      $._arrow_body,
    )),
    mount_declaration: $ => seq('mount', optional($.needs_clause), field('body', $.block)),
    semantics_declaration: $ => seq('semantics', field('arguments', $.arguments)),
    page_declaration: $ => seq('page', field('arguments', $.arguments)),

    spec_block: $ => seq('spec', '{', lines($, $._spec_clause), '}'),
    _spec_clause: $ => choice($.given_clause, $.assert_clause, $.budget_clause),
    given_clause: $ => seq('given', field('condition', $.expression)),
    assert_clause: $ => seq('assert', field('condition', $.expression)),
    budget_clause: $ => seq(
      'budget',
      field('condition', $.expression),
      optional(seq('on', field('device', $._operand))),
    ),

    // Style

    template_declaration: $ => seq(
      optional($.modifiers),
      'template',
      field('name', $.type_identifier),
      optional(field('parameters', $.parameters)),
      'for',
      field('target', $.type),
      field('body', $.style_block),
    ),
    style_block: $ => seq(
      '{',
      lines($, choice($.set_rule, $.use_clause, $.when_rule)),
      '}',
    ),
    set_rule: $ => seq('set', field('name', $._lower_name), '=', field('value', $.expression)),
    when_rule: $ => seq('when', field('condition', $.expression), field('body', $.style_block)),
    use_clause: $ => seq(
      'use',
      field('name', $._path),
      optional(field('arguments', $.arguments)),
    ),

    theme_declaration: $ => seq(
      optional($.modifiers),
      'theme',
      field('name', $.type_identifier),
      optional(seq(':', field('base', $._path))),
      field('body', $.theme_body),
    ),
    theme_body: $ => seq(
      '{',
      lines($, choice($.token_group, $.token_declaration, $.theme_use, $.function_declaration), ','),
      '}',
    ),
    token_group: $ => seq(field('name', $._lower_name), field('body', $.theme_body)),
    token_declaration: $ => seq(
      field('name', $._lower_name),
      optional($._type_annotation),
      $._initializer,
    ),
    theme_use: $ => seq($.use_clause, 'for', field('target', $.type)),

    // Custom layout, drawing, gestures and foreign code

    layout_declaration: $ => seq(
      optional($.modifiers),
      'layout',
      field('name', $.type_identifier),
      optional(field('parameters', $.parameters)),
      field('body', $.declaration_body),
    ),
    draw_declaration: $ => seq(
      optional($.modifiers),
      'draw',
      field('name', $.type_identifier),
      optional(field('parameters', $.parameters)),
      field('body', $.declaration_body),
    ),

    gesture_declaration: $ => seq(
      optional($.modifiers),
      'gesture',
      field('name', $.type_identifier),
      optional(field('parameters', $.parameters)),
      field('body', $.component_body),
    ),
    gesture_state: $ => seq(
      'when',
      field('name', $._lower_name),
      '{',
      lines($, $.event_handler),
      '}',
    ),

    platform_declaration: $ => seq(
      optional($.modifiers),
      'platform',
      field('name', $.type_identifier),
      field('body', $.component_body),
    ),
    platform_impl: $ => seq('impl', field('platform', $._lower_name), field('view', $.string)),

    extern_declaration: $ => seq(
      optional($.modifiers),
      'extern',
      field('language', $._lower_name),
      field('source', $.string),
      repeat($.extern_option),
      '{',
      lines($, choice(
        $.type_declaration, $.struct_declaration, $.const_declaration, $.function_declaration, $.enum_declaration,
      )),
      '}',
    ),
    extern_option: $ => seq(field('name', $._lower_name), field('value', choice($.string, $._literal))),

    kernel_declaration: $ => seq(
      optional($.modifiers),
      'kernel',
      field('name', $._lower_name),
      field('parameters', $.parameters),
      optional(seq('->', field('return_type', $.type))),
      '{',
      lines($, choice($.kernel_reference, $.kernel_impl, $.kernel_verify, $.kernel_keep, $.function_declaration)),
      '}',
    ),
    kernel_reference: $ => seq('reference', choice(seq('=', field('body', $.expression)), field('body', $.block))),
    kernel_impl: $ => seq(
      'impl',
      field('target', $._lower_name),
      // `impl gpu` is made from the reference.
      optional(choice(seq('=', field('body', $.expression)), field('body', $.block))),
    ),
    kernel_verify: $ => seq('verify', field('method', $._operand), optional(seq('within', field('within', $._operand)))),
    kernel_keep: $ => seq('keep', 'if', field('condition', $.expression)),

    // Exploration and apps

    explore_declaration: $ => seq(
      'explore',
      field('component', $._path),
      '{',
      lines($, choice($.vary_clause, $.across_clause, $.judge_clause)),
      '}',
    ),
    vary_clause: $ => seq('vary', $.expression),
    across_clause: $ => seq('across', $.expression),
    judge_clause: $ => seq('judge', $.expression),

    app_declaration: $ => seq(
      optional($.modifiers),
      'app',
      field('name', $.type_identifier),
      '{',
      lines($, choice($.app_setting, $.app_targets, $.app_route, $.app_routes, $.app_provide, $.app_window, $.event_handler)),
      '}',
    ),
    app_setting: $ => seq(
      field('name', choice($._lower_name, ...names($, 'targets', 'route', 'window'))),
      $._initializer,
    ),
    app_targets: $ => seq('targets', '{', commaSep($._lower_name), '}'),
    app_route: $ => seq('route', field('path', $.string), '=>', field('view', $.expression)),
    app_routes: $ => seq(
      'for',
      field('pattern', $.pattern),
      'in',
      field('items', $.expression),
      '{',
      lines($, choice($.app_route, $.app_routes)),
      '}',
    ),
    app_provide: $ => seq('provide', field('name', $._path), $._initializer),
    app_window: $ => seq(
      'window',
      field('name', $.type_identifier),
      optional(field('arguments', $.arguments)),
      field('body', $.block),
    ),

    // Types

    _type_annotation: $ => seq(':', field('type', $.type)),
    _initializer: $ => seq('=', field('value', $.expression)),

    type: $ => choice(
      $._type_name,
      $.scoped_type,
      $.generic_type,
      $.optional_type,
      $.fixed_list_type,
      $.tuple_type,
      $.function_type,
    ),
    _type_name: $ => choice($.type_identifier, alias($.identifier, $.type_identifier), alias($._word_name, $.type_identifier)),
    scoped_type: $ => prec(1, seq(
      field('scope', choice($._lower_name, $.type_identifier, alias($.scoped_type, $.scoped_identifier))),
      '.',
      field('name', $._type_name),
    )),
    generic_type: $ => prec(1, seq(
      field('name', choice($._type_name, $.scoped_type)),
      field('type_arguments', $.type_arguments),
    )),
    type_arguments: $ => seq('<', commaSep1(choice($.type, $.type_binding)), '>'),
    /** `Item = int` and `Item: Hashable` in the bound `Source<…>`. */
    type_binding: $ => seq(
      field('name', $.type_identifier),
      choice(seq('=', field('type', $.type)), $._bounds),
    ),
    optional_type: $ => prec(PREC.postfix, seq($.type, '?')),
    // `float32[16]`
    fixed_list_type: $ => prec(PREC.postfix, seq(field('item', $.type), token.immediate('['), field('count', $.integer), ']')),
    tuple_type: $ => seq('(', commaSep1($.type), ')'),
    function_type: $ => prec.right(seq(
      optional('async'),
      field('parameters', alias($._function_type_parameters, $.parameter_types)),
      '->',
      field('return_type', $.type),
    )),
    _function_type_parameters: $ => seq('(', commaSep(choice($.type, $.named_type)), ')'),
    // `(at: int) -> string`
    named_type: $ => seq(field('name', $._name), ':', field('type', $.type)),

    // Statements

    block: $ => seq('{', lines($, $.statement), '}'),

    statement: $ => choice(
      $.expression,
      $.let_statement,
      $.assignment,
      $.return_statement,
      $.break_statement,
      $.continue_statement,
      $.while_statement,
      $.for_statement,
      $.provide_statement,
      $.key_statement,
      $.defer_statement,
      $.expect_statement,
      $.go_statement,
    ),

    let_statement: $ => prec.right(seq(
      choice('let', 'var'),
      field('pattern', $.pattern),
      optional($._type_annotation),
      optional($._initializer),
      optional(seq('else', field('else', $.block))),
    )),
    assignment: $ => prec.right(seq(
      field('target', $._operand),
      field('operator', choice('=', '+=', '-=', '*=', '/=', '%=', '&=', '|=', '^=', '<<=', '>>=')),
      field('value', $.expression),
    )),
    return_statement: $ => prec.right(seq('return', optional(field('value', $.expression)))),
    break_statement: _ => 'break',
    continue_statement: _ => 'continue',
    while_statement: $ => seq('while', $._conditions, field('body', $.block)),
    for_statement: $ => seq(
      'for',
      field('pattern', $.pattern),
      'in',
      field('items', $.expression),
      optional(seq('key', field('key', $.expression))),
      field('body', $.block),
    ),
    provide_statement: $ => seq(
      'provide',
      field('name', $._path),
      '=',
      field('value', $.expression),
      field('body', $.block),
    ),
    /** `key id { … }`: what is in it begins anew with another value. */
    key_statement: $ => seq('key', field('key', $.expression), field('body', $.block)),
    defer_statement: $ => prec.right(seq('defer', choice($.statement, $.block))),
    expect_statement: $ => prec.right(seq('expect', $.expression)),
    go_statement: $ => seq('go', field('state', $._lower_name)),

    _conditions: $ => commaSep1NoTrailing(field('condition', choice($.expression, $.let_condition))),
    let_condition: $ => seq('let', field('pattern', $.pattern), '=', field('value', $.expression)),

    // Expressions

    expression: $ => choice(
      $._operand,
      $.lambda,
      $.quantifier,
      $.raw_expression,
      $.render_expression,
      $.binary_expression,
      $.range_expression,
      $.is_expression,
      $.unary_expression,
      $._waiting,
    ),

    /** What can be followed by `.name`, `(…)`, `[…]` and `?`. */
    _operand: $ => choice($._plain_expression, $._component_name),

    _plain_expression: $ => choice(
      // In the guard of a match arm, `=>` starts the arm's body and not a lambda's.
      prec(PREC.name, $._name),
      $.self,
      $._literal,
      $.string,
      $.multiline_string,
      alias($._raw_text, $.raw_expression),
      $.implied_member,
      $.member_expression,
      $.index_expression,
      $.try_expression,
      $.call_expression,
      $.list,
      $.map,
      $.tuple,
      $.parenthesized_expression,
      $.if_expression,
      $.match_expression,
    ),

    /** A name that may be followed by a children block. */
    _component_name: $ => prec(PREC.head, choice(
      $.type_identifier,
      alias($._component_member, $.member_expression),
    )),
    _component_member: $ => prec(PREC.postfix, seq(
      field('object', $._operand),
      choice('.', '?.'),
      field('property', $.type_identifier),
    )),

    self: _ => 'self',

    implied_member: $ => prec(PREC.postfix, seq(
      '.',
      field('name', choice(alias($._member_name, $.identifier), $.type_identifier)),
    )),
    member_expression: $ => prec(PREC.postfix, seq(
      field('object', $._operand),
      choice('.', '?.'),
      field('property', choice(alias($._member_name, $.identifier), alias(/[0-9]+/, $.integer))),
    )),
    index_expression: $ => prec(PREC.postfix, seq(
      field('object', $._operand),
      '[',
      field('index', $.expression),
      ']',
    )),
    // `await f()?` is `(await f())?`.
    try_expression: $ => prec(PREC.try, seq(choice($._operand, $._waiting), '?')),

    call_expression: $ => choice(
      prec(PREC.head, $._component_call),
      prec(PREC.children, seq($._component_call, field('children', $.block))),
      prec(PREC.children, seq(
        field('function', $._component_name),
        optional(field('type_arguments', alias($._call_type_arguments, $.type_arguments))),
        field('children', $.block),
      )),
      prec(PREC.postfix, seq(
        field('function', $._plain_expression),
        optional(field('type_arguments', alias($._call_type_arguments, $.type_arguments))),
        field('arguments', $.arguments),
      )),
    ),
    _component_call: $ => prec(PREC.postfix, seq(
      field('function', $._component_name),
      optional(field('type_arguments', alias($._call_type_arguments, $.type_arguments))),
      field('arguments', $.arguments),
    )),
    _call_type_arguments: $ => seq(alias($._type_arguments_open, '<'), commaSep1($.type), '>'),

    arguments: $ => seq('(', commaSep($._argument), ')'),
    _argument: $ => choice(
      $.expression,
      // Views, for what takes a `View`.
      $.block,
      $.named_argument,
      $.bind_expression,
      $.lent_expression,
      $.event_handler,
      $.use_clause,
      alias($.when_rule, $.when_clause),
    ),
    named_argument: $ => seq(
      // Fields of foreign structs are named like this, too.
      field('name', choice($._name, $.type_identifier)),
      ':',
      field('value', choice($.expression, $.block, $.bind_expression, $.lent_expression)),
    ),
    bind_expression: $ => seq('bind', field('target', $.expression)),
    lent_expression: $ => seq('&', field('target', $.expression)),
    raw_expression: $ => prec.right(seq('raw', field('value', $.expression))),
    /** Only the text itself: `raw "a" + b` is `(raw "a") + b`. */
    _raw_text: $ => prec(PREC.name, seq('raw', field('value', choice($.string, $.multiline_string)))),

    event_handler: $ => prec.right(seq(
      'on',
      field('event', $._lower_name),
      optional(field('parameters', $.handler_parameters)),
      // `on open` alone passes the event on. Behind a condition something has to stand: the comma behind it could end the argument.
      optional(seq(optional(seq('if', $._conditions)), $._arrow_body)),
    )),
    handler_parameters: $ => seq('(', commaSep(seq(choice($._lower_name, $.wildcard), optional($._type_annotation))), ')'),

    /** `=> statement`, `=> { … }` or `{ … }` */
    _arrow_body: $ => choice(
      field('body', $.block),
      seq('=>', field('body', choice($.statement, $.block))),
    ),

    lambda: $ => prec.right(seq(
      optional('async'),
      choice(field('parameter', choice($._name, $.wildcard)), field('parameters', $.lambda_parameters)),
      '=>',
      field('body', choice($.statement, $.block)),
    )),
    lambda_parameters: $ => seq('(', commaSep($.lambda_parameter), ')'),
    lambda_parameter: $ => choice(
      // As strong as a name in an expression, so that both readings are kept.
      prec(PREC.name, field('name', choice($._name, $.wildcard))),
      seq(field('name', choice($._name, $.wildcard)), $._type_annotation),
    ),

    quantifier: $ => seq(
      choice('forall', 'exists'),
      commaSep1NoTrailing(field('name', $._lower_name)),
      'in',
      field('domain', $.expression),
      optional(seq('where', field('filter', $.expression))),
      '{',
      field('body', $.expression),
      '}',
    ),

    render_expression: $ => prec.right(PREC.unary, seq(
      'render',
      field('view', $._operand),
      optional(choice(
        seq($.with_clause, optional($._render_size)),
        seq($._render_size, optional($.with_clause)),
      )),
    )),
    _render_size: $ => seq('at', field('size', $._operand)),
    with_clause: $ => seq('with', '{', commaSep($.with_entry), '}'),
    with_entry: $ => seq(field('name', $._lower_name), optional(seq(':', field('value', $.expression)))),

    if_expression: $ => prec.right(seq(
      'if',
      $._conditions,
      field('consequence', $.block),
      optional(seq('else', field('alternative', choice($.block, $.if_expression)))),
    )),

    match_expression: $ => seq('match', field('value', $.expression), field('body', $.match_body)),
    match_body: $ => seq('{', lines($, $.match_arm, ','), '}'),
    match_arm: $ => prec.right(seq(
      'case',
      field('pattern', $.pattern),
      optional(seq('if', field('guard', $.expression))),
      $._arrow_body,
    )),

    unary_expression: $ => prec(PREC.unary, seq(
      field('operator', choice('!', '-')),
      field('operand', $.expression),
    )),
    _waiting: $ => choice($.await_expression, $.spawn_expression),
    await_expression: $ => prec(PREC.wait, seq('await', choice($._operand, $._waiting))),
    spawn_expression: $ => prec(PREC.wait, seq('spawn', choice($._operand, $._waiting))),

    binary_expression: $ => {
      /** @type {[number, string[]][]} */
      const table = [
        [PREC.coalesce, ['??']],
        [PREC.or, ['||']],
        [PREC.and, ['&&']],
        [PREC.compare, ['==', '!=', '<', '<=', '>', '>=', 'in']],
        [PREC.bit_or, ['|']],
        [PREC.bit_xor, ['^']],
        [PREC.bit_and, ['&']],
        [PREC.shift, ['<<', '>>']],
        [PREC.add, ['+', '-']],
        [PREC.multiply, ['*', '/', '%']],
      ];
      return choice(...table.map(([strength, operators]) => prec.left(strength, seq(
        field('left', $.expression),
        field('operator', operators.length === 1 ? operators[0] : choice(...operators)),
        field('right', $.expression),
      ))));
    },
    range_expression: $ => prec.left(PREC.range, seq(
      field('start', $.expression),
      field('operator', choice('..', '..<')),
      field('end', $.expression),
    )),
    is_expression: $ => prec.left(PREC.compare, seq(
      field('value', $.expression),
      'is',
      field('pattern', $.pattern),
    )),

    parenthesized_expression: $ => seq('(', $.expression, ')'),
    tuple: $ => seq('(', $.expression, ',', commaSep1($.expression), ')'),
    list: $ => seq('[', commaSep($.expression), ']'),
    map: $ => seq('[', choice(':', commaSep1($.map_entry)), ']'),
    map_entry: $ => seq(field('key', $.expression), ':', field('value', $.expression)),

    // Patterns

    pattern: $ => choice($._single_pattern, $.or_pattern),
    or_pattern: $ => prec.right(PREC.pattern, seq($._single_pattern, repeat1(seq('|', $._single_pattern)))),
    _single_pattern: $ => prec.right(PREC.pattern, choice(
      $._any_name,
      $.wildcard,
      $.case_pattern,
      $._bound,
      $._constant,
      $.string,
      $.range_pattern,
      $.tuple_pattern,
    )),
    wildcard: _ => '_',
    case_pattern: $ => prec.right(PREC.pattern, choice(
      seq('.', field('name', $._any_name), optional(field('arguments', $.pattern_arguments))),
      seq(field('name', $._any_name), field('arguments', $.pattern_arguments)),
      seq(
        field('enum', $._path),
        '.',
        field('name', $._any_name),
        optional(field('arguments', $.pattern_arguments)),
      ),
    )),
    pattern_arguments: $ => seq('(', commaSep($.pattern), ')'),
    tuple_pattern: $ => seq('(', commaSep1($.pattern), ')'),
    range_pattern: $ => prec.right(PREC.pattern, seq(
      field('start', $._bound),
      field('operator', choice('..', '..<')),
      field('end', $._bound),
    )),
    _bound: $ => choice($._number, $.negative_number, $.character),
    negative_number: $ => seq('-', $._number),

    // Literals

    _literal: $ => choice($._number, $.character, $._constant),
    _constant: $ => choice($.boolean, $.none, $.color),
    _number: $ => choice($.integer, $.float, $.quantity),

    integer: _ => token(choice(/[0-9][0-9_]*/, /0x[0-9a-fA-F][0-9a-fA-F_]*/, /0b[01][01_]*/)),
    float: _ => token(choice(
      /[0-9][0-9_]*\.[0-9][0-9_]*([eE][+-]?[0-9][0-9_]*)?/,
      /[0-9][0-9_]*[eE][+-]?[0-9][0-9_]*/,
    )),
    /** `16px`, `50%`, `1.2x`. The unit touches the number. */
    quantity: $ => seq(field('value', choice($.integer, $.float)), field('unit', $.unit)),
    unit: _ => token.immediate(prec(1, /%|\p{XID_Start}\p{XID_Continue}*/)),

    boolean: _ => choice('true', 'false'),
    none: _ => 'none',
    color: _ => /#\p{XID_Continue}+/,

    character: $ => seq(
      '\'',
      choice(alias(token.immediate(prec(1, /[^'\\\r\n]+/)), $.character_content), $.escape_sequence),
      token.immediate('\''),
    ),

    /** `#"…"#` has no parts, because nothing in it is special. */
    string: $ => choice($._raw_string, seq(
      '"',
      repeat(choice(alias($._string_text, $.string_content), $.escape_sequence, $.interpolation)),
      token.immediate('"'),
    )),
    multiline_string: $ => choice($._raw_multiline_string, seq(
      '"""',
      repeat(choice(alias($._multiline_string_text, $.string_content), $.escape_sequence, $.interpolation)),
      token.immediate('"""'),
    )),
    /** After `$` a word is always a name, whatever the text says next: `"$event event"`. */
    _name_in_text: _ => token.immediate(prec(1, /[\p{XID_Start}_&&[^\p{Lu}]]\p{XID_Continue}*/)),
    escape_sequence: _ => token.immediate(/\\(u\{[^}"\r\n]*\}|[^\r\n])/),
    interpolation: $ => choice(
      seq(alias(token.immediate('$'), '$'), choice(
        alias($._name_in_text, $.identifier), $.type_identifier, alias(token.immediate(prec(1, 'self')), $.self),
      )),
      seq(alias($._interpolation_open, '${'), $.expression, '}'),
    ),

    // Comments

    line_comment: _ => token(choice(/\/\/([^\/!\r\n][^\r\n]*)?/, /\/\/\/\/[^\r\n]*/)),
    block_comment: $ => seq('/*', $._block_comment_rest),
    doc_comment: $ => seq('///', alias($._doc_text, $.doc_content)),
    module_doc_comment: $ => seq('//!', alias($._doc_text, $.doc_content)),
  },
});

/**
 * What stands on lines of its own or between `;`, also with `;` in front of it. The scanner's line break has no text, so
 * it can't be repeated.
 * @param {RuleOrLiteral} item What annotations can stand in front of.
 * @param {string[]} between What else can separate two of them.
 */
function lines($, item, ...between) {
  return repeat(choice(';', seq(repeat($.annotation), item, optional(choice($._line_break, ...between)))));
}

/** @param {RuleOrLiteral} rule */
function commaSep(rule) {
  return optional(commaSep1(rule));
}

/** @param {RuleOrLiteral} rule */
function commaSep1(rule) {
  return seq(rule, repeat(seq(',', rule)), optional(','));
}

/** @param {RuleOrLiteral} rule */
function commaSep1NoTrailing(rule) {
  return seq(rule, repeat(seq(',', rule)));
}
