/*
Language: Mosaic
Description: A language for user interfaces
Website: https://github.com/jay3332/mosaic
Category: common, web
*/

/** @type {import('highlight.js').LanguageFn} */
export default function mosaic(hljs) {
  const re = String.raw;
  const WORD = re`[\p{L}\p{N}_]`;
  const NAME = re`[\p{L}_]${WORD}*`;
  const PRIMITIVE = '(?:bool|bytes|char|px|string|void|u?int(?:8|16|32|64)?|float(?:2|3|4|32|64)?)';
  const UPPER = re`\p{Lu}${WORD}*`;
  const LOWER = re`(?!\p{Lu})${NAME}`;
  /** Not in the middle of a word or after a dot. */
  const START = re`(?<![\p{L}\p{N}_.$])`;
  const END = re`(?!${WORD})`;
  /** Type arguments in a call. */
  const ARGUMENTS = re`(?:<[\p{L}\p{N}_\s<>,.?()\-]{0,200}>)?`;

  // Most words are keywords only before what they belong to: `state n = 0`, but `state.count`.
  const NOT_INFIX = re`(?!(?:as|case|else|for|in|is)${END})`;
  // `case theme if x` has a name.
  const NAME_AHEAD = re`(?=[ \t]+${NOT_INFIX}(?!if${END}|(?:key|where)[ \t]+[\p{L}_])[\p{L}_])`;
  const VALUE_AHEAD = re`(?=[ \t]+(?:${NOT_INFIX}[\p{L}_\d"'#(\[]|\.(?!\.)|-(?![\s=>])|!(?!=)))`;
  const anyOf = words => `(?:${words.replaceAll(' ', '|')})`;
  const keywords = [
    anyOf('async await break case const continue defer else enum export extend for func if import in is let match '
      + 'return spawn struct trait var while') + re`${END}(?!\s*:)`,
    re`(?<=${WORD}[ \t]+)as(?=[ \t]+${NOT_INFIX}[\p{L}_])`,
    anyOf('across app component computed consume context draw event exists explore forall gesture go impl intrinsic '
      + 'kernel layout mutating on out platform private property provide pure render service state static template theme type '
      + 'use vary window') + NAME_AHEAD,
    anyOf('assert bind budget expect given judge key raw verify when where') + VALUE_AHEAD,
    anyOf('needs spec targets with') + re`(?=[ \t]*\{)`,
    re`mount(?=[ \t]*(?:\{|needs${END}))`,
    anyOf('route test') + re`(?=[ \t]+")`,
    re`extern(?=[ \t]+${LOWER}[ \t]+")`,
    re`expect(?=\()`,
    re`set(?=[ \t]+${NAME}[ \t]*=)`,
    re`watch(?=[ \t]+(?:\(|${NOT_INFIX}[\p{L}_]))`,
    re`(?<!case[ \t]+)(?:page|semantics)(?=\([\p{L}_]+:)`,
    re`(?<=(?:^|[{;])[ \t]*)reference(?=[ \t]*(?:\{|=(?:\s|$)))`,
    re`(?<=^[ \t]*type[ \t]+${UPPER}[ \t]+(?:=[ \t]*"[^"\n]*"[ \t]+)?(?:(?:close|cancel):[ \t]*${NAME}[ \t]+)?)(?:close|cancel)${END}`,
    // `-> Bytes count: size free: "pack_free"`, but not `out count: int`
    re`(?:count(?=:[ \t]+[\p{L}_\d(\-])|free(?=:[ \t]+"))(?<=[\p{L}\p{N}_?>)\]"][ \t]+(?:count|free))`
      + re`(?<!${START}(?:computed|const|context|keep|let|mutating|out|private|property|state|var)[ \t]+(?:count|free))`,
    re`keep(?=[ \t]+(?:if${END}|${NAME}[ \t]*:))`,
    re`at(?=[ \t]+\()`,
    re`on(?=[ \t]+\.)`,
  ];

  const CODE = [];
  const interpolation = begin => ({ scope: 'subst', begin, end: /\}/, contains: CODE });
  const TEXT = [
    { scope: 'char.escape', match: /\\(?:u\{[0-9a-fA-F]*\}|.)/ },
    { scope: 'subst', match: re`\$${NAME}` },
  ];
  const STRING = {
    scope: 'string',
    variants: [
      { match: /(#+)(?:"""[^]*?"""|"(?!"")[^\n]*?")\1/ },
      { begin: /"""/, end: /"""/, contains: [...TEXT, interpolation(/\$\{/)] },
      // One without its end stops at the line break, and so does an interpolation: then it is text.
      { begin: /"/, end: /"|$/, contains: [...TEXT, interpolation(/\$\{(?=[^\n]*\})/)] },
      { begin: /'(?:\\(?:u\{[0-9a-fA-F]*\}|.)|[^'\\\n]+)'/ },
    ],
  };

  CODE.push(
    hljs.COMMENT(/\/\/[/!](?!\/)/, /$/, { contains: [{ scope: 'code', match: /`[^`\n]+`/ }] }),
    hljs.COMMENT(/\/\//, /$/),
    hljs.COMMENT(/\/\*/, /\*\//, { contains: ['self'] }),
    STRING,
    { match: [/@allow(?=\()/, /\(\s*/, /[a-z_.]+/], scope: { 1: 'meta', 3: 'symbol' } },
    {
      match: [
        START + anyOf('app component draw enum explore gesture layout platform service struct template theme trait '
          + 'type'),
        /[ \t]+/,
        UPPER,
      ],
      scope: { 1: 'keyword', 3: 'title.class' },
    },
    {
      match: [re`${START}(?:func|kernel|(?:event|on)(?=[ \t]+${NOT_INFIX}[\p{L}_]))`, /[ \t]+/, NAME],
      scope: { 1: 'keyword', 3: 'title.function' },
    },
    // `func +(other: Money)`
    {
      match: [`${START}func`, /[ \t]+/, /[-+*/%&|^!](?=[ \t]*\()/],
      scope: { 1: 'keyword', 3: 'title.function' },
    },
    { scope: 'keyword', match: `${START}(?:${keywords.join('|')})` },
    { scope: 'literal', match: re`${START}(?:false|none|true)${END}(?!\s*:)` },
    { scope: 'variable.language', match: `${START}self${END}` },
    { match: [START + NAME, /\s*:/], scope: { 1: 'attr' } },
    { scope: 'number', match: /#[0-9a-fA-F]{3,8}\b/ },
    {
      scope: 'number',
      match: re`(?<![\p{L}\p{N}_$]|[^.]\.)(?:0x[0-9a-fA-F_]+|0b[01_]+|\d[\d_]*(?:\.\d[\d_]*)?(?:[eE][+-]?\d+)?(?:%|${NAME})?)`,
    },
    // `.center`, but not the member in `a.center`, `f().x`, `a?.b` or `"text".count`.
    { scope: 'variable.constant', match: re`(?<![\p{L}\p{N}_)\]?."'}])\.${LOWER}` },
    { scope: 'title.class', match: re`(?<!\$)${UPPER}(?=${ARGUMENTS}(?:\(|[ \t]*\{))` },
    { scope: 'type', match: re`(?<!\$)${UPPER}` },
    {
      scope: 'type',
      match: re`(?<=[:<(,=>?][ \t]*)${PRIMITIVE}${END}(?![ \t]*[:.(])`,
    },
    { scope: 'title.function', match: re`${LOWER}(?=${ARGUMENTS}\()` },
    // A name is passed over as a whole, so that its end isn't taken for a word.
    { match: NAME },
    // Braces are counted, for the end of an interpolation.
    { begin: /\{/, end: /\}/, contains: CODE },
  );

  return { name: 'Mosaic', aliases: ['mos'], unicodeRegex: true, contains: CODE };
}
