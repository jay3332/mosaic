// Says how an answer divides among the parts of the checker, out of a profile of profile.mjs.
import { readFileSync } from 'node:fs';
const p = JSON.parse(readFileSync(process.argv[2])), by = new Map(p.nodes.map(n => [n.id, n])), total = new Map(p.nodes.map(n => [n.id, 0])), parent = new Map();
for (const n of p.nodes) for (const c of n.children ?? []) parent.set(c, n.id);
p.samples.forEach((s, i) => { for (let i2 = s; i2; i2 = parent.get(i2)) total.set(i2, total.get(i2) + p.timeDeltas[i]); });
const name = n => { const s = n.callFrame.functionName, m = [...s.matchAll(/\d+([a-z_][A-Za-z_]*)/g)].map(m => m[1]); return m.length ? m.slice(-3).join('::') : s; };
const said = p.nodes.filter(n => name(n).endsWith('::said')); const all = said.reduce((a, n) => a + total.get(n.id), 0);
const runs = p.nodes.filter(n => /Checker3run|::run$/.test(n.callFrame.functionName) || name(n).endsWith('::run')).filter(n => /checker/.test(name(n)));
const kids = new Map(); let r = 0; for (const n of runs) { r += total.get(n.id); for (const c of n.children ?? []) { const k = name(by.get(c)); kids.set(k, (kids.get(k) ?? 0) + total.get(c)); } }
console.log(process.argv[2].split('/')[0], 'said', (all / 1000).toFixed(0), 'ms; run', (r * 100 / all).toFixed(0) + ' %'); for (const [k, t] of [...kids].sort((a, b) => b[1] - a[1]).slice(0, 12)) console.log('  ', (t * 100 / all).toFixed(1).padStart(5), '%', k);
