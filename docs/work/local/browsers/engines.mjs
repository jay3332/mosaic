// engines.mjs <out folder> <size> <folder...>: walks each page in the engine of MOSAIC_ENGINE and writes what it is.
import { writeFileSync, mkdirSync } from 'node:fs';
const dir = process.env.MOSAIC + '/crates/mosaic_js/tests/browser/'; // The folder of the repository.
const { launch, engine } = await import(dir + 'driver.mjs'), { open, serve } = await import(dir + 'run.mjs');
const [out, size, ...folders] = process.argv.slice(2), [width, height] = size.split('x').map(Number);
mkdirSync(out, { recursive: true });
const browser = await launch();
for (const folder of folders) {
  const name = folder.split('/').at(-1), { address, close } = await serve(folder), result = {};
  try {
    const { page, problems } = await open(browser, address, { viewport: { width, height } });
    await page.goto(address + '/');
    await page.waitForTimeout(700);
    result.all = await page.evaluate(() => {
      const out = [], r = v => Math.round(v * 10) / 10;
      const walk = (n, path) => {
        if (n.nodeType === 3) {
          if (!n.data.trim()) return;
          const range = document.createRange(); range.selectNodeContents(n);
          const b = range.getBoundingClientRect(), s = getComputedStyle(n.parentNode);
          return void out.push([path + '>#text', n.data.slice(0, 40), r(b.x), r(b.y), r(b.width), r(b.height), range.getClientRects().length]);
        }
        if (n.nodeType !== 1 || /^(SCRIPT|STYLE)$/.test(n.tagName)) return;
        const s = getComputedStyle(n), b = n.getBoundingClientRect();
        if (s.display === 'none') return void out.push([path + '>' + n.tagName.toLowerCase() + '!none', '', 0, 0, 0, 0]);
        const own = n.tagName.toLowerCase() + '.' + String(n.getAttribute('class') || '').split(' ').filter(c => c.length > 2).slice(0, 3).join('.');
        out.push([path + '>' + own, s.visibility + (s.display.includes('grid') ? ' grid' : ''), r(b.x), r(b.y), r(b.width), r(b.height), n.scrollWidth - n.clientWidth > 1 ? 1 : 0, n.scrollHeight - n.clientHeight > 1 ? 1 : 0]);
        n.childNodes.forEach(c => walk(c, (path + '>' + own).split('>').slice(-4).join('>')));
      };
      walk(document.body, '');
      return out;
    });
    result.problems = problems;
    await page.screenshot({ path: `${out}/${name}.${engine}.png` });
    await page.close();
  } catch (error) { result.error = String(error).slice(0, 300) }
  close();
  writeFileSync(`${out}/${name}.${engine}.json`, JSON.stringify(result));
}
await browser.close();
