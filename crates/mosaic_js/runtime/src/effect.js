// Effects: a `draw` whose `pixel` sees what is behind it. No browser gives that to a page, so it is painted here once more, from what the page says about itself: colors,
// gradients, borders, shadows, round corners, pictures, drawings, icons, texts, fields, what is selected, layers, opacity, `blur`, `backdrop_blur` and `blend`. The caret is
// missing, and so are pictures from other servers that don't allow pages to read them.
import { canvases, drawing, picture, readsFromRight } from './canvas.js';
import { frameIn } from './video.js';   //?LIVE
import { layers } from './layer.js';
import { cardOf, paintWith } from './shader.js';

/** `_all`: every effect, with the function that paints it. `_asked`: those to paint. `_late` tells of the end of a frame. `_canvas`: a 2D context to paint in, and `_ink` one
 * for lines under texts. `_cuts`: the lines that are seen of texts that are cut off. `_field`: an element that nobody sees, with the text of a field. */
export const effects = { _all: new Map, _asked: false, _late: undefined, _canvas: undefined, _ink: undefined, _cuts: new Map, _field: undefined };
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
  'scroll load input change pointerover pointerout pointerdown pointerup keydown keyup focusin focusout selectionchange transitionrun animationstart toggle'.split(' ').forEach(type => document.addEventListener(type, ask, { capture: true, passive: true }));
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
/** Without a graphics card, `pixel` runs here and reads what is painted. */
export const newCanvas = (width, height) => Object.assign(document.createElement('canvas'), { width, height }).getContext('2d', { willReadFrequently: !cardOf() });

/** A canvas with what is behind the content of `el`, since the nearest view around it that is painted as a whole. */
export const paintBehind = (el, { $width: width, $height: height }) => {
  const { width: w, height: h } = el, c = effects._canvas ||= newCanvas(w, h), s = getComputedStyle(el), turn = turnOf(el), box = boxOf(el, s, turn);
  c.canvas.width = w, c.canvas.height = h;
  effects._cuts.clear();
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
/** Paints an element and all in it, but nothing from `end` on. Gives whether it came to that. `drawn`: the lines that the texts in it have from views around it. */
export const paintView = (c, el, base, around, end, isFirst, drawn = []) => {
  const s = getComputedStyle(el);
  if (s.display === 'none' || !isFirst && layers.includes(el)) return false;
  if (!isFirst && isGroup(s)) {
    const { width, height } = c.canvas, own = newCanvas(width, height), scale = Math.hypot(base.a, base.b);
    paintView(own, el, base, around, end, true, drawn);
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
  // A part of a text has a box on each line.
  const parts = s.display === 'inline' && turn.isIdentity ? [...el.getClientRects()] : [];
  if (isSeen && parts.length > 1) parts.forEach(({ x, y, width, height }) => { c.setTransform(base.translate(x, y)), paintBox(c, el, s, width, height) });
  else if (isSeen) place(), paintBox(c, el, s, w, h);
  if (el === end) return true;
  const ring = () => { if (isSeen && s.outlineStyle !== 'none') place(), paintRing(c, s, w, h) };
  if (isSeen && el.localName === 'video') return paintPicture(c, el, s, w, h), false;   //?LIVE
  if (isSeen && /^(img|canvas|svg)$/.test(el.localName)) return paintPicture(c, el, s, w, h), false;
  if (/^(input|textarea)$/.test(el.localName)) {
    if (isSeen) place(), paintField(c, el, s, base.translate(box._x, box._y).multiply(turn).translate(-w / 2, -h / 2), w, h), ring();
    return false;
  }
  if (s.textDecorationLine !== 'none') drawn = [...drawn, s];
  if (turn.isIdentity && (s.textOverflow === 'ellipsis' || +s.webkitLineClamp)) cutTexts(c, el, s);
  const cuts = isSeen && s.overflowX !== 'visible' && el !== document.body;
  if (cuts) c.save(), place(), c.beginPath(), c.roundRect(0, 0, w, h, cornersOf(s, w, h)), c.clip();
  let found = false;
  const z = node => node.nodeType === 1 && +getComputedStyle(node).zIndex || 0;
  for (const node of [...el.childNodes].sort((a, b) => z(a) - z(b))) {
    if (node.nodeType === 1 ? found = paintView(c, node, base, turn, end, false, drawn) : node.nodeType === 3 && s.visibility === 'visible' && (paintWords(c, node, s, base, turn, drawn, pickedIn(node, s)), false)) break;
  }
  if (cuts) c.restore();
  if (!found) ring();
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
/** A picture whose pixels can be read, for an element that shows it. */
export const readable = (el, address) => {
  el._again ||= () => askEffects();
  return picture({ canvas: el }, address, true);
};
/** What shows that a view has the focus. */
export const paintRing = (c, s, w, h) => {
  const width = parseFloat(s.outlineWidth), by = parseFloat(s.outlineOffset) + width / 2;
  c.beginPath(), c.roundRect(-by, -by, Math.max(w + 2 * by, 0), Math.max(h + 2 * by, 0), cornersOf(s, w, h).map(r => r && Math.max(r + by, 0)));
  c.lineWidth = width, c.strokeStyle = s.outlineColor, c.stroke();
};
/** Shadows, background and border. */
export const paintBox = (c, el, s, w, h) => {
  // Pictures that it doesn't show any more are forgotten. A <canvas> does that itself.
  if (el.localName !== 'canvas' && el._pictures) [el._pictures, el._older] = [new Map, el._pictures];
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
    const image = address && readable(el, address);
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
  } else if (el._shows?._e) {   //?LIVE
    el._again ||= () => askEffects();   //?LIVE
    const { _shows: p } = el, image = frameIn(el, p, true);   //?LIVE
    if (el === p._e && p._isTurned) c.translate(w, 0), c.scale(-1, 1); // The element itself is turned already.   //?LIVE
    if (image) drawFitted(c, image, s.objectFit, w, h);   //?LIVE
  } else if (el.localName === 'canvas' ? el.width && el.height : el.complete && el.naturalWidth) {
    const image = isReadable(el) ? el : el.localName === 'img' && readable(el, el.src);
    if (image) drawFitted(c, image, s.objectFit, w, h);
  }
  c.restore();
};
/** The lines of a text node: the text of each, where it is in the node, and its box. */
export const textLines = node => {
  const { data } = node, range = document.createRange(), box = (from, to) => (range.setStart(node, from), range.setEnd(node, to), range), lines = [];
  const add = (from, to, top, height) => {
    const line = lines.at(-1);
    if (line && Math.abs(line._top - top) < height / 2) line._to = to;
    else lines.push({ _from: from, _to: to, _top: top });
  };
  if (box(0, data.length).getClientRects().length < 2) lines.push({ _from: 0, _to: data.length });
  else for (const found of data.matchAll(/\s+|\S+/g)) {
    const word = found[0], from = found.index, to = from + word.length, { top, height } = box(from, to).getBoundingClientRect();
    // Spaces belong to the line before them, even if there is no room for them.
    if (lines[0] && !word.trim()) lines.at(-1)._to = to;
    else if (range.getClientRects().length < 2) add(from, to, top, height);
    else {
      // A word that is broken.
      let at = from;
      for (const letter of word) {
        const { top, height } = box(at, at + letter.length).getBoundingClientRect();
        add(at, at += letter.length, top, height);
      }
    }
  }
  lines.forEach(line => {
    line._text = data.slice(line._from, line._to).replace(/[\r\n]+$/, ''), line._to = line._from + line._text.length;
    line._box = box(line._from, line._to).getBoundingClientRect();
    // Spaces at the end that the page gives no room aren't in the box either.
    const end = line._text.trimEnd().length;
    if (end && end < line._text.length && !box(line._from + end, line._to).getBoundingClientRect().width) line._text = line._text.slice(0, end);
  });
  return lines.filter(line => line._text);
};
export const useFontOf = (c, s) => {
  c.font = `${s.fontStyle} ${s.fontWeight} ${s.fontSize} ${s.fontFamily}`, c.letterSpacing = s.letterSpacing === 'normal' ? '0px' : s.letterSpacing;
  c.fontKerning = 'normal';
};
/** Whether a paragraph is read from right to left: the one with the character at `at` of a text node. */
export const isFromRight = (node, at) => {
  let el = node.parentElement;
  while (getComputedStyle(el).display === 'inline') el = el.parentElement;
  const s = getComputedStyle(el), from = node.data.lastIndexOf('\n', at - 1) + 1;
  return s.unicodeBidi === 'plaintext' ? readsFromRight(from ? node.data.slice(from) : el.textContent) : s.direction === 'rtl';
};
/** Finds what is seen of the texts in an element that ends them with "…". */
export const cutTexts = (c, el, s) => {
  const { left, right, bottom } = el.getBoundingClientRect(), nodes = document.createTreeWalker(el, NodeFilter.SHOW_TEXT), rows = [];
  let isMore = false;
  while (nodes.nextNode()) {
    const node = nodes.currentNode, seen = [];
    textLines(node).forEach(line => {
      const { y, height } = line._box, row = rows.at(-1);
      line._style = getComputedStyle(node.parentElement);
      if (y + height / 2 > bottom) return isMore = true;
      seen.push(line);
      if (row && Math.abs(row[0]._box.y - y) < height / 2) row.push(line);
      else rows.push([line]);
    });
    effects._cuts.set(node, seen);
  }
  const isRight = isFromRight({ parentElement: el, data: '' }, 0);
  useFontOf(c, s);
  const dots = c.measureText('…').width;
  rows.forEach((row, i) => {
    // How far something is from where the line begins.
    const far = ({ _box: box }, isEnd) => isRight ? right - (isEnd ? box.left : box.right) : (isEnd ? box.right : box.left) - left, room = right - left;
    if (!(isMore && i === rows.length - 1) && row.every(line => far(line, true) < room + .5)) return;
    const start = far(row[0]);
    for (const line of row.reverse()) {
      const own = room - dots - far(line) + start;
      useFontOf(c, line._style);
      while (line._text && c.measureText(line._text).width > own) line._text = line._text.replace(/.$/su, '');
      line._to = line._from + line._text.length;
      const width = c.measureText(line._text).width, { x, y, right: end, height } = line._box;
      line._box = new DOMRect(isRight ? end - width : x, y, width, height);
      if (!line._text && line !== row.at(-1)) continue;
      line._dots = s;
      break;
    }
  });
};
/** What is selected of a text node: from where, to where, and its color. */
export const pickedIn = (node, s) => {
  const all = getSelection();
  if (all.isCollapsed || !all.containsNode(node, true) || (s.userSelect || s.webkitUserSelect) === 'none') return;
  const range = all.getRangeAt(0);
  return [range.startContainer === node ? range.startOffset : 0, range.endContainer === node ? range.endOffset : node.data.length, pickedColor(node.parentElement)];
};
export const pickedColor = el => {
  const color = getComputedStyle(el, '::selection').backgroundColor;
  return !color || color === 'rgba(0, 0, 0, 0)' ? 'Highlight' : color;
};
/** `drawn`: the styles of views that draw lines under or through this text. `picked` is what `pickedIn` gives. */
export const paintWords = (c, node, s, base, turn, drawn, picked) => {
  if (!node.data) return;
  let isRight;
  (effects._cuts.get(node) || textLines(node)).forEach(line => {
    const { _text: text, _from: from, _to: to, _box: { x, y, width, height }, _dots: dots } = line;
    if (isRight === undefined || node.data[from - 1] === '\n') isRight = isFromRight(node, from);
    const place = c => c.setTransform(base.translate(x + width / 2, y + height / 2).multiply(turn));
    place(c), useFontOf(c, s);
    if (picked && picked[0] < to && picked[1] > from) {
      const range = document.createRange(), high = parseFloat(s.lineHeight) || height;
      range.setStart(node, Math.max(picked[0], from)), range.setEnd(node, Math.min(picked[1], to));
      // The end of a line is shown as a space.
      const box = range.getBoundingClientRect(), more = picked[1] > to && to < node.data.length ? c.measureText(' ').width : 0;
      const m = c.getTransform(), start = box.x - x - width / 2 - (isRight && more);
      // It begins and ends with whole pixels where nothing is turned.
      const whole = at => m.b || m.c ? at : (Math.round(m.a * at + m.e) - m.e) / m.a, left = whole(start);
      c.fillStyle = picked[2], c.fillRect(left, -high / 2, whole(start + box.width + more) - left, high);
    }
    c.direction = isRight ? 'rtl' : 'ltr', c.textAlign = 'center', c.fillStyle = s.color;
    const { fontBoundingBoxAscent: above, fontBoundingBoxDescent: below } = c.measureText(text), baseline = (above - below) / 2;
    const lines = isThrough => drawn.forEach(of => {
      if (!of.textDecorationLine.includes(isThrough ? 'line-through' : 'underline')) return;
      const m = c.getTransform(), size = Math.max(parseFloat(of.fontSize) / 10, 1), top = isThrough ? baseline - above / 3 - size / 2 : baseline + Math.max(Math.ceil(size / 2), 1);
      // Browsers paint them on whole pixels of the page where nothing is turned.
      const scale = devicePixelRatio, isEven = !m.b && !m.c, thick = isEven ? Math.floor(size) : size, at = isEven ? (Math.round((m.d * top + m.f) / scale) * scale - m.f) / m.d : top;
      if (isThrough) return c.fillStyle = of.color, c.fillRect(-width / 2, at, width, thick);
      // It is interrupted where letters reach through it.
      const { width: w, height: h } = c.canvas, ink = effects._ink ||= newCanvas(w, h);
      ink.canvas.width = w, ink.canvas.height = h;
      place(ink), useFontOf(ink, s), ink.direction = c.direction, ink.textAlign = 'center', ink.lineJoin = 'round';
      ink.fillStyle = of.color, ink.fillRect(-width / 2, at, width, thick);
      ink.globalCompositeOperation = 'destination-out', ink.lineWidth = 2 * thick, ink.fillText(text, 0, baseline), ink.strokeText(text, 0, baseline);
      c.save(), c.resetTransform(), c.drawImage(ink.canvas, 0, 0), c.restore();
    });
    lines();
    c.fillStyle = s.color, c.fillText(text, 0, baseline);
    lines(true);
    if (dots) useFontOf(c, dots), c.fillStyle = dots.color, c.textAlign = isRight ? 'right' : 'left', c.fillText('…', isRight ? -width / 2 : width / 2, baseline);
  });
};
/** The text of a field. No page is told where its lines are, so an element of the same size, out of sight, has the same text. Its place is that of the field in `base`. */
export const paintField = (c, el, s, base, w, h) => {
  const { value, placeholder } = el, isMany = el.localName === 'textarea', [top, right, bottom, left] = ['Top', 'Right', 'Bottom', 'Left'].map(name => parseFloat(s[`border${name}Width`]));
  // A bar for scrolling takes some of the width.
  const width = isMany ? el.clientWidth : w - left - right, height = h - top - bottom;
  const text = (el.type === 'password' ? '•'.repeat(value.length) : value) || placeholder;
  if (!text) return;
  if (!effects._field) {
    const host = document.createElement('div');
    // Changes inside of it are no changes of the page.
    effects._field = host.attachShadow({ mode: 'open' }).appendChild(document.createElement('div'));
    host.style.cssText = 'position:fixed;top:0;left:0;visibility:hidden;pointer-events:none', host.ariaHidden = true;
    document.documentElement.append(host);
  }
  const field = effects._field;
  field.style.cssText = `box-sizing:border-box;width:${width}px;white-space:pre${isMany ? '-wrap' : ''}`;
  for (const name of ['fontStyle', 'fontWeight', 'fontSize', 'fontFamily', 'lineHeight', 'letterSpacing', 'textAlign', 'direction', 'unicodeBidi', 'tabSize', 'overflowWrap', 'wordBreak', 'padding']) field.style[name] = s[name];
  field.textContent = text;
  const down = isMany ? 0 : (height - field.offsetHeight) / 2, side = isMany ? 0 : parseFloat(s.paddingLeft), other = isMany ? 0 : parseFloat(s.paddingRight);
  c.save(), c.beginPath(), c.rect(left + side, top, width - side - other, height), c.clip();
  const picked = el === document.activeElement && value && el.selectionStart !== el.selectionEnd ? [el.selectionStart, el.selectionEnd, pickedColor(el)] : undefined;
  const style = value ? s : Object.assign(Object.create(null), ...['fontStyle', 'fontWeight', 'fontSize', 'fontFamily', 'letterSpacing', 'lineHeight'].map(name => ({ [name]: s[name] })), { color: getComputedStyle(el, '::placeholder').color });
  paintWords(c, field.firstChild, style, base.translate(left - el.scrollLeft, top + down - el.scrollTop), new DOMMatrix, [], picked);
  c.restore();
};
