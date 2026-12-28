#!/usr/bin/env node
// Makes the picture of a program in a terminal: `node site/terminal.mjs path/to/mosaic`. It runs the program in a terminal of its own,
// reads what comes out, and lets a browser draw the letters. It needs `script` of Linux, Pillow, and the packages of `package.json`.

import { spawnSync } from 'node:child_process';
import { mkdtempSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const { chromium } = await import('playwright').catch(async () => (await import('node:module')).createRequire('/opt/node22/lib/node_modules/')('playwright'));
const root = dirname(dirname(fileURLToPath(import.meta.url)));
const command = resolve(process.argv[2] ?? join(root, 'target/release/mosaic'));
const [COLUMNS, ROWS] = [76, 27];

/** What the program writes in its first three seconds. */
const run = `stty cols ${COLUMNS} rows ${ROWS}; exec timeout 3 '${command}' run examples/dashboard.mos --target terminal`;
const written = spawnSync('script', ['-qec', run, '/dev/null'], { cwd: root, encoding: 'utf8', env: { ...process.env, TERM: 'xterm-256color', COLORTERM: 'truecolor' } }).stdout;

// The few codes that Mosaic writes: go to a place, go right, change the look.
const cells = Array.from({ length: ROWS }, () => Array.from({ length: COLUMNS }, () => ({ text: ' ', look: '' })));
let [row, column, look] = [0, 0, {}];
const NAMED = ['#15172B', '#F47A8A', '#74CB8D', '#E8C46A', '#7C9CFF', '#CB97D3', '#5CCDE6', '#D9DBEE'];
const BRIGHT = ['#7A7F9E', '#FF9AA6', '#8FE0A6', '#F6D98A', '#A3B9FF', '#E3B4EA', '#86E0F3', '#FFFFFF'];
const color = codes => {
  if (codes[0] === 2) return `rgb(${codes.splice(0, 4).slice(1)})`;
  const [, n] = codes.splice(0, 2);
  if (n < 16) return n < 8 ? NAMED[n] : BRIGHT[n - 8];
  if (n > 231) return `rgb(${Array(3).fill(8 + (n - 232) * 10)})`;
  return `rgb(${[36, 6, 1].map(by => Math.floor((n - 16) / by) % 6).map(v => (v ? 55 + v * 40 : 0))})`;
};
// Questions to the terminal and their ends are no picture.
const shown = written.replace(/\x1b\[\?1049l[^]*$/, '').replace(/\x1b[\]P_][^\x1b\x07]*(\x07|\x1b\\)/g, '');
for (const [, codes, letter, other] of shown.matchAll(/\x1b\[([0-?]*)[ -/]*([@-~])|\x1b[=>78]|([^\x1b])/gu)) {
  if (letter === 'H') [row, column] = codes.split(';').map(n => (Number(n) || 1) - 1);
  else if (letter === 'C') column += Number(codes) || 1;
  else if (letter === 'm') {
    const list = codes.split(';').map(Number);
    while (list.length) {
      const code = list.shift();
      if (code === 0) look = {};
      else if (code === 1) look = { ...look, weight: 'font-weight:700' };
      else if (code === 22) look = { ...look, weight: undefined };
      else if (code === 38 || code === 48) look = { ...look, [code]: (code === 38 ? 'color:' : 'background:') + color(list) };
      else if (code === 39 || code === 49) look = { ...look, [code - 1]: undefined };
      else if ((code >= 30 && code < 38) || (code >= 40 && code < 48)) look = { ...look, [code < 40 ? 38 : 48]: (code < 40 ? 'color:' : 'background:') + NAMED[code % 10] };
      else if ((code >= 90 && code < 98) || (code >= 100 && code < 108)) look = { ...look, [code < 100 ? 38 : 48]: (code < 100 ? 'color:' : 'background:') + BRIGHT[code % 10] };
    }
  } else if (other === '\r') column = 0;
  else if (other === '\n') row++;
  else if (other && other >= ' ' && cells[row]?.[column]) cells[row][column++] = { text: other, look: Object.values(look).filter(Boolean).join(';') };
}
if (!cells.some(line => line.some(cell => cell.text !== ' '))) throw new Error(`nothing came out:\n${written}`);

const escape = text => text.replace(/&/g, '&amp;').replace(/</g, '&lt;');
const body = cells.map(line => `<div>${line.map(cell => `<i style="${cell.look}">${escape(cell.text)}</i>`).join('')}</div>`).join('');
const browser = await chromium.launch();
const page = await browser.newPage({ deviceScaleFactor: 2 });
await page.setContent(`<style>body{margin:0}main{display:inline-block;background:#0B0C18;color:#D9DBEE;padding:14px 12px;font:14px/18px "JetBrains Mono","DejaVu Sans Mono",monospace;font-variant-ligatures:none}div{display:flex;height:18px}i{width:8.4px;font-style:normal;white-space:pre;overflow:visible;flex:none}</style><main>${body}</main>`);
const png = join(mkdtempSync(join(tmpdir(), 'terminal-')), 'picture.png');
await page.locator('main').screenshot({ path: png });
await browser.close();
const out = join(root, 'site/files/terminal.webp');
const made = spawnSync('python3', ['-c', 'import sys;from PIL import Image;Image.open(sys.argv[1]).convert("RGB").save(sys.argv[2],lossless=True,quality=100,method=6)', png, out], { encoding: 'utf8' });
if (made.status) throw new Error(made.stderr);
console.log(`${out}: ${COLUMNS} columns, ${ROWS} lines`);
