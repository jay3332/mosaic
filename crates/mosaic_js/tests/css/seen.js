// Opens the pages in this folder in several states, and compares what the browser computes with what each page expects: a list of
// `[{ width, dark, focus }, { "selector property": value }]`, in which the first can leave out everything.
'use strict';
const { chromium } = require('playwright'), fs = require('fs'), path = require('path');

(async () => {
  const browser = await chromium.launch(), page = await browser.newPage(), wrong = [];
  let count = 0;
  for (const file of fs.readdirSync('.').filter(name => name.endsWith('.html')).sort()) {
    await page.goto('file://' + path.resolve(file));
    const states = JSON.parse(await page.locator('#expected').textContent());
    for (const [state, wanted] of states) {
      const { width = 800, dark = false, focus } = state;
      await page.setViewportSize({ width, height: 600 });
      await page.emulateMedia({ colorScheme: dark ? 'dark' : 'light' });
      // A key makes the ring visible, whatever had the focus before.
      await page.keyboard.press('Shift');
      await page.evaluate(selector => selector ? document.querySelector(selector).focus() : document.activeElement?.blur(), focus);
      const found = await page.evaluate(asked => asked.map(name => {
        const [selector, property] = name.split(' '), el = document.querySelector(selector);
        return property in el.getBoundingClientRect() ? `${el.getBoundingClientRect()[property]}px` : getComputedStyle(el).getPropertyValue(property);
      }), Object.keys(wanted));
      Object.entries(wanted).forEach(([name, value], i) => {
        count++;
        if (found[i] !== value) wrong.push(`${file} ${JSON.stringify(state)}: ${name} is ${found[i]}, not ${value}`);
      });
    }
  }
  await browser.close();
  console.log([...wrong, `${count - wrong.length} of ${count} values`].join('\n'));
  process.exitCode = wrong.length || !count ? 1 : 0;
})();
