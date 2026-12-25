// How many hovers of a program change when a line is begun, at every line of a component:
// EVERY=3 node every.mjs ../../../../examples/counter.mos 'Text(' 'func f('
import { readFileSync } from 'node:fs';
import { about } from './ask.mjs';
const code = readFileSync(process.argv[2], 'utf8'), lines = code.split('\n');
const words = text => [...text.matchAll(/[A-Za-z_]\w*/g)].map(m => m.index);
const at = (ls, l, c) => { const x = [...ls]; x[l] = x[l].slice(0, c) + '‸' + x[l].slice(c); return about('hover', x.join('\n'))?.contents?.value; };
const every = +(process.env.EVERY ?? 1), names = lines.flatMap((t, l) => words(t).map(c => [l, c, at(lines, l, c)])).filter(n => n[2]).filter((_, i) => i % every === 0);
for (const begun of process.argv.slice(3)) { let all = 0, bad = 0; const by = [];
 lines.forEach((line, i) => { if (!line.startsWith('  ')) return; const x = [...lines]; x.splice(i, 0, line.match(/^ */)[0] + begun);
  let m = 0; for (const [l, c, a] of names) if (at(x, l + (l >= i), c) !== a) m++; all += names.length; bad += m; if (m > 4) by.push(`${i + 1}:${m}`); });
 console.log(JSON.stringify(begun), (bad * 100 / all).toFixed(1) + ' %', 'of', names.length, 'names; many at', by.join(' ')); }
