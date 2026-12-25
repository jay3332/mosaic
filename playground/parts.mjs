// Says where the bytes of a module are: `node parts.mjs module.wasm`, or `node build.mjs --parts`. The module needs its section with names.
import { readFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';
import { brotliCompressSync } from 'node:zlib';

/** Reads a module from start to end. */
class Reader {
  constructor(bytes) {
    this.bytes = bytes;
    this.at = 0;
  }
  number() {
    let value = 0, scale = 1, byte;
    do {
      byte = this.bytes[this.at++];
      value += (byte & 127) * scale;
      scale *= 128;
    } while (byte & 128);
    return value;
  }
  take(size) {
    return this.bytes.subarray(this.at, this.at += size);
  }
  text() {
    return this.take(this.number()).toString();
  }
}

/** The crate that a function was written in: the first that its name mentions, `_RNvMNtNtCsabc_12mosaic_check4body…`. */
const crate = name => {
  const [found] = name.matchAll(/Cs[0-9A-Za-z]*_(\d+)/g);
  return found ? name.substr(found.index + found[0].length, +found[1]) : '(others)';
};

export const parts = module => {
  const reader = new Reader(module);
  reader.at = 8;
  const sections = [], names = new Map, kinds = ['custom', 'types', 'imports', 'functions', 'tables', 'memory', 'globals', 'exports', 'start', 'elements', 'code', 'data', 'data count'];
  let imported = 0, code;
  while (reader.at < module.length) {
    const kind = module[reader.at++], size = reader.number(), body = new Reader(reader.take(size));
    let name = kinds[kind];
    if (kind === 0) {
      name = body.text();
      while (name === 'name' && body.at < size) {
        const part = body.bytes[body.at++], end = body.number() + body.at;
        if (part === 1) for (let n = body.number(); n--;) names.set(body.number(), body.text());
        body.at = end;
      }
    }
    if (kind === 2) imported = body.number(); // Mosaic's module has none, so they are all functions, or it is another module.
    if (kind === 10) code = body;
    sections.push([name, body.bytes]);
  }
  const functions = [];
  for (let n = code.number(), i = 0; i < n; i++) {
    const from = code.at, body = code.take(code.number());
    functions.push({ name: names.get(imported + i) ?? '', bytes: code.bytes.subarray(from, from + body.length + 4) });
  }
  const groups = new Map;
  for (const { name, bytes } of functions) {
    const from = crate(name);
    groups.set(from, [...groups.get(from) ?? [], bytes]);
  }
  const kB = n => (n / 1000).toFixed(1).padStart(9), line = (name, bytes) => console.log(`${name.padEnd(28)}${kB(bytes.length)}${kB(brotliCompressSync(bytes).length)}`);
  const list = entries => entries.map(([name, bytes]) => [name, Array.isArray(bytes) ? Buffer.concat(bytes) : bytes]).sort((a, b) => b[1].length - a[1].length).filter(([, bytes]) => bytes.length > 999).forEach(([name, bytes]) => line(name, bytes));
  console.log('Section                        kB   brotli');
  list(sections);
  console.log('\nFunctions of                   kB   brotli');
  list([...groups]);
  console.log('\nLargest functions              kB');
  for (const { name, bytes } of functions.sort((a, b) => b.bytes.length - a.bytes.length).slice(0, 25)) console.log(`${kB(bytes.length).padStart(33)}  ${name}`);
};

if (import.meta.url === pathToFileURL(process.argv[1]).href) parts(readFileSync(process.argv[2]));
