// Programs in addresses, and what is no program.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { deflateSync } from 'node:zlib';
import { AddressError, MOST_PACKED, MOST_TEXT, pack, unpack } from '../page/address.js';

const read = name => readFileSync(new URL(`../../examples/${name}.mos`, import.meta.url), 'utf8');
const wrong = words => error => (assert.ok(error instanceof AddressError, String(error)), assert.match(error.message, words), true);

test('there and back', async () => {
  for (const text of ['', 'a', '\n', '😀 é 日本\n', read('todo'), read('counter')]) {
    const packed = await pack(text);
    assert.match(packed, /^1\.[\w-]*$/);
    assert.equal(await unpack(packed), text);
  }
  const packed = await pack(read('todo'));
  // About half as long, although it is written in letters that an address can have.
  assert.ok(packed.length < read('todo').length * 0.6, String(packed.length));
});

test('100 kB', async () => {
  const names = ['darkroom', 'glass', 'sketch', 'settings', 'todo', 'chat', 'album'];
  const text = names.map(read).join('// 😀 é 日本\n').repeat(3).slice(0, 100_000);
  assert.equal(text.length, 100_000);
  assert.equal(await unpack(await pack(text)), text);
});

test('without compression', async () => {
  const { CompressionStream, DecompressionStream } = globalThis;
  delete globalThis.CompressionStream;
  const plain = await pack('a = "é"');
  assert.match(plain, /^0\./);
  assert.equal(await unpack(plain), 'a = "é"');
  delete globalThis.DecompressionStream;
  assert.equal(await unpack(plain), 'a = "é"');
  await assert.rejects(unpack('1.abc'), wrong(/too old/));
  Object.assign(globalThis, { CompressionStream, DecompressionStream });
  assert.equal(await unpack(plain), 'a = "é"');
});

test('what is broken', async () => {
  const good = await pack(read('counter'));
  for (const packed of ['', 'x', '1', 'section-2', '.abc', '1a.b']) await assert.rejects(unpack(packed), wrong(/no program/));
  for (const packed of ['1.', '1.*', '1.%F0', '1.AAAA', good.slice(0, -20), good.slice(0, 40), `1.${good.slice(9)}`, '0.*', '0.gICA']) await assert.rejects(unpack(packed), wrong(/can't be read/), packed.slice(0, 30));
  // One letter that is another one is always noticed.
  for (let i = 2; i < good.length; i += 7) await assert.rejects(unpack(good.slice(0, i) + (good[i] === 'A' ? 'B' : 'A') + good.slice(i + 1)), AddressError);
  await assert.rejects(unpack('2.abc'), wrong(/newer/));
});

test('what is too long', async () => {
  await assert.rejects(pack('a'.repeat(MOST_TEXT + 1)), wrong(/too long/));
  await assert.rejects(unpack(`1.${'a'.repeat(MOST_PACKED)}`), wrong(/too long/));
  let text = '';
  for (let i = 0; text.length < MOST_TEXT - 40; i++) text += Math.sin(i).toString(36);
  await assert.rejects(pack(text), wrong(/too long/));
  // 40 MB in 40 kB. Not all of it is unpacked.
  const bomb = `1.${deflateSync(Buffer.alloc(40e6, 'a')).toString('base64url')}`;
  assert.ok(bomb.length < MOST_PACKED);
  const start = performance.now();
  await assert.rejects(unpack(bomb), wrong(/too long/));
  assert.ok(performance.now() - start < 500);
});

test('line breaks of Windows', async () => assert.equal(await unpack(`1.${deflateSync('a\r\nb\rc').toString('base64url')}`), 'a\nb\nc'));
