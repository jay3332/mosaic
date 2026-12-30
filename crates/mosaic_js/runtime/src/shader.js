// `draw` with `pixel`: a function from a position to a color. A shader does it, all of them in one WebGL 2 context, because a page can only have about 16. Where there
// is none, or it can't do this one, the function itself runs for each pixel.
import { drawing, picture, grayOf, isValues } from './canvas.js';
import { stopped } from './stop.js';
import { liveIn } from './video.js';   //?LIVE

/** `_gl` is null where there is no WebGL 2, or no graphics card for it: a browser that computes shaders itself can take minutes to compile one. `_programs`: by the text of the shader. `_textures`: by picture. */
export const card = { _gl: undefined, _programs: new Map, _textures: new WeakMap, _behind: undefined };
export const cardOf = () => {
  if (card._gl !== undefined) return card._gl;
  const canvas = document.createElement('canvas');
  canvas.addEventListener('webglcontextlost', () => {
    [card._gl, card._programs, card._textures, card._behind] = [undefined, new Map, new WeakMap];
    document.querySelectorAll('canvas').forEach(el => el._again?.());
  });
  const gl = canvas.getContext('webgl2', { antialias: false, depth: false, failIfMajorPerformanceCaveat: true });
  return card._gl = gl && isSoftware(gl) ? null : gl;
};
/** Chromium gives a context without a graphics card since version 161, whatever it was asked for. Only it hides the name behind an extension. */
export const isSoftware = gl => {
  const name = gl.getParameter(gl.RENDERER), hidden = name === 'WebKit WebGL' && gl.getExtension('WEBGL_debug_renderer_info');
  return /swiftshader|llvmpipe|softpipe|software|basic render/i.test(hidden ? gl.getParameter(hidden.UNMASKED_RENDERER_WEBGL) : name);
};

/** What `mosaic_gpu` puts in front of its shaders, and the one for the corners. */
export const COMMON = `#version 300 es
precision highp float;precision highp int;precision highp sampler2D;
uniform vec4 target;uniform vec4 u[16];uniform sampler2D t0,t1,t2,t3,t4;
`;
export const CORNERS = 'void main(){vec2 p=mix(u[0].xy,u[0].zw,vec2(gl_VertexID&1,gl_VertexID>>1));gl_Position=vec4(p.x*target.x-1.,1.-p.y*target.y,0.,1.);}';
export const PIXEL = 'vec2 pixel(){return vec2(gl_FragCoord.x,target.w-gl_FragCoord.y);}\n';
export const programOf = (gl, text) => {
  let made = card._programs.get(text);
  if (made !== undefined) return made;
  const program = gl.createProgram();
  [[gl.VERTEX_SHADER, COMMON + CORNERS], [gl.FRAGMENT_SHADER, COMMON + PIXEL + text]].forEach(([kind, text]) => {
    const shader = gl.createShader(kind);
    gl.shaderSource(shader, text), gl.compileShader(shader), gl.attachShader(program, shader);
  });
  gl.linkProgram(program);
  made = gl.getProgramParameter(program, gl.LINK_STATUS) ? { _program: program, _u: gl.getUniformLocation(program, 'u'), _target: gl.getUniformLocation(program, 'target') } : null;
  if (made) gl.useProgram(program), [0, 1, 2, 3, 4].forEach(i => gl.uniform1i(gl.getUniformLocation(program, 't' + i), i));
  if (!made && !gl.isContextLost()) console.warn('a shader can\'t be compiled here', gl.getAttachedShaders(program).map(s => gl.getShaderInfoLog(s)).join('\n'));   //?DEV
  card._programs.set(text, made);
  return made;
};
/** Fills the texture that is bound. */
export const fillTexture = (gl, p) => {
  const T = gl.TEXTURE_2D, { _width: w, _height: h, _data: data } = p;
  gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, !data || !isValues(p));
  if (!data) gl.texImage2D(T, 0, gl.RGBA8, gl.RGBA, gl.UNSIGNED_BYTE, p._image);
  else if (!isValues(p)) gl.texImage2D(T, 0, gl.RGBA8, w, h, 0, gl.RGBA, gl.UNSIGNED_BYTE, data);
  else {
    // Four numbers in each texel, and each row in texels of its own.
    const across = Math.ceil(w / 4);
    let all = data;
    if (w % 4) {
      all = new Float32Array(across * 4 * h);
      for (let y = 0; y < h; y++) all.set(data.subarray(y * w, y * w + w), y * across * 4);
    }
    gl.texImage2D(T, 0, gl.RGBA32F, across, h, 0, gl.RGBA, gl.FLOAT, all);
  }
  [gl.TEXTURE_MIN_FILTER, gl.TEXTURE_MAG_FILTER].forEach(which => gl.texParameteri(T, which, gl.NEAREST));
  [gl.TEXTURE_WRAP_S, gl.TEXTURE_WRAP_T].forEach(which => gl.texParameteri(T, which, gl.CLAMP_TO_EDGE));
};
/** A picture for `pixel`: `{ _width, _height, _data }`, or `_image` in the place of the numbers. Nothing if it isn't there yet. */
export const seenIn = (c, p) => {
  if (p._data) return p._height ? p : undefined;
  if (p._e) return liveIn(c.canvas, p);   //?LIVE
  const image = picture(c, p, true);
  return image && (image._seen ||= { _width: image.naturalWidth, _height: image.naturalHeight, _data: undefined, _image: image });
};

/**
 * Paints with a shader, and gives whether it could. `job` has what `runPixels` needs too: `_width`, `_height` in pixels, `_size` in px, `_seen` for each picture, `_values`,
 * and for an effect `_behind`, a canvas of the same size.
 */
export const runShader = (c, text, job, stops) => {
  const gl = cardOf(), { _width: w, _height: h, _size: size, _seen: seen, _behind: behind } = job;
  const most = gl?.getParameter(gl.MAX_TEXTURE_SIZE), made = gl && [job, ...seen].every(p => !p || Math.max(p._width, p._height) <= most) && programOf(gl, text);
  if (!made) return false;
  const { canvas } = gl;
  if (canvas.width < w) canvas.width = w;
  if (canvas.height < h) canvas.height = h;
  if (gl.drawingBufferWidth < canvas.width || gl.drawingBufferHeight < canvas.height) return false;
  if (behind) {
    gl.activeTexture(gl.TEXTURE0), gl.bindTexture(gl.TEXTURE_2D, card._behind ||= gl.createTexture());
    fillTexture(gl, { _image: behind });
  }
  seen.forEach((p, i) => {
    if (!p) return;
    const old = card._textures.get(p);
    gl.activeTexture(gl.TEXTURE1 + i), gl.bindTexture(gl.TEXTURE_2D, old || gl.createTexture());
    if (!old) card._textures.set(p, gl.getParameter(gl.TEXTURE_BINDING_2D)), fillTexture(gl, p);
    else if (p._isLive) fillTexture(gl, p);   //?LIVE
  });
  gl.useProgram(made._program);
  // What `mosaic_shader::Pixel::numbers` gives. With a `step`, each pixel stands for a square, and says where the function stopped in it.
  const draw = (w, h, step) => {
    const { $width: width, $height: height } = size, { _width: right, _height: bottom } = job, u = new Float32Array(64);
    u.set([
      0, 0, w, h, width / right, 0, 0, height / bottom, 0, 0, width, height, step, right, bottom,
      ...behind ? [right / width, 0, 0, bottom / height, 0, 0, 0, 0, right - 1, bottom - 1] : [],
      ...seen.flatMap(p => p ? [p._width, isValues(p) ? -p._height : p._height] : [0, 0]), ...job._values,
    ]);
    gl.viewport(0, 0, w, h);
    gl.uniform4f(made._target, 2 / w, 2 / h, -1, h), gl.uniform4fv(made._u, u);
    gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
  };
  gl.disable(gl.BLEND);
  if (stops) findStops(gl, w, h, draw, stops);   //?DEV
  draw(w, h, 1);
  if (gl.isContextLost()) return false;
  c.drawImage(canvas, 0, canvas.height - h, w, h, 0, 0, w, h);
  return true;
};
/** Says where a shader stopped, once for each place. `stops`: places with what `panic` says there. */
export const findStops = (gl, w, h, draw, stops) => {
  const step = 8, across = Math.ceil(w / step), down = Math.ceil(h / step), found = new Uint8Array(across * down * 4);
  draw(across, down, step);
  gl.readPixels(0, 0, across, down, gl.RGBA, gl.UNSIGNED_BYTE, found);
  for (let i = 0; i < found.length; i += 4) {
    const number = (found[i] << 24 | found[i + 1] << 16 | found[i + 2] << 8 | found[i + 3]) >>> 0;
    if (number) tellStop(stops, number);
  }
};
/** What `mosaic_shader::Stop` means by its numbers. */
export const reasons = ['', 'int.overflow', 'int.divide_by_zero', 'int.shift', 'float.to_int', 'list.index', 'program.panic', 'gpu.too_long'];
export const tellStop = (stops, number) => {
  const [place, message] = stops[number >>> 3], reason = reasons[number & 7], told = stops._told ||= new Set;
  if (!told.has(number)) console.warn(`\`pixel\` stops here for some pixels, which are magenta: ${reason}${reason === 'program.panic' && message ? `, "${message}"` : ''} ${place}`);
  told.add(number);
};

/** What `pixel` reads while it runs here. */
export const reading = { _seen: undefined };
/** Colors of a picture as they are, for the processor. */
export const dataOf = p => {
  if (p._data) return p._data;
  const { _width: width, _height: height, _image: image } = p, c = Object.assign(document.createElement('canvas'), { width, height }).getContext('2d');
  c.drawImage(image, 0, 0);
  return p._data = c.getImageData(0, 0, width, height).data;
};
/** Runs `pixel` for each pixel. One that stops is clear, and magenta in a development build. */
export const runPixels = (c, pixel, pictures, job) => {
  const { _width: w, _height: h, _size: size, _seen: seen, _behind: behind } = job, out = new ImageData(w, h);
  const layer = behind && { _width: w, _height: h, _data: behind.getContext('2d').getImageData(0, 0, w, h).data, _across: w / size.$width, _down: h / size.$height };
  reading._seen = new Map(pictures.map((p, i) => [p, seen[i]]));
  for (let y = 0, i = 0; y < h; y++) for (let x = 0; x < w; x++) {
    let color = 0;
    try {
      color = pixel({ $x: (x + .5) * size.$width / w, $y: (y + .5) * size.$height / h }, size, layer);
    } catch (error) {
      if (error !== stopped._by) throw error;
      stopped._by = undefined;
      color = 0xff00ffff;   //?DEV
      if (!pixel._told) console.warn(`\`pixel\` stops here for some pixels, which are magenta: ${error.message}`), pixel._told = true;   //?DEV
    }
    for (let shift = 24; shift >= 0; shift -= 8) out.data[i++] = color >>> shift & 255;
  }
  c.putImageData(out, 0, 0);
};
/** The two numbers around a place, and how much of the second. */
export const neighbors = (at, size, smooth) => {
  if (!smooth) return [at = Math.floor(Math.min(Math.max(at || 0, 0), size - 1)), at, 0];
  const q = Math.floor(Math.min(Math.max(at - .5 || 0, 0), size - 1) * 256 + .5) / 256, first = Math.floor(q);
  return [first, Math.min(first + 1, size - 1), q - first];
};
/** Four neighbors as one, where `of(i)` is the number of the pixel `i`. */
export const mixed = (of, width, [left, right, x], [above, below, y]) => {
  const row = down => of(down * width + left) * (1 - x) + of(down * width + right) * x;
  return row(above) * (1 - y) + row(below) * y;
};
/** The color at a place, which is counted in pixels. */
export const colorAt = (p, x, y, smooth) => {
  const data = dataOf(p), across = neighbors(x, p._width, smooth), down = neighbors(y, p._height, smooth), part = k => mixed(i => Math.round(data[i * 4 + k] * data[i * 4 + 3] / 255), p._width, across, down);
  const alpha = Math.floor(mixed(i => data[i * 4 + 3], p._width, across, down) + .5), all = mixed(i => data[i * 4 + 3], p._width, across, down);
  if (!alpha) return 0;
  const [red, green, blue] = [0, 1, 2].map(k => Math.floor(Math.min(part(k) / all, 1) * 255 + .5));
  return (red << 24 | green << 16 | blue << 8 | alpha) >>> 0;
};
export const numberAt = (p, x, y, smooth) => mixed(i => p._data[i], p._width, neighbors(x * p._width, p._width, smooth), neighbors(y * p._height, p._height, smooth));
/** `layer.at` */
export const layerAt = (layer, at) => colorAt(layer, at.$x * layer._across, at.$y * layer._down, true);
/** `image.at` */
export const pictureAt = (picture, x, y, smooth) => {
  const p = reading._seen.get(picture);
  if (!p) return 0;
  return isValues(p) ? (grayOf(numberAt(p, x, y, smooth)) * 0x1010100 | 255) >>> 0 : colorAt(p, x * p._width, y * p._height, smooth);
};
/** `image.value` */
export const pictureValue = (picture, x, y, smooth) => {
  const p = reading._seen.get(picture);
  if (!p) return 0;
  return isValues(p) ? Math.fround(numberAt(p, x, y, smooth)) : Math.fround((colorAt(p, x * p._width, y * p._height, smooth) >>> 24) / 255);
};

/** An integer, a color or a case as two numbers, for a shader. */
export const halves = x => [x & 65535, x >>> 16];
/** Paints all of `c` with `pixel`. `read()` gives what that reads: pictures, and numbers. */
export const paintWith = (c, size, pixel, read, text, behind, stops) => {
  const [pictures, values] = read(), { width, height } = c.canvas;
  const job = { _width: width, _height: height, _size: size, _seen: pictures.map(p => seenIn(c, p)), _values: values, _behind: behind };
  c.resetTransform();
  runShader(c, text, job, stops) || runPixels(c, pixel, pictures, job);
};
/** A `draw` with `pixel(at, size)`. Gives the function that paints it again. */
export const shading = (el, pixel, read, text, stops) => drawing(el, (c, size) => paintWith(c, size, pixel, read, text, undefined, stops));
