// Colors for programs. Mosaic comes from the grammar in `editors/prism`, so that the site and the editors agree. What reads that
// grammar is a small version of Prism's own algorithm, because the site is built without packages from others.

import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { runInNewContext } from 'node:vm';

/** A text in HTML. */
export const escape = text => text.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
/** A text in the quotes of an attribute. */
export const attribute = text => escape(text).replace(/"/g, '&quot;');

/**
 * The pieces of a program: texts, and `{ type, content }` where the content is a text or more pieces. What Prism calls greedy (texts
 * and comments, which can hold each other's signs) is looked for first and all at once, so that whatever begins first wins.
 */
function tokenize(text, grammar) {
  const { rest, ...own } = grammar;
  const rules = Object.entries({ ...own, ...rest }).flatMap(([type, patterns]) =>
    [patterns].flat().map(rule => {
      const { pattern, lookbehind, greedy, inside } = rule.pattern ? rule : { pattern: rule };
      return { type, search: new RegExp(pattern.source, pattern.flags.replace('g', '') + 'g'), lookbehind, greedy, inside };
    }),
  );
  const first = rules.filter(rule => rule.greedy);
  let pieces = cut(text, first);
  for (const rule of rules.filter(rule => !rule.greedy)) pieces = pieces.flatMap(piece => (typeof piece === 'string' ? cut(piece, [rule]) : [piece]));
  return pieces;
}

/** Takes what the rules find out of a text, from the start to the end. */
function cut(text, rules) {
  const out = [];
  let done = 0;
  const next = rules.map(() => undefined);
  const find = (rule, from) => {
    // As in Prism, a greedy rule sees what stands before, and every other only the rest of the text.
    const [seen, skipped] = rule.greedy ? [text, 0] : [text.slice(from), from];
    rule.search.lastIndex = from - skipped;
    for (let found; (found = rule.search.exec(seen)); ) {
      const start = skipped + found.index + (rule.lookbehind ? (found[1]?.length ?? 0) : 0);
      const end = skipped + found.index + found[0].length;
      if (start >= from && end > start) return { rule, start, end };
      rule.search.lastIndex = found.index + 1;
    }
    return { start: Infinity };
  };
  for (;;) {
    // What stands before the last find can be the start of the next one, but not a part of it.
    rules.forEach((rule, i) => (next[i] === undefined || next[i].start < done) && (next[i] = find(rule, done)));
    const best = next.reduce((a, b) => (b.start < a.start ? b : a), { start: Infinity });
    if (best.start === Infinity) break;
    if (best.start > done) out.push(text.slice(done, best.start));
    const inner = text.slice(best.start, best.end);
    out.push({ type: best.rule.type, content: best.rule.inside ? tokenize(inner, best.rule.inside) : inner });
    done = best.end;
  }
  if (done < text.length) out.push(text.slice(done));
  return out;
}

const words = text => new RegExp(`\\b(?:${text.split(' ').join('|')})\\b`);
const string = { pattern: /(["'`])(?:\\[^]|(?!\1)[^\\\n])*\1/, greedy: true };
const number = /\b(?:0x[\da-f]+|\d[\d_]*(?:\.\d+)?(?:[a-z]+|%)?)/i;
const comments = [{ pattern: /\/\*[^]*?\*\//, greedy: true }, { pattern: /(^|[^:])\/\/.*/, lookbehind: true, greedy: true }];
const like_c = keywords => ({
  comment: comments,
  string,
  keyword: words(keywords),
  'class-name': /\b\p{Lu}\w*\b/u,
  number,
});

/** The few other languages that the pages show. */
const languages = {
  sh: { comment: { pattern: /(^|\s)#.*/, lookbehind: true, greedy: true }, string, command: { pattern: /(^|[|&;]\s*|\n)[\w./-]+/, lookbehind: true, alias: 'function' }, argument: /\s--?[a-z][\w-]*/i },
  toml: { comment: { pattern: /#.*/, greedy: true }, 'class-name': /^\s*\[+[^\]\n]+\]+/m, string, argument: /^\s*[\w.-]+(?=\s*=)/m, boolean: /\b(?:true|false)\b/, number },
  json: { argument: { pattern: /"(?:\\.|[^"\\\n])*"(?=\s*:)/, greedy: true }, string, boolean: /\b(?:true|false|null)\b/, number },
  js: like_c('as async await break case catch class const continue default delete do else export extends finally for from function if import in instanceof interface let new null of return static super switch this throw true false try type typeof undefined var void while yield'),
  swift: like_c('actor any as associatedtype async await break case catch class continue default defer deinit do else enum extension false fileprivate final for func guard if import in init inout internal is let mutating nil open override private protocol public repeat return self some static struct subscript super switch throw throws true try typealias var weak where while'),
  c: like_c('auto break bool case char const continue default do double else enum extern false float for goto if inline int long nullptr register return short signed sizeof static struct switch true typedef union unsigned void volatile while'),
  rust: like_c('as async await break const continue crate dyn else enum extern false fn for if impl in let loop match mod move mut pub ref return self static struct super trait true type unsafe use where while'),
  kotlin: like_c('as break by class companion const continue data do else enum false final for fun if import in interface internal is it lateinit null object open operator out override package private protected public return sealed super suspend this throw true try typealias val var when where while'),
  css: { comment: { pattern: /\/\*[^]*?\*\//, greedy: true }, string, keyword: /@[\w-]+/, argument: /[\w-]+(?=\s*:)/, number, 'class-name': /[.#][\w-]+/ },
  html: { comment: { pattern: /<!--[^]*?-->/, greedy: true }, string, keyword: /<\/?[\w-]+|\/?>/, argument: /\s[\w-]+(?==)/ },
};
Object.assign(languages, {
  bash: languages.sh, shell: languages.sh, console: languages.sh, jsx: languages.js, tsx: languages.js, ts: languages.js, javascript: languages.js,
  typescript: languages.js, cpp: languages.c, h: languages.c, rs: languages.rust, kt: languages.kotlin,
});

/** The few classes that the style sheet knows. What isn't here has the color of the text. */
const classes = {
  comment: 'r', 'doc-comment': 'r', 'triple-quoted-string': 's', interpolation: '', keyword: 'k', self: 'k', boolean: 'k', constant: 'k', string: 's', char: 's', escape: 's', number: 'n', color: 'n',
  'enum-case': 'e', argument: 'a', declaration: 'd', 'function-declaration': 'd', 'class-name': 'h', function: 'u',
};

/**
 * Makes `(text, language, link?) => html`. `link` gets a name that begins with an upper-case letter and what stands before it,
 * and gives an address or nothing.
 * @param root The folder of the repository.
 */
export function highlighter(root) {
  const Prism = { languages: {} };
  runInNewContext(readFileSync(join(root, 'editors/prism/mosaic.js'), 'utf8'), { Prism });
  languages.mosaic = languages.mos = Prism.languages.mosaic;

  /** A flat list of texts with their class. */
  const flat = (pieces, name, out) => {
    for (const piece of [pieces].flat()) {
      if (typeof piece !== 'string') flat(piece.content, piece.type in classes ? classes[piece.type] : name, out);
      else if (out.length && (out.at(-1).name === name || !piece.trim()) && out.at(-1).name !== 'h') out.at(-1).text += piece;
      else out.push({ name: piece.trim() ? name : '', text: piece });
    }
    return out;
  };
  return (text, language = '', link) => {
    const grammar = languages[language.toLowerCase()];
    if (!grammar) return escape(text);
    let before = '';
    return flat(tokenize(text, grammar), '', [])
      .map(({ name, text }) => {
        const href = name === 'h' ? link?.(text, before) : undefined;
        before += text;
        const [, inner, space] = /^([^]*?)(\s*)$/.exec(text);
        if (href) return `<a class=h href="${attribute(href)}">${escape(inner)}</a>${space}`;
        return name ? `<i class=${name}>${escape(inner)}</i>${space}` : escape(text);
      })
      .join('');
  };
}

/**
 * Each line of colored code in an element of its own, which knows how far the line is indented. Where the window is too narrow for a
 * line, it goes on below its own beginning.
 */
export function lines(html) {
  let open = [];
  return html.split('\n').map(line => {
    const before = open.join('');
    for (const [tag, end] of line.matchAll(/<(\/)?\w+[^>]*>/g)) end ? open.pop() : (open = [...open, tag]);
    const after = open.map(tag => `</${/\w+/.exec(tag)[0]}>`).reverse().join('');
    const indent = Math.min(12, line.replace(/<[^>]+>/g, '').search(/\S|$/) & ~1);
    return `<span class=l${indent}>${before}${line}${after}\n</span>`;
  }).join('');
}
