// What fits the letters that somebody types, and texts with places to fill in.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { fitting, lettersIn } from '../page/match.js';
import { readSnippet } from '../page/snippet.js';

test('letters are found at the start of words and in a row', () => {
  for (const [typed, name, places] of [
    ['', 'x', []], ['row', 'Row', [0, 1, 2]], ['cl', 'count_letters', [0, 6]], ['ib', 'IconButton', [0, 4]], ['icbu', 'IconButton', [0, 1, 4, 5]],
    ['button', 'IconButton', [4, 5, 6, 7, 8, 9]], ['p2', 'plug_2', [0, 5]], ['text_m', 'text_muted', [0, 1, 2, 3, 4, 5]], ['textm', 'text_muted', [0, 1, 2, 3, 5]],
    ['.pl', '.plus', [0, 1, 2]], ['utton', 'Button', undefined], ['btn', 'Button', undefined], ['rows', 'Row', undefined], ['sas', 'surface_and_sunken', [0, 8, 12]],
  ]) assert.deepEqual(lettersIn(typed, name), places, `${typed} in ${name}`);
});

test('a name with very many equal letters takes no time', () => {
  const begun = performance.now();
  assert.equal(lettersIn(`${'a'.repeat(30)}b`, 'aA'.repeat(200)), undefined);
  assert.ok(performance.now() - begun < 200);
});

test('what begins with the letters comes first', () => {
  const named = names => names.map(searched => ({ searched })), shown = (names, typed) => fitting(named(names), typed).map(({ entry }) => entry.searched);
  assert.deepEqual(shown(['TextButton', 'button', 'Button', 'Bar'], 'Bu'), ['Button', 'button', 'TextButton']);
  assert.deepEqual(shown(['b', 'a'], ''), ['b', 'a']);
});

test('snippets', () => {
  for (const [snippet, margin, text, places] of [
    ['Button($0)', '', 'Button()', [[7, 7]]],
    ['if $0 {\n}', '    ', 'if  {\n    }', [[3, 3]]],
    ['for ${1:item} in ${2:items} {\n  $0\n}', '  ', 'for item in items {\n    \n  }', [[4, 8], [12, 17], [24, 24]]],
    ['cost \\$5 \\} $', '', 'cost $5 } $', [[11, 11]]],
    ['${1|start,end|}: $2', '', 'start: ', [[0, 5], [7, 7], [7, 7]]],
    ['$2 $1 $0 $1', '', '   ', [[1, 1], [0, 0], [2, 2]]],
    ['${1:a ${2:b} c}', '', 'a b c', [[0, 5], [2, 3], [5, 5]]],
    ['none', '  ', 'none', [[4, 4]]],
  ]) assert.deepEqual(readSnippet(snippet, margin), { text, places: places.map(([from, to]) => ({ from, to })) }, snippet);
});
