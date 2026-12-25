// Reads what a window shows: a small decoder for PNG, and Tesseract for the text. It is the only way to compare all
// toolkits that treats them the same, because not all of them tell the system what is in their windows.
import { spawnSync } from 'node:child_process';
import { readFileSync, rmSync, writeFileSync } from 'node:fs';
import { inflateSync } from 'node:zlib';

export const canRead = () => spawnSync('tesseract', ['--version']).status === 0;

/** Brightness of every pixel of a PNG with 8 bits per channel, without interlacing. */
function decode(path) {
  const file = readFileSync(path), parts = [];
  let width, height, channels;
  for (let at = 8; at < file.length;) {
    const length = file.readUInt32BE(at), type = file.toString('latin1', at + 4, at + 8), data = file.subarray(at + 8, at + 8 + length);
    if (type === 'IHDR') {
      width = data.readUInt32BE(0), height = data.readUInt32BE(4), channels = { 0: 1, 2: 3, 4: 2, 6: 4 }[data[9]];
      if (data[8] !== 8 || !channels || data[12]) throw new Error(`${path} is a kind of PNG that isn't supported here`);
    } else if (type === 'IDAT') parts.push(data);
    at += length + 12;
  }
  const raw = inflateSync(Buffer.concat(parts)), line = width * channels, gray = new Uint8Array(width * height);
  let before = new Uint8Array(line);
  for (let y = 0; y < height; y++) {
    const start = y * (line + 1), filter = raw[start], now = new Uint8Array(line);
    for (let i = 0; i < line; i++) {
      const a = i < channels ? 0 : now[i - channels], b = before[i], c = i < channels ? 0 : before[i - channels];
      const p = a + b - c, pa = Math.abs(p - a), pb = Math.abs(p - b), pc = Math.abs(p - c);
      now[i] = raw[start + 1 + i] + [0, a, b, (a + b) >> 1, pa <= pb && pa <= pc ? a : pb <= pc ? b : c][filter];
    }
    for (let x = 0; x < width; x++) gray[y * width + x] = channels < 3 ? now[x * channels] : (now[x * channels] * 3 + now[x * channels + 1] * 6 + now[x * channels + 2]) / 10;
    before = now;
  }
  return { width, height, gray };
}

/** The same picture without lines through text, which is how items look that are done. */
function withoutStrikes({ width, height, gray }) {
  const result = gray.slice(), differs = (a, b) => Math.abs(gray[a] - gray[b]) > 12;
  for (let y = 2; y < height - 3; y++) {
    for (let x = 0, start = 0; x < width; x++) {
      const at = y * width + x;
      if (x < width - 1 && !differs(at, at + 1)) continue;
      // It is longer than a letter is wide, and thin, and above it are letters that go on below.
      let thin = 0, letters = 0;
      for (let i = start; i <= x; i++) {
        const here = y * width + i;
        thin += differs(here, here - width) && differs(here, here + 2 * width);
        letters += i > start && differs(here - width, here - width - 1);
      }
      if (x - start >= 20 && thin > (x - start) / 2 && letters > 2) for (let i = start; i <= x; i++) result[y * width + i] = result[(y - 1) * width + i];
      start = x + 1;
    }
  }
  return { width, height, gray: result };
}

/**
 * The same picture with black text on white. Areas and lines of one color that are larger than a letter are what is
 * behind the text, and everything else is compared with the area around it. So it doesn't matter whether a theme is
 * dark, a button is blue, or the text of one that is disabled is pale.
 */
function flatten({ width, height, gray }) {
  const letter = 36, size = width * height, area = new Int32Array(size).fill(-1), queue = new Int32Array(size), areas = [];
  const each = (at, use) => {
    const x = at % width;
    if (x) use(at - 1);
    if (x < width - 1) use(at + 1);
    if (at >= width) use(at - width);
    if (at < size - width) use(at + width);
  };
  for (let start = 0; start < size; start++) {
    if (area[start] !== -1) continue;
    let end = 0, left = width, right = 0, top = height, bottom = 0;
    queue[end++] = start;
    area[start] = areas.length;
    for (let i = 0; i < end; i++) {
      const at = queue[i], x = at % width, y = (at - x) / width;
      if (x < left) left = x;
      if (x > right) right = x;
      if (y < top) top = y;
      if (y > bottom) bottom = y;
      // Colors may change slowly, as in buttons with a gradient.
      each(at, next => {
        if (area[next] === -1 && Math.abs(gray[next] - gray[at]) < 3) area[next] = areas.length, queue[end++] = next;
      });
    }
    areas.push({ large: right - left >= letter || bottom - top >= letter, contrast: 40 });
  }
  // Every pixel of a letter gets the color of the nearest area behind it.
  const ground = new Uint8Array(size), behind = new Int32Array(size).fill(-1);
  let end = 0;
  for (let at = 0; at < size; at++) if (areas[area[at]].large) queue[end++] = at, ground[at] = gray[at], behind[at] = area[at];
  for (let i = 0; i < end; i++) {
    const at = queue[i];
    each(at, next => {
      if (behind[next] === -1) behind[next] = behind[at], ground[next] = ground[at], queue[end++] = next;
    });
  }
  const difference = at => Math.abs(gray[at] - ground[at]);
  for (let at = 0; at < size; at++) if (behind[at] !== -1) areas[behind[at]].contrast = Math.max(areas[behind[at]].contrast, difference(at));
  return { width, height, gray: gray.map((_, at) => behind[at] === -1 ? 255 : 255 - Math.min(1, difference(at) / areas[behind[at]].contrast * 1.5) * 255) };
}

/** A picture of black text on white without what is left of the borders of buttons and of lines through text. */
function clean({ width, height, gray }) {
  const result = gray.slice(), seen = new Uint8Array(gray.length), parts = [];
  for (let start = 0; start < gray.length; start++) {
    if (seen[start] || gray[start] > 245) continue;
    const points = [start];
    let left = width, right = 0, top = height, bottom = 0;
    seen[start] = 1;
    for (const at of points) {
      const x = at % width, y = (at - x) / width;
      left = Math.min(left, x), right = Math.max(right, x), top = Math.min(top, y), bottom = Math.max(bottom, y);
      for (const next of [at - 1, at + 1, at - width, at + width]) if (gray[next] <= 245 && !seen[next]) seen[next] = 1, points.push(next);
    }
    parts.push({ points, left, right, top, bottom, small: right - left < 6 && bottom - top < 6 });
  }
  const near = (a, b) => a.left - b.right < 4 && b.left - a.right < 4 && a.top - b.bottom < 5 && b.top - a.bottom < 5;
  for (const part of parts) {
    // No letter is that high and narrow. A dot belongs to a letter, and the corner of a border doesn't.
    const border = part.bottom - part.top >= 18 && part.right - part.left <= 6;
    if (border || part.small && !parts.some(other => !other.small && other.bottom - other.top < 40 && near(part, other))) for (const at of part.points) result[at] = 255;
  }
  for (let y = 2; y < height - 2; y++) {
    for (let x = 0, start = 0; x < width; x++) {
      const at = y * width + x;
      if (gray[at] < 200) continue;
      // The strokes of a letter aren't that wide.
      if (x - start >= 20) for (let i = at - x + start; i < at; i++) if (gray[i - 2 * width] >= 200 || gray[i + 2 * width] >= 200) result[i] = 255;
      start = x + 1;
    }
  }
  return { width, height, gray: result };
}

/** The same picture three times as large, because Tesseract expects letters as large as in a scanned book. */
function enlarge({ width, height, gray }) {
  const w = width * 3, h = height * 3, result = new Uint8Array(w * h);
  for (let y = 0; y < h; y++) {
    const v = Math.max(0, (y - 1) / 3), y0 = Math.min(height - 1, Math.floor(v)), y1 = Math.min(height - 1, y0 + 1), fy = v - y0;
    for (let x = 0; x < w; x++) {
      const u = Math.max(0, (x - 1) / 3), x0 = Math.min(width - 1, Math.floor(u)), x1 = Math.min(width - 1, x0 + 1), fx = u - x0;
      const upper = gray[y0 * width + x0] * (1 - fx) + gray[y0 * width + x1] * fx, lower = gray[y1 * width + x0] * (1 - fx) + gray[y1 * width + x1] * fx;
      result[y * w + x] = upper * (1 - fy) + lower * fy;
    }
  }
  return { width: w, height: h, gray: result };
}

function recognize(picture, path, ...options) {
  const { width, height, gray } = enlarge(picture), bitmap = `${path}.pgm`;
  writeFileSync(bitmap, Buffer.concat([Buffer.from(`P5\n${width} ${height}\n255\n`), gray]));
  // With several threads, Tesseract takes many times as long.
  const { stdout, status } = spawnSync('tesseract', [bitmap, '-', '--dpi', '288', ...options], { encoding: 'utf8', env: { ...process.env, OMP_THREAD_LIMIT: '1' } });
  rmSync(bitmap);
  if (status) throw new Error('Tesseract failed');
  return stdout;
}

/** The lines of text in a picture, each with its words, and where the middle of each word is. */
export function readText(path) {
  const picture = clean(flatten(withoutStrikes(decode(path))));
  const words = recognize(picture, path, '--psm', '11', 'tsv').split('\n').slice(1).map(line => line.split('\t'))
    .filter(cells => cells.length > 11 && /\w/.test(cells[11]) && Number(cells[10]) > 0)
    .map(cells => ({ text: cells[11].trim(), x: (Number(cells[6]) + cells[8] / 2) / 3, y: (Number(cells[7]) + cells[9] / 2) / 3 }));
  // Words on the same height are a line, however far they are from each other.
  const lines = [];
  for (const word of words.sort((a, b) => a.y - b.y)) {
    const line = lines.findLast(line => Math.abs(line.y - word.y) < 9);
    if (line) line.words.push(word);
    else lines.push({ y: word.y, words: [word] });
  }
  for (const line of lines) {
    line.words.sort((a, b) => a.x - b.x);
    line.text = line.words.map(word => word.text).join(' ');
    line.y = line.words.reduce((sum, word) => sum + word.y, 0) / line.words.length;
  }
  return lines;
}

/** What is in a part of a picture, by itself. Among other text, `readText` misses words that are alone and short. */
function readPart({ width, height, gray }, path, top, bottom, ...options) {
  const from = Math.max(0, Math.round(top)), to = Math.min(height, Math.round(bottom));
  return recognize({ width, height: to - from, gray: gray.subarray(from * width, to * width) }, path, ...options).trim();
}

/** The number in a part of a picture where nothing else is. */
export function readNumber(path, top, bottom) {
  const text = readPart(flatten(withoutStrikes(decode(path))), path, top, bottom, '--psm', '6', '-c', 'tessedit_char_whitelist=0123456789');
  return /^\d+$/.test(text) ? Number(text) : null;
}

/** The line of text whose middle is at a height. */
export const readLine = (path, y) => readPart(clean(flatten(withoutStrikes(decode(path)))), path, y - 12, y + 12, '--psm', '7');

/** How alike two texts are, from 0 to 1, because reading makes mistakes. */
export function likeness(a, b) {
  let row = Array.from({ length: b.length + 1 }, (_, i) => i);
  for (let i = 1; i <= a.length; i++) {
    const next = [i];
    for (let j = 1; j <= b.length; j++) next[j] = Math.min(row[j] + 1, next[j - 1] + 1, row[j - 1] + (a[i - 1] !== b[j - 1]));
    row = next;
  }
  return 1 - row[b.length] / Math.max(a.length, b.length, 1);
}
