// What an editor asks, answered by the module: hover, definitions, completion and signatures, most of all in programs that aren't finished.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { open } from '../compiler/module.js';

const module = new WebAssembly.Module(readFileSync(new URL('../mosaic.wasm', import.meta.url)));
const example = name => readFileSync(new URL(`../../examples/${name}.mos`, import.meta.url), 'utf8');

/** @param {string} text @param {number} at */
const position = (text, at) => ({ line: text.slice(0, at).split('\n').length - 1, character: at - text.lastIndexOf('\n', at - 1) - 1 });

/** Asks about the place of `‸` in a file of the program. */
const about = (compiler, method, text, { path = 'main.mos', others = {}, ...more } = {}) => {
  const at = text.indexOf('‸'), whole = text.replace('‸', '');
  const files = Object.entries({ ...others, [path]: whole }).map(([path, text]) => ({ path, text }));
  return said(compiler, `textDocument/${method}`, { textDocument: { uri: `play:///${path}` }, position: position(whole, at), ...more }, files);
};
const said = (compiler, method, params, files) => {
  const answer = compiler.ask({ do: 'ask', files, message: { jsonrpc: '2.0', id: 'a', method, params } });
  assert.equal(answer.ok, true);
  assert.equal(answer.said.length, 1);
  assert.equal(answer.said[0].id, 'a');
  assert.equal(answer.said[0].error, undefined, JSON.stringify(answer.said[0].error));
  return answer.said[0].result;
};
const labels = ({ items }) => items.map(item => item.label);

test('the first question of a module can be any', () => {
  const text = 'export func twice(n: int) -> int = n * 2\nconst a = tw‸ice(2)\n';
  assert.match(about(open(module), 'hover', text).contents.value, /func twice\(n: int\) -> int/);
  assert.deepEqual(about(open(module), 'definition', text), [{ uri: 'play:///main.mos', range: { start: { line: 0, character: 12 }, end: { line: 0, character: 17 } } }]);
  assert.equal(labels(about(open(module), 'completion', text.replace('tw‸ice(2)', 'tw‸')))[0], 'twice');
  assert.equal(about(open(module), 'signatureHelp', text.replace('tw‸ice(2)', 'twice(‸')).signatures[0].label, 'twice(n: int) -> int');
  assert.ok(open(module).ask({ do: 'version' }).requests.includes('ask'));
});

test('files of the program and of the library', () => {
  const compiler = open(module), others = { 'parts/row.mos': '/// One line.\nexport component Row_of(text: string) { Text(text) }\n' };
  const text = 'import parts.row.{Row_of}\n\ncomponent App { Row‸_of(text: "a") }\n';
  assert.match(about(compiler, 'hover', text, { others }).contents.value, /One line\./);
  const [{ uri, range }] = about(compiler, 'definition', text, { others });
  assert.equal(uri, 'play:///parts/row.mos');
  assert.deepEqual(range.start, { line: 1, character: 17 });
  const [button] = about(compiler, 'definition', 'component App { But‸ton() { "a" } }\nimport std.ui.{Button}\n');
  assert.equal(button.uri, 'mosaic-std:/ui/buttons.mos');
  const { text: source } = said(compiler, 'workspace/textDocumentContent', { uri: button.uri });
  assert.match(source.split('\n')[button.range.start.line].slice(button.range.start.character), /^Button/);
  assert.match(said(compiler, 'textDocument/hover', { textDocument: { uri: button.uri }, position: button.range.start }).contents.value, /component Button/);
});

test('hover and completion have the documentation of the library', () => {
  const compiler = open(module);
  // Also before it is imported: then the card says from where.
  for (const more of ['import std.ui.{Button}\n', '']) assert.match(about(compiler, 'hover', `component App { But‸ton() { "a" } }\n${more}`).contents.value, /component Button.*\n\n\w+.*From `std\.ui`/s);
  const { items } = about(compiler, 'completion', 'component App { Butt‸ }\n'), button = items.find(item => item.label === 'Button');
  const { documentation } = said(compiler, 'completionItem/resolve', button);
  assert.equal(documentation.kind, 'markdown');
  assert.match(documentation.value, /\n\n\w+/);
});

test('messages that are wrong', () => {
  const compiler = open(module), ask = message => compiler.ask({ do: 'ask', files: [{ path: 'main.mos', text: '' }], message });
  assert.match(compiler.ask({ do: 'ask' }).error, /`message` is missing/);
  assert.deepEqual(ask({ method: 'initialized' }), { ok: true, said: [] });
  assert.equal(ask({ id: 1 }).said[0].error.code, -32600);
  assert.equal(ask({ id: 1, method: 'textDocument/hover', params: { textDocument: { uri: 'play:///other.mos' } } }).said[0].error.code, -32602);
  assert.equal(ask({ id: 1, method: 'textDocument/other' }).said[0].error.code, -32601);
  // A place behind the end is the end.
  assert.equal(ask({ id: 1, method: 'textDocument/hover', params: { textDocument: { uri: 'play:///main.mos' }, position: { line: 99, character: 99 } } }).said[0].result, null);
});

test('an answer is about the text that comes with it, whatever was checked before', () => {
  const compiler = open(module), text = type => `func made() -> ${type} = [‸one]\nconst one = 1\n`;
  for (const type of ['List<int>', 'Set<int>', 'List<int>']) {
    assert.match(about(compiler, 'hover', text(type).replace('‸', '').replace('made', 'ma‸de')).contents.value, new RegExp(type));
    compiler.ask({ do: 'check', files: [{ path: 'main.mos', text: text(type).replace('‸', '') }] });
    assert.match(about(compiler, 'hover', text(type).replace('‸', '').replace('made', 'ma‸de')).contents.value, new RegExp(type));
  }
  // `fix` and `format` change the texts, too.
  compiler.ask({ do: 'format', files: [{ path: 'main.mos', text: 'const   a = 1\nconst b = a\n' }] });
  const message = { id: 1, method: 'textDocument/hover', params: { textDocument: { uri: 'play:///main.mos' }, position: { line: 0, character: 6 } } };
  assert.match(compiler.ask({ do: 'ask', message }).said[0].result.contents.value, /const a: int/);
});

test('while a program is typed from its first letter to its last', () => {
  const compiler = open(module), text = example('counter'), declared = text.indexOf('step: int') + 1;
  for (let at = 0; at <= text.length; at += 3) {
    const written = `${text.slice(0, at)}‸`;
    about(compiler, 'completion', written);
    about(compiler, 'signatureHelp', written);
    // What stands above goes on being known, whatever isn't closed.
    if (at > declared + 10) assert.match(about(compiler, 'hover', `${text.slice(0, declared)}‸${text.slice(declared, at)}`).contents.value, /property step: int/, text.slice(0, at));
  }
});
