// `vault` of std/core/secrets.mos: a page has none, and a test has one in memory. Built with DEV, which says so.
import * as m from 'mosaic';
import { same, test } from './check.js';
import { program, until } from './page.js';

const { child, start, turn } = m;
/** What a task gives. */
const result = async steps => {
  let o, done = false, value;
  program(up => { o = child(up), o._n = document.createElement('div'); return o });
  turn(() => start(o, function* () { value = yield* steps(), done = true }()));
  await until(() => done);
  return [value.$what, value.$text];
};

test('a page keeps no secrets, and says so', async () => {
  const lines = [], real = console.warn;
  console.warn = line => lines.push(line);
  const told = [await result(() => m.noVault('a')), await result(() => m.noVault('a', 'tok_4f9a81'))];
  console.warn = real;
  same(told, [[3, ''], [3, '']]);
  same(lines.every(line => line.startsWith('secrets.unsupported: ') && !line.includes('tok_')), true, lines);
  same(lines.length, 2);
});

test('a state with what is in a field for passwords is known', () => {
  const field = document.body.appendChild(document.createElement('input'));
  field.type = 'password', field.value = 'hun"ter2';
  same([m.hasPassword('it is hun"ter2'), m.hasPassword([3, 'x'], '{"word":"hun\\"ter2"}'), m.hasPassword('hunter')], [true, true, false]);
  // Its button shows it.
  field.type = 'text', same(m.hasPassword('hun"ter2'), false), field.setAttribute('autocomplete', 'new-password'), same(m.hasPassword('hun"ter2'), true);
  field.value = 'da', same([m.hasPassword('da'), m.hasPassword('Ada')], [true, false]);
  field.value = '', same(m.hasPassword(''), false);
  field.remove();
});
