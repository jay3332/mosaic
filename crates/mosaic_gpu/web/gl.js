// Connects a program with WebGL 2: the functions that `src/gl/api.rs` imports from the module "mosaic_gl".
//
//   const canvas = document.querySelector('canvas');
//   const painter = connect(canvas);
//   const { instance } = await WebAssembly.instantiateStreaming(fetch('program.wasm'), { mosaic_gl: painter.imports });
//   painter.memory = instance.exports.memory;
//
// The browser may take the context away at any time. The program notices with its next frame, and has to begin again after
// the event `webglcontextrestored` of the canvas. Without WebGL 2 it hears that when it begins.
export function connect(canvas) {
  const gl = canvas.getContext('webgl2', {
    alpha: true,
    antialias: false,
    depth: false,
    stencil: false,
    premultipliedAlpha: true,
    // Only what changes is painted.
    preserveDrawingBuffer: true,
    powerPreference: 'low-power',
  });
  const painter = { imports: {}, memory: null };
  if (!gl) {
    // The program hears of no version, and can paint in another way. Without any functions it couldn't even start.
    painter.imports = new Proxy({}, { get: () => () => 0 });
    return painter;
  }
  // Whether everything that the program made is gone, which is still so when the context is back.
  let gone = false;
  canvas.addEventListener('webglcontextlost', (event) => {
    // Without this it would never come back.
    event.preventDefault();
    gone = true;
  });
  // All vertices of a shape have the same numbers. If the first one may provide them, as in Metal and Direct3D, browsers
  // have less to do.
  const start = () => {
    const convention = gl.getExtension('WEBGL_provoking_vertex');
    convention?.provokingVertexWEBGL(convention.FIRST_VERTEX_CONVENTION_WEBGL);
  };
  start();
  canvas.addEventListener('webglcontextrestored', start);

  // Memory may move when it grows, so views on it are made again then.
  let bytes = new Uint8Array(0);
  let words, floats, halves;
  const look = () => {
    if (bytes.buffer !== painter.memory.buffer) {
      const { buffer } = painter.memory;
      bytes = new Uint8Array(buffer);
      halves = new Uint16Array(buffer);
      words = new Uint32Array(buffer);
      floats = new Float32Array(buffer);
    }
    return bytes;
  };
  // Addresses beyond 2 GiB arrive as negative numbers, which `>>>` makes right.
  const read = (at, length) => new TextDecoder().decode(look().slice(at >>> 0, (at >>> 0) + length));
  const readZ = (at) => read(at, look().indexOf(0, at >>> 0) - (at >>> 0));
  // Returns how many bytes were written.
  const write = (text, at, room) =>
    new TextEncoder().encodeInto(text, look().subarray(at >>> 0, (at >>> 0) + room)).written;
  // For pixels of a type at an address: a view, and the position in it.
  const pixels = (type, at) => {
    look();
    if (type === gl.FLOAT) return [floats, at >>> 2];
    if (type === gl.HALF_FLOAT) return [halves, at >>> 1];
    if (type === gl.UNSIGNED_INT) return [words, at >>> 2];
    return [bytes, at >>> 0];
  };

  // Programs have numbers for objects. 0 is none.
  const objects = [null];
  const free = [];
  const add = (object) => {
    const name = free.pop() ?? objects.length;
    objects[name] = object;
    return name;
  };
  const drop = (name) => {
    const object = objects[name];
    objects[name] = null;
    if (object) free.push(name);
    return object ?? null;
  };
  const locations = [];
  const f = painter.imports;

  // Those that only have numbers.
  for (const name of [
    'activeTexture', 'blendFuncSeparate', 'blitFramebuffer', 'clear', 'clearColor', 'cullFace', 'depthMask', 'disable',
    'drawArraysInstanced', 'drawElementsInstanced', 'enable', 'enableVertexAttribArray', 'flush', 'frontFace',
    'generateMipmap', 'getError', 'pixelStorei', 'readBuffer', 'renderbufferStorageMultisample', 'scissor', 'texParameteri',
    'vertexAttribDivisor', 'vertexAttribIPointer', 'vertexAttribPointer', 'viewport',
  ]) {
    f[`gl${name[0].toUpperCase()}${name.slice(1)}`] = gl[name].bind(gl);
  }
  // Those that make objects, and those that delete them.
  for (const kind of ['Buffer', 'Framebuffer', 'Renderbuffer', 'Texture', 'VertexArray']) {
    f[`glGen${kind}s`] = (n, names) => {
      for (let i = 0; i < n; i++) {
        const name = add(gl[`create${kind}`]());
        look();
        words[(names >>> 2) + i] = name;
      }
    };
    f[`glDelete${kind}s`] = (n, names) => {
      look();
      for (let i = 0; i < n; i++) gl[`delete${kind}`](drop(words[(names >>> 2) + i]));
    };
  }
  for (const kind of ['Buffer', 'Framebuffer', 'Renderbuffer', 'Texture']) {
    f[`glBind${kind}`] = (target, name) => gl[`bind${kind}`](target, objects[name]);
  }
  f.glBindVertexArray = (name) => gl.bindVertexArray(objects[name]);
  f.glFramebufferRenderbuffer = (target, place, kind, name) => gl.framebufferRenderbuffer(target, place, kind, objects[name]);
  f.glFramebufferTexture2D = (target, place, kind, name, level) => gl.framebufferTexture2D(target, place, kind, objects[name], level);

  f.glCreateShader = (kind) => add(gl.createShader(kind));
  f.glShaderSource = (shader, n, texts, lengths) => {
    look();
    let source = '';
    for (let i = 0; i < n; i++) source += read(words[(texts >>> 2) + i], words[(lengths >>> 2) + i]);
    gl.shaderSource(objects[shader], source);
  };
  f.glCompileShader = (shader) => gl.compileShader(objects[shader]);
  f.glDeleteShader = (shader) => gl.deleteShader(drop(shader));
  f.glCreateProgram = () => add(gl.createProgram());
  f.glAttachShader = (program, shader) => gl.attachShader(objects[program], objects[shader]);
  f.glLinkProgram = (program) => gl.linkProgram(objects[program]);
  f.glDeleteProgram = (program) => gl.deleteProgram(drop(program));
  f.glUseProgram = (program) => gl.useProgram(objects[program]);
  const INFO_LOG_LENGTH = 0x8b84;
  for (const kind of ['Shader', 'Program']) {
    const log = (name) => gl[`get${kind}InfoLog`](objects[name]) ?? '';
    f[`glGet${kind}iv`] = (name, what, out) => {
      // With room for characters of several bytes, and a zero.
      const value = what === INFO_LOG_LENGTH ? 3 * log(name).length + 1 : gl[`get${kind}Parameter`](objects[name], what);
      look();
      words[out >>> 2] = Number(value);
    };
    f[`glGet${kind}InfoLog`] = (name, room, length, out) => {
      const written = write(log(name), out, room);
      words[length >>> 2] = written;
    };
  }
  f.glGetUniformLocation = (program, name) => {
    const location = gl.getUniformLocation(objects[program], readZ(name));
    return location ? locations.push(location) - 1 : -1;
  };
  f.glUniform1i = (location, value) => gl.uniform1i(locations[location] ?? null, value);
  f.glUniform4fv = (location, n, values) => {
    look();
    gl.uniform4fv(locations[location] ?? null, floats, values >>> 2, 4 * n);
  };

  // WebGL takes a length of 0 for everything up to the end of the memory.
  f.glBufferData = (target, size, data, usage) =>
    data && size ? gl.bufferData(target, look(), usage, data >>> 0, size) : gl.bufferData(target, size, usage);
  f.glBufferSubData = (target, offset, size, data) => {
    if (size) gl.bufferSubData(target, offset, look(), data >>> 0, size);
  };
  f.glTexImage2D = (target, level, internal, width, height, border, format, type, data) =>
    data
      ? gl.texImage2D(target, level, internal, width, height, border, format, type, ...pixels(type, data))
      : gl.texImage2D(target, level, internal, width, height, border, format, type, null);
  f.glTexSubImage2D = (target, level, x, y, width, height, format, type, data) =>
    gl.texSubImage2D(target, level, x, y, width, height, format, type, ...pixels(type, data));
  f.glReadPixels = (x, y, width, height, format, type, out) =>
    gl.readPixels(x, y, width, height, format, type, ...pixels(type, out));
  f.glDrawBuffers = (n, buffers) => {
    look();
    gl.drawBuffers(Array.from(words.subarray(buffers >>> 2, (buffers >>> 2) + n)));
  };
  f.glInvalidateFramebuffer = (target, n, what) => {
    look();
    gl.invalidateFramebuffer(target, Array.from(words.subarray(what >>> 2, (what >>> 2) + n)));
  };
  f.glGetIntegerv = (what, out) => {
    const value = gl.getParameter(what) ?? 0;
    look();
    words[out >>> 2] = value;
  };
  f.glGetGraphicsResetStatus = () => (gone || gl.isContextLost() ? 1 : 0);

  // Instead of functions that return texts.
  f.glText = (what, out, room) => {
    const known = gl.getExtension('WEBGL_debug_renderer_info');
    let text;
    if (what === gl.VERSION) {
      // Only who begins asks for this.
      gone = gl.isContextLost();
      text = gone ? 'nothing: the context is lost' : 'OpenGL ES 3.0 (WebGL 2.0)';
    } else if (what === gl.RENDERER && known) text = gl.getParameter(known.UNMASKED_RENDERER_WEBGL);
    else if (what === gl.VENDOR && known) text = gl.getParameter(known.UNMASKED_VENDOR_WEBGL);
    else text = gl.getParameter(what);
    return write(text ?? '', out, room);
  };
  f.glExtension = (name, length) => (gl.getExtension(read(name, length).replace(/^GL_/, '')) ? 1 : 0);
  f.glResize = (width, height) => {
    if (canvas.width !== width) canvas.width = width;
    if (canvas.height !== height) canvas.height = height;
  };
  return painter;
}
