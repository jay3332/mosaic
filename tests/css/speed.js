// Measures how long a browser takes for the layout after one row of a long list has changed, with each of the forms that a vertical `Scroll` can have
// in docs/design/css-mapping.md. See README.md in this directory.
const fs = require('fs');
const os = require('os');
const path = require('path');
const { launch } = require('./browser.js');

const option = (name, usual) => {
  const at = process.argv.indexOf(`--${name}`);
  return at < 0 ? usual : process.argv[at + 1];
};
const mapping = fs.readFileSync(path.join(__dirname, '../../docs/design/css-mapping.md'), 'utf8');
const sheet = mapping.split('## Stylesheet')[1].split('```css\n')[1].split('```')[0];

const row = i => `<div class="m R" style="gap:8px;padding:4px 8px"><p class="m fx">Row ${i} with some text</p><p class="m k" style="height:30px">${i}</p><div class="m">Delete</div></div>`;
// The content has a title and the list, as most do.
const content = n => `<h1 class=m>Rows</h1><div class="m C" style="gap:2px">${Array.from({ length: n }, (_, i) => row(i)).join('')}</div>`;
const pad = 'padding:12px;gap:8px';
const forms = {
  'two elements': c => `<div class="m fy s Sy"><div class="m C Y" style="${pad}">${c}</div></div>`,
  'three elements': c => `<div class="m fy s scroll"><div class="Sy"><div class="m C Y" style="${pad}">${c}</div></div></div>`,
  'three elements, with `fy`': c => `<div class="m fy s scroll"><div class="Sy"><div class="m C Y fy" style="${pad}">${c}</div></div></div>`,
  'the content scrolls itself': c => `<div class="m fy s scroll"><div class="C Y Sy" style="${pad};--kt:-12px;--kb:-12px">${c}</div></div>`,
};
const page = html => `<!doctype html><meta charset=utf-8><style>@layer{${sheet}}
  html, body { height: 100%; margin: 0; }
  body { overflow: hidden; font: 16px/24px sans-serif; }
</style><body class=C><div class="m h R" style="height:40px"><p class=m>Title</p></div>${html}</body>`;

/** Runs in the page: ms for one change of each kind. The fastest of many series, because other programs only ever make it slower. */
async function measure() {
  const cells = document.querySelectorAll('.k'), title = document.body.firstElementChild;
  // Each round over all rows sets the other value.
  const sides = [0, 0, 0];
  const changes = {
    height: i => { cells[(i * 37) % cells.length].style.height = (sides[0] ^= i % cells.length === 0) ? '50px' : '30px'; },
    text: i => { cells[(i * 37) % cells.length].firstChild.data = (sides[1] ^= i % cells.length === 0) ? 'n' : 'nnn'; },
    window: () => { title.style.height = (sides[2] ^= 1) ? '41px' : '40px'; },
  };
  const result = {};
  for (const [name, change] of Object.entries(changes)) {
    let best = Infinity, i = 0;
    for (const end = performance.now() + 1500; performance.now() < end;) {
      const from = performance.now();
      for (let n = 0; n < 20; n++) {
        change(i++);
        document.body.offsetHeight;
      }
      best = Math.min(best, (performance.now() - from) / 20);
      await new Promise(done => setTimeout(done));
    }
    result[name] = best.toFixed(3);
  }
  return result;
}

async function main() {
  const file = path.join(fs.mkdtempSync(path.join(process.env.MOSAIC_TMP || os.tmpdir(), 'mosaic-css-')), 'speed.html');
  const browser = await launch(option('browser', 'chromium'));
  const tab = await browser.newPage();
  console.log(`${tab.version}: ms for the layout after a change of the height of a row, of a text in it, and of the height of the scroll`);
  for (const n of option('rows', '100,1000').split(',').map(Number)) {
    for (const [name, form] of Object.entries(forms)) {
      fs.writeFileSync(file, page(form(content(n))));
      await tab.goto('file://' + file);
      const { height, text, window } = await tab.run(measure);
      console.log(`${String(n).padStart(6)} rows, ${name.padEnd(28)} ${height}  ${text}  ${window}`);
    }
  }
  await browser.close();
  fs.rmSync(path.dirname(file), { recursive: true });
}

main().catch(error => { console.error(error); process.exit(2); });
