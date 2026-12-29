// Temporary: what limits that aren't lengths do in each kind of parent.
import { createRequire } from 'node:module';
const all = createRequire(import.meta.url)('playwright');
const inner = '<div style="width:30px;height:20px;flex:none"></div>';
const row = (css, p = '') => `<div style="display:flex;width:200px;height:100px;${p}"><div id=t style="${css}">${inner}</div></div>`;
const col = (css, p = '') => `<div style="display:flex;flex-direction:column;width:200px;height:100px;${p}"><div id=t style="${css}">${inner}</div></div>`;
const grid = (css, p = '') => `<div style="display:grid;grid-template:minmax(0,1fr)/100%;width:200px;height:100px;${p}"><div id=t style="${css}">${inner}</div></div>`;
const tests = [];
for (const kind of ['fit-content', 'max-content', 'min-content', 'calc-size(auto, size)', 'calc-size(fit-content, size)']) for (const [side, sizes] of [['max-height', ['60px', '50%']], ['min-height', ['5px', '5%']]]) {
  for (const display of ['flex', 'grid', 'block']) {
    const d = `display:${display};${side}:${kind};`;
    for (const h of sizes) tests.push([`row h=${h}`, row(d + `height:${h}`)], [`column h=${h}`, col(d + `flex:none;height:${h}`)], [`grid h=${h}`, grid(d + `height:${h}`)]);
    if (side === 'max-height') tests.push(['row stretch', row(d + 'align-self:stretch')], ['row stretch auto', row(d, 'height:auto;min-height:100px')], ['column fill', col(d + 'flex:1 1 0%')], ['grid stretch', grid(d)], ['grid 100%', grid(d + 'height:100%')]);
    else tests.push(['column shrinks', col(d + 'flex:0 1 5px;overflow:hidden')]);
  }
}
const others = [
  // What takes the place of `max-height: fit-content`.
  ['row, own height, at most all', row('align-self:start;height:fit-content;max-height:100%')], ['the same, low', row('align-self:start;height:fit-content;max-height:100%', 'height:10px')],
  ['column, own height, shrinks', col('flex:0 1 auto;min-height:0;height:fit-content')], ['the same, low', col('flex:0 1 auto;min-height:0;height:fit-content', 'height:10px')],
  ['grid, own height, at most all', grid('align-self:start;height:fit-content;max-height:100%')], ['the same, low', grid('align-self:start;height:fit-content;max-height:100%', 'height:10px')],
  ['h=60px as max', row('height:fit-content;max-height:60px')], ['h=50% as max', row('height:fit-content;max-height:50%')], ['h=10px as max', row('height:fit-content;max-height:10px')],
  // Ratios.
  ['ratio, min 80% in a grid, start', grid('aspect-ratio:2;justify-self:start;min-height:80%;align-self:start')], ['ratio, min 80px', grid('aspect-ratio:2;justify-self:start;min-height:80px;align-self:start')], ['ratio, min 80%, max-content', grid('aspect-ratio:2;justify-self:start;min-height:80%;align-self:start;width:max-content')], ['ratio, min 80%, min-width auto', grid('aspect-ratio:2;justify-self:start;min-height:80%;align-self:start;width:fit-content;min-width:0')],
  // Widths.
  ['row w=60 max fit', row('width:60px;flex:none;max-width:fit-content')], ['row w=60 max fit, narrow', row('width:60px;flex:none;max-width:fit-content', 'width:10px')], ['row w=60 max fit, clip', row('width:60px;flex:none;overflow:clip;max-width:fit-content', 'width:10px')],
  ['row w=5 min fit', row('width:5px;flex:none;min-width:fit-content')], ['row w=5 min fit, narrow', row('width:5px;flex:none;min-width:fit-content', 'width:10px')],
];
const text = (css, p, before = '', after = '') => `<div style="display:flex;align-items:start;width:100px"><p id=t style="margin:0;font:16px monospace;white-space:pre-wrap;flex:none;${p}">${before}<span style="${css}">two words of it</span>${after}</p></div>`;
const c = 'white-space-collapse:preserve-breaks;';
others.push(['text plain', text('', '')], ['text span', text(c, '')], ['text both', text('', c)], ['text both and span', text(c, c)], ['text joiner before', text(c, '', '\u200b')], ['text joiner after', text(c, '', '', '\u200b')], ['text space after', text(c, '', '', ' x')], ['text pre-line', text('white-space:pre-line', '')], ['text normal', text('white-space:normal', '')], ['text inline-block', text(c + 'display:inline-block', '')], ['text decorated', text(c + 'box-decoration-break:clone;-webkit-box-decoration-break:clone', '')], ['text empty element before', text(c, '', '<b></b>')], ['text two spans', text(c, '', '<span>a</span>')]);
tests.push(...others);
const found = {};
for (const name of ['chromium', 'firefox', 'webkit']) {
  const browser = await all[name].launch(), page = await browser.newPage();
  found[name] = await page.evaluate(tests => tests.map(([, html]) => { document.body.innerHTML = html; const r = document.getElementById('t').getBoundingClientRect(); return [r.width, r.height].map(v => Math.round(v * 10) / 10).join('x'); }), tests);
  await browser.close();
}
console.log('FACTS');
tests.forEach(([name, html], i) => { const m = /(max|min)-height:([^;"]*?(?:\([^)]*\))?);/.exec(html), d = /id=t style="display:(\w+)/.exec(html); console.log(`${name.padEnd(34)} ${d ? `${d[1]} ${m[1]} ${m[2]}`.padEnd(42) : ''.padEnd(42)} ${found.chromium[i].padEnd(12)} ${found.firefox[i].padEnd(12)} ${found.webkit[i]}`); });
console.log('END');
