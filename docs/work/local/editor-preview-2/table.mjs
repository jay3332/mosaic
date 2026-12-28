// Sends the table UNFINISHED of crates/mosaic_lsp/tests/session/ask.rs through the module, and says how many cases there are and how many are wrong.
import { labels } from './ask.mjs';
import { readFileSync } from 'node:fs';
const src = readFileSync(new URL('../../../../crates/mosaic_lsp/tests/session/ask.rs', import.meta.url), 'utf8');
const table = src.slice(src.indexOf('const UNFINISHED'), src.indexOf('];', src.indexOf('const UNFINISHED')));
let bad = 0, n = 0;
for (const m of table.matchAll(/\(\s*"((?:[^"\\]|\\.)*)",\s*"((?:[^"\\]|\\.)*)",?\s*\)/g)) for (const rest of ['\n}\n', '\n}\n\ncomponent Other { Text("b") }\n', '']) {
  const code = JSON.parse(`"${m[1]}"`), l = labels(`component App {\n  state items = ["a"]\n  state count = 0\n  state is_open = false\n  ${code}${rest}`), at = l.indexOf(JSON.parse(`"${m[2]}"`)); n++;
  if (at < 0 || at > 9) { bad++; console.log(JSON.stringify(code), JSON.stringify(rest), m[2], at, l.length, l.slice(0, 12).join(' ')); } }
console.log(n, bad);
