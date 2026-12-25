// What `web/compute.js` does if the driver has no memory left for WebGL 2. No browser says that when somebody wants it, so this pretends to have a
// context. `tests/browser.rs` runs it with Node.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

// The function that finds no memory when it is called next.
let full = '';
let error = 0;
let bound = null;
const attached = new Map();
const textures = new Set();
const finds = (name) => {
  if (full !== name) return true;
  full = '';
  error ||= 'OUT_OF_MEMORY';
  return false;
};
const functions = {
  getError() {
    const first = error;
    error = 0;
    return first;
  },
  isContextLost: () => false,
  getExtension: () => null,
  getParameter: () => 16384,
  getProgramParameter: () => true,
  getUniformLocation: () => null,
  clientWaitSync: () => 'ALREADY_SIGNALED',
  createTexture() {
    const texture = { hasRoom: false };
    textures.add(texture);
    return texture;
  },
  deleteTexture: (texture) => textures.delete(texture),
  bindTexture: (_, texture) => (bound = texture),
  texStorage2D: () => (bound.hasRoom = finds('texStorage2D')),
  texSubImage2D: () => finds('texSubImage2D'),
  framebufferTexture2D: (_, place, kind, texture) => attached.set(place, texture),
  drawArrays() {
    if ([...attached.values()].some((texture) => texture && !texture.hasRoom)) error ||= 'INVALID_FRAMEBUFFER_OPERATION';
  },
};
// Constants are their names, and other functions do nothing.
const gl = new Proxy(functions, { get: (all, name) => all[name] ?? (name === name.toUpperCase() ? name : () => ({})) });
globalThis.OffscreenCanvas = class {
  getContext = () => gl;
};

const script = readFileSync(new URL('../web/compute.js', import.meta.url), 'base64');
const { connect } = await import(`data:text/javascript;base64,${script}`);
const compute = connect('webgl2');
const card = compute.imports;
compute.memory = new WebAssembly.Memory({ initial: 1 });
const words = new Uint32Array(compute.memory.buffer);
const why = () => new TextDecoder().decode(new Uint8Array(compute.memory.buffer, 0, card.mc_why(0, 100)));
card.mc_open();
while (card.mc_state() === 1) await new Promise((resolve) => setTimeout(resolve));

// A kernel from one list to another, both with one word for each item.
const ITEMS = 5000;
const [WIDTHS, NUMBERS, LISTS, DATA] = [100, 200, 300, 400];
words[WIDTHS / 4] = 1;
words.set([0, ITEMS, 0, 0], NUMBERS / 4);
const kernel = card.mc_program(0, 0, WIDTHS, 1, 1);
const list = card.mc_buffer(1, ITEMS);
const out = card.mc_buffer(1, ITEMS);
words[LISTS / 4] = list;
const run = () => card.mc_run(kernel, NUMBERS, 4, LISTS, 1, out);

// A list that didn't arrive isn't there.
full = 'texSubImage2D';
assert.equal(card.mc_write(list, DATA, ITEMS), 0);
assert.equal(why(), 'the graphics card has no more memory');
assert.equal(card.mc_write(list, DATA, ITEMS), 1);

// If there is no room for the stops of a kernel, only this run fails, and nothing stays behind.
const before = textures.size;
full = 'texStorage2D';
assert.equal(run(), 0);
assert.equal(why(), 'the graphics card has no more memory');
assert.equal(textures.size, before);
assert.notEqual(run(), 0, why());
