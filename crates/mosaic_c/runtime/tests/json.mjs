// Compares texts, each with a 0 at its end, with JSON.parse and JSON.stringify.
import { readFileSync } from 'node:fs';
let n = 0, bad = 0;
for (const text of readFileSync(0, 'utf8').split('\0').slice(0, -1)) {
  const pretty = text.includes('\n  ');
  // Keys are never like numbers here, so their order stays.
  const again = JSON.stringify(JSON.parse(text), null, pretty ? 2 : 0);
  n++;
  if (again !== text && ++bad < 5) console.log(text, again);
}
console.log(n, 'texts,', bad, 'differ');
process.exitCode = bad || !n ? 1 : 0;
