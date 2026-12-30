// Writes mosaic.tmLanguage.json.
//
//   node build.mjs [--check]
//
// Most words of Mosaic are keywords only where they are used as such: `state n = 0` declares something, `state.count`
// reads a variable. A line is all that a TextMate grammar can look at, so each word comes with a pattern for what
// follows it on its line, the same way the tree-sitter scanner decides.

import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

const re = String.raw;

// Names.
const NAME = re`[\p{L}_]\w*`;
const LOWER = re`(?!\p{Lu})[\p{L}_]\w*`;
const UPPER = re`\p{Lu}\w*`;
/** Not in the middle of a word or after a dot. */
const START = re`(?<![\w.$])`;
/** The beginning of a statement on a line, after which white space is skipped. */
const STATEMENT = re`(?:^|(?<=[{};]))\s*`;

// What follows a contextual keyword.
const NOT_INFIX = re`(?!(?:as|case|else|for|in|is)\b)`;
/** A name, so that the word before it can't be one. `for x in state key x.id` has a variable `state`. */
const NAME_AHEAD = re`(?=[ \t]+${NOT_INFIX}(?!(?:key|where)[ \t]+[\p{L}_])[\p{L}_])`;
const UPPER_AHEAD = re`(?=[ \t]+\p{Lu})`;
/** A value. `raw - 1` subtracts and `raw(1)` calls, while `raw -1` and `raw (1)` have a value of their own. */
const VALUE_AHEAD = re`(?=[ \t]+(?:${NOT_INFIX}[\p{L}_\d"'#(\[]|\.(?!\.)|-(?![\s=>])|!(?!=)))`;
const BRACE_AHEAD = re`(?=[ \t]*\{)`;
/** Type arguments of a call, up to what is called with them. */
const TYPE_ARGUMENTS = re`<[\w\s<>,.?()\-]*>`;
const CALL_AHEAD = re`(?=(?:${TYPE_ARGUMENTS})?\()`;
const COMPONENT_AHEAD = re`(?=(?:${TYPE_ARGUMENTS})?(?:\(|[ \t]*\{))`;

/** Code in `${…}` up to its closing brace, with characters, comments, and strings that may hold code in turn. */
export const INTERPOLATED = [
  re`(?<code>(?:[^"'(){}\[\]/]`, re`/(?!\*)`, re`/\*.*?\*/`, re`'(?:[^'\\]|\\.)*'`,
  re`"(?:[^"\\$]|\\.|\$(?!\{)|\$\{\g<code>\})*"`, re`\{\g<code>\}`, re`\(\g<code>\)`, re`\[\g<code>\])*)`,
].join('|');

/**
 * A declaration at the very beginning of a line. It ends whatever is open, so that a bracket somebody is about to close
 * can't change the colors of the rest of the file.
 */
export const TOP = [
  re`^(?=(?:(?:export|async|pure|intrinsic)[ \t]+)*(?:`,
  [
    re`(?:component|const|context|draw|enum|explore|extend|extern|func|gesture|kernel|layout|platform|service|struct`,
    re`template|theme|trait|type|app)[ \t]+[\p{L}_<]`, re`test[ \t]+#*"`, re`import[ \t]+[\p{L}_])`,
  ].join('|'),
  ')',
].join('');

/** @param {string[]} names */
const include = (...names) => names.map(name => ({ include: name }));

/** @param {string[]} scopes Without the language. An empty one leaves the group alone. */
function captures(...scopes) {
  return Object.fromEntries(scopes.flatMap((scope, i) => (scope ? [[String(i + 1), { name: `${scope}.mosaic` }]] : [])));
}

/** A word or several that share a scope: `[pattern, scope]`. */
const words = (/** @type {[string, string][]} */ ...rules) =>
  rules.map(([match, scope]) => ({ match, name: `${scope}.mosaic` }));

/** `keyword Name…` where the name is being declared. */
const declaration = (/** @type {string} */ keyword, /** @type {string} */ name, /** @type {string} */ scope,
  storage = `storage.type.${keyword}`) => ({
  match: re`${START}(${keyword})[ \t]+(${name})`,
  captures: captures(storage, scope),
});

/** Brackets whose content has patterns of its own. */
const region = (/** @type {string} */ open, /** @type {string} */ close, /** @type {string} */ kind,
  /** @type {object[]} */ patterns, meta = '') => ({
  ...(meta && { name: `${meta}.mosaic` }),
  begin: open,
  beginCaptures: { 0: { name: `punctuation.${kind}.begin.mosaic` } },
  end: `${close}|${TOP}`,
  endCaptures: { 0: { name: `punctuation.${kind}.end.mosaic` } },
  patterns,
});

const brackets = {
  braces: region(re`\{`, re`\}`, 'section.block', include('$self')),
  parens: region(re`\(`, re`\)`, 'section.parens', include('#comments', '#argument', '#leading-case', '$self')),
  brackets: region(re`\[`, re`\]`, 'section.brackets', include('#comments', '#leading-case', '$self')),
};

/** Named parts of the grammar. */
/** `= 4px` behind the type of a parameter, or of a field of a case. */
const DEFAULT = {
  begin: '=',
  beginCaptures: { 0: { name: 'keyword.operator.assignment.mosaic' } },
  end: '(?=[,)])',
  patterns: include('$self'),
};

const repository = {
  ...brackets,

  // Comments

  comments: {
    patterns: [
      ...['///(?!/)', '//!'].map(mark => ({
        name: 'comment.block.documentation.mosaic',
        begin: re`(${mark}) ?`,
        beginCaptures: captures('punctuation.definition.comment'),
        // The lines of one comment are read together, so that lists and code blocks may span them.
        while: re`^\s*(${mark}) ?`,
        whileCaptures: captures('punctuation.definition.comment'),
        patterns: include('text.html.markdown'),
      })),
      {
        name: 'comment.line.double-slash.mosaic',
        match: re`(//).*$`,
        captures: captures('punctuation.definition.comment'),
      },
      { include: '#block-comment' },
    ],
  },
  'block-comment': {
    name: 'comment.block.mosaic',
    begin: re`/\*`,
    beginCaptures: { 0: { name: 'punctuation.definition.comment.begin.mosaic' } },
    end: re`\*/`,
    endCaptures: { 0: { name: 'punctuation.definition.comment.end.mosaic' } },
    patterns: include('#block-comment'),
  },

  // Strings and other literals

  strings: {
    patterns: [
      {
        name: 'string.quoted.other.raw.mosaic',
        begin: '(#+)"""',
        beginCaptures: { 0: { name: 'punctuation.definition.string.begin.mosaic' } },
        end: re`"""\1`,
        endCaptures: { 0: { name: 'punctuation.definition.string.end.mosaic' } },
      },
      {
        name: 'string.quoted.other.raw.mosaic',
        begin: '(#+)"',
        beginCaptures: { 0: { name: 'punctuation.definition.string.begin.mosaic' } },
        end: re`"\1|$`,
        endCaptures: { 0: { name: 'punctuation.definition.string.end.mosaic' } },
      },
      {
        name: 'string.quoted.triple.mosaic',
        begin: '"""',
        beginCaptures: { 0: { name: 'punctuation.definition.string.begin.mosaic' } },
        end: '"""',
        endCaptures: { 0: { name: 'punctuation.definition.string.end.mosaic' } },
        patterns: [...include('#escape', '#interpolated-name'), interpolation(re`\$\{`)],
      },
      {
        name: 'string.quoted.double.mosaic',
        begin: '"',
        beginCaptures: { 0: { name: 'punctuation.definition.string.begin.mosaic' } },
        // One without its end stops at the line break.
        end: '"|$',
        endCaptures: { 0: { name: 'punctuation.definition.string.end.mosaic' } },
        // An interpolation can't span lines here. One that isn't closed is text, or it would take the next lines.
        patterns: [
          ...include('#escape', '#interpolated-name'),
          interpolation(re`\$\{(?=${INTERPOLATED}\})`),
        ],
      },
      {
        name: 'string.quoted.single.mosaic',
        match: re`(')(?:(\\(?:u\{[0-9a-fA-F]*\}|.))|[^'\\]+)(')`,
        captures: captures(
          'punctuation.definition.string.begin', 'constant.character.escape', 'punctuation.definition.string.end',
        ),
      },
    ],
  },
  escape: {
    patterns: [
      ...words([re`\\(?:u\{[0-9a-fA-F]{1,6}\}|[nrt0"'\\$])`, 'constant.character.escape'], [re`\\.`, 'invalid.illegal.escape']),
    ],
  },
  'interpolated-name': {
    patterns: [
      {
        name: 'meta.template.expression.mosaic',
        match: re`(\$)(?:(self)\b|(${NAME}))`,
        captures: captures(
          'punctuation.definition.template-expression', 'variable.language.self', 'variable.other.readwrite',
        ),
      },
    ],
  },
  literals: {
    patterns: [
      ...words(
        [re`${START}(?:true|false)\b(?!\s*:)`, 'constant.language.boolean'],
        [re`${START}none\b(?!\s*:)`, 'constant.language.none'],
        [re`#\w+`, 'constant.other.color.rgb-value.hex'],
        [re`(?<![\w$])0x[0-9a-fA-F][0-9a-fA-F_]*\b`, 'constant.numeric.hex'],
        [re`(?<![\w$])0b[01][01_]*\b`, 'constant.numeric.binary'],
      ),
      {
        match: re`(?<![\w$])(\d[\d_]*(?:\.\d[\d_]*)?(?:[eE][+-]?\d[\d_]*)?)(%|${NAME})?`,
        captures: captures('constant.numeric.decimal', 'keyword.other.unit'),
      },
    ],
  },

  // Types

  types: {
    patterns: [
      ...include('#comments'),
      region(re`<`, re`>`, 'definition.typeparameters', include('#types')),
      region(re`\(`, re`\)`, 'section.parens', include('#types')),
      ...words(
        [re`\basync\b`, 'storage.modifier.async'],
        [re`${NAME}(?=\s*\.)`, 'entity.name.namespace'],
        [re`${UPPER}`, 'entity.name.type'],
        [re`${LOWER}`, 'support.type.primitive'],
        ['->', 'keyword.operator.arrow'],
        [re`\?`, 'keyword.operator.optional'],
        [re`\+`, 'keyword.operator.type'],
        [',', 'punctuation.separator'],
        [re`[.:]`, 'punctuation.separator'],
      ),
    ],
  },
  'type-parameters': region('<', '>', 'definition.typeparameters', include('#types')),
  /** `: T` after a name that is being declared. */
  annotation: {
    begin: ':',
    beginCaptures: { 0: { name: 'punctuation.separator.type.mosaic' } },
    end: re`(?=[=,){};]|\bwhere\b|//|$)`,
    patterns: include('#types'),
  },
  parameters: region(re`\(`, re`\)`, 'definition.parameters', [
    ...include('#comments'),
    {
      begin: re`(?:\b(out|keep|mutating)[ \t]+)?(${NAME})\s*(:)`,
      beginCaptures: captures('storage.modifier.out', 'variable.parameter', 'punctuation.separator.type'),
      end: re`(?=[=,)]|$)`,
      patterns: [
        {
          // `out all: List<int> count: size`
          begin: re`\b(count|free)(:)`,
          beginCaptures: captures('keyword.other.memory', 'punctuation.separator'),
          end: re`(?=[,)]|\b(?:count|free):|$)`,
          patterns: include('$self'),
        },
        ...include('#types'),
      ],
    },
    DEFAULT,
    ...words([NAME, 'variable.parameter'], [',', 'punctuation.separator']),
  ], 'meta.parameters'),

  // Declarations

  declarations: {
    patterns: [
      // Names with parameters.
      {
        begin: re`${START}(func)[ \t]+(${NAME}|[-+*/%&|^!])(?=\s*[<(])`,
        beginCaptures: captures('storage.type.function', 'entity.name.function'),
        end: re`(?<=\))|${TOP}`,
        patterns: include('#comments', '#type-parameters', '#parameters'),
      },
      {
        begin: re`${START}(event)[ \t]+(${LOWER})(\?)?(?=\()`,
        beginCaptures: captures('storage.type.event', 'entity.name.function.event', 'keyword.operator.optional'),
        end: re`(?<=\))|${TOP}`,
        patterns: include('#parameters'),
      },
      {
        begin: re`${START}(template|layout|draw|gesture)[ \t]+(${UPPER})(?=\()`,
        beginCaptures: captures('storage.type.$1', 'entity.name.type.$1'),
        end: re`(?<=\))|${TOP}`,
        patterns: include('#parameters'),
      },
      { match: re`${START}(func)\b`, captures: captures('storage.type.function') },
      { include: '#returns' },

      // Structs and enums, whose fields and cases look like something else in other places.
      {
        begin: re`${START}(struct)[ \t]+(${NAME})(?=[^{]*\{)`,
        beginCaptures: captures('storage.type.struct', 'entity.name.type.struct'),
        end: re`(?<=\})|${TOP}`,
        patterns: [
          ...include('#type-parameters'),
          region(re`\{`, re`\}`, 'section.block', [
            ...include('#comments', '#members'),
            {
              begin: re`(${LOWER})\s*(:)`,
              beginCaptures: captures('variable.other.property', 'punctuation.separator.type'),
              end: re`(?=[=,;}]|//|$)`,
              patterns: include('#types'),
            },
            ...include('$self'),
          ]),
        ],
      },
      {
        begin: re`${START}(enum)[ \t]+(${UPPER})(?=[^{]*\{)`,
        beginCaptures: captures('storage.type.enum', 'entity.name.type.enum'),
        end: re`(?<=\})|${TOP}`,
        patterns: [
          ...include('#type-parameters'),
          {
            begin: re`:`,
            beginCaptures: { 0: { name: 'punctuation.separator.type.mosaic' } },
            end: re`(?=\{)|${TOP}`,
            patterns: include('#types'),
          },
          region(re`\{`, re`\}`, 'section.block', [
            ...include('#comments'),
            {
              begin: re`${START}(case)[ \t]+(${NAME})(?=\()`,
              beginCaptures: captures('keyword.control.case', 'variable.other.enummember'),
              end: re`(?<=\))|${TOP}`,
              patterns: [
                region(re`\(`, re`\)`, 'definition.parameters', [
                  ...include('#comments'),
                  {
                    match: re`(${LOWER})\s*(:)`,
                    captures: captures('variable.parameter', 'punctuation.separator.type'),
                  },
                  DEFAULT,
                  ...include('#types'),
                ]),
              ],
            },
            {
              match: re`${START}(case)[ \t]+(${NAME})`,
              captures: captures('keyword.control.case', 'variable.other.enummember'),
            },
            ...include('$self'),
          ]),
        ],
      },
      // The library has some with a small letter: `float3`.
      declaration('struct', NAME, 'entity.name.type.struct'),
      declaration('enum', UPPER, 'entity.name.type.enum'),

      // Themes: groups and values.
      {
        begin: re`${START}(theme)[ \t]+(${UPPER})(?=[^{]*\{)`,
        beginCaptures: captures('storage.type.theme', 'entity.name.type.theme'),
        end: re`(?<=\})|${TOP}`,
        patterns: include('#base', '#theme-body'),
      },
      declaration('theme', UPPER, 'entity.name.type.theme'),
      {
        begin: re`${START}(app)[ \t]+(${UPPER})(?=[ \t]*\{)`,
        beginCaptures: captures('storage.type.app', 'entity.name.type.app'),
        end: re`(?<=\})|${TOP}`,
        patterns: [region(re`\{`, re`\}`, 'section.block', include('#comments', '#setting', '$self'))],
      },

      // Kernels: `reference` is a name anywhere else.
      {
        begin: re`${START}(kernel)[ \t]+(${LOWER})(?=\()`,
        beginCaptures: captures('storage.type.kernel', 'entity.name.function'),
        end: re`(?<=\})|${TOP}`,
        patterns: [
          ...include('#comments', '#parameters', '#returns'),
          region(re`\{`, re`\}`, 'section.block', [
            {
              match: re`${STATEMENT}(reference)(?=[ \t]*[={])`,
              captures: captures('keyword.other.reference'),
            },
            ...include('$self'),
          ]),
        ],
      },

      // The rest.
      ...['component', 'trait'].map(k => ({
        begin: re`${START}(${k})[ \t]+(${UPPER})`,
        beginCaptures: captures(`storage.type.${k}`, `entity.name.type.${k}`),
        end: re`(?=[\s{/])|$`,
        patterns: include('#type-parameters'),
      })),
      ...['template', 'layout', 'draw', 'gesture', 'platform', 'app'].map(k =>
        declaration(k, UPPER, `entity.name.type.${k}`)),
      {
        match: re`${START}(service)[ \t]+${NOT_INFIX}(?:(${UPPER})|(${LOWER}))(?:[ \t]+(for)[ \t]+(${UPPER}))?`,
        captures: captures(
          'storage.type.service', 'entity.name.type.service', 'variable.other.service', 'keyword.other.for',
          'entity.name.type',
        ),
      },
      {
        begin: re`${START}(type)[ \t]+${NOT_INFIX}(${NAME})(?!\s*[.(:])`,
        beginCaptures: captures('storage.type.type', 'entity.name.type'),
        end: re`(?=//|;|\}|\bwhere\b|$)`,
        patterns: [
          ...include('#type-parameters', '#strings'),
          { match: re`\b(close|cancel)\b\s*(:)?\s*(${NAME})`,
            captures: captures('keyword.other.close', 'punctuation.separator', 'entity.name.function') },
          ...words(['=', 'keyword.operator.assignment']),
          ...include('#types'),
        ],
      },
      {
        begin: re`${START}(extend)\b(?=\s*[<\p{L}(])`,
        beginCaptures: captures('storage.type.extend'),
        end: re`(?=\{|//|$)`,
        patterns: include('#types'),
      },
      {
        match: re`${START}(extern)[ \t]+(${LOWER})(?=[ \t]+")`,
        captures: captures('storage.type.extern', 'entity.name.namespace'),
      },
      {
        // `extern c "sqlite3.h" link "sqlite3" {`
        match: re`(?<=" )(${LOWER})(?=[ \t]+(?:"|true\b|false\b|\d))`,
        captures: captures('variable.parameter.option'),
      },
      ...words([re`${START}test(?=[ \t]+")`, 'storage.type.test'], [re`${START}explore${NAME_AHEAD}`, 'storage.type.explore']),
      {
        begin: re`${START}(import)\b`,
        beginCaptures: captures('keyword.control.import'),
        end: re`(?=//|;|$)`,
        patterns: [
          region(re`\{`, re`\}`, 'section.imports', [
            ...include('#comments'),
            ...words(
              [re`\bas\b`, 'keyword.control.as'], [UPPER, 'entity.name.type'], [NAME, 'variable.other.readwrite.alias'],
              [',', 'punctuation.separator'],
            ),
          ]),
          ...words([UPPER, 'entity.name.type'], [NAME, 'entity.name.namespace'], [re`\.`, 'punctuation.separator']),
        ],
      },
    ],
  },
  returns: {
    begin: '->',
    beginCaptures: { 0: { name: 'keyword.operator.arrow.mosaic' } },
    end: re`(?=[={]|\b(?:needs\b|(?:count|free):)|//|$)`,
    patterns: include('#types'),
  },
  /** `: Light` */
  base: {
    begin: ':',
    beginCaptures: { 0: { name: 'punctuation.separator.type.mosaic' } },
    end: re`(?=\{)`,
    patterns: include('#types'),
  },
  'theme-body': region(re`\{`, re`\}`, 'section.block', [
    ...include('#comments', '#use'),
    {
      begin: re`${STATEMENT}(?!else\b)(${LOWER})(?=[ \t]*\{)`,
      beginCaptures: captures('support.type.property-name'),
      end: re`(?<=\})|${TOP}`,
      patterns: include('#theme-body'),
    },
    ...include('#setting'),
    {
      begin: re`${START}(${LOWER})\s*(:)`,
      beginCaptures: captures('support.type.property-name', 'punctuation.separator.type'),
      end: re`(?=[=;}]|//|$)`,
      patterns: include('#types'),
    },
    ...include('$self'),
  ]),

  /** `title = "Harbor"` in an app or theme. */
  setting: {
    match: re`${START}(${LOWER})(?=[ \t]*=(?![=>]))`,
    captures: captures('support.type.property-name'),
  },

  /** Members of components, and variables. */
  members: {
    patterns: [
      ...[
        ['property', 'variable.other.property'],
        ['state', 'variable.other.state'],
        ['computed', 'variable.other.computed'],
        ['context', 'variable.other.context'],
        ['const', 'variable.other.constant'],
        ['let', 'variable.other.readwrite'],
        ['var', 'variable.other.readwrite'],
      ].map(([keyword, scope]) => ({
        begin: re`${START}(${keyword})[ \t]+${NOT_INFIX}(${NAME})(?=\s*:)`,
        beginCaptures: captures(`storage.type.${keyword}`, scope),
        end: re`(?=[^:\s])|$`,
        patterns: include('#annotation'),
      })),
      ...[
        ['property', 'variable.other.property'],
        ['state', 'variable.other.state'],
        ['computed', 'variable.other.computed'],
        ['context', 'variable.other.context'],
        ['event', 'entity.name.function.event'],
        ['consume', 'variable.other.context'],
      ].map(([keyword, scope]) => ({
        match: re`${START}(${keyword})${NAME_AHEAD}[ \t]+(${NAME})`,
        captures: captures(`storage.type.${keyword}`, scope),
      })),
      ...words([re`${START}const(?=[ \t]+func\b)`, 'storage.modifier']),
      declaration('const', NAME, 'variable.other.constant'),
      ...words([re`${START}(?:const|let|var)\b`, 'storage.type.variable']),
      ...[
        [re`mount(?=[ \t]*(?:\{|needs\b))`, 'mount'], [re`semantics(?=\()`, 'semantics'],
        [re`page(?=\([ \t]*(?:$|[\p{L}_]+:))`, 'page'],
        [re`spec${BRACE_AHEAD}`, 'spec'],
      ].map(([word, name]) => ({
        match: re`${STATEMENT}(${word})`,
        captures: captures(`storage.type.${name}`),
      })),
      ...words([re`${START}watch${VALUE_AHEAD}`, 'storage.type.watch']),
      {
        match: re`${STATEMENT}(?:(targets)${BRACE_AHEAD}|(route)(?=[ \t]*")|(window)${UPPER_AHEAD})`,
        captures: captures('keyword.other.targets', 'keyword.other.route', 'keyword.other.window'),
      },
    ],
  },

  // Keywords

  keywords: {
    patterns: [
      {
        name: 'meta.annotation.mosaic',
        begin: re`(@)(allow)(\()`,
        beginCaptures: captures('punctuation.definition.annotation', 'keyword.other.annotation', 'punctuation.section.parens.begin'),
        end: re`\)`,
        endCaptures: { 0: { name: 'punctuation.section.parens.end.mosaic' } },
        patterns: [
          { include: '#comments' }, { include: '#strings' },
          { match: re`[a-z_]+(?:\.[a-z_]+)*`, name: 'constant.other.warning.mosaic' },
        ],
      },
      {
        match: re`${START}(on)[ \t]+(${NAME})(?=[ \t]*(?:\(|=>|\{))`,
        captures: captures('keyword.other.on', 'entity.name.function.event'),
      },
      {
        match: re`${START}(go)[ \t]+${NOT_INFIX}(${LOWER})`,
        captures: captures('keyword.control.go', 'entity.name.label'),
      },
      {
        match: re`${START}(set)[ \t]+(${LOWER})(?=[ \t]*=(?!=))`,
        captures: captures('keyword.other.set', 'support.type.property-name'),
      },
      {
        match: re`${START}(impl)[ \t]+(${LOWER})`,
        captures: captures('keyword.other.impl', 'entity.name.namespace'),
      },
      {
        begin: re`${START}(with)[ \t]*(\{)`,
        beginCaptures: captures('keyword.other.with', 'punctuation.section.block.begin'),
        end: re`\}`,
        endCaptures: { 0: { name: 'punctuation.section.block.end.mosaic' } },
        patterns: include('#comments', '#argument', '$self'),
      },
      {
        // `-> Bytes count: size free: "pack_free"`, but not `private count: int`
        match: re`(?<=[\w?>)\]"] )(?<!private )(?:(count)(:)(?=[ \t]+[\p{L}\d(\-])|(free)(:)(?=[ \t]+"))`,
        captures: captures(
          'keyword.other.memory', 'punctuation.separator', 'keyword.other.memory', 'punctuation.separator',
        ),
      },
      { include: '#use' },
      {
        // `case call("a", b) => …`, which has no parameters although an arrow follows.
        name: 'meta.section.parens.mosaic',
        begin: re`${START}(case)[ \t]+(${LOWER})(\()(?=[^()]*(?:\([^()]*\)[^()]*)*["'][^\n]*=>)`,
        beginCaptures: captures('keyword.control.conditional', 'variable.other.enummember', 'punctuation.section.parens.begin'),
        end: re`\)|${TOP}`,
        endCaptures: { 0: { name: 'punctuation.section.parens.end.mosaic' } },
        patterns: include('#comments', '#argument', '#leading-case', '$self'),
      },
      {
        // `case ready(value) =>`: a name after `case` is nearly always a case, even without the dot.
        match: re`${START}(case)[ \t]+(${LOWER})(?=[ \t]*(?:[(|{]|=>|if\b))`,
        captures: captures('keyword.control.conditional', 'variable.other.enummember'),
      },
      ...words(
        [re`${START}(?:if|else|match|case)\b`, 'keyword.control.conditional'],
        // `template Primary for Button`, but `for item in items`
        [re`${START}for(?=[ \t]+(?:${LOWER}\.)*${UPPER})`, 'keyword.other.for'],
        [re`${START}(?:for|while|break|continue)\b`, 'keyword.control.loop'],
        [re`${START}(?:return|defer)\b`, 'keyword.control.flow'],
        [re`${START}(?:await|spawn)\b`, 'keyword.control.flow.async'],
        [re`${START}(?:in|is)\b`, 'keyword.operator.expression'],
        [re`${START}(?:export|async)\b`, 'storage.modifier'],
        [re`${START}(?:private|static|mutating|pure|intrinsic)${NAME_AHEAD}`, 'storage.modifier'],
        [re`${START}(?:bind|raw)${VALUE_AHEAD}`, 'storage.modifier'],
        [re`${START}when${VALUE_AHEAD}`, 'keyword.control.conditional'],
        [re`${START}expect(?:(?=\()|${VALUE_AHEAD})`, 'keyword.other.expect'],
        [re`${START}(?:forall|exists)${NAME_AHEAD}`, 'keyword.control.quantifier'],
        [re`${START}(?:render|provide|on)${NAME_AHEAD}`, 'keyword.other'],
        [re`${START}(?:given|assert|budget|vary|across|judge|verify)${VALUE_AHEAD}`, 'keyword.other'],
        [re`${START}(?:key|where)${VALUE_AHEAD}`, 'keyword.other'],
        [re`${START}keep(?=[ \t]+if\b)`, 'keyword.other'],
        [re`${START}needs${BRACE_AHEAD}`, 'keyword.other'],
        [re`(?<=[\w)}] )at(?=[ \t]+\()`, 'keyword.other'],
        // `budget self.memory <= 1mb on .phone`
        [re`(?<=[\w)%] )on(?=[ \t]+\.)`, 'keyword.other'],
      ),
    ],
  },
  /** `use Raised(2) for Button` */
  use: {
    patterns: [
      {
        match: re`${START}(use)[ \t]+((?:${NAME}\.)*)(${UPPER})`,
        captures: {
          1: { name: 'keyword.other.use.mosaic' },
          2: { patterns: words([NAME, 'entity.name.namespace'], [re`\.`, 'punctuation.separator']) },
          3: { name: 'support.class.component.mosaic' },
        },
      },
      ...words([re`${START}use${NAME_AHEAD}`, 'keyword.other.use']),
    ],
  },

  // Expressions

  /** `name:` */
  argument: {
    match: re`${START}(${NAME})\s*(:)`,
    captures: captures('entity.other.attribute-name', 'punctuation.separator.key-value'),
  },
  /** `.name` at the start of a line. Between brackets it stands alone, elsewhere it continues the line above. */
  'leading-case': {
    match: re`^\s*(\.)(${LOWER})`,
    captures: captures('variable.other.enummember', 'variable.other.enummember'),
  },
  expressions: {
    patterns: [
      // `(a: int, b) => …`. With a string or a character it is a pattern, `case (.get, "tags") => …`, or a call after an `if` in one.
      {
        begin: re`(?!\([^()"']*(?:\([^()"']*\)[^()"']*)*\(?[^()"']*["'])(?=\([^()]*(?:\([^()]*\)[^()]*)*\)\s*=>)`,
        end: re`(?<=\))|${TOP}`,
        patterns: include('#parameters'),
      },
      {
        match: re`${START}(${LOWER})(?=\s*=>)`,
        captures: captures('variable.parameter'),
      },

      // Members, before keywords: every word after a dot is a name.
      {
        match: re`${START}(${UPPER})(\.)(${LOWER})\b(?!\s*[(<.])`,
        captures: captures('entity.name.type', 'punctuation.accessor', 'variable.other.enummember'),
      },
      {
        match: re`(?:(?<=[\w)\]}"'?])|^\s*)(\??\.)(?:(${UPPER})${COMPONENT_AHEAD}|(${UPPER})|(${NAME})${CALL_AHEAD}|(${NAME})|(\d+))`,
        captures: captures(
          'punctuation.accessor', 'support.class.component', 'entity.name.type', 'entity.name.function.member',
          'variable.other.property', 'constant.numeric.index',
        ),
      },
      {
        match: re`(?<!\.)(\.)(${NAME})`,
        captures: captures('variable.other.enummember', 'variable.other.enummember'),
      },
    ],
  },
  names: {
    patterns: [
      {
        begin: re`(?<=\w)<(?=[\w\s<>,.?()\-]*>[ \t]*[({])`,
        beginCaptures: { 0: { name: 'punctuation.definition.typeparameters.begin.mosaic' } },
        end: '>',
        endCaptures: { 0: { name: 'punctuation.definition.typeparameters.end.mosaic' } },
        patterns: include('#types'),
      },
      ...words(
        [re`${START}self\b`, 'variable.language.self'],
        [re`${START}_\b`, 'variable.language.wildcard'],
        [re`\b${UPPER}${COMPONENT_AHEAD}`, 'support.class.component'],
        [re`\b${UPPER}`, 'entity.name.type'],
        [re`${START}${NAME}${CALL_AHEAD}`, 'entity.name.function'],
        [re`${START}${NAME}`, 'variable.other.readwrite'],
      ),
    ],
  },
  operators: {
    patterns: words(
      ['=>', 'storage.type.function.arrow'],
      [re`\?\?`, 'keyword.operator.coalesce'],
      [re`&&|\|\||!(?!=)`, 'keyword.operator.logical'],
      ['==|!=|<=|>=', 'keyword.operator.comparison'],
      [re`\.\.<?`, 'keyword.operator.range'],
      ['(?:<<|>>|[&|^])=', 'keyword.operator.assignment.compound'],
      ['<<|>>|[&|^]', 'keyword.operator.bitwise'],
      ['[<>]', 'keyword.operator.comparison'],
      [re`[+\-*/%]=`, 'keyword.operator.assignment.compound'],
      ['=', 'keyword.operator.assignment'],
      [re`[+\-*/%]`, 'keyword.operator.arithmetic'],
      [re`\?`, 'keyword.operator.optional'],
      [',', 'punctuation.separator'],
      [':', 'punctuation.separator.key-value'],
      [';', 'punctuation.terminator.statement'],
    ),
  },
};

/** `${…}` in a string. */
function interpolation(/** @type {string} */ begin) {
  return {
    name: 'meta.template.expression.mosaic',
    begin,
    beginCaptures: { 0: { name: 'punctuation.definition.template-expression.begin.mosaic' } },
    end: re`\}`,
    endCaptures: { 0: { name: 'punctuation.definition.template-expression.end.mosaic' } },
    patterns: include('$self'),
  };
}

export const grammar = {
  $schema: 'https://raw.githubusercontent.com/martinring/tmlanguage/master/tmlanguage.json',
  information_for_contributors: ['Written by build.mjs. Change that file, not this one.'],
  name: 'Mosaic',
  scopeName: 'source.mosaic',
  fileTypes: ['mos', 'mosaic'],
  patterns: include(
    '#comments', '#strings', '#expressions', '#declarations', '#members', '#keywords', '#literals', '#names',
    '#braces', '#parens', '#brackets', '#operators',
  ),
  repository,
};

/** Writes a file, or with `--check` complains when it isn't up to date. */
export function write(/** @type {string} */ path, /** @type {string} */ text) {
  if (!process.argv.includes('--check')) {
    writeFileSync(path, text);
  } else if (!existsSync(path) || readFileSync(path, 'utf8') !== text) {
    console.error(`${path} is out of date; run node ${process.argv[1]}`);
    process.exitCode = 1;
  }
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  write(fileURLToPath(new URL('mosaic.tmLanguage.json', import.meta.url)), `${JSON.stringify(grammar, null, 2)}\n`);
}
