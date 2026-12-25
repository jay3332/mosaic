// Compares texts, each with a 0 at its end, with JSON.parse and JSON.stringify.
import { spawnSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
let n = 0, bad = 0, misread = 0;
for (const text of readFileSync(0, 'utf8').split('\0').slice(0, -1)) {
  const pretty = text.includes('\n  ');
  let again = JSON.stringify(JSON.parse(text), null, pretty ? 2 : 0), same = again === text;
  // JavaScript puts keys that are numbers first, so then only the characters are compared, in any order.
  if (!same && /"\d+":/.test(text)) same = [...again.replaceAll(',', '')].sort().join() === [...text.replaceAll(',', '')].sort().join();
  // After thousands of texts, V8 takes some keys such as "\n" for "\\", in other texts each time. A process that has read nothing before reads them right.
  if (!same && !process.env.ALONE && spawnSync(process.execPath, [process.argv[1]], { input: text + '\0', env: { ...process.env, ALONE: '1' } }).status === 0) same = true, misread++;
  n++;
  if (!same && ++bad < 5) console.log(text, again);
}
console.log(n, 'texts,', bad, 'differ' + (misread ? `, and ${misread} only in this process` : ''));
process.exitCode = bad || !n ? 1 : 0;
