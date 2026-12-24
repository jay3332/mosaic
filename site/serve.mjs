#!/usr/bin/env node
// Shows the site as GitHub Pages does: `node site/serve.mjs [port]`, at http://localhost:4000/mosaic/

import { createReadStream, existsSync, statSync } from 'node:fs';
import { createServer } from 'node:http';
import { dirname, extname, join, normalize } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createGzip } from 'node:zlib';

const TYPES = { '.html': 'text/html; charset=utf-8', '.css': 'text/css', '.js': 'text/javascript', '.json': 'application/json', '.svg': 'image/svg+xml', '.png': 'image/png', '.webp': 'image/webp', '.woff2': 'font/woff2', '.md': 'text/markdown; charset=utf-8', '.txt': 'text/plain; charset=utf-8', '.xml': 'application/xml' };

export function serve(folder, port = 0, base = '/mosaic/') {
  const server = createServer((request, response) => {
    let path = decodeURIComponent(new URL(request.url, 'http://x').pathname);
    if (path === '/') return response.writeHead(302, { location: base }).end();
    if (!path.startsWith(base)) return response.writeHead(404).end();
    path = normalize(path.slice(base.length - 1));
    let file = join(folder, path);
    if (existsSync(file) && statSync(file).isDirectory()) {
      if (!path.endsWith('/')) return response.writeHead(301, { location: `${base}${path.slice(1)}/` }).end();
      file = join(file, 'index.html');
    }
    if (!existsSync(file) && existsSync(`${file}.html`)) file += '.html';
    const found = existsSync(file);
    if (!found) file = join(folder, '404.html');
    const type = TYPES[extname(file)] ?? 'application/octet-stream';
    const pack = /text|json|javascript|svg|xml/.test(type) && /gzip/.test(request.headers['accept-encoding'] ?? '');
    response.writeHead(found ? 200 : 404, { 'content-type': type, 'cache-control': 'max-age=600', ...(pack ? { 'content-encoding': 'gzip' } : {}) });
    const data = createReadStream(file);
    if (pack) data.pipe(createGzip()).pipe(response);
    else data.pipe(response);
  });
  return new Promise(done => server.listen(port, () => done({ address: `http://localhost:${server.address().port}${base}`, close: () => server.close() })));
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const { address } = await serve(join(dirname(fileURLToPath(import.meta.url)), 'dist'), Number(process.argv[2] ?? 4000));
  console.log(address);
}
