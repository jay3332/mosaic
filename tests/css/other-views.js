// Checks what docs/design/css-mapping.md says under "Other views" and "Layer" and the random trees of compare.js don't contain, with sizes worked
// out by hand. See README.md in this directory.
const fs = require('fs');
const os = require('os');
const path = require('path');
const { launch } = require('./browser.js');

const at = process.argv.indexOf('--browser');
const browserName = at < 0 ? 'chromium' : process.argv[at + 1];
const mapping = fs.readFileSync(path.join(__dirname, '../../docs/design/css-mapping.md'), 'utf8');
const sheet = mapping.split('## Stylesheet')[1].split('```css\n')[1].split('```')[0];

// Words are boxes 40px wide and 20px high, with 10px between them.
const words = (n, between = ' ') => Array.from({ length: n }, () => '<i></i>').join(between);
const ellipsis = (n, text) => `<div class=ell style="${n > 1 ? `-webkit-line-clamp:${n};word-break:normal` : ''}">${text}</div>`;
const clip = (n, text) => `<div class=clip style="${n ? `max-height:${n}lh` : ''}">${text}</div>`;
const pad = 'padding-block:8px 6px;padding-inline:12px 5px', out = 'margin-block:-8px -6px;margin-inline:-12px -5px';
const custom = '<div id=v class="m rel" style="display:grid;grid-template-columns:minmax(50px,120px)"></div>';
const icon = '<svg id=in class=over viewBox="0 0 24 24"></svg>';
const gif = 'data:image/gif;base64,R0lGODlhAQABAIAAAAAAAP///ywAAAAAAQABAAACAkQBADs=';
// Two columns, much higher than its only row, which is 40px high.
const grid = html => `<div class="m fy B grid c2" style="grid-template-columns:repeat(2,minmax(0,1fr))"><div class="m h" style="height:40px"></div>${html}</div>`;

// The parent and its size, what is in it, and the size that the view with `id=v` has. `hits` are points in the view, from its corner, where a click
// has to get to the element `id=in`.
const cases = [
  // 5 words are 240 wide.
  ['a line with "…", natural width', 'R', 400, `<div id=v class="m cut">${ellipsis(1, words(5))}</div>`, [240, 20]],
  ['a line with "…", cut', 'R', 100, `<div id=v class="m cut">${ellipsis(1, words(5))}</div>`, [100, 20]],
  ['a line with "…", of a text with two', 'R', 400, `<div id=v class="m cut">${ellipsis(1, words(2, '\n'))}</div>`, [40, 20]],
  ['"…" after two lines, natural width', 'R', 400, `<div id=v class="m cut">${ellipsis(2, words(5))}</div>`, [240, 20]],
  ['"…" after two lines, two lines', 'R', 100, `<div id=v class="m cut">${ellipsis(2, words(4))}</div>`, [100, 40]],
  ['"…" after two lines, more', 'R', 100, `<div id=v class="m cut">${ellipsis(2, words(9))}</div>`, [100, 40]],
  ['a cut text makes nothing around it wider', 'R', 60, `<div id=v class="m C"><div class="m cut">${ellipsis(2, words(5))}</div></div>`, [60, 40]],
  ['a cut text in one element, a word wide', 'R', 30, `<div id=v class="m ell" style="min-width:0">${words(5)}</div>`, [30, 20]],
  ['cut without "…"', 'R', 100, `<div id=v class="m cut">${clip(0, words(5))}</div>`, [100, 20]],
  ['cut without "…", three lines', 'R', 100, `<div id=v class="m cut">${clip(0, words(3, '\n'))}</div>`, [40, 60]],
  ['cut without "…" after two lines', 'R', 100, `<div id=v class="m cut">${clip(2, words(3, '\n'))}</div>`, [40, 40]],
  // `normal`, because Firefox puts a space after an inline block on a line of its own. It doesn't do that after a word.
  ['a text that wraps', 'R', 30, `<div id=v class="m C"><div class="m" style="white-space:normal">${words(5)}</div></div>`, [40, 100]],
  ['a text that wraps, two lines of it', 'R', 100, `<div id=v class="m" style="${pad};max-height:calc(2lh + 14px);overflow:clip">${words(9)}</div>`, [100, 54]],
  ['an empty text has one line', 'R', 100, '<p id=v class="m text"></p>', [0, 20]],
  ['a canvas asks for nothing', 'R', 400, '<canvas id=v class="m"></canvas>', [0, 0]],
  ['a canvas in a column', 'C', 400, '<canvas id=v class="m h" style="height:30px"></canvas>', [400, 30]],
  ['a canvas in a box', 'B box', 400, '<div class="m h" style="height:50px"></div><canvas id=v class="m"></canvas>', [400, 50]],
  ['a canvas with a size', 'R', 400, '<canvas id=v class="m w h" style="width:70px;height:30px" width=700 height=100></canvas>', [70, 30]],
  ['a canvas that fills a row', 'R', 400, '<div class="m w h" style="width:100px;height:40px"></div><canvas id=v class="m fx fy"></canvas>', [300, 40]],
  ['a canvas with a ratio', 'C', 400, '<div id=v class="m hy ratio rel" style="--ratio:4;padding:5px"><canvas id=in class=over></canvas></div>', [400, 100], [[1, 1], [399, 99]]],
  // Safari takes the height of the whole grid for a picture or canvas in one of its cells.
  ['a canvas that fills a cell', 'C', 400, grid('<canvas id=v class="m fx fy"></canvas>'), [200, 40]],
  ['a picture that covers a cell', 'C', 400, grid(`<img id=v class="m fx fy pic cover" src="${gif}">`), [200, 40]],
  ['and is limited', 'C', 400, grid(`<div id=v class="m fx fy pic cover rel" style="max-height:20px;${pad}"><img id=in class=over src="${gif}"></div>`), [200, 20], [[1, 1], [199, 19]]],
  ['a picture that covers half of a cell', 'C', 400, grid(`<div id=v class="m fx h p pic cover rel" style="height:50%"><img id=in class=over src="${gif}"></div>`), [200, 20], [[1, 1], [199, 19]]],
  ['an icon with a ratio', 'C', 400, `<div id=v class="m w hy pic icon rel by" style="width:25%;--icon:16px;--by:calc((100% + 17px) / 2 - 14px);${pad}">${icon}</div>`, [100, 50], [[50, 25]]],
  ['has the natural width of its size', 'R', 400, `<div class=m><div id=v class="m fx hy pic icon rel by" style="--icon:16px;--by:calc(100% / 2)">${icon}</div></div>`, [16, 8]],
  ['an icon that fills a column', 'C', 400, `<div id=v class="m w fy pic icon rel" style="width:30px;--icon:16px">${icon}</div>`, [30, 200], [[15, 100]]],
  ['or its size, where the column hugs', 'R', 400, `<div class="m C"><div id=v class="m w fy pic icon rel" style="width:30px;--icon:16px">${icon}</div></div>`, [30, 16]],
  ['a custom layout has its natural width', 'R', 400, custom, [120, 0]],
  ['and shrinks', 'R', 80, custom, [80, 0]],
  ['down to its least width', 'R', 30, custom, [50, 0]],
  ['a field has room for 160px', 'R', 400, `<div id=v class="m cut" style="${pad}"><input id=in style="${out}"></div>`, [177, 34], [[1, 1], [176, 33], [90, 17]]],
  ['a field shrinks to nothing', 'R', 50, `<div class="m w" style="width:50px"></div><div id=v class="m cut" style="${pad}"><input style="${out}"></div>`, [17, 34]],
  ['a field with a width', 'R', 400, `<div id=v class="m w cut" style="width:300px;${pad}"><input id=in style="${out}"></div>`, [300, 34], [[1, 1], [299, 33]]],
  ['a text area has one line', 'R', 400, '<div id=v class="m cut area"><textarea id=in rows=1></textarea></div>', [160, 20]],
  ['or as many as it needs', 'R', 400, `<div id=v class="m cut area" style="${pad}"><textarea id=in rows=1 style="${out}">1\n2\n3</textarea></div>`, [177, 74], [[1, 1], [176, 73]]],
  ['up to its limit', 'R', 400, `<div id=v class="m cut area" style="${pad};max-height:54px"><textarea id=in rows=1 style="${out}">1\n2\n3</textarea></div>`, [177, 54], [[1, 1], [176, 53]]],
  ['and is as high as its view', 'R', 400, `<div id=v class="m h cut area" style="${pad};height:104px"><textarea id=in rows=1 style="${out}">1</textarea></div>`, [177, 104], [[1, 1], [176, 103]]],
  ['a text area that fills a column', 'C', 400, `<div id=v class="m fy cut area" style="${pad}"><textarea id=in rows=1 style="${out}">1</textarea></div>`, [400, 200], [[1, 1], [399, 199]]],
  ['a layer', 'R', 400, `<div id=v class="m C L" popover=manual><div class=m>${words(5)}</div></div>`, [240, 20]],
  ['a modal layer', 'R', 400, `<dialog id=v class="m C L"><div class=m>${words(5)}</div></dialog>`, [240, 20]],
  ['a layer that fills', 'R', 400, '<div id=v class="m C L lx ly" popover=manual style="--gx:100px;--gy:50px"></div>', ['w-100', 'h-50']],
  ['a layer with half the width of its parent', 'R', 400, '<div id=v class="m C L w" popover=manual style="--aw:90px;width:calc(var(--aw) * 0.5)"></div>', [45, 0]],
];

const page = `<!doctype html><meta charset=utf-8><style>@layer{${sheet}}
  body { margin: 0; font: 16px/20px sans-serif; }
  .text:empty::before { content: "\\200b"; }
  i { display: inline-block; width: 40px; height: 20px; vertical-align: top; }
  input, textarea { font: inherit; resize: none; }
  .window { white-space: pre-wrap; font-size: 0; line-height: 20px; word-spacing: 10px; }
</style><body></body>`;

/** Runs in the page: shows one case after the other. */
function measure(cases) {
  return cases.map(([, parent, width, html, , hits = []]) => {
    document.body.innerHTML = `<div class="window ${parent}" style="width:${width}px${parent === 'C' ? ';height:200px' : ''}">${html}</div>`;
    const view = document.getElementById('v');
    if (view.localName === 'dialog') view.showModal();
    else if (view.popover) view.showPopover();
    const field = document.querySelector('textarea');
    if (field && !CSS.supports('field-sizing', 'content')) {
      // What the runtime does there. Both sizes are without padding and with it.
      const { paddingTop, paddingBottom } = getComputedStyle(field);
      field.style.height = field.scrollHeight - parseFloat(paddingTop) - parseFloat(paddingBottom) + 'px';
    }
    const box = view.getBoundingClientRect(), target = document.getElementById('in');
    const missed = hits.filter(([x, y]) => document.elementFromPoint(box.left + x, box.top + y) !== target);
    return { size: [box.width, box.height], missed, window: { w: document.documentElement.clientWidth, h: document.documentElement.clientHeight } };
  });
}

async function main() {
  const file = path.join(fs.mkdtempSync(path.join(process.env.MOSAIC_TMP || os.tmpdir(), 'mosaic-css-')), 'views.html');
  fs.writeFileSync(file, page);
  const browser = await launch(browserName);
  const tab = await browser.newPage();
  await tab.goto('file://' + file);
  const results = await tab.run(measure, cases);
  await browser.close();
  fs.rmSync(path.dirname(file), { recursive: true });
  let failed = 0;
  results.forEach(({ size, missed, window }, i) => {
    const [name, , , , size0] = cases[i];
    const want = size0.map(v => typeof v === 'string' ? window[v[0]] + parseFloat(v.slice(1)) : v);
    const same = size.every((v, i) => Math.abs(v - want[i]) <= 0.6) && !missed.length;
    if (!same) failed++;
    const why = missed.length ? `, and a click at ${missed.map(at => at.join(' ')).join(', ')} misses it` : '';
    console.log(`${same ? 'ok    ' : 'FAILED'} ${name}: ${size.join(' x ')}${same ? '' : ` instead of ${want.join(' x ')}${why}`}`);
  });
  process.exit(failed ? 1 : 0);
}

main().catch(error => { console.error(error); process.exit(2); });
