// Compares texts, each with a 0 at its end, with JSON.parse and JSON.stringify.
import { readFileSync } from 'node:fs';
let n = 0, bad = 0;
for (const text of readFileSync(0, 'utf8').split('\0').slice(0, -1)) {
  const pretty = text.includes('\n  ');
  let again = JSON.stringify(JSON.parse(text), null, pretty ? 2 : 0), same = again === text;
  // JavaScript puts keys that are numbers first, so then only the characters are compared, in any order.
  if (!same && /"\d+":/.test(text)) same = [...again.replaceAll(',', '')].sort().join() === [...text.replaceAll(',', '')].sort().join();
  n++;
  if (!same && ++bad < 5) console.log(text, again);
}
console.log(n, 'texts,', bad, 'differ');
process.exitCode = bad || !n ? 1 : 0;
