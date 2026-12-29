// Temporary: how wide the background of a part of a text is where a line ends in a space.
import { createRequire } from 'node:module';
const all = createRequire(import.meta.url)('playwright');
const cases = [['pre-wrap', 'white-space:pre-wrap'], ['pre-line', 'white-space:pre-line'], ['normal', 'white-space:normal'], ['collapse', 'white-space-collapse:preserve-breaks'], ['break-spaces', 'white-space:break-spaces']];
const texts = ['the old lighthouse on the island', ' code ', 'two  spaces in  the  middle  of  it', 'a\ttab', 'ends with one '];
for (const name of ['chromium', 'firefox', 'webkit']) {
  const browser = await all[name].launch(), page = await browser.newPage();
  console.log(name, browser.version());
  const rows = await page.evaluate(([cases, texts]) => {
    const out = [];
    for (const text of texts) for (const [name, css] of cases) for (const [before, after] of [['The road to ', ' is open'], ['', '']]) {
      document.body.innerHTML = `<p style="margin:0;font:16px monospace;width:130px;white-space:pre-wrap;overflow-wrap:break-word">${before}<span style="${css}">${text}</span>${after}</p>`;
      const p = document.querySelector('p'), span = p.querySelector('span'), left = p.getBoundingClientRect().left, base = p.getBoundingClientRect().top;
      const range = document.createRange(); range.selectNodeContents(p);
      p.style.width = 'max-content'; const natural = p.offsetWidth; p.style.width = '130px';
      out.push(`${JSON.stringify(text).padEnd(38)} ${name.padEnd(13)} natural ${natural} ${[...span.getClientRects()].map(r => [r.left - left, r.top - base, r.width].map(v => Math.round(v * 10) / 10).join(',')).join(' | ')}`);
    }
    return out;
  }, [cases, texts]);
  console.log(rows.join('\n'));
  await browser.close();
}
