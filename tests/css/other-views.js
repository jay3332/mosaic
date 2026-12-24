// Checks what docs/design/css-mapping.md says under "Other views", which the random trees of compare.js don't contain, with sizes worked out by hand.
// See README.md in this directory.
const { chromium } = require('playwright');
const fs = require('fs');
const path = require('path');

const mapping = fs.readFileSync(path.join(__dirname, '../../docs/design/css-mapping.md'), 'utf8');
const sheet = mapping.split('## Stylesheet')[1].split('```css\n')[1].split('```')[0];

// Words are boxes 40px wide and 20px high, with 10px between them.
const words = n => Array.from({ length: n }, () => '<i></i>').join(' ');
const clamp = n => `overflow:hidden;display:-webkit-box;-webkit-box-orient:vertical;-webkit-line-clamp:${n}`;
const clip = n => `overflow:hidden;max-height:calc(${n} * 1lh)`;
const input = 'display:block;width:160px;min-width:100%;max-width:100%;box-sizing:border-box;margin:0;border:0;padding:0;font:inherit;resize:none';

// The parent, what is in it, and the size that the view with `id=v` has.
const cases = [
  // 5 words are 240 wide.
  ['ellipsis after two lines, natural width', 'R', 400, `<div id=v class="m cut"><div style="${clamp(2)}">${words(5)}</div></div>`, [240, 20]],
  ['ellipsis after two lines, two lines', 'R', 100, `<div id=v class="m cut"><div style="${clamp(2)}">${words(4)}</div></div>`, [100, 40]],
  ['ellipsis after two lines, more', 'R', 100, `<div id=v class="m cut"><div style="${clamp(2)}">${words(9)}</div></div>`, [100, 40]],
  ['clip after two lines, more', 'R', 100, `<div id=v class="m cut"><div style="${clip(2)}">${words(9)}</div></div>`, [100, 40]],
  ['a cut text makes nothing around it wider', 'R', 60, `<div id=v class="m C"><div class="m cut"><div style="${clamp(2)}">${words(5)}</div></div></div>`, [60, 40]],
  ['a text that wraps does', 'R', 30, `<div id=v class="m C"><div class="m">${words(5)}</div></div>`, [40, 100]],
  ['an empty text has one line', 'R', 100, '<p id=v class="m text"></p>', [0, 20]],
  ['a canvas asks for nothing', 'R', 400, '<div id=v class="m" style="position:relative"><canvas style="position:absolute;inset:0;width:100%;height:100%"></canvas></div>', [0, 0]],
  ['a canvas with a size', 'R', 400, '<div class="m w h" style="position:relative;width:70px;height:30px"><canvas id=v style="position:absolute;inset:0;width:100%;height:100%"></canvas></div>', [70, 30]],
  ['a custom layout has its natural width', 'R', 400, '<div id=v class="m" style="position:relative;display:grid;grid-template-columns:minmax(50px,120px)"></div>', [120, 0]],
  ['and shrinks', 'R', 80, '<div id=v class="m" style="position:relative;display:grid;grid-template-columns:minmax(50px,120px)"></div>', [80, 0]],
  ['down to its least width', 'R', 30, '<div id=v class="m" style="position:relative;display:grid;grid-template-columns:minmax(50px,120px)"></div>', [50, 0]],
  ['an input has room for 160px', 'R', 400, `<div id=v class="m cut" style="padding-inline:5px"><input style="${input}"></div>`, [170, 20]],
  ['and shrinks to nothing', 'R', 50, `<div class="m w" style="width:50px"></div><div id=v class="m cut" style="padding-inline:5px"><input style="${input}"></div>`, [10, 20]],
  ['a text area has one line', 'R', 400, `<div id=v class="m cut"><textarea style="${input};field-sizing:content"></textarea></div>`, [160, 20]],
  ['or as many as it needs', 'R', 400, `<div id=v class="m cut"><textarea style="${input};field-sizing:content">1\n2\n3</textarea></div>`, [160, 60]],
];

async function main() {
  const browser = await chromium.launch();
  const page = await browser.newPage();
  let failed = 0;
  for (const [name, parent, width, html, want] of cases) {
    await page.setContent(`<!doctype html><style>${sheet}
      body { margin: 0; font: 16px/20px sans-serif; word-spacing: 0; }
      p:empty::before { content: "\\200b"; }
      i { display: inline-block; width: 40px; height: 20px; vertical-align: top; margin-inline-end: 0; }
      .window { width: ${width}px; font-family: monospace; font-size: 0; line-height: 20px; word-spacing: 10px; }
    </style><div class="window ${parent}">${html}</div>`);
    const got = await page.$eval('#v', v => { const r = v.getBoundingClientRect(); return [r.width, r.height]; });
    const same = got.every((v, i) => Math.abs(v - want[i]) <= 0.6);
    if (!same) failed++;
    console.log(`${same ? 'ok    ' : 'FAILED'} ${name}: ${got.join(' x ')}${same ? '' : ` instead of ${want.join(' x ')}`}`);
  }
  await browser.close();
  process.exit(failed ? 1 : 0);
}

main().catch(error => { console.error(error); process.exit(1); });
