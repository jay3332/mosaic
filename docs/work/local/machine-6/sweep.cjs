// Every page at two widths: which one is wider than the window?
const { chromium } = require(process.cwd() + '/site/node_modules/playwright'); const fs = require('fs'), path = require('path');
const root = 'site/dist'; const pages = [];
(function walk(d) { for (const f of fs.readdirSync(d, { withFileTypes: true })) { const p = path.join(d, f.name); if (f.isDirectory()) walk(p); else if (f.name.endsWith('.html')) pages.push(path.relative(root, p).replace(/(^|\/)index\.html$/, '$1').replace(/\.html$/, '')); } })(root);
(async () => {
  const b = await chromium.launch(); let bad = 0, i = 0;
  await Promise.all([1, 2, 3].map(async () => {
    const p = await b.newPage(); await p.route(/\.(webp|png)$/, r => r.abort());
    while (i < pages.length) { const at = pages[i++]; await p.goto('http://localhost:4000/mosaic/' + at, { waitUntil: 'domcontentloaded' }); await p.evaluate(() => document.fonts.ready);
      for (const w of [320, 1920]) { await p.setViewportSize({ width: w, height: 800 }); const n = await p.evaluate(() => document.documentElement.scrollWidth); if (n > w) { bad++; console.log(at, w, n); } } }
  }));
  console.log(`${pages.length} pages, ${bad} too wide`); await b.close();
})();
