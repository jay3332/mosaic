// Effects: a `draw` whose `pixel` sees what is behind it. No browser gives that to a page, so it is painted here once more, from what the page says about itself: colors,
// gradients, borders, shadows, round corners, pictures, drawings, icons, texts, layers, opacity, `blur`, `backdrop_blur` and `blend`. What a field has in it and lines under
// texts are missing, and pictures from other servers, which nobody may read.
import { canvases, drawing, picture } from './canvas.js';
import { layers } from './layer.js';
import { paintWith } from './shader.js';

/** `_all`: every effect, with the function that paints it. `_asked`: those to paint. `_late` tells of the end of a frame. `_canvas`: a 2D context to paint in. */
export const effects = { _all: new Map, _asked: false, _late: undefined, _canvas: undefined };
/** A `draw` with `pixel(at, size, behind)`. Gives the function that paints it again. */
export const effect = (el, pixel, read, text, stops) => {
  watchPage();
  return drawing(el, (c, size) => paintWith(c, size, pixel, read, text, paintBehind(el, size), stops), (el, run, isResizing) => {
    effects._all.set(el, run);
    askEffects(isResizing);
  });
};
/** Paints all effects again: at the end of the next frame, or of this one if it has begun, after everything that they could show. */
export const askEffects = isResizing => {
  if (effects._asked) return;
  effects._asked = true;
  // While sizes are told, nothing else can be told of them.
  if (isResizing) return queueMicrotask(paintEffects);
  effects._late ||= new ResizeObserver(() => { if (effects._asked) paintEffects() });
  effects._late.disconnect(), effects._late.observe(document.documentElement);
  // So that there is a frame.
  requestAnimationFrame(() => {});
};
export const isBefore = (a, b) => a.compareDocumentPosition(b) & 4;
export const paintEffects = () => {
  effects._asked = false;
  for (const el of effects._all.keys()) if (!el.isConnected) effects._all.delete(el);
  const all = [...effects._all].sort(([a], [b]) => isBefore(a, b) ? -1 : 1);
  all.forEach(([, run]) => run());
  // What moves by itself says nothing about it.
  if (document.getAnimations().some(({ playState, effect }) => playState === 'running' && effect?.target && all.some(([el]) => el !== effect.target && isBefore(effect.target, el)))) requestAnimationFrame(() => askEffects());
};
/** Everything that can change what is behind an effect. */
export const watchPage = () => {
  if (canvases._painted) return;
  const ask = canvases._painted = () => { if (effects._all.size) askEffects() };
  new MutationObserver(ask).observe(document, { subtree: true, childList: true, characterData: true, attributeFilter: ['class', 'style', 'src', 'd', 'open', 'data-theme'] });
  'scroll load input change pointerover pointerout pointerdown pointerup keydown keyup focusin focusout transitionrun animationstart toggle'.split(' ').forEach(type => document.addEventListener(type, ask, { capture: true, passive: true }));
};

/** How an element is turned and scaled by its own style. */
export const ownTurn = s => {
  const turn = new DOMMatrix;
  if (s.rotate !== 'none') turn.rotateSelf(parseFloat(s.rotate));
  if (s.scale !== 'none') {
    const [x, y = x] = s.scale.split(' ').map(Number);
    turn.scaleSelf(x, y);
  }
  if (s.transform !== 'none') turn.multiplySelf(new DOMMatrix(s.transform));
  turn.e = turn.f = 0;
  return turn;
};
export const turnOf = el => {
  let turn = new DOMMatrix;
  for (; el; el = el.parentElement) turn = ownTurn(getComputedStyle(el)).multiply(turn);
  return turn;
};
/** The middle of an element in the window, and its size before it is turned. */
export const boxOf = (el, s, turn) => {
  const { x, y, width, height } = el.getBoundingClientRect(), box = { _x: x + width / 2, _y: y + height / 2, _width: width, _height: height };
  if (!turn.isIdentity) box._width = el.offsetWidth ?? parseFloat(s.width), box._height = el.offsetHeight ?? parseFloat(s.height);
  return box;
};
export const isGroup = s => s.opacity < 1 || s.filter !== 'none' || s.mixBlendMode !== 'normal';
export const newCanvas = (width, height) => Object.assign(document.createElement('canvas'), { width, height }).getContext('2d');

/** A canvas with what is behind the content of `el`, since the nearest view around it that is painted as a whole. */
export const paintBehind = (el, { $width: width, $height: height }) => {
  const { width: w, height: h } = el, c = effects._canvas ||= newCanvas(w, h), s = getComputedStyle(el), turn = turnOf(el), box = boxOf(el, s, turn);
  c.canvas.width = w, c.canvas.height = h;
  const side = name => parseFloat(s['padding' + name]) + parseFloat(s[`border${name}Width`]);
  // From the window to the pixels of `el`.
  const base = new DOMMatrix().scaleSelf(w / width, h / height).translateSelf((width - side('Left') + side('Right')) / 2, (height - side('Top') + side('Bottom')) / 2);
  base.multiplySelf(turn.inverse()).translateSelf(-box._x, -box._y);
  let root = el;
  while (root && !layers.includes(root) && !isGroup(getComputedStyle(root))) root = root.parentElement;
  if (root && isGroup(getComputedStyle(root))) paintView(c, root, base, root.parentElement ? turnOf(root.parentElement) : new DOMMatrix, el, true);
  else {
    c.fillStyle = '#fff', c.fillRect(0, 0, w, h);
    if (paintView(c, document.documentElement, base, new DOMMatrix, el)) return c.canvas;
    for (const layer of layers) {
      c.resetTransform(), c.fillStyle = getComputedStyle(layer, '::backdrop').backgroundColor, c.fillRect(0, 0, w, h);
      if (paintView(c, layer, base, turnOf(layer.parentElement), el, true)) break;
    }
  }
  return c.canvas;
};
/** Paints an element and all in it, but nothing from `end` on. Gives whether it came to that. */
export const paintView = (c, el, base, around, end, isFirst) => {
  const s = getComputedStyle(el);
  if (s.display === 'none' || !isFirst && layers.includes(el)) return false;
  if (!isFirst && isGroup(s)) {
    const { width, height } = c.canvas, own = newCanvas(width, height), scale = Math.hypot(base.a, base.b);
    paintView(own, el, base, around, end, true);
    c.save(), c.resetTransform(), c.globalAlpha = s.opacity;
    if (s.mixBlendMode !== 'normal') c.globalCompositeOperation = s.mixBlendMode === 'plus-lighter' ? 'lighter' : s.mixBlendMode;
    if (s.filter !== 'none') c.filter = scaled(s.filter, scale);
    c.drawImage(own.canvas, 0, 0), c.restore();
    return false;
  }
  const turn = around.multiply(ownTurn(s)), box = boxOf(el, s, turn), { _width: w, _height: h } = box;
  const isSeen = s.visibility === 'visible' && s.display !== 'contents' && w > 0 && h > 0;
  // The left top corner of the element is at 0.
  const place = () => c.setTransform(base.translate(box._x, box._y).multiply(turn).translate(-w / 2, -h / 2));
  if (isSeen) place(), paintBox(c, el, s, w, h);
  if (el === end) return true;
  if (isSeen && /^(img|canvas|svg)$/.test(el.localName)) return paintPicture(c, el, s, w, h), false;
  const cuts = isSeen && s.overflowX !== 'visible' && el !== document.body;
  if (cuts) c.save(), place(), c.beginPath(), c.roundRect(0, 0, w, h, cornersOf(s, w, h)), c.clip();
  let found = false;
  const z = node => node.nodeType === 1 && +getComputedStyle(node).zIndex || 0;
  for (const node of [...el.childNodes].sort((a, b) => z(a) - z(b))) {
    if (node.nodeType === 1 ? found = paintView(c, node, base, turn, end) : node.nodeType === 3 && s.visibility === 'visible' && (paintWords(c, node, s, base, turn), false)) break;
  }
  if (cuts) c.restore();
  return found;
};
export const cornersOf = (s, w, h) => ['TopLeft', 'TopRight', 'BottomRight', 'BottomLeft'].map(name => {
  const text = s[`border${name}Radius`];
  return parseFloat(text) * (text.includes('%') ? Math.min(w, h) / 100 : 1);
});
/** `a(1, 2), b` as two texts. */
export const partsOf = text => text.match(/(?:[^,(]|\((?:[^()]|\([^()]*\))*\))+/g).map(part => part.trim());
/** A filter in pixels of a canvas. */
export const scaled = (filter, scale) => filter.replace(/([\d.]+)px/g, (_, n) => n * scale + 'px');
/** Shadows, background and border. */
export const paintBox = (c, el, s, w, h) => {
  const corners = cornersOf(s, w, h), shape = (by = 0) => (c.beginPath(), c.roundRect(-by, -by, Math.max(w + 2 * by, 0), Math.max(h + 2 * by, 0), corners.map(r => r && Math.max(r + by, 0))));
  const shadows = s.boxShadow === 'none' ? [] : partsOf(s.boxShadow).reverse(), shadow = (text, isInset) => {
    if (text.endsWith('inset') !== isInset) return;
    const color = /^\S+\([^)]*\)|^\S+/.exec(text)[0], [x, y, blur, spread] = text.slice(color.length).match(/-?[\d.]+/g).map(Number), m = c.getTransform(), far = 1e4;
    c.save(), c.beginPath();
    if (!isInset) c.rect(-far, -far, 2 * far, 2 * far);
    c.roundRect(0, 0, w, h, corners), c.clip('evenodd');
    // The shape itself is far away, so that only its shadow is seen.
    c.shadowColor = color, c.shadowBlur = blur * Math.hypot(m.a, m.b), c.shadowOffsetX = m.a * x + m.c * y + far, c.shadowOffsetY = m.b * x + m.d * y;
    m.e -= far, c.setTransform(m), shape(isInset ? -spread : spread);
    if (isInset) c.rect(-w - blur * 3 - Math.abs(x), -h - blur * 3 - Math.abs(y), 3 * w + blur * 6 + 2 * Math.abs(x), 3 * h + blur * 6 + 2 * Math.abs(y));
    c.fillStyle = '#000', c.fill('evenodd'), c.restore();
  };
  shadows.forEach(text => shadow(text, false));
  if (s.backdropFilter && s.backdropFilter !== 'none') {
    const { canvas } = c, m = c.getTransform(), seen = newCanvas(canvas.width, canvas.height);
    seen.filter = scaled(s.backdropFilter, Math.hypot(m.a, m.b)), seen.drawImage(canvas, 0, 0);
    c.save(), shape(), c.clip(), c.resetTransform(), c.drawImage(seen.canvas, 0, 0), c.restore();
  }
  shape(), c.fillStyle = s.backgroundColor, c.fill();
  if (s.backgroundImage !== 'none') partsOf(s.backgroundImage).reverse().forEach(text => {
    const address = /^url\("(.*)"\)$/.exec(text)?.[1], gradient = !address && gradientOf(c, text, w, h);
    if (gradient) c.fillStyle = gradient, c.fill();
    const image = address && picture({ canvas: el }, address, true);
    if (image) c.save(), c.clip(), drawFitted(c, image, 'cover', w, h), c.restore();
  });
  shadows.forEach(text => shadow(text, true));
  const sides = ['Top', 'Right', 'Bottom', 'Left'].map(name => [parseFloat(s[`border${name}Width`]), s[`border${name}Color`]]), [[top, color], [right], [bottom], [left]] = sides;
  if (sides.every(([width, of]) => width === top && of === color)) {
    if (top) shape(-top / 2), c.lineWidth = top, c.strokeStyle = color, c.stroke();
  } else [[0, 0, w, top], [w - right, 0, right, h], [0, h - bottom, w, bottom], [0, 0, left, h]].forEach((r, i) => { c.fillStyle = sides[i][1], c.fillRect(...r) });
};
/** A gradient as `getComputedStyle` writes it, for a box with this size. */
export const gradientOf = (c, text, w, h) => {
  const [, kind, inside] = /^(linear|radial|conic)-gradient\((.*)\)$/s.exec(text) || [];
  if (!kind) return;
  const parts = partsOf(inside), form = /^(rgb|color|okl|lab|lch|hsl|#)/.test(parts[0]) ? '' : parts.shift(), length = (text, of) => parseFloat(text) * (text.endsWith('%') ? of / 100 : 1);
  const [, left = '50%', top = '50%'] = /at (\S+) (\S+)/.exec(form) || [], x = length(left, w), y = length(top, h);
  let g, line = 1;
  if (kind === 'linear') {
    const a = parseFloat(/[-\d.]+deg/.exec(form)?.[0] ?? 180) * Math.PI / 180, sin = Math.sin(a), cos = Math.cos(a), half = (Math.abs(w * sin) + Math.abs(h * cos)) / 2;
    line = 2 * half, g = c.createLinearGradient(w / 2 - sin * half, h / 2 + cos * half, w / 2 + sin * half, h / 2 - cos * half);
  } else if (kind === 'radial') {
    const given = /^(?:circle )?([\d.]+)px/.exec(form)?.[1];
    line = +given || Math.max(x, y, w - x, h - y), g = c.createRadialGradient(x, y, 0, x, y, line);
  } else g = c.createConicGradient((parseFloat(/from ([-\d.]+)deg/.exec(form)?.[1] ?? 0) - 90) * Math.PI / 180, x, y);
  const stops = parts.map(text => {
    const [, color, at] = /^(.*?)(?: ([-\d.]+(?:%|px|deg)))?$/.exec(text);
    return [color, at && (at.endsWith('deg') ? parseFloat(at) / 360 : length(at, line) / line)];
  });
  stops[0][1] ??= 0, stops.at(-1)[1] ??= 1;
  let last = 0;
  stops.forEach((stop, i) => {
    if (stop[1] === undefined) {
      const next = stops.findIndex((s, k) => k > i && s[1] !== undefined);
      stop[1] = last + (stops[next][1] - last) / (next - i + 1);
    }
    g.addColorStop(last = Math.min(Math.max(stop[1], last), 1), stop[0]);
  });
  return g;
};
export const drawFitted = (c, image, fit, w, h) => {
  if (fit === 'fill') return c.drawImage(image, 0, 0, w, h);
  const iw = image.naturalWidth || image.width, ih = image.naturalHeight || image.height, scale = Math[fit === 'cover' ? 'max' : 'min'](w / iw, h / ih);
  c.drawImage(image, (w - iw * scale) / 2, (h - ih * scale) / 2, iw * scale, ih * scale);
};
/** Whether a page may read what an <img> or <canvas> shows: nothing comes from another server. Those with `read ` in front were asked for in a way that says so. */
export const isReadable = el => (el.localName === 'img' ? [el.src] : [...el._pictures?.keys() ?? []]).every(address => /^(data:|read )/.test(address) || new URL(address, location).origin === location.origin);
/** What an <img>, <canvas> or <svg> shows. */
export const paintPicture = (c, el, s, w, h) => {
  const [top, right, bottom, left] = ['Top', 'Right', 'Bottom', 'Left'].map(name => parseFloat(s['padding' + name]) + parseFloat(s[`border${name}Width`]));
  c.save(), c.beginPath(), c.roundRect(0, 0, w, h, cornersOf(s, w, h)), c.clip(), c.translate(left, top);
  w -= left + right, h -= top + bottom;
  if (el.localName === 'svg') {
    const { x, y, width, height } = el.viewBox.baseVal, scale = Math.min(w / width, h / height);
    c.translate((w - width * scale) / 2, (h - height * scale) / 2), c.scale(scale, scale), c.translate(-x, -y);
    el.querySelectorAll('path').forEach(el => {
      const s = getComputedStyle(el), path = new Path2D(el.getAttribute('d'));
      if (s.fill !== 'none') c.fillStyle = s.fill, c.fill(path, s.fillRule);
      if (s.stroke !== 'none') c.strokeStyle = s.stroke, c.lineWidth = parseFloat(s.strokeWidth), c.lineCap = s.strokeLinecap, c.lineJoin = s.strokeLinejoin, c.stroke(path);
    });
  } else if (el.localName === 'canvas' ? el.width && el.height : el.complete && el.naturalWidth) if (isReadable(el)) drawFitted(c, el, s.objectFit, w, h);
  c.restore();
};
/** The texts of the lines that a text node has, each with its box. */
export const textLines = node => {
  const range = document.createRange(), box = (from, to) => (range.setStart(node, from), range.setEnd(node, to), range.getBoundingClientRect()), lines = [];
  range.selectNodeContents(node);
  if (range.getClientRects().length < 2) return [{ _text: node.data, _box: range.getBoundingClientRect() }];
  for (const word of node.data.matchAll(/\S+/g)) {
    const from = word.index, to = from + word[0].length, at = box(from, to), line = lines.at(-1);
    if (line && Math.abs(line._top - at.top) < at.height / 2) line._to = to;
    else lines.push({ _from: from, _to: to, _top: at.top });
  }
  return lines.map(({ _from: from, _to: to }) => ({ _text: node.data.slice(from, to), _box: box(from, to) }));
};
export const paintWords = (c, node, s, base, turn) => {
  if (!node.data.trim()) return;
  textLines(node).forEach(({ _text: text, _box: { x, y, width, height } }) => {
    c.setTransform(base.translate(x + width / 2, y + height / 2).multiply(turn));
    c.font = `${s.fontStyle} ${s.fontWeight} ${s.fontSize} ${s.fontFamily}`, c.letterSpacing = s.letterSpacing === 'normal' ? '0px' : s.letterSpacing;
    c.direction = s.direction, c.textAlign = 'center', c.fillStyle = s.color;
    const { fontBoundingBoxAscent: above, fontBoundingBoxDescent: below } = c.measureText(text);
    c.fillText(text, 0, (above - below) / 2);
  });
};
