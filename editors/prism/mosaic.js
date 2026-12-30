// Mosaic for Prism. Load it after Prism itself, or call it: `require('./mosaic.js')(Prism)`.

(function (define) {
  if (typeof module !== 'undefined' && module.exports) module.exports = define;
  if (typeof Prism !== 'undefined') define(Prism);
})(function (Prism) {
  var WORD = /[\p{L}\p{N}_]/u.source;
  var NAME = '[\\p{L}_]' + WORD + '*';
  var UPPER = '\\p{Lu}' + WORD + '*';
  var LOWER = '(?!\\p{Lu})' + NAME;
  /** Not in the middle of a word or after a dot. */
  var START = '(?<![\\p{L}\\p{N}_.$])';
  var END = '(?!' + WORD + ')';
  /** Type arguments in a call. */
  var ARGUMENTS = '(?:<[\\p{L}\\p{N}_\\s<>,.?()\\-]{0,200}>)?';

  // Most words are keywords only before what they belong to: `state n = 0`, but `state.count`.
  var NOT_INFIX = '(?!(?:as|case|else|for|in|is)' + END + ')';
  // `case theme if x` has a name.
  var NAME_AHEAD = '(?=[ \\t]+' + NOT_INFIX + '(?!if' + END + '|(?:key|where)[ \\t]+[\\p{L}_])[\\p{L}_])';
  var VALUE_AHEAD = '(?=[ \\t]+(?:' + NOT_INFIX + '[\\p{L}_\\d"\'#(\\[]|\\.(?!\\.)|-(?![\\s=>])|!(?!=)))';

  function anyOf(words) {
    return '(?:' + words.split(' ').join('|') + ')';
  }

  function pattern(source, options) {
    return Object.assign({ pattern: new RegExp(source, 'u') }, options);
  }

  var keywords = [
    anyOf('async await break case const continue defer else enum export extend for func if import in is let match ' +
      'return spawn struct trait var while') + END + '(?!\\s*:)',
    '(?<=(?:^|' + WORD + ')[ \\t]+)as(?=[ \\t]+' + NOT_INFIX + '(?:$|[\\p{L}_]))',
    anyOf('across app component computed consume context draw event exists explore forall gesture go impl intrinsic ' +
      'kernel layout mutating on out platform private property provide pure render service state static template theme type ' +
      'use vary window') + NAME_AHEAD,
    anyOf('assert bind budget expect given judge key raw verify when where') + VALUE_AHEAD,
    anyOf('needs spec targets with') + '(?=[ \\t]*\\{)',
    'mount(?=[ \\t]*(?:\\{|needs' + END + '))',
    'expect(?=\\()',
    'set(?=[ \\t]+' + NAME + '[ \\t]*=)',
    'watch(?=[ \\t]+(?:\\(|' + NOT_INFIX + '[\\p{L}_]))',
    '(?:page|semantics)(?=\\([\\p{L}_]+:)',
    '(?<=(?:^|[\\n{;])[ \\t]*)reference(?=[ \\t]*(?:\\{|=(?:\\s|$)))',
    'keep(?=[ \\t]+(?:if' + END + '|' + NAME + '[ \\t]*:))',
    'at(?=[ \\t]+\\()',
    'on(?=[ \\t]+\\.)',
    // Before a name or a string that has become a token of its own by now, or after one.
    anyOf('app assert component computed draw enum event expect explore func gesture given judge kernel key layout on platform ' +
      'property raw route service state struct template test theme trait type verify when') + '(?=[ \\t]+$)',
    'extern(?=[ \\t]+' + LOWER + '[ \\t]+$)',
    '(?<=(?:^|' + WORD + ')[ \\t]+)(?:close|cancel)(?=:[ \\t]+' + NAME + ')',
    // `-> Bytes count: size free: "pack_free"`. After `out` a new text begins, and so `out count: int` has a name.
    '(?<=[\\p{L}\\p{N}_?>)\\]][ \\t]+)(?:count(?=:[ \\t]+[\\p{L}_\\d(\\-])|free(?=:[ \\t]+$))',
    '(?<=^[ \\t]+)close(?=[ \\t]+' + NAME + '[ \\t]*(?:\\n|$))'
  ];

  // Code in `${…}` may hold strings that hold code, and comments hold comments. Expressions can't count, so four levels
  // are written out. The alternatives begin differently, which keeps the search short when something isn't closed.
  var plain = '[^"\'{}/]|\\/(?!\\*)|\\/\\*[^]{0,500}?\\*\\/|\'(?:\\\\.|[^\'\\\\\\n])*\'';
  var code = '(?:' + plain + ')*';
  var comment = '[^*/]|\\*(?!\\/)|\\/(?!\\*)';
  for (var i = 0; i < 4; i++) {
    code = '(?:' + plain + '|\\{' + code + '\\}|"(?:\\\\.|[^"\\\\$\\n]|\\$(?!\\{)|\\$\\{' + code + '\\})*")*';
    comment = '[^*/]|\\*(?!\\/)|\\/(?!\\*)|\\/\\*(?:' + comment + ')*\\*\\/';
  }
  var line = code.replaceAll('[^"\'{}/]', '[^"\'{}/\\n]').replaceAll('[^]{', '[^\\n]{');

  var interpolation = {
    // `\\$name` is a backslash and a name.
    pattern: new RegExp('((?:^|[^\\\\])(?:\\\\\\\\)*)(?:\\$\\{' + code + '\\}|\\$' + NAME + ')', 'u'),
    lookbehind: true,
    inside: {
      'interpolation-punctuation': { pattern: /^\$\{?|\}$/, alias: 'punctuation' },
      rest: null
    }
  };
  var inString = {
    interpolation: interpolation,
    escape: { pattern: /\\(?:u\{[0-9a-fA-F]*\}|[^])/, alias: 'constant' }
  };

  var mosaic = {
    'doc-comment': {
      pattern: /(^|[^\\:])\/\/[/!](?!\/).*/,
      lookbehind: true,
      greedy: true,
      alias: 'comment',
      inside: { code: /`[^`\n]+`/ }
    },
    comment: [
      { pattern: new RegExp('\\/\\*(?:' + comment + ')*(?:\\*\\/|$)'), greedy: true },
      { pattern: /\/\/.*/, greedy: true }
    ],
    'raw-string': { pattern: /(#+)(?:"""[^]*?"""|"(?!"")[^\n]*?")\1/, greedy: true, alias: 'string' },
    'triple-quoted-string': {
      pattern: new RegExp('"""(?:\\\\[^]|(?!""")[^\\\\$]|\\$(?!\\{)|\\$\\{' + code + '\\})*"""'),
      greedy: true,
      alias: 'string',
      inside: inString
    },
    string: {
      // One without its end stops at the line break, and an interpolation without its end is text.
      pattern: new RegExp('"(?:\\\\.|[^"\\\\$\\n]|\\$(?!\\{' + line + '\\})|\\$\\{' + line + '\\})*(?:"|$)', 'm'),
      greedy: true,
      inside: inString
    },
    char: { pattern: /'(?:\\(?:u\{[0-9a-fA-F]*\}|.)|[^'\\\n]+)'/, greedy: true, alias: 'string' },
    annotation: { pattern: /@allow(?=\()/, alias: 'keyword' },
    // The name of a warning, whose words are none of the language.
    'warning-name': { pattern: /(@allow\(\s*)[a-z_.]+/, lookbehind: true, alias: 'symbol' },
    declaration: pattern(
      '(' + START + anyOf('app component draw enum explore gesture layout platform service struct template theme trait ' +
        'type') + '[ \\t]+)' + UPPER,
      { lookbehind: true, alias: 'class-name' }
    ),
    'function-declaration': [
      pattern(
        '(' + START + '(?:func|kernel|(?:event|on)(?=[ \\t]+' + NOT_INFIX + '[\\p{L}_]))[ \\t]+)' + NAME,
        { lookbehind: true, alias: 'function' }
      ),
      // `func +(other: Money)`
      pattern('(' + START + 'func[ \\t]+)[-+*/%&|^!](?=[ \\t]*\\()', { lookbehind: true, alias: 'function' })
    ],
    // Two words that are keywords before the same brackets elsewhere.
    'case-name': pattern('(' + START + 'case[ \\t]+)(?:page|semantics)(?=\\()', { lookbehind: true, alias: 'function' }),
    // The same for two that are keywords behind the name of a foreign type.
    'declared-name': pattern(
      '(' + START + anyOf('computed const let property state var') + '[ \\t]+)(?:close|cancel)(?=\\s*:)',
      { lookbehind: true, alias: 'attr-name' }
    ),
    keyword: pattern(START + '(?:' + keywords.join('|') + ')'),
    boolean: pattern(START + '(?:false|true)' + END + '(?!\\s*:)'),
    constant: pattern(START + 'none' + END + '(?!\\s*:)'),
    self: pattern(START + 'self' + END, { alias: 'keyword' }),
    argument: pattern(START + NAME + '(?=\\s*:)', { alias: 'attr-name' }),
    color: { pattern: /#[0-9a-fA-F]{3,8}\b/, alias: 'number' },
    number: pattern(
      '(?<![\\p{L}\\p{N}_$]|[^.]\\.)(?:0x[0-9a-fA-F_]+|0b[01_]+|\\d[\\d_]*(?:\\.\\d[\\d_]*)?(?:[eE][+-]?\\d+)?(?:%|' + NAME + ')?)',
      { inside: { unit: pattern('(\\d)(?!x[\\da-fA-F]|b[01]|[eE][+-]?\\d)(?:%|\\p{L}' + WORD + '*)$', { lookbehind: true }) } }
    ),
    // `.center`, but not the member in `a.center`, `f().x`, `a?.b` or `"text".count`, whose string is a token already.
    'enum-case': pattern('(?<=[^\\p{L}\\p{N}_)\\]?.}])\\.' + LOWER, { alias: 'symbol' }),
    'class-name': [
      pattern('(?<![\\p{L}\\p{N}_$])' + UPPER),
      pattern('(?<=[:<(,=>?][ \\t]*)(?:bool|bytes|char|px|string|void|u?int(?:8|16|32|64)?|float(?:2|3|4|32|64)?)' + END +
        '(?![ \\t]*[:.(])', { alias: 'builtin' })
    ],
    function: pattern('(?<![\\p{L}\\p{N}_$])' + LOWER + '(?=' + ARGUMENTS + '\\()'),
    operator: /=>|->|\.\.<?|\?\?|&&|\|\||<<=?|>>=?|[-+*/%=!<>&|^]=?|\?/,
    punctuation: /[{}[\]();,.:]/
  };
  interpolation.inside.rest = mosaic;

  Prism.languages.mosaic = Prism.languages.mos = mosaic;
});
