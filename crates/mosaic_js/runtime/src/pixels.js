// The pixels of a picture in a file, and files of pixels, as std/core/style.mos asks for them. The browser decodes, so it knows the profiles of colors and how
// a camera was held. The kinds of files are those that native programs read, although a browser may know more.
import { noBytes } from './bytes.js';
import { settled } from './service.js';

/** The library's `Converted`, whose `what` is a case of `Outcome`: 0 done, 1 unknown, 2 broken, 3 too_large. */
export const converted = (what, width = 0, data = noBytes, why = '') => ({ $what: what, $width: width, $why: why, $data: data });
/** Steps that wait for one. What the browser refuses is broken, and a buffer that it can't make is too large. */
export function* convertedBy(promise) {
  const { _tag: failed, _0: value } = yield* settled(promise);
  return failed ? converted(value instanceof RangeError ? 3 : 2, 0, noBytes, `${value?.message ?? value}`) : value;
}
/** Lets the browser show a frame, and hear the person, before a long work goes on. A timer would wait for a second in a page that nobody sees. */
export const pause = () => new Promise(done => {
  const { port1, port2 } = new MessageChannel;
  port1.onmessage = () => { port1.close(), done() };
  port2.postMessage(0);
});

/** The kind of a file by how it begins. */
export const kindOfPicture = file => {
  const start = String.fromCharCode(...file.subarray(0, 12));
  return start.startsWith('\u0089PNG\r\n\u001a\n') ? 'png' : start.startsWith('\u00ff\u00d8\u00ff') ? 'jpeg' : /^GIF8[79]a/.test(start) ? 'gif' : /^RIFF[^]{4}WEBP/.test(start) ? 'webp' : undefined;
};
/** Pixels in one unit of a length in an SVG. */
export const unitsOfDrawing = { in: 96, cm: 96 / 2.54, mm: 96 / 25.4, pt: 96 / 72, pc: 16, em: 16, rem: 16, ex: 8 };
/**
 * Stops what would make very much of a small SVG, which the browser does in this thread: entities, and values for all elements of a name. As natively,
 * entities add at most eight times the text. Ones in others may multiply, so they are refused.
 */
export const checkDeclared = text => {
  if (!/<!(?:ENTITY|ATTLIST)/.test(text)) return;
  const sizes = new Map;
  let isLarge = /<!(?:ATTLIST|ENTITY\s+%)/.test(text), added = 0;
  // Each place that looks like a declaration counts, and the longest value of a name, because a comment can have some, and half a quote.
  for (const [, name, value] of text.matchAll(/<!ENTITY\s+([^\s"'>]+)\s+(?=("[^"]*"|'[^']*'))/g)) {
    isLarge ||= /&(?!(?:lt|gt|amp|quot|apos);)/.test(value);
    sizes.set(name, Math.max(sizes.get(name) || 0, value.length));
  }
  for (const [, name] of text.matchAll(/&([^\s&;<>"']+);/g)) added += sizes.get(name) || 0;
  if (isLarge || added > 8 * text.length) throw Error('not supported: declarations with this much text');
};
/** Where an element of an SVG refers to. */
export const addressIn = element => (element.getAttribute('href') ?? element.getAttributeNS('http://www.w3.org/1999/xlink', 'href') ?? '').trim();
/** Stops an SVG whose elements are nested too deeply, or that draws too many by using some again and again. */
export const checkUses = page => {
  const counts = new Map, count = (element, depth) => {
    if (depth > 128) throw Error('not supported: elements nested this deeply');
    if (counts.has(element)) return counts.get(element);
    // One that uses itself isn't drawn there.
    counts.set(element, 0);
    let all = 1, used;
    for (let child = element.firstElementChild; child; child = child.nextElementSibling) all += count(child, depth + 1);
    if (element.localName === 'use') {
      const id = addressIn(element);
      if (id[0] === '#' && (used = page.getElementById(id.slice(1)))) all += count(used, depth + 1);
    }
    counts.set(element, all);
    return all;
  };
  if (count(page.documentElement, 0) > 2 ** 20) throw Error('not supported: a drawing with this much detail');
};
/**
 * An SVG with its size, which it then says itself: browsers have different ones for those that don't. Nothing if the file is no SVG. Neither this nor an
 * <img> loads anything that it refers to. A picture that isn't in the file itself is left out, because browsers paint a sign for a missing one there.
 */
export const drawingIn = file => {
  const read = bytes => new TextDecoder(bytes[0] === 255 ? 'utf-16le' : bytes[0] === 254 ? 'utf-16be' : 'utf-8').decode(bytes);
  if (read(file.subarray(0, 256)).trimStart()[0] !== '<') return;
  const text = read(file);
  checkDeclared(text);
  const page = new DOMParser().parseFromString(text, 'image/svg+xml'), root = page.documentElement;
  if (page.querySelector('parsererror')) {
    if (/<(?![?!])(?:[^\s/<>:]*:)?svg[\s/>]/.exec(text)?.index === text.search(/<(?![?!])/)) throw Error('the SVG is damaged');
    return;
  }
  if (root.localName !== 'svg') return;
  checkUses(page);
  for (const el of page.querySelectorAll('*|image, *|img')) if (!/^data:/i.test(addressIn(el) || el.getAttribute('src')?.trim())) el.remove();
  const side = name => {
    const [, value, unit] = /^\s*([+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?)([a-z]*|%)/i.exec(root.getAttribute(name)) || [];
    return unit !== '%' && value > 0 ? value * (unitsOfDrawing[unit] || 1) : undefined;
  };
  const [, , w, h] = (root.getAttribute('viewBox') || '').trim().split(/[\s,]+/).map(Number), isBox = w > 0 && h > 0;
  let width = side('width'), height = side('height');
  if (isBox) width ??= height ? height * w / h : w, height ??= width * h / w;
  const [across, down] = [width ?? 300, height ?? 150].map(x => Math.max(Math.floor(x + .5), 1));
  root.setAttribute('width', across), root.setAttribute('height', down);
  return [new XMLSerializer().serializeToString(page), across, down];
};
/** `decode_picture`: `maxSide` is 0 if any is right. */
export const decodePicture = (file, maxSide, maxPixels) => convertedBy((async () => {
  let kind = kindOfPicture(file), width, height;
  if (!kind) {
    const drawing = drawingIn(file);
    if (!drawing) return converted(1);
    [file, width, height] = drawing, kind = 'svg+xml';
    if (width * height > maxPixels) return converted(3);
  }
  const image = new Image, address = URL.createObjectURL(new Blob([file], { type: `image/${kind}` }));
  let all, shown = image;
  try {
    // It is loaded when its size is known, and decoded only when somebody asks for that.
    await new Promise((done, fail) => {
      image.onload = done, image.onerror = () => fail(Error('the browser can’t read it'));
      image.src = address;
    });
    width ??= image.naturalWidth, height ??= image.naturalHeight;
    if (width * height > maxPixels) return converted(3);
    await image.decode();
    // Its pixels stay, while those of an <img> may be thrown away and decoded again for each piece. This one is upright.
    shown = await createImageBitmap(image).catch(() => image);
    const longest = Math.max(width, height);
    if (maxSide && longest > maxSide) {
      [width, height] = [width, height].map(x => Math.max(Math.floor((x * maxSide * 2 + longest) / (longest * 2)), 1));
      const whole = shown;
      shown = await createImageBitmap(whole, { resizeWidth: width, resizeHeight: height, resizeQuality: 'high' }).catch(() => whole);
      if (shown !== whole) whole.close?.();
    }
    all = new Uint8Array(width * height * 4);
    // Piece by piece: a canvas can't have any size, and reading a large one takes long.
    const most = 1024, canvas = document.createElement('canvas'), c = canvas.getContext('2d', { willReadFrequently: true });
    canvas.width = Math.min(width, most), canvas.height = Math.min(height, most);
    c.imageSmoothingQuality = 'high';
    for (let y = 0; y < height; y += most) for (let x = 0; x < width; x += most) {
      await pause();
      const w = Math.min(width - x, most), h = Math.min(height - y, most);
      c.clearRect(0, 0, most, most);
      c.drawImage(shown, -x, -y, width, height);
      const { data } = c.getImageData(0, 0, w, h);
      for (let row = 0; row < h; row++) all.set(data.subarray(row * w * 4, (row + 1) * w * 4), ((y + row) * width + x) * 4);
    }
  } finally {
    shown.close?.();
    URL.revokeObjectURL(address);
  }
  return converted(0, width, all);
})());

/** A part of a PNG file, with its sum: `sums` has that of each byte. */
export const chunkOf = (sums, name, data) => {
  const all = new Uint8Array(data.length + 12), numbers = new DataView(all.buffer);
  numbers.setUint32(0, data.length);
  for (let i = 0; i < 4; i++) all[4 + i] = name.charCodeAt(i);
  all.set(data, 8);
  let sum = -1;
  for (let i = 4; i < data.length + 8; i++) sum = sums[(sum ^ all[i]) & 255] ^ sum >>> 8;
  numbers.setUint32(data.length + 8, ~sum);
  return all;
};
/** `encode_picture`. A canvas would lose colors where they are nearly clear, and some browsers change its pixels. */
export const encodePicture = (pixels, width) => convertedBy((async () => {
  const height = pixels.length / 4 / width;
  if (!(width > 0 && height > 0 && height % 1 === 0)) return converted(2, 0, noBytes, 'these are no whole rows of pixels');
  let at = 3;
  while (at < pixels.length && pixels[at] === 255) at += 4;
  // Red, green and blue are enough if all of it is opaque.
  const size = at < pixels.length ? 4 : 3, line = width * size, packing = new CompressionStream('deflate'), into = packing.writable.getWriter();
  const sums = new Int32Array(256).map((_, n) => {
    for (let i = 0; i < 8; i++) n = n & 1 ? n >>> 1 ^ 0xedb88320 : n >>> 1;
    return n;
  });
  const head = new Uint8Array(13), numbers = new DataView(head.buffer);
  numbers.setUint32(0, width), numbers.setUint32(4, height), head[8] = 8, head[9] = size === 4 ? 6 : 2;
  const parts = [new Uint8Array([137, 80, 78, 71, 13, 10, 26, 10]), chunkOf(sums, 'IHDR', head)];
  const packed = (async () => {
    const reader = packing.readable.getReader();
    for (let part; part = (await reader.read()).value;) parts.push(chunkOf(sums, 'IDAT', part));
  })();
  const write = async () => {
    let above = new Uint8Array(line), row = new Uint8Array(line);
    for (let y = 0, most = Math.max(Math.floor(2 ** 18 / width), 1); y < height; y += most) {
      await pause();
      const count = Math.min(most, height - y), rows = new Uint8Array(count * (line + 1));
      for (let n = 0; n < count; n++) {
        const from = (y + n) * width * 4, to = n * (line + 1) + 1;
        if (size === 4) row.set(pixels.subarray(from, from + line));
        else for (let i = 0, j = from; i < line; i += 3, j += 4) row[i] = pixels[j], row[i + 1] = pixels[j + 1], row[i + 2] = pixels[j + 2];
        // Each byte as what it differs from its neighbors, if that makes smaller numbers.
        let plain = 0, changed = 0;
        for (let i = 0; i < line; i++) {
          const a = i < size ? 0 : row[i - size], b = above[i], c = i < size ? 0 : above[i - size];
          const p = Math.abs(b - c), q = Math.abs(a - c), r = Math.abs(a + b - c - c), value = row[i];
          const by = value - (p <= q && p <= r ? a : q <= r ? b : c) & 255;
          rows[to + i] = by;
          plain += value < 128 ? value : 256 - value, changed += by < 128 ? by : 256 - by;
        }
        if (plain <= changed) rows.set(row, to);
        else rows[to - 1] = 4;
        [above, row] = [row, above];
      }
      await into.write(rows);
    }
    await into.close();
  };
  await Promise.all([write(), packed]);
  parts.push(chunkOf(sums, 'IEND', noBytes));
  return converted(0, width, new Uint8Array(await new Blob(parts).arrayBuffer()));
})());
