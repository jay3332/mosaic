// `draw`: a <canvas> that is painted again when something that `paint` reads has changed, or its size has. `c` is the 2D context.
import { isMirrored } from './event.js';

/** The std's `LineCap` and `LineJoin` */
export const caps = ['butt', 'round', 'square'];
export const joins = ['miter', 'round', 'bevel'];

/** `_painted`: what runs when one was painted, if there are effects. */
export const canvases = { _listens: false, _painted: undefined };
/**
 * `paint(c, size)` runs once before the next frame, however often the function is called that this gives. `size` is that of the content, inside of the padding. With
 * `later`, that gets the element and a function that paints, and decides when it runs.
 */
export const drawing = (el, paint, later) => {
  let asked = 0, width = 0, height = 0;
  const run = () => {
    asked = 0;
    const scale = devicePixelRatio, c = el.getContext('2d'), w = Math.round(width * scale), h = Math.round(height * scale);
    if (el.width !== w || el.height !== h) el.width = w, el.height = h;
    else c.reset();
    if (!w || !h) return;
    [el._pictures, el._older] = [new Map, el._pictures];
    c.scale(w / width, h / height);
    paint(c, { $width: width, $height: height });
    if (!later) canvases._painted?.();
  }, again = () => { later ? later(el, run) : asked ||= requestAnimationFrame(run) };
  // Runs after layout and before the frame, so a new size never shows the old picture.
  new ResizeObserver(([e]) => {
    ({ width, height } = e.contentRect);
    cancelAnimationFrame(asked);
    later ? later(el, run, true) : run();
  }).observe(el);
  if (!canvases._listens) document.fonts.addEventListener('loadingdone', () => document.querySelectorAll('canvas').forEach(el => el._again?.()));
  canvases._listens = true;
  return el._again = again;
};

export const colorOf = c => '#' + (c + 0x100000000).toString(16).slice(1);
/** Fills the current path with a `Paint`, which gradients spread over `r`. */
export const fillWith = (c, p, r, rule) => {
  if (p._tag === 4) return p._0.slice().reverse().forEach(p => fillWith(c, p, r, rule));
  c.fillStyle = brush(c, p, r);
  if (p._tag !== 5) return c.fill(rule);
  c.save();
  c.clip(rule);
  coverWith(c, p._0, r);
  c.restore();
};
/** The std's `Paint` other than `layers` and `picture`, as a style. */
export const brush = (c, p, { $x: x, $y: y, $width: w, $height: h }) => {
  if (p._tag === 0) return colorOf(p._0);
  if (p._tag === 5) return '#0000';
  let g;
  if (p._tag === 1) {
    // As in CSS: the line goes through the middle, and is so long that the corners have the first and last color.
    const a = p._0 * Math.PI / 180, sin = Math.sin(a), cos = Math.cos(a), half = (Math.abs(w * sin) + Math.abs(h * cos)) / 2, mx = x + w / 2, my = y + h / 2;
    g = c.createLinearGradient(mx - sin * half, my + cos * half, mx + sin * half, my - cos * half);
  } else {
    const mx = x + w * p._0, my = y + h * p._1;
    g = p._tag === 2 ? c.createRadialGradient(mx, my, 0, mx, my, Math.max(p._2 * Math.max(w, h), 0)) : c.createConicGradient((p._2 - 90) * Math.PI / 180, mx, my);
  }
  let last = 0;
  // Positions never go back, and are cut to the range that a canvas takes.
  (p._tag === 1 ? p._1 : p._3).forEach(s => g.addColorStop(last = Math.min(Math.max(s.$at, last), 1), colorOf(s.$color)));
  return g;
};

// A picture is its address, but one from `image.pixels` or `image.values` has none and is an object. A <canvas> shows its numbers in the same frame. As a BMP file in a Blob
// they are ready about 8 ms later, for 1280 × 720 in Chrome, and Safari reads no such file from a Blob.
/** A picture of numbers, `count` of them for each pixel. If these aren't whole rows, there is nothing to see. */
export const numbersIn = (data, count, width) => {
  const height = data.length / count / width;
  const made = { _width: width, _height: height > 0 && height % 1 === 0 ? height : 0, _data: data, _colors: undefined, _address: undefined };
  // For `src` and `url()`.
  made.toString = () => pictureAddress(made);
  return made;
};
/** `image.pixels`: red, green, blue and alpha of each pixel. */
export const pixelsOf = (bytes, width) => numbersIn(new Uint8ClampedArray(bytes), 4, width);
/** `image.values`: one number for each pixel. */
export const valuesOf = (values, width) => numbersIn(new Float32Array(values), 1, width);
export const isValues = p => p._data instanceof Float32Array;
/** Bytes of its colors. Numbers are grays, from 0 to 1. */
export const colorsOf = p => p._colors ||= isValues(p) ? new Uint8ClampedArray(new Uint32Array(p._data.length).map((_, i) => grayOf(p._data[i]) * 0x10101 | 0xff000000).buffer) : p._data;
export const grayOf = x => x > 0 ? Math.floor(Math.min(x, 1) * 255 + .5) : 0;
/** What makes numbers equal: NaN is the same as itself. */
export const bitsOf = p => isValues(p) ? new Int32Array(p._data.buffer) : p._data;
/** `==` for pictures, where some are made of numbers. */
export const samePicture = (a, b) => {
  if (!a._data || a._width !== b._width || a._data.length !== b._data.length || isValues(a) !== isValues(b)) return a === b;
  const x = bitsOf(a), y = bitsOf(b);
  // Ten times as fast as `every`, for millions of numbers.
  let i = x.length;
  while (i-- && x[i] === y[i]);
  return i < 0;
};
/** A text that is different for different pictures. */
export const keyOfPicture = p => p._data ? `${p._width},${p._data.length}${isValues(p) ? ';' : ':'}${bitsOf(p)}` : `${p.length}:${p}`;
/** Paints pixels on a <canvas>, which gets their size. */
export const paintPixels = (el, p) => {
  const width = p._height && p._width;
  if (el.width !== width) el.width = width;
  if (el.height !== p._height) el.height = p._height;
  if (width) el.getContext('2d').putImageData(new ImageData(colorsOf(p), width), 0, 0);
  return el;
};
export const canvasOf = p => p._canvas ||= paintPixels(document.createElement('canvas'), p);
/** The address of a picture, for CSS. Pixels get one that contains them, which takes a while for large pictures. */
export const pictureAddress = p => p._data ? p._address ||= canvasOf(p).toDataURL() : p;
/**
 * Shows a picture in the element of an `Image`. For pixels, a <canvas> takes the place of the <img>, and the other way round. Gives the element that is there now. `label` is '' for
 * a picture that is only decoration.
 */
export const showPicture = (el, p, label) => {
  const name = p._data ? 'canvas' : 'img';
  if (el.localName !== name) {
    const next = document.createElement(name);
    next.className = el.className;
    next.style.cssText = el.style.cssText;
    el.replaceWith(next);
    el = next;
  }
  if (!p._data) return Object.assign(el, { src: p, alt: label });
  // Without a name, nobody is told of a <canvas>.
  return paintPixels(Object.assign(el, { role: label ? 'img' : null, ariaLabel: label || null }), p);
};

/**
 * An image that can be drawn. When it is loaded later, all is painted again. A canvas keeps those that it painted the last time. With `isRead`, its pixels can be read, so
 * one from another server is only there if that server allows it.
 */
export const picture = ({ canvas: el }, address, isRead) => {
  if (address._data) return address._height ? canvasOf(address) : undefined;
  const now = el._pictures ||= new Map, key = (isRead ? 'read ' : '') + address;
  let image = now.get(key) || el._older?.get(key);
  if (!image) {
    image = new Image;
    if (isRead) image.crossOrigin = 'anonymous';
    image.onload = () => el._again?.();
    image.src = address;
  }
  now.set(key, image);
  return image.complete && image.naturalWidth ? image : undefined;
};
/** Draws an image so that it covers a box. */
export const coverWith = (c, address, { $x: x, $y: y, $width: w, $height: h }) => {
  const image = picture(c, address);
  if (!image) return;
  const iw = image.naturalWidth || image.width, ih = image.naturalHeight || image.height, scale = Math.max(w / iw, h / ih), sw = w / scale, sh = h / scale;
  c.drawImage(image, (iw - sw) / 2, (ih - sh) / 2, sw, sh, x, y, w, h);
};
export const pen = (c, s) => {
  c.lineWidth = s.$width;
  c.strokeStyle = colorOf(s.$color);
  c.lineCap = caps[s.$cap];
  c.lineJoin = joins[s.$join];
  // As the other targets have it. Browsers begin with 10.
  c.miterLimit = 4;
  c.setLineDash(s.$dash);
  c.lineDashOffset = s.$dash_offset;
};
export const boxPath = (c, r, radius) => {
  c.beginPath();
  c.roundRect(r.$x, r.$y, r.$width, r.$height, Math.max(Math.min(radius, r.$width / 2, r.$height / 2), 0));
};
export const circlePath = (c, at, radius) => {
  c.beginPath();
  c.arc(at.$x, at.$y, Math.max(radius, 0), 0, Math.PI * 2);
};
/** The std's `Path`. Gives the box around its points. */
export const tracePath = (c, path) => {
  let left = Infinity, top = Infinity, right = -Infinity, bottom = -Infinity;
  c.beginPath();
  path.$commands.forEach(step => {
    const points = [step._0, step._1, step._2].filter(p => p), numbers = points.flatMap(p => [p.$x, p.$y]);
    points.forEach(({ $x: x, $y: y }) => { left = Math.min(left, x), right = Math.max(right, x), top = Math.min(top, y), bottom = Math.max(bottom, y) });
    step._tag === 0 ? c.moveTo(...numbers) : step._tag === 1 ? c.lineTo(...numbers) : step._tag === 2 ? c.quadraticCurveTo(...numbers) : step._tag === 3 ? c.bezierCurveTo(...numbers) : c.closePath();
  });
  return { $x: left, $y: top, $width: right - left, $height: bottom - top };
};

export const fillRect = (c, r, paint, radius) => {
  boxPath(c, r, radius);
  fillWith(c, paint, r);
};
/** The line is centered on the edge. */
export const strokeRect = (c, r, stroke, radius) => {
  pen(c, stroke);
  boxPath(c, r, radius);
  c.stroke();
};
export const fillCircle = (c, at, radius, paint) => {
  circlePath(c, at, radius);
  fillWith(c, paint, { $x: at.$x - radius, $y: at.$y - radius, $width: radius * 2, $height: radius * 2 });
};
export const strokeCircle = (c, at, radius, stroke) => {
  pen(c, stroke);
  circlePath(c, at, radius);
  c.stroke();
};
export const strokeLine = (c, from, to, stroke) => {
  pen(c, stroke);
  c.beginPath();
  c.moveTo(from.$x, from.$y);
  c.lineTo(to.$x, to.$y);
  c.stroke();
};
export const strokeArc = (c, at, radius, start, sweep, stroke) => {
  pen(c, stroke);
  c.beginPath();
  c.arc(at.$x, at.$y, Math.max(radius, 0), start * Math.PI / 180, (start + Math.max(Math.min(sweep, 360), -360)) * Math.PI / 180, sweep < 0);
  c.stroke();
};
/** For the std's `FillRule`. */
export const ruleOf = rule => rule ? 'evenodd' : 'nonzero';
export const fillPath = (c, path, paint, rule = 0) => fillWith(c, paint, tracePath(c, path), ruleOf(rule));
export const clipPath = (c, path, rule) => {
  tracePath(c, path);
  c.clip(ruleOf(rule));
};
export const strokePath = (c, path, stroke) => {
  pen(c, stroke);
  tracePath(c, path);
  c.stroke();
};
/** The std's `Font` as CSS. The families that the system chooses have the names of the reset. */
export const fontOf = f => `${f.$italic ? 'italic ' : ''}${f.$weight} ${f.$size}px ${familyOf(f.$family)}`;
export const familyOf = name => ({
  system: 'system-ui,sans-serif',
  system_mono: 'ui-monospace,Menlo,Consolas,monospace',
  system_serif: 'ui-serif,Georgia,serif',
  system_rounded: 'ui-rounded,system-ui,sans-serif',
})[name] || JSON.stringify(name);
export const useFont = (c, f) => {
  c.font = fontOf(f);
  c.letterSpacing = f.$tracking + 'px';
  c.fontVariantCaps = 'normal';
  // Also between a letter and a space, as in the rest of the page.
  c.fontKerning = 'normal';
};
/** Whether a text is read from right to left, which its first letter says. A canvas can't tell by itself. */
export const readsFromRight = text => /^[^\p{L}\u200e\u200f]*(\u200f|(?=\p{L})[\u0590-\u08ff\ufb1d-\ufefc\u{10800}-\u{10fff}\u{1e800}-\u{1efff}])/u.test(text);
// A canvas has no setting for ligatures that every browser knows, so what a font could join is drawn piece by piece. Text with
// letters that are read from right to left stays whole, as its pieces would change places.
export const joinable = /(?<=[!-/:-@[-`{-~])(?=[!-/:-@[-`{-~])|(?<=f)(?=[bfhijklt])|(?<=w)(?=w)/i;
export const piecesOf = (text, font) => font.$ligatures || /[\u0590-\u08ff\ufb1d-\ufefc]/.test(text) ? [text] : text.split(joinable);
export const widthOf = (c, pieces) => pieces.reduce((sum, piece) => sum + c.measureText(piece).width, 0);
/** `align` is the std's `TextAlign`. Its sides are those of the page, whatever the text is. */
export const drawText = (c, text, at, font, color, align) => {
  useFont(c, font);
  c.fillStyle = colorOf(color);
  c.direction = readsFromRight(text) ? 'rtl' : 'ltr';
  // How much of the text is on the left of the point.
  const pieces = piecesOf(text, font), before = align === 1 ? .5 : +((align === 2) !== isMirrored(c.canvas));
  if (pieces.length < 2) {
    c.textAlign = ['left', 'center', 'right'][before * 2];
    c.fillText(text, at.$x, at.$y);
    return;
  }
  let x = at.$x - widthOf(c, pieces) * before;
  c.textAlign = 'left';
  for (const piece of pieces) {
    c.fillText(piece, x, at.$y);
    x += c.measureText(piece).width;
  }
};
export const measureText = (c, text, font) => {
  useFont(c, font);
  return widthOf(c, piecesOf(text, font));
};
export const drawImage = (c, address, r) => {
  const image = picture(c, address);
  if (image) c.drawImage(image, r.$x, r.$y, r.$width, r.$height);
};
/** Whole pixels of a picture that is `size` long: the first one, and how many. */
export const pixelsFrom = (at, length, size) => {
  const low = Math.max(at, 0), high = Math.min(at + length, size), first = Math.min(Math.round(low), size - 1);
  return low < high ? [first, Math.max(Math.round(high) - first, 1)] : [0, 0];
};
/** Pixels of the screen between two places: those whose middle is there, and at least one. As the other targets have it, a little less than a half is rounded up too. */
export const pixelsBetween = (low, high) => {
  const [first, end] = [low, high].map(v => Math.floor(v + .5 + 1 / 64)), middle = Math.floor((low + high) / 2);
  return first < end ? [first, end] : [middle, middle + 1];
};
/**
 * A part of an image on a <canvas> of its own, with its colors multiplied by `tint`. Its outermost pixels are there twice, because browsers mix what is beside a part into its edges. The
 * image keeps it.
 */
export const pieceOf = (image, x, y, w, h, tint) => {
  const all = image._pieces ||= { _byKey: new Map, _pixels: 0 }, key = [x, y, w, h, tint].join(), size = (w + 2) * (h + 2), known = all._byKey.get(key);
  if (known) return known;
  // All tiles of a sheet fit in, but not every place of a part that moves, or every color of a tint that changes.
  if ((all._pixels += size) > 4 * image.width * image.height + 65536) all._byKey.clear(), all._pixels = size;
  const el = document.createElement('canvas'), c = Object.assign(el, { width: w + 2, height: h + 2 }).getContext('2d');
  for (const [from, wide, to] of [[x, 1, 0], [x, w, 1], [x + w - 1, 1, w + 1]])
    for (const [top, high, down] of [[y, 1, 0], [y, h, 1], [y + h - 1, 1, h + 1]]) c.drawImage(image, from, top, wide, high, to, down, wide, high);
  if (tint !== 0xffffff) {
    try {
      const pixels = c.getImageData(0, 0, w + 2, h + 2), by = [tint >> 16, tint >> 8 & 255, tint & 255];
      pixels.data.forEach((v, i, data) => { if (i % 4 < 3) data[i] = v * by[i % 4] / 255 });
      c.putImageData(pixels, 0, 0);
    } catch {
      // From another server, so nobody may read it. Where it is half transparent, this isn't exact.
      c.globalCompositeOperation = 'multiply';
      c.fillStyle = colorOf(tint * 256 + 255);
      c.fillRect(0, 0, w + 2, h + 2);
      c.globalCompositeOperation = 'destination-in';
      c.drawImage(pieceOf(image, x, y, w, h, 0xffffff), 0, 0);
    }
  }
  all._byKey.set(key, el);
  return el;
};
/** Parts of one picture, in this order. What isn't turned on the screen covers whole pixels, so that no line shows between neighbors. */
export const drawSprites = (c, address, list, smooth) => {
  const image = picture(c, address);
  if (!image) return;
  const iw = image.naturalWidth || image.width, ih = image.naturalHeight || image.height, m = c.getTransform(), { width, height } = c.canvas;
  // After a quarter turn, what should be 0 is only almost.
  const near = v => Math.abs(v) < 1e-9 ? 0 : v;
  c.save();
  for (const { $rect: { $x: x, $y: y, $width: w, $height: h }, $part: part, $mirrored: mirrored, $rotate: rotate, $opacity: opacity, $tint: color } of list) {
    const [px, pw] = part ? pixelsFrom(part.$x, part.$width, iw) : [0, iw], [py, ph] = part ? pixelsFrom(part.$y, part.$height, ih) : [0, ih];
    const alpha = Math.min(opacity, 1) * (color & 255) / 255;
    if (!(w > 0 && h > 0 && pw && ph && alpha > 0)) continue;
    // From its own middle to the screen.
    const angle = rotate * Math.PI / 180, cos = Math.cos(angle), sin = Math.sin(angle);
    const ma = near(m.a * cos + m.c * sin), mb = near(m.b * cos + m.d * sin), mc = near(m.c * cos - m.a * sin), md = near(m.d * cos - m.b * sin);
    const mx = x + w / 2, my = y + h / 2, midX = m.a * mx + m.c * my + m.e, midY = m.b * mx + m.d * my + m.f;
    // How far it reaches to the right and down.
    const right = (Math.abs(ma) * w + Math.abs(mc) * h) / 2, down = (Math.abs(mb) * w + Math.abs(md) * h) / 2;
    if (!(right && down && midX + right > -1 && midY + down > -1 && midX - right < width + 1 && midY - down < height + 1)) continue;
    const enlarged = Math.sqrt(Math.abs(ma * md - mb * mc) * w * h / (pw * ph)) >= 1, tint = color >>> 8, flip = mirrored ? -1 : 1;
    // Where it goes, from the middle, and what is painted there, from the corner of the part.
    let toW = w, toH = h, from = [0, 0, pw, ph];
    if ((mb || mc) && (ma || md)) c.setTransform(ma * flip, mb * flip, mc, md, midX, midY);
    else {
      const [left, end] = pixelsBetween(midX - right, midX + right), [top, bottom] = pixelsBetween(midY - down, midY + down), [ax, bx, cx, dx] = [ma, mb, mc, md].map(Math.sign);
      const atX = (left + end) / 2, atY = (top + bottom) / 2;
      [toW, toH] = ax ? [end - left, bottom - top] : [bottom - top, end - left];
      c.setTransform(ax * flip, bx * flip, cx, dx, atX, atY);
      if (smooth) {
        // It is painted where it really is, which is up to half a pixel beside those that it covers.
        const [realW, realH] = ax ? [right * 2, down * 2] : [down * 2, right * 2], offX = midX - atX, offY = midY - atY;
        const byX = pw / realW, byY = ph / realH;
        from = [((realW - toW) / 2 - (ax * offX + bx * offY) * flip) * byX, ((realH - toH) / 2 - (cx * offX + dx * offY)) * byY, toW * byX, toH * byY];
      }
    }
    c.globalAlpha = alpha;
    c.imageSmoothingEnabled = smooth || !enlarged;
    if (!smooth && enlarged && tint === 0xffffff) c.drawImage(image, px, py, pw, ph, -toW / 2, -toH / 2, toW, toH);
    else {
      const cut = (at, length, size) => [Math.max(at + 1, 0), Math.min(at + 1 + length, size + 2)];
      const [x0, x1] = cut(from[0], from[2], pw), [y0, y1] = cut(from[1], from[3], ph);
      c.drawImage(pieceOf(image, px, py, pw, ph, tint), x0, y0, x1 - x0, y1 - y0, -toW / 2, -toH / 2, toW, toH);
    }
  }
  c.restore();
};
export const moveBy = (c, by) => c.translate(by.$x, by.$y);
export const turnBy = (c, degrees) => c.rotate(degrees * Math.PI / 180);
export const scaleBy = (c, by) => c.scale(by, by);
export const clipTo = (c, r, radius) => {
  boxPath(c, r, radius);
  c.clip();
};
