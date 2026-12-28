// Runs kernels on the graphics card for programs in browsers, with WebGPU or, where that is missing, by painting into textures with WebGL 2.
// These are the functions that `src/web.rs` imports from the module "mosaic_compute".
//
//   const compute = connect();
//   const { instance } = await WebAssembly.instantiateStreaming(fetch('program.wasm'), { mosaic_compute: compute.imports });
//   compute.memory = instance.exports.memory;
//
// Nothing here waits: a card only goes on after the program has returned to the browser. `only` is "webgpu" or "webgl2" if it has to be that.

// What the numbers are that the program gets.
const [WAITING, DONE, REFUSED, LOST] = [0, 1, 2, 3];
const [NONE, LOOKING, WEBGPU, WEBGL] = [0, 1, 2, 3];
// Items in a row of a texture, and in a group. The shaders say the same.
const ROW = 2048;
const GROUP = 64;
// Stands after the numbers that come from a card with WebGL. If the context is lost, browsers give zeros, and only say later that it is.
const MARK = 0x6d6f7361;

// Things with numbers, which are used again. 0 is none.
class Slots {
  all = [null];
  free = [];
  add(value) {
    const name = this.free.pop() ?? this.all.length;
    this.all[name] = value;
    return name;
  }
  get(name) {
    return this.all[name];
  }
  take(name) {
    const value = this.all[name];
    this.all[name] = null;
    if (value) this.free.push(name);
    return value;
  }
}

class WebGpu {
  kind = WEBGPU;
  step = GROUP;
  latency = Infinity;
  isLost = false;
  // Small buffers for numbers, stops, and for reading these, and marks for the beginning and the end.
  spare = { numbers: [], least: [], word: [], marks: [] };

  static async open() {
    const adapter = await navigator.gpu?.requestAdapter();
    if (!adapter) throw new Error('there is no WebGPU');
    const { maxBufferSize, maxStorageBufferBindingSize } = adapter.limits;
    const device = await adapter.requestDevice({
      requiredFeatures: ['timestamp-query'].filter((name) => adapter.features.has(name)),
      requiredLimits: { maxBufferSize, maxStorageBufferBindingSize },
    });
    const card = new WebGpu(device);
    const { vendor, architecture, device: model, description } = adapter.info ?? {};
    card.name = ['WebGPU', vendor, architecture, model, description].filter(Boolean).join(' ');
    for (let i = 0; i < 4; i++) {
      const before = performance.now();
      const buffer = card.small('word');
      const encoder = device.createCommandEncoder();
      encoder.clearBuffer(buffer);
      device.queue.submit([encoder.finish()]);
      await buffer.mapAsync(GPUMapMode.READ);
      buffer.unmap();
      card.spare.word.push(buffer);
      card.latency = Math.min(card.latency, performance.now() - before);
    }
    return card;
  }

  constructor(device) {
    this.device = device;
    device.lost.then(({ message }) => {
      this.isLost = true;
      this.why = message || 'the graphics card was reset';
    });
    // Whatever fails here makes a run fail that needs it, and that says so.
    device.addEventListener('uncapturederror', (event) => event.preventDefault());
  }

  small(kind) {
    const { COPY_DST, COPY_SRC, MAP_READ, STORAGE, UNIFORM } = GPUBufferUsage;
    // After the word there are the two marks.
    const [size, usage] = {
      numbers: [256, UNIFORM | COPY_DST],
      least: [4, STORAGE | COPY_SRC | COPY_DST],
      word: [24, MAP_READ | COPY_DST],
    }[kind];
    return this.spare[kind].pop() ?? this.device.createBuffer({ size, usage });
  }

  // Marks for the beginning and the end of some work, if the card has a clock.
  marks() {
    const { device } = this;
    if (!device.features.has('timestamp-query')) return undefined;
    const usage = GPUBufferUsage.QUERY_RESOLVE | GPUBufferUsage.COPY_SRC;
    const make = () => ({ querySet: device.createQuerySet({ type: 'timestamp', count: 2 }), all: device.createBuffer({ size: 16, usage }) });
    return this.spare.marks.pop() ?? make();
  }

  program(text, lists, result) {
    const { device } = this;
    const visibility = GPUShaderStage.COMPUTE;
    const types = ['uniform', 'storage', 'storage', ...lists.map(() => 'read-only-storage')];
    // Not the layout of the shader, where parameters are missing that it doesn't use.
    const layout = device.createBindGroupLayout({
      entries: types.map((type, binding) => ({ binding, visibility, buffer: { type } })),
    });
    const pipeline = device.createComputePipeline({
      layout: device.createPipelineLayout({ bindGroupLayouts: [layout] }),
      compute: { module: device.createShaderModule({ code: text }), entryPoint: 'mo_main' },
    });
    return { layout, pipeline, result };
  }

  buffer(words, items) {
    const size = 4 * Math.max(words * items, 1);
    const { maxBufferSize, maxStorageBufferBindingSize } = this.device.limits;
    if (size > Math.min(maxBufferSize, maxStorageBufferBindingSize)) throw new Error('a list is too long for the graphics card');
    const { COPY_DST, COPY_SRC, STORAGE } = GPUBufferUsage;
    return { size, all: this.device.createBuffer({ size, usage: STORAGE | COPY_SRC | COPY_DST }) };
  }

  write(buffer, words) {
    this.device.queue.writeBuffer(buffer.all, 0, words);
  }

  free(buffer) {
    buffer.all.destroy();
  }

  // Copies a part of a buffer here after everything before.
  bring(encoder, from, at, size, to) {
    encoder.copyBufferToBuffer(from, at, to, 0, size);
    this.device.queue.submit([encoder.finish()]);
  }

  run(program, numbers, lists, out) {
    const { device } = this;
    const [uniform, least, word] = ['numbers', 'least', 'word'].map((kind) => this.small(kind));
    const work = { state: WAITING };
    device.pushErrorScope('out-of-memory');
    device.pushErrorScope('validation');
    const marks = this.marks();
    const timestampWrites = marks && { querySet: marks.querySet, beginningOfPassWriteIndex: 0, endOfPassWriteIndex: 1 };
    device.queue.writeBuffer(uniform, 0, numbers);
    device.queue.writeBuffer(least, 0, new Uint32Array([0xffffffff]));
    const all = [uniform, least, out.all, ...lists.map((list) => list.all)];
    const entries = all.map((buffer, binding) => ({ binding, resource: { buffer } }));
    const encoder = device.createCommandEncoder();
    const pass = encoder.beginComputePass({ timestampWrites });
    pass.setPipeline(program.pipeline);
    pass.setBindGroup(0, device.createBindGroup({ layout: program.layout, entries }));
    pass.dispatchWorkgroups(Math.ceil(numbers[1] / GROUP));
    pass.end();
    if (marks) {
      encoder.resolveQuerySet(marks.querySet, 0, 2, marks.all, 0);
      encoder.copyBufferToBuffer(marks.all, 0, word, 8, 16);
    }
    this.bring(encoder, least, 0, 4, word);
    const problems = Promise.all([device.popErrorScope(), device.popErrorScope()]);
    this.finish(work, async () => {
      await word.mapAsync(GPUMapMode.READ);
      const problem = (await problems).find(Boolean);
      if (problem) throw problem;
      const all = word.getMappedRange();
      const [at] = new Uint32Array(all);
      if (marks) {
        // Browsers round times to a tenth of a millisecond, and they must not be too short.
        const [first, last] = new BigUint64Array(all, 8);
        if (last >= first) work.time = Number(last - first) / 1e6 + 0.1;
        this.spare.marks.push(marks);
      }
      word.unmap();
      if (at !== 0xffffffff) {
        work.stopped = at;
        // The stop is in place of the result.
        this.bring(device.createCommandEncoder(), out.all, 4 * at * program.result, 4, word);
        await word.mapAsync(GPUMapMode.READ);
        work.words = new Uint32Array(word.getMappedRange().slice(0, 4));
        word.unmap();
      }
      this.spare.numbers.push(uniform);
      this.spare.least.push(least);
      this.spare.word.push(word);
    });
    return work;
  }

  read(buffer) {
    const { device } = this;
    const { size } = buffer;
    device.pushErrorScope('out-of-memory');
    device.pushErrorScope('validation');
    const here = device.createBuffer({ size, usage: GPUBufferUsage.MAP_READ | GPUBufferUsage.COPY_DST });
    const work = { state: WAITING, end: () => here.destroy() };
    this.bring(device.createCommandEncoder(), buffer.all, 0, size, here);
    const problems = Promise.all([device.popErrorScope(), device.popErrorScope()]);
    this.finish(work, async () => {
      await here.mapAsync(GPUMapMode.READ);
      const problem = (await problems).find(Boolean);
      if (problem) throw problem;
      // It stays mapped until the program has taken it.
      work.words = new Uint32Array(here.getMappedRange());
    });
    return work;
  }

  // Remembers what becomes of work.
  finish(work, all) {
    all().then(
      () => (work.state = DONE),
      (error) => {
        // Waiting fails without a reason if the device is gone, which may only be known later.
        const refused = error instanceof GPUError;
        work.state = refused ? REFUSED : LOST;
        work.why = error.message;
      },
    );
  }

  look(work) {
    return work.state;
  }

  forget(work) {
    work.end?.();
  }

  close() {
    this.device.destroy();
  }
}

class WebGl {
  kind = WEBGL;
  step = ROW;
  latency = Infinity;
  why = 'the graphics card was reset';
  // Whether the numbers of some work never came.
  isGone = false;
  // How often the times of the clock were wrong.
  stumbles = 0;

  static async open() {
    const gl = new OffscreenCanvas(1, 1).getContext('webgl2', { alpha: false, antialias: false, depth: false });
    if (!gl) throw new Error('there is no WebGL 2');
    const card = new WebGl(gl);
    // Returns to the browser for a moment. With `setTimeout` that would take 4 ms, or a second in a page that nobody sees.
    const { port1, port2 } = new MessageChannel();
    const pause = () => new Promise((resolve) => ((port1.onmessage = resolve), port2.postMessage(0)));
    for (let i = 0; i < 3; i++) {
      const before = performance.now();
      const work = { sync: card.fence() };
      while (card.look(work) === WAITING) await pause();
      card.latency = Math.min(card.latency, performance.now() - before);
    }
    port1.close();
    return card;
  }

  constructor(gl) {
    this.gl = gl;
    const info = gl.getExtension('WEBGL_debug_renderer_info');
    this.name = `WebGL 2 ${gl.getParameter(info ? info.UNMASKED_RENDERER_WEBGL : gl.RENDERER)}`;
    this.most = gl.getParameter(gl.MAX_TEXTURE_SIZE);
    this.clock = gl.getExtension('EXT_disjoint_timer_query_webgl2');
    this.frame = gl.createFramebuffer();
    gl.bindFramebuffer(gl.FRAMEBUFFER, this.frame);
    gl.bindVertexArray(gl.createVertexArray());
    gl.pixelStorei(gl.UNPACK_ALIGNMENT, 4);
    // Finds the first item of every row that stopped, and why it did.
    this.first = this.link(`precision highp float;precision highp int;precision highp usampler2D;
uniform usampler2D mo_t0;
layout(location=0) out uvec4 found;
void main() {
  found = uvec4(0u);
  int y = int(gl_FragCoord.y);
  for (int x = 0; x < ${ROW}; x++) {
    uint why = texelFetch(mo_t0, ivec2(x, y), 0).x;
    if (why != 0u) { found = uvec4(why, uint(x), 0u, 0u); return; }
  }
}`);
  }

  get isLost() {
    return this.isGone || this.gl.isContextLost();
  }

  link(text) {
    const { gl } = this;
    const program = gl.createProgram();
    // One triangle over everything.
    const corners = 'void main(){gl_Position=vec4(gl_VertexID==1?3.:-1.,gl_VertexID==2?3.:-1.,0.,1.);}';
    const parts = [[gl.VERTEX_SHADER, corners], [gl.FRAGMENT_SHADER, text]].map(([kind, text]) => {
      const part = gl.createShader(kind);
      gl.shaderSource(part, `#version 300 es\n${text}`);
      gl.compileShader(part);
      gl.attachShader(program, part);
      return part;
    });
    gl.linkProgram(program);
    if (!gl.getProgramParameter(program, gl.LINK_STATUS) && !gl.isContextLost()) {
      const why = [...parts.map((part) => gl.getShaderInfoLog(part)), gl.getProgramInfoLog(program)].filter(Boolean);
      gl.deleteProgram(program);
      throw new Error(why.join('\n') || 'a kernel is wrong for this graphics card');
    }
    parts.forEach((part) => gl.deleteShader(part));
    gl.useProgram(program);
    for (let i = 0; ; i++) {
      const at = gl.getUniformLocation(program, `mo_t${i}`);
      // Textures that the shader doesn't use have no place, but others may follow.
      if (at) gl.uniform1i(at, i);
      else if (i >= 32) break;
    }
    return program;
  }

  program(text, lists, result) {
    const { gl } = this;
    const planes = Math.ceil(result / 4) + 1;
    if (planes > Math.min(gl.getParameter(gl.MAX_DRAW_BUFFERS), gl.getParameter(gl.MAX_COLOR_ATTACHMENTS))) {
      throw new Error('the result of a kernel has too many numbers for WebGL 2');
    }
    if (lists.reduce((sum, words) => sum + Math.ceil(words / 4), 0) > gl.getParameter(gl.MAX_TEXTURE_IMAGE_UNITS)) {
      throw new Error('the lists of a kernel have too many numbers for WebGL 2');
    }
    const program = this.link(text);
    return { program, numbers: gl.getUniformLocation(program, 'mo_c') };
  }

  // A texture for up to four words of every item.
  texture(words, height) {
    const { gl } = this;
    const [inside, format, width] =
      words === 1 ? [gl.R32UI, gl.RED_INTEGER, 1] : words === 2 ? [gl.RG32UI, gl.RG_INTEGER, 2] : [gl.RGBA32UI, gl.RGBA_INTEGER, 4];
    const texture = gl.createTexture();
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, texture);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
    gl.texStorage2D(gl.TEXTURE_2D, 1, inside, ROW, height);
    return { texture, format, width };
  }

  check() {
    const { gl } = this;
    const error = gl.getError();
    if (error === gl.OUT_OF_MEMORY) throw new Error('the graphics card has no more memory');
    if (error && error !== gl.CONTEXT_LOST_WEBGL) throw new Error(`WebGL has the error ${error}`);
  }

  // Gives textures that were just made, or none of them if there is no memory for all.
  made(planes) {
    try {
      this.check();
    } catch (error) {
      this.free({ planes });
      throw error;
    }
    return planes;
  }

  buffer(words, items) {
    const height = Math.max(Math.ceil(items / ROW), 1);
    if (height > this.most) throw new Error('a list is too long for the graphics card');
    const planes = this.made(Array.from({ length: Math.ceil(words / 4) }, () => this.texture(words, height)));
    return { words, items, height, planes };
  }

  write({ words, items, planes }, from) {
    const { gl } = this;
    const whole = Math.floor(items / ROW);
    gl.activeTexture(gl.TEXTURE0);
    planes.forEach(({ texture, format, width }, i) => {
      gl.bindTexture(gl.TEXTURE_2D, texture);
      let all = from;
      if (words !== width) {
        all = new Uint32Array(width * items);
        const count = Math.min(words - 4 * i, 4);
        for (let item = 0; item < items; item++) {
          for (let k = 0; k < count; k++) all[4 * item + k] = from[words * item + 4 * i + k];
        }
      }
      if (whole) gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, ROW, whole, format, gl.UNSIGNED_INT, all, 0);
      const rest = items - whole * ROW;
      if (rest) gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, whole, rest, 1, format, gl.UNSIGNED_INT, all, whole * ROW * width);
    });
    // Some drivers only look for the memory now. Kernels must not read a list that never arrived.
    this.check();
  }

  free({ planes }) {
    planes.forEach(({ texture }) => this.gl.deleteTexture(texture));
  }

  // Paints into textures from now on.
  target(textures) {
    const { gl } = this;
    const most = Math.max(textures.length, this.targets ?? 0);
    for (let i = 0; i < most; i++) {
      gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0 + i, gl.TEXTURE_2D, textures[i] ?? null, 0);
    }
    this.targets = textures.length;
    gl.drawBuffers(textures.map((_, i) => gl.COLOR_ATTACHMENT0 + i));
  }

  source(textures) {
    const { gl } = this;
    textures.forEach((texture, i) => {
      gl.activeTexture(gl.TEXTURE0 + i);
      gl.bindTexture(gl.TEXTURE_2D, texture);
    });
  }

  // Starts to copy pixels of the target here.
  pack(x, y, width, height, format, size) {
    const { gl } = this;
    const pixels = gl.createBuffer();
    const length = 4 * size * width * height;
    gl.bindBuffer(gl.PIXEL_PACK_BUFFER, pixels);
    gl.bufferData(gl.PIXEL_PACK_BUFFER, length + 4, gl.STREAM_READ);
    gl.bufferSubData(gl.PIXEL_PACK_BUFFER, length, new Uint32Array([MARK]));
    gl.readPixels(x, y, width, height, format, gl.UNSIGNED_INT, 0);
    gl.bindBuffer(gl.PIXEL_PACK_BUFFER, null);
    return pixels;
  }

  unpack(pixels, words) {
    const { gl } = this;
    const all = new Uint32Array(words + 1);
    gl.bindBuffer(gl.PIXEL_PACK_BUFFER, pixels);
    gl.getBufferSubData(gl.PIXEL_PACK_BUFFER, 0, all);
    gl.bindBuffer(gl.PIXEL_PACK_BUFFER, null);
    gl.deleteBuffer(pixels);
    if (all[words] !== MARK) this.isGone = true;
    return all.subarray(0, words);
  }

  fence() {
    const { gl } = this;
    const sync = gl.fenceSync(gl.SYNC_GPU_COMMANDS_COMPLETE, 0);
    gl.flush();
    return sync;
  }

  // How many milliseconds the card worked, if that is known and right. Nobody waits for it.
  time(query, stumbles) {
    const { gl, clock } = this;
    if (gl.getParameter(clock.GPU_DISJOINT_EXT)) this.stumbles++;
    const isRight = stumbles === this.stumbles && gl.getQueryParameter(query, gl.QUERY_RESULT_AVAILABLE);
    const time = isRight ? gl.getQueryParameter(query, gl.QUERY_RESULT) / 1e6 : 0;
    gl.deleteQuery(query);
    return time;
  }

  run({ program, numbers: place }, numbers, lists, out) {
    const { gl, clock, stumbles } = this;
    const row = numbers[0] / ROW;
    const rows = Math.ceil(numbers[1] / ROW);
    if (!this.stops || this.stops.height < out.height) {
      if (this.stops) this.free(this.stops);
      this.stops = null;
      // The second one only needs its first column.
      const planes = this.made([1, 4].map((words) => this.texture(words, out.height)));
      this.stops = { height: out.height, planes };
    }
    const [stops, found] = this.stops.planes;
    const query = clock && gl.createQuery();
    if (query) gl.beginQuery(clock.TIME_ELAPSED_EXT, query);
    gl.useProgram(program);
    gl.uniform4uiv(place, numbers);
    this.source(lists.flatMap((list) => list.planes.map((plane) => plane.texture)));
    this.target([...out.planes, stops].map((plane) => plane.texture));
    gl.viewport(0, row, ROW, rows);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    gl.useProgram(this.first);
    this.source([stops.texture]);
    this.target([found.texture]);
    gl.viewport(0, row, 1, rows);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    const pixels = this.pack(0, row, 1, rows, gl.RGBA_INTEGER, 4);
    if (query) gl.endQuery(clock.TIME_ELAPSED_EXT);
    this.check();
    const end = (work) => {
      if (query) work.time = this.time(query, stumbles);
      const all = this.unpack(pixels, 4 * rows);
      const y = all.findIndex((why, i) => i % 4 === 0 && why) / 4;
      if (y >= 0) {
        work.stopped = (row + y) * ROW + all[4 * y + 1];
        work.words = all.subarray(4 * y, 4 * y + 1);
      }
    };
    return { sync: this.fence(), end, pixels: [pixels], query };
  }

  read({ words, items, planes, height }) {
    const { gl } = this;
    const parts = planes.map(({ texture, format, width }) => {
      this.target([texture]);
      // Four numbers are always possible, and fewer only if the browser says so.
      const fits =
        gl.getParameter(gl.IMPLEMENTATION_COLOR_READ_FORMAT) === format &&
        gl.getParameter(gl.IMPLEMENTATION_COLOR_READ_TYPE) === gl.UNSIGNED_INT;
      const size = fits ? width : 4;
      return { size, pixels: this.pack(0, 0, ROW, height, fits ? format : gl.RGBA_INTEGER, size) };
    });
    this.check();
    const end = (work) => {
      const all = parts.map(({ size, pixels }) => this.unpack(pixels, size * ROW * height));
      work.words = all[0];
      if (parts[0].size !== words) {
        work.words = new Uint32Array(words * items);
        for (let item = 0; item < items; item++) {
          for (let k = 0; k < words; k++) work.words[words * item + k] = all[k >> 2][parts[k >> 2].size * item + (k & 3)];
        }
      }
      work.words = work.words.subarray(0, words * items);
    };
    return { sync: this.fence(), end, pixels: parts.map((part) => part.pixels) };
  }

  look(work) {
    const { gl } = this;
    if (!work.sync) return DONE;
    // Browsers only change this after the program has returned.
    const state = gl.clientWaitSync(work.sync, 0, 0);
    if (state === gl.TIMEOUT_EXPIRED) return WAITING;
    if (state === gl.WAIT_FAILED) return LOST;
    gl.deleteSync(work.sync);
    work.sync = null;
    work.end?.(work);
    work.end = null;
    return this.isLost ? LOST : DONE;
  }

  // What is gone already may be named again.
  forget(work) {
    this.gl.deleteSync(work.sync);
    work.pixels.forEach((pixels) => this.gl.deleteBuffer(pixels));
    if (work.query) this.gl.deleteQuery(work.query);
  }

  close() {
    this.gl.getExtension('WEBGL_lose_context')?.loseContext();
  }
}

export function connect(only) {
  const compute = { imports: {}, memory: null, card: null };
  let state = NONE;
  // Whether nothing was found, which nobody knows yet.
  let hasFailed = false;
  // Whether a `Compute` has the card. Only one can: it gives it back when it goes away, and nobody else could tell its lists from others.
  let isTaken = false;
  // Goes up when a card is given back, so that one that is found later isn't used.
  let round = 0;
  let why = '';
  let slots;
  let last = {};
  const view = (at, count) => new Uint32Array(compute.memory.buffer, at >>> 0, count);
  // A copy, because browsers don't decode memory that can be shared or grow.
  const read = (at, length) => new TextDecoder().decode(new Uint8Array(compute.memory.buffer, at >>> 0, length).slice());
  const write = (text, at, room) => new TextEncoder().encodeInto(text, new Uint8Array(compute.memory.buffer, at >>> 0, room)).written;
  // Does something that gives a number, or 0 if the card refuses or is lost.
  const attempt = (work) => {
    try {
      return work();
    } catch (error) {
      why = String(error.message || error);
      return 0;
    }
  };
  const look = async () => {
    const mine = round;
    let problem = '';
    for (const [name, kind] of [['webgpu', WebGpu], ['webgl2', WebGl]]) {
      if (only && only !== name) continue;
      try {
        const card = await kind.open();
        if (mine !== round) return card.close();
        slots = { programs: new Slots(), buffers: new Slots(), work: new Slots() };
        compute.card = card;
        state = card.kind;
        return;
      } catch (error) {
        problem += `${problem && ', '}${error.message || error}`;
      }
    }
    if (mine !== round) return;
    why = problem;
    state = NONE;
    hasFailed = true;
  };
  Object.assign(compute.imports, {
    mc_now: () => performance.now(),
    // Gives a card to a `Compute`: which kind it is, or 0 if there is none for it. Looks for one if nobody does.
    mc_open() {
      if (isTaken) {
        why = 'another `Compute` of this page has the graphics card';
        return NONE;
      }
      if (hasFailed) {
        // Who asks again wants another try.
        hasFailed = false;
        return NONE;
      }
      if (state === NONE) {
        state = LOOKING;
        look();
      }
      isTaken = state === WEBGPU || state === WEBGL;
      return state;
    },
    mc_state: () => state,
    mc_close() {
      round++;
      compute.card?.close();
      compute.card = null;
      state = NONE;
      isTaken = false;
    },
    mc_is_lost: () => Number(!compute.card || compute.card.isLost),
    mc_latency: () => compute.card.latency,
    mc_step: () => compute.card.step,
    // Texts: the name, and what went wrong last. Give how many bytes there are.
    mc_name: (at, room) => write(compute.card.name, at, room),
    mc_why: (at, room) => write(why || compute.card?.why || '', at, room),
    mc_program: (text, length, lists, count, result) =>
      attempt(() => slots.programs.add(compute.card.program(read(text, length), [...view(lists, count)], result))),
    mc_buffer: (words, items) => attempt(() => slots.buffers.add(compute.card.buffer(words, items))),
    mc_write: (buffer, at, count) =>
      attempt(() => {
        compute.card.write(slots.buffers.get(buffer), view(at, count));
        return 1;
      }),
    mc_free: (buffer) => attempt(() => compute.card.free(slots.buffers.take(buffer))),
    mc_run: (program, numbers, count, lists, length, out) =>
      attempt(() => {
        const names = [...view(lists, length)].map((name) => slots.buffers.get(name));
        const work = compute.card.run(slots.programs.get(program), view(numbers, count).slice(), names, slots.buffers.get(out));
        return slots.work.add(work);
      }),
    mc_read: (buffer) => attempt(() => slots.work.add(compute.card.read(slots.buffers.get(buffer)))),
    // Whether work is done. Afterwards the other functions say what became of it. What failed keeps its number until it is forgotten.
    mc_answer(ticket) {
      const work = slots.work.get(ticket);
      let state = LOST;
      try {
        if (!compute.card.isLost) state = compute.card.look(work);
      } catch (error) {
        // Such as no memory for the numbers here.
        state = REFUSED;
        work.why = String(error.message || error);
      }
      if (state === DONE) last = slots.work.take(ticket);
      else if (state !== WAITING) why = work.why ?? '';
      return state;
    },
    mc_stopped: () => last.stopped ?? -1,
    mc_time: () => last.time ?? 0,
    mc_count: () => last.words?.length ?? 0,
    mc_take(at) {
      if (last.words) view(at, last.words.length).set(last.words);
      last.end?.();
      last = {};
    },
    mc_forget: (ticket) => attempt(() => compute.card.forget(slots.work.take(ticket))),
  });
  return compute;
}
