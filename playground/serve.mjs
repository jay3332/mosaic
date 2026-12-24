// A small server for working on the page: `node serve.mjs [--port 8080] [folder]`. Any other server for files does as well.
import { existsSync, readFileSync, statSync } from 'node:fs';
import { createServer } from 'node:http';
import { extname, join, resolve, sep } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { parseArgs } from 'node:util';

const types = { '.css': 'text/css', '.html': 'text/html', '.js': 'text/javascript', '.mjs': 'text/javascript', '.svg': 'image/svg+xml', '.wasm': 'application/wasm' };
const here = fileURLToPath(new URL('.', import.meta.url));

/**
 * @param {object} [options]
 * @param {string} [options.folder]
 * @param {number} [options.port] 0 for any.
 * @param {(path: string, answer: import('node:http').ServerResponse) => boolean | void} [options.first] Can answer in its own way, for tests.
 * @returns {Promise<{ address: string, close: () => void }>}
 */
export const serve = ({ folder = here, port = 0, first } = {}) => new Promise((done, failed) => {
  const root = resolve(folder), server = createServer((question, answer) => {
    let path = decodeURIComponent(new URL(question.url ?? '/', 'http://localhost').pathname);
    if (path.endsWith('/')) path += 'index.html';
    if (first?.(path, answer)) return;
    const file = join(root, path);
    if (!file.startsWith(root + sep) || !existsSync(file) || !statSync(file).isFile()) return answer.writeHead(404, { 'content-type': 'text/plain' }).end('There is no such file');
    // Browsers ask again each time, so nobody looks at an old page.
    answer.writeHead(200, { 'content-type': types[/** @type {keyof typeof types} */ (extname(file))] ?? 'application/octet-stream', 'cache-control': 'no-cache', 'last-modified': statSync(file).mtime.toUTCString() }).end(readFileSync(file));
  });
  server.on('error', failed);
  server.listen(port, '127.0.0.1', () => done({ address: `http://127.0.0.1:${/** @type {any} */ (server.address()).port}/`, close: () => server.close() }));
});

if (process.argv[1] && pathToFileURL(process.argv[1]).href === import.meta.url) {
  const { values: { port }, positionals: [folder] } = parseArgs({ options: { port: { type: 'string', default: '8080' } }, allowPositionals: true });
  console.log((await serve({ folder, port: Number(port) })).address);
}
