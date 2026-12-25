// Packs lists with meshoptimizer itself, for the test `packed` next to `src/gltf/packed.rs`:
//
//   npm install meshoptimizer@1.3.0        (in any folder, and run this there)
//   node packed.mjs <file> [lists]
//
// Without a number, the file has few lists, as `tests/packed.bin`. `PACKED=<file>` lets the test read one with many.
//
// Each list has: how it is packed, the filter, the bytes of an item (2), the number of items (4), the number of packed
// bytes (4), the packed bytes, and what they are unpacked.

import { createRequire } from 'node:module';
import { writeFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';

const require = createRequire(process.cwd() + '/');
const load = name => import(pathToFileURL(require.resolve(`meshoptimizer/${name}`)));
const { MeshoptEncoder: encoder } = await load('encoder');
const { MeshoptDecoder: decoder } = await load('decoder');
await Promise.all([encoder.ready, decoder.ready]);

const [file, many] = process.argv.slice(2);

// The same numbers every time.
let state = 12345;
const random = () => {
  state = (Math.imul(state, 1103515245) + 12345) >>> 0;
  return (state >>> 8) / 2 ** 24;
};
const below = n => Math.floor(random() * n);
const one = list => list[below(list.length)];

const MODES = ['ATTRIBUTES', 'TRIANGLES', 'INDICES'];
const FILTERS = ['NONE', 'OCTAHEDRAL', 'QUATERNION', 'EXPONENTIAL', 'COLOR'];
const lists = [];
let differ = 0;

function add(mode, filter, stride, count, packed) {
  const out = new Uint8Array(count * stride);
  decoder.decodeGltfBuffer(out, count, stride, packed, mode, filter);
  const head = Buffer.alloc(12);
  head.writeUInt8(MODES.indexOf(mode), 0);
  head.writeUInt8(FILTERS.indexOf(filter), 1);
  head.writeUInt16LE(stride, 2);
  head.writeUInt32LE(count, 4);
  head.writeUInt32LE(packed.length, 8);
  lists.push(head, packed, out);
  return out;
}

const bytes = list => new Uint8Array(list.buffer, list.byteOffset, list.byteLength);

/** Items as they are in models: lines that rise, waves, and noise, in numbers of 1, 2 and 4 bytes. */
function items(count, stride) {
  const out = Buffer.alloc(count * stride);
  for (let at = 0; at < stride; at += 4) {
    const kind = below(7);
    const [step, noise] = [random() * 300 - 150, one([0, 0, 3, 40, 70000])];
    for (let i = 0; i < count; i++) {
      const place = i * stride + at;
      const value = i * step + Math.sin(i / 9) * 100 + below(noise + 1);
      if (kind === 0) out.writeUInt32LE(7, place);
      else if (kind === 1) for (let k = 0; k < 4; k++) out[place + k] = value / (k + 1);
      else if (kind === 2) for (let k = 0; k < 4; k += 2) out.writeUInt16LE((value * (k + 1)) & 0xffff, place + k);
      else if (kind === 3) out.writeInt32LE(value | 0, place);
      else if (kind === 4) out.writeFloatLE(value / 100, place);
      else if (kind === 5) out.writeUInt32LE(random() * 2 ** 32, place);
      else out[place + below(4)] = below(noise + 1);
    }
  }
  return bytes(out);
}

function attributes(count, stride, version, level) {
  const source = items(count, stride);
  const packed = encoder.encodeVertexBufferLevel(source, count, stride, level, version);
  const out = add('ATTRIBUTES', 'NONE', stride, count, packed);
  if (Buffer.compare(source, out) !== 0) differ++;
}

function filtered(filter, stride, count, version) {
  const width = filter === 'EXPONENTIAL' ? stride / 4 : 4;
  const source = new Float32Array(count * width);
  for (let i = 0; i < count; i++) {
    let item = Array.from({ length: width }, (_, k) => Math.sin(i / 20 + k * 2) + (random() - 0.5) / 5);
    const length = Math.hypot(...item.slice(0, filter === 'OCTAHEDRAL' ? 3 : 4));
    if (filter === 'OCTAHEDRAL') item = [...item.slice(0, 3).map(v => v / length), one([-1, 1])];
    if (filter === 'QUATERNION') item = item.map(v => v / length);
    if (filter === 'EXPONENTIAL') item = item.map(v => v * 10 ** (below(9) - 4));
    if (filter === 'COLOR') item = item.map(v => Math.min(Math.abs(v), 1));
    source.set(item, i * width);
  }
  const most = stride === 4 ? 8 : 16;
  const packed = {
    OCTAHEDRAL: () => encoder.encodeFilterOct(source, count, stride, 2 + below(most - 1)),
    QUATERNION: () => encoder.encodeFilterQuat(source, count, stride, 4 + below(13)),
    EXPONENTIAL: () => encoder.encodeFilterExp(source, count, stride, 1 + below(24)),
    COLOR: () => encoder.encodeFilterColor(source, count, stride, 2 + below(most - 1)),
  }[filter]();
  add('ATTRIBUTES', filter, stride, count, encoder.encodeGltfBuffer(packed, count, stride, 'ATTRIBUTES', version));
}

function indices(mode, stride, triangles) {
  const width = 2 + below(20);
  const list = [];
  const start = one([0, 0, 0, 500]);
  while (list.length < triangles * 3) {
    const quad = Math.floor(list.length / 6);
    const [x, y] = [quad % width, Math.floor(quad / width)];
    const a = start + y * (width + 1) + x;
    if (random() < 0.05) list.push(...[0, 0, 0].map(() => below(stride === 2 ? 65535 : 2 ** 28)));
    else if (list.length % 6 === 0) list.push(a, a + 1, a + width + 1);
    else list.push(a + width + 1, a + 1, a + width + 2);
  }
  list.length = triangles * 3;
  let source = Uint32Array.from(list);
  if (random() < 0.5 && Math.max(...source) < 100_000) {
    // As it comes from tools: in the order in which the vertices are used first.
    const [places] = encoder.reorderMesh(source.slice(), true, random() < 0.5);
    source = source.map(i => places[i]);
  }
  source = bytes(stride === 2 ? Uint16Array.from(source) : source);
  const packed = mode === 'TRIANGLES'
    ? encoder.encodeIndexBuffer(source, triangles * 3, stride)
    : encoder.encodeIndexSequence(source, triangles * 3, stride);
  add(mode, 'NONE', stride, triangles * 3, packed);
}

if (many) {
  for (let i = 0; i < Number(many); i++) {
    const count = one([1, 15, 16, 17, 100, 255, 256, 257, 1000, 1 + below(3000)]);
    const kind = below(8);
    if (kind < 3) attributes(count, 4 * (1 + below(one([4, 16, 64]))), below(2), below(4));
    else if (kind === 3) filtered('EXPONENTIAL', 4 * (1 + below(4)), count, below(2));
    else if (kind === 4) filtered('QUATERNION', 8, count, below(2));
    else if (kind === 5) filtered(one(['OCTAHEDRAL', 'COLOR']), one([4, 8]), count, below(2));
    else indices(one(['TRIANGLES', 'TRIANGLES', 'INDICES']), one([2, 4]), count);
  }
} else {
  attributes(300, 4, 0, 2);
  attributes(70, 12, 0, 2);
  attributes(20, 256, 0, 2);
  for (const level of [0, 2, 3]) attributes(280, 16, 1, level);
  attributes(1, 28, 1, 2);
  attributes(40, 256, 1, 3);
  for (const [filter, stride] of [['OCTAHEDRAL', 4], ['OCTAHEDRAL', 8], ['QUATERNION', 8], ['EXPONENTIAL', 12], ['COLOR', 4], ['COLOR', 8]]) {
    filtered(filter, stride, 50, 1);
  }
  for (const mode of ['TRIANGLES', 'INDICES']) for (const stride of [2, 4]) indices(mode, stride, 150);
}
writeFileSync(file, Buffer.concat(lists));
console.log(`${lists.length / 3} lists`, differ ? `, ${differ} OF THEM WRONG` : '');
