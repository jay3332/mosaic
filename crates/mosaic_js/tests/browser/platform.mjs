// `node platform.mjs <folder>`: does things with `programs/platform.mos`, and gives a line of JSON after each: what the class heard, the texts, and where
// the two views and what is in them are.
import { createRequire } from 'node:module';
import { open, serve } from './run.mjs';

const { chromium } = createRequire(import.meta.url)('playwright');
const { address, close } = await serve(process.argv[2]), browser = await chromium.launch();
const { page, problems } = await open(browser, address, { viewport: { width: 600, height: 500 } });
const look = async what => {
  await page.waitForTimeout(100);
  const found = await page.evaluate(() => {
    const news = window.heard || [];
    window.heard = [];
    const size = el => el && [el.offsetWidth, el.offsetHeight], place = id => {
      const el = document.getElementById(id);
      return el && [size(el), size(el.firstElementChild), el.getAttribute('aria-label')];
    };
    return [news, [...document.querySelectorAll('body *')].filter(el => !el.children.length && /^(level|log)/.test(el.textContent)).map(el => el.textContent.trim()), place('meter'), place('wide')];
  });
  console.log(JSON.stringify([what, ...found, problems.splice(0).map(text => text.split('\n')[0])]));
};
const button = name => page.getByRole('button', { name }).click();
await page.goto(address + '/');
await look('start');
await button('Both');
await look('two properties in one update');
await page.click('#meter > *');
await look('an event');
await button('Other');
await look('nothing changed for it');
await page.click('#meter > *', { modifiers: ['Shift'] });
await look('it removes itself');
await button('Toggle');
await look('a new one');
await page.setViewportSize({ width: 200, height: 500 });
await look('less room');
await page.click('#meter > *', { modifiers: ['Alt'] });
await look('an event that is not there');
await browser.close();
close();
