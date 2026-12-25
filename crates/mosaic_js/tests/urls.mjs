// Compares what the program in `app.mjs` prints about each address with what `URL` says.
import { readFileSync } from 'node:fs';

const lines = [], say = console.log;
console.log = line => { lines.push(line) };
const { tests, runTest } = await import('./app.mjs');
for (const [, a, b] of tests) await runTest(a, b);
console.log = say;

/** The parts of an address in the standard's words, in the form that the program gives them. */
const parts = text => {
  let u;
  try { u = new URL(text) } catch { return null }
  const pairs = [...u.searchParams];
  // The library drops a `?` and a `#` with nothing behind it.
  if (!u.search) u.search = '';
  if (!u.hash) u.hash = '';
  const url = { scheme: u.protocol.slice(0, -1), host: u.hostname, port: u.port && +u.port, path: u.pathname, query: u.search.slice(1), fragment: u.hash.slice(1), user: u.username, password: u.password };
  return { url, text: u.href, pairs };
};
/** Without what the library does differently on purpose, and what is wrong or old in some versions of Node. */
const alike = found => {
  if (!found) return null;
  const { url: { path, slashes, ...url }, text, pairs } = found;
  // What stands around the path in the whole address.
  const [before] = /^[^?#]*/.exec(text), around = [before.slice(0, before.length - path.length), text.slice(before.length)];
  let clean = path;
  // In an address without slashes, the standard has written a space at the end of the path as `%20` since 2025, and dropped it before.
  if (/^[^:]*:(?!\/)/.test(text)) clean = path.replace(/( |%20)+$/, '');
  // Since 2024 it writes `^` in all other paths as `%5E`.
  else clean = path.replaceAll('^', '%5E');
  // Ada, which reads addresses in Node, leaves `/.` and `/..` at the end of some paths, or drops their last slash.
  clean = clean.replace(/\/\.$/, '/').replace(/\/[^/]*\/\.\.$/, '/') || '/';
  return { ...url, port: url.port || 0, path: clean, around, pairs: pairs.some(pair => pair.join('').includes('\ufffd')) ? 'no text' : pairs };
};

const count = { address: 0, none: 0, 'left out': 0 }, wrong = [];
JSON.parse(readFileSync('addresses.json', 'utf8')).forEach((address, i) => {
  const [, scheme = '', place = ''] = /^\s*([^:]*):[/\\]*([^/\\?#]*)/.exec(address.replace(/[\t\n\r]/g, '')) ?? [];
  // The library doesn't convert names of servers, and knows nothing about the letters of drives.
  if (/[^\0-\x7f]|%[89a-f]|xn--/i.test(place) || /^file$/i.test(scheme) && /[a-z][:|]/i.test(address.slice(address.indexOf(':') + 1))) return void count['left out']++;
  const ours = JSON.parse(lines[i]), theirs = parts(address);
  count[ours ? 'address' : 'none']++;
  const again = !ours || ours.again;
  const [a, b] = [alike(ours && { ...ours, url: { ...ours.url, query: ours.url.query.text } }), alike(theirs)];
  if (Array.isArray(a?.pairs) && b?.pairs === 'no text') a.pairs = b.pairs;
  const sorted = found => JSON.stringify(found && Object.entries(found).sort());
  if (!again || sorted(a) !== sorted(b)) wrong.push(`${JSON.stringify(address)}${again ? '' : ' is another one when it is read again'}\n  ${JSON.stringify(a)}\n  ${JSON.stringify(b)}`);
});
say(wrong.length ? `${wrong.length} are different:\n${wrong.slice(0, 20).join('\n')}` : `the same: ${JSON.stringify(count)}`);
