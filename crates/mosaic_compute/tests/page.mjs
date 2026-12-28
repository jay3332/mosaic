// What `web/compute.js` tells a program about the card of a page: that there is none, that somebody else has it, that it was lost, that something was
// refused, and how fast it answers. No browser does this when a test wants it, so the cards here are pretended ones. `tests/page.rs` runs it with Node.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const [WAITING, DONE, REFUSED, LOST] = [0, 1, 2, 3];
const [NONE, LOOKING, WEBGPU, WEBGL] = [0, 1, 2, 3];
const script = readFileSync(new URL('../web/compute.js', import.meta.url), 'base64');
const { connect } = await import(`data:text/javascript;base64,${script}`);
const later = globalThis.setTimeout;
const pause = () => new Promise((resolve) => later(resolve));

const test = async (name, work) => {
  try {
    await work();
    console.log(`${name}: right`);
  } catch (error) {
    console.log(`${name}: ${error.stack}`);
    process.exitCode = 1;
  }
};

// WebGL 2 with textures of one row and one word for each item. Constants are their names, and other functions do nothing.
function webgl() {
  let texture, target, pixels;
  const functions = {
    getError: () => 0,
    isContextLost: () => false,
    getExtension: () => null,
    getParameter: (name) => ({ IMPLEMENTATION_COLOR_READ_FORMAT: 'RED_INTEGER', IMPLEMENTATION_COLOR_READ_TYPE: 'UNSIGNED_INT' })[name] ?? 16384,
    getUniformLocation: () => null,
    clientWaitSync: () => 'ALREADY_SIGNALED',
    createTexture: () => ({ words: new Uint32Array(2048) }),
    bindTexture: (_, one) => (texture = one),
    texSubImage2D: (...all) => texture.words.set(all[8]),
    framebufferTexture2D: (_, place, kind, one) => (target = one ?? target),
    createBuffer: () => ({}),
    bindBuffer: (_, one) => (pixels = one),
    bufferData: (_, size) => (pixels.words = new Uint32Array(size / 4)),
    bufferSubData: (_, at, words) => pixels.words.set(words, at / 4),
    readPixels: (x, y, width, height, format) => pixels.words.set(target.words.subarray(0, width * height * (format === 'RED_INTEGER' ? 1 : 4))),
    getBufferSubData: (_, at, all) => all.set(pixels.words.subarray(0, all.length)),
  };
  return new Proxy(functions, { get: (all, name) => all[name] ?? (name === name.toUpperCase() ? name : () => ({})) });
}

// WebGPU that can bring lists here. The next work gets one of the `problems`.
function webgpu() {
  Object.assign(globalThis, { GPUError: class extends Error {}, GPUBufferUsage: {}, GPUMapMode: {} });
  const problems = [];
  const gpu = { problems, destroyed: 0 };
  const bytes = (of, at, size) => new Uint8Array(of, at, size);
  const encoder = {
    clearBuffer() {},
    finish() {},
    copyBufferToBuffer: (from, at, to, start, size) => bytes(to.all, start, size).set(bytes(from.all, at, size)),
  };
  const device = {
    lost: new Promise(() => {}),
    features: new Set(),
    limits: { maxBufferSize: 1e6, maxStorageBufferBindingSize: 1e6 },
    addEventListener() {},
    destroy() {},
    createBuffer({ size }) {
      const all = new ArrayBuffer(size);
      return { all, destroy: () => gpu.destroyed++, unmap() {}, mapAsync: async () => {}, getMappedRange: () => all };
    },
    createCommandEncoder: () => encoder,
    queue: { submit() {}, writeBuffer: (to, at, { buffer, byteOffset, byteLength }) => bytes(to.all, at, byteLength).set(bytes(buffer, byteOffset, byteLength)) },
    pushErrorScope() {},
    popErrorScope: async () => problems.pop(),
  };
  const { features, limits } = device;
  gpu.requestAdapter = async () => ({ features, limits, requestDevice: async () => device });
  return gpu;
}

// A page with these ways to a card, and what a program does there.
function open({ gl, gpu }) {
  const page = { searches: 0 };
  Object.defineProperty(globalThis, 'navigator', { value: { gpu }, configurable: true });
  globalThis.OffscreenCanvas = class {
    getContext() {
      page.searches++;
      return gl;
    }
  };
  const compute = connect();
  compute.memory = new WebAssembly.Memory({ initial: 1 });
  const words = (at, count) => new Uint32Array(compute.memory.buffer, at, count);
  const card = Object.assign(page, compute.imports);
  // Asks for the card until there is an answer, but not for ever.
  page.find = async () => {
    for (let i = 0; i < 1000; i++) {
      const kind = card.mc_open();
      if (kind !== LOOKING) return kind;
      await pause();
    }
    return LOOKING;
  };
  page.why = () => new TextDecoder().decode(new Uint8Array(compute.memory.buffer, 0, card.mc_why(0, 100)));
  page.list = (...all) => {
    words(1000, all.length).set(all);
    const list = card.mc_buffer(1, all.length);
    assert.equal(card.mc_write(list, 1000, all.length), 1);
    return list;
  };
  page.answer = async (ticket) => {
    let state;
    while ((state = card.mc_answer(ticket)) === WAITING) await pause();
    return state;
  };
  page.take = () => {
    const count = card.mc_count();
    card.mc_take(2000);
    return [...words(2000, count)];
  };
  // A kernel from one list to another.
  page.run = (list, out, items) => {
    words(100, 1).set([1]);
    words(200, 4).set([0, items, 0, 0]);
    words(300, 1).set([list]);
    return card.mc_run(card.mc_program(0, 0, 100, 1, 1), 200, 4, 300, 1, out);
  };
  return page;
}

await test('a page without a card', async () => {
  const page = open({});
  assert.equal(await page.find(), NONE);
  assert.equal(page.why(), 'there is no WebGPU, there is no WebGL 2');
  assert.equal(page.searches, 1);
  // Who asks later may have more luck.
  assert.equal(page.mc_open(), LOOKING);
});

await test('two parts of a program that want the card', async () => {
  const page = open({ gl: webgl() });
  assert.equal(await page.find(), WEBGL);
  const list = page.list(11, 22, 33);
  // The second one doesn't get it, so it can't give it back.
  assert.equal(page.mc_open(), NONE);
  assert.equal(page.why(), 'another `Compute` of this page has the graphics card');
  assert.equal(await page.answer(page.mc_read(list)), DONE);
  assert.deepEqual(page.take(), [11, 22, 33]);
  page.mc_close();
  assert.equal(await page.find(), WEBGL);
});

for (const says of ['at once', 'later']) {
  await test(`a card that is lost while numbers come, and the browser says it ${says}`, async () => {
    for (const work of ['read', 'run']) {
      const gl = webgl();
      const page = open({ gl });
      await page.find();
      const list = page.list(11, 22, 33);
      const ticket = work === 'read' ? page.mc_read(list) : page.run(list, page.mc_buffer(1, 3), 3);
      let isLost = false;
      gl.getBufferSubData = () => (isLost = true);
      gl.isContextLost = () => says === 'at once' && isLost;
      assert.equal(await page.answer(ticket), LOST);
      assert.equal(page.why(), 'the graphics card was reset');
      assert.equal(page.mc_is_lost(), 1);
    }
  });
}

await test('no memory for the numbers that come', async () => {
  const gl = webgl();
  const page = open({ gl });
  await page.find();
  const ticket = page.mc_read(page.list(11, 22, 33));
  gl.getBufferSubData = () => {
    throw new RangeError('Array buffer allocation failed');
  };
  assert.equal(await page.answer(ticket), REFUSED);
  assert.equal(page.why(), 'Array buffer allocation failed');
});

await test('work that was refused, and is forgotten after other work began', async () => {
  const gpu = webgpu();
  const page = open({ gpu });
  assert.equal(await page.find(), WEBGPU);
  const list = page.list(11, 22, 33);
  gpu.problems.push(new GPUError('no more memory'));
  const refused = page.mc_read(list);
  assert.equal(await page.answer(refused), REFUSED);
  assert.equal(page.why(), 'no more memory');
  const other = page.mc_read(list);
  page.mc_forget(refused);
  assert.equal(gpu.destroyed, 1);
  assert.equal(await page.answer(other), DONE);
  assert.deepEqual(page.take(), [11, 22, 33]);
});

await test('how fast a card answers in a page that nobody sees', async () => {
  // Browsers let the timers of such a page wait.
  globalThis.setTimeout = (work) => later(work, 100);
  const gl = webgl();
  let looks = 0;
  gl.clientWaitSync = () => (++looks % 3 ? 'TIMEOUT_EXPIRED' : 'ALREADY_SIGNALED');
  const page = open({ gl });
  assert.equal(await page.find(), WEBGL);
  globalThis.setTimeout = later;
  assert(page.mc_latency() < 100, `it is said to take ${page.mc_latency()} ms`);
});
