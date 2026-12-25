// What the extension declares: files exist, and patterns do what they should.

import assert from 'node:assert/strict';
import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { before, test } from 'node:test';
import { loadLanguage } from '../../tree-sitter-mosaic/test/language.mjs';

const file = path => new URL(`../${path}`, import.meta.url);
const json = path => JSON.parse(readFileSync(file(path), 'utf8'));

const manifest = json('package.json');
const { contributes } = manifest;

/** A pattern of the language configuration: a string, or an object with flags. */
const pattern = p => (typeof p === 'string' ? new RegExp(p) : new RegExp(p.pattern, p.flags));

test('files it names exist', () => {
  const paths = [
    manifest.main,
    manifest.icon,
    ...contributes.languages.flatMap(l => [l.configuration, l.icon.light, l.icon.dark]),
    ...contributes.grammars.map(g => g.path),
    ...contributes.snippets.map(s => s.path),
    ...contributes.chatSkills.map(s => s.path),
  ];
  for (const path of paths) assert.ok(existsSync(file(path)), path);
});

test('commands are there, in the list and in the extension', () => {
  const source = readFileSync(file('src/extension.ts'), 'utf8');
  const registered = [...source.matchAll(/registerCommand\('([^']+)'/g)].map(([, name]) => name);
  assert.deepEqual(contributes.commands.map(({ command }) => command).sort(), registered.sort());
  const used = [...Object.values(contributes.menus).flat(), ...contributes.keybindings].map(({ command }) => command);
  assert.deepEqual(used.filter(name => !registered.includes(name)), []);
});

test('panels come back after the editor was closed', () => {
  const [, view] = /VIEW = '([^']+)'/.exec(readFileSync(file('src/preview.ts'), 'utf8'));
  assert.ok(manifest.activationEvents.includes(`onWebviewPanel:${view}`));
});

test('everything that the panel loads is in the package', () => {
  const packed = readFileSync(file('.vscodeignore'), 'utf8').split('\n');
  for (const [, name] of readFileSync(file('src/preview.ts'), 'utf8').matchAll(/address\('([^']+)'\)/g)) assert.ok(packed.includes(`!dist/${name}`), name);
});

test('it brings every guide, under its own name', () => {
  const names = readdirSync(file('../../skills/')).filter(name => existsSync(file(`../../skills/${name}/SKILL.md`)));
  assert.deepEqual(contributes.chatSkills.map(({ path }) => path.split('/').at(-2)).sort(), names.sort());
  // The editor leaves out a guide whose folder has another name, and says nothing.
  for (const { path } of contributes.chatSkills) {
    assert.equal(/^name: (.+)$/m.exec(readFileSync(file(path), 'utf8'))?.[1], path.split('/').at(-2));
  }
});

test('the scopes that semantic colors fall back to are in the grammar', () => {
  const grammar = readFileSync(file('syntaxes/mosaic.tmLanguage.json'), 'utf8');
  for (const { scopes } of contributes.semanticTokenScopes) {
    for (const [token, names] of Object.entries(scopes)) {
      for (const name of names) assert.ok(grammar.includes(`"${name}"`), `${token}: ${name}`);
    }
  }
});

test('problems are found in the output of mosaic check', () => {
  // As written by `text` in crates/mosaic_base/src/render.rs.
  const output = [
    'error[type.mismatch]: `width` needs `Extent`, but this is `int`',
    '  --> src/app.mos:12:9',
    '12 |   width: 320',
    '   |          ^^^ ',
    '  fix (certain): Write 320px',
    'warning[name.unused]: `a` is never used: [x]',
    ' --> C:\\ui\\a b.mos:3:1',
  ];
  const [{ owner, fileLocation, pattern: [head, place] }] = contributes.problemMatchers;
  // `autoDetect` looks at the disk first, and the editor forgets a problem that is still being looked up when the
  // program ends.
  assert.equal(fileLocation[0], 'relative');
  // With the name of the language client, a task would erase the problems from the server.
  assert.notEqual(owner, 'mosaic');
  const found = [];
  for (let i = 0; i + 1 < output.length; i++) {
    const [first, second] = [new RegExp(head.regexp).exec(output[i]), new RegExp(place.regexp).exec(output[i + 1])];
    if (!first || !second) continue;
    found.push([
      first[head.severity], first[head.code], first[head.message],
      second[place.file], second[place.line], second[place.column],
    ]);
  }
  assert.deepEqual(found, [
    ['error', 'type.mismatch', '`width` needs `Extent`, but this is `int`', 'src/app.mos', '12', '9'],
    ['warning', 'name.unused', '`a` is never used: [x]', 'C:\\ui\\a b.mos', '3', '1'],
  ]);
});

const language = json('language-configuration.json');

test('lines that open a bracket indent the next', () => {
  const { increaseIndentPattern, decreaseIndentPattern } = language.indentationRules;
  const [increase, decrease] = [pattern(increaseIndentPattern), pattern(decreaseIndentPattern)];
  for (const line of [
    'component A {', '  Row(', '  let a = [', '  ) {', '  } else {', '  Button("Save",', '  Link(to: "https://a.b") {',
    '  Row(gap: 4px, // why (', '  on click => { // {', '  Text("a {", x: [1, 2], y: f(',
  ]) assert.match(line, increase);
  for (const line of [
    '', 'component A { }', '  f(a, b)', '  // f(', '  let a = "{"', '  let a = "(" // (', '  a / (b)', '  /* { */', '  }',
  ]) assert.doesNotMatch(line, increase);
  for (const line of ['}', '  })', '    ],', '  ) {']) assert.match(line, decrease);
  for (const line of ['f()', '  a }', '{']) assert.doesNotMatch(line, decrease);
});

test('indentation of a very long line is decided quickly', () => {
  const increase = pattern(language.indentationRules.increaseIndentPattern);
  const start = performance.now();
  increase.test(`${'f(['.repeat(2000)}"`);
  assert.ok(performance.now() - start < 500, `${performance.now() - start} ms`);
});

test('Enter continues documentation, not other comments', () => {
  const [item, module] = language.onEnterRules.map(rule => pattern(rule.beforeText));
  assert.match('  /// Adds', item);
  assert.match('///', item);
  assert.doesNotMatch('//// line', item);
  assert.doesNotMatch('// note', item);
  assert.doesNotMatch('let a = 1 /// no', item);
  assert.match('//! About', module);
});

test('double-clicking selects whole words', () => {
  const words = text => text.match(new RegExp(language.wordPattern.pattern, `g${language.wordPattern.flags}`));
  assert.deepEqual(words('höhe_2: 1_000.5px, #1a73e8, 50%, a.b2'), ['höhe_2', '1_000.5px', '#1a73e8', '50%', 'a', 'b2']);
});

let parser;
before(async () => ({ parser } = await loadLanguage()));

/** Fills in a snippet with its own suggestions. */
function filled(body) {
  const values = new Map();
  let text = [body].flat().join('\n');
  const inner = /\$\{(\d+)(?::((?:[^${}\\]|\\.)*)|\|([^,|]*)[^|]*\|)?\}|(?<!\\)\$(\d+)/g;
  while (inner.test(text)) {
    text = text.replace(inner, (_, number, value, choice, plain) => {
      const given = value ?? choice;
      if (given !== undefined) values.set(number, given);
      return given ?? values.get(number ?? plain) ?? '';
    });
  }
  return text.replace(/\\(.)/g, '$1');
}

/** Around a snippet that isn't a declaration. */
const PLACES = [
  text => text,
  text => `component A {\n${text}\n}`,
  text => `component A {\n  Row(${text})\n}`,
];

test('snippets are Mosaic', async t => {
  for (const [name, { prefix, body }] of Object.entries(json('snippets.json'))) {
    await t.test(name, () => {
      const text = filled(body);
      assert.doesNotMatch(text, /\$\{\d/);
      const fits = PLACES.some(place => {
        const tree = parser.parse(place(text));
        const { hasError } = tree.rootNode;
        tree.delete();
        return !hasError;
      });
      assert.ok(fits, text);
      for (const word of [prefix].flat()) assert.match(word, /^[a-z ]+$/);
    });
  }
});
