// Writes mosaic.sublime-syntax, here and for the formal specification, from the TextMate grammar. Sublime Text and
// Typst read TextMate's kind of rules in another notation.
//
//   node build.mjs [--check]

import { fileURLToPath } from 'node:url';
import { INTERPOLATED, TOP, grammar, write } from '../textmate/build.mjs';

/** Documentation. Rules over several lines and other languages are different here, so Markdown is reduced to this. */
const DOCUMENTATION = ['///(?!/)', '//!'].map(mark => [
  ['match', `(${mark}) ?`],
  ['captures', [['1', 'punctuation.definition.comment.mosaic']]],
  ['push', [
    [['meta_scope', 'comment.line.documentation.mosaic']],
    [['match', '$'], ['pop', true]],
    [['match', '`[^`]+`'], ['scope', 'markup.raw.inline.markdown']],
    [['match', re`\*\*[^*]+\*\*`], ['scope', 'markup.bold.markdown']],
  ]],
]);

function re(strings, ...values) {
  return String.raw(strings, ...values);
}

/** Typst's engine has no recursion, so here it is enough that some brace follows on the line. */
function pattern(/** @type {string} */ source) {
  const text = source.replace(INTERPOLATED, re`[^\n]*`).replace(TOP, '{{top}}');
  if (text.includes(re`\g<`)) throw new Error(`recursion in ${source}`);
  return text;
}

/** Scopes of groups. A group that has patterns of its own gets the scope of the first. */
function captured(captures) {
  const scopes = Object.entries(captures ?? {}).map(([group, { name, patterns }]) => [group, name ?? patterns[0].name]);
  if (scopes.length === 0) return [];
  return scopes[0][0] === '0' ? [['scope', scopes[0][1]]] : [['captures', scopes]];
}

/** Rules as lists of keys and values, in the order in which they are written. */
function rules(rule) {
  if (rule.include) return [[['include', rule.include === '$self' ? 'main' : rule.include.replace(/^#/, '')]]];
  if (rule.while) return [];
  if (rule.match) {
    const scope = rule.name && [['scope', rule.name]];
    return [[['match', pattern(rule.match)], ...(scope || []), ...captured(rule.captures)]];
  }
  if (!rule.begin) return rule.patterns.flatMap(rules);
  return [[
    ['match', pattern(rule.begin)],
    ...captured(rule.beginCaptures),
    ['push', [
      // Code in a string isn't text.
      ...(rule.name?.startsWith('meta.template') ? [[['clear_scopes', '1']]] : []),
      ...(rule.name ? [[['meta_scope', rule.name]]] : []),
      // The end is looked for before anything else.
      [['match', pattern(rule.end)], ...captured(rule.endCaptures), ['pop', true]],
      ...(rule.patterns ?? []).flatMap(rules),
    ]],
  ]];
}

const quote = value => (value === true ? 'true' : `'${String(value).replaceAll("'", "''")}'`);

/** YAML of a list of rules. */
function yaml(list, indent) {
  return list.map(rule => rule.map(([key, value], i) => {
    const start = `${indent}${i === 0 ? '- ' : '  '}${key}:`;
    if (key === 'captures') return [start, ...value.map(([group, scope]) => `${indent}    ${group}: ${scope}`)].join('\n');
    if (key === 'push') return `${start}\n${yaml(value, `${indent}    `)}`;
    if (key === 'match') return `${start} ${quote(value)}`;
    return `${start} ${value}`;
  }).join('\n')).join('\n');
}

const contexts = Object.entries({ main: { patterns: grammar.patterns }, ...grammar.repository }).map(([name, rule]) => {
  const list = [...(name === 'comments' ? DOCUMENTATION : []), ...rules(rule)];
  return `  ${name}:\n${yaml(list, '    ')}\n`;
});

const text = `%YAML 1.2
---
# Written by editors/sublime/build.mjs from the TextMate grammar. Change that one, not this file.
name: Mosaic
file_extensions:
  - mos
  - mosaic
scope: source.mosaic

variables:
  # A declaration at the very beginning of a line, which ends whatever is open.
  top: ${quote(TOP)}

contexts:
${contexts.join('\n')}`;

for (const path of ['mosaic.sublime-syntax', '../../spec/assets/mosaic.sublime-syntax']) {
  write(fileURLToPath(new URL(path, import.meta.url)), text);
}
