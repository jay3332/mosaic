// Photographs every NAME.html in a directory as NAME.browser.png, with the Chromium that comes with Playwright.
const fs = require('fs');
const path = require('path');
const { pathToFileURL } = require('url');
const { chromium } = require('playwright');

(async () => {
  const dir = path.resolve(process.argv[2]);
  const browser = await chromium.launch();
  const page = await browser.newPage({ viewport: { width: 160, height: 120 } });
  for (const file of fs.readdirSync(dir).filter((f) => f.endsWith('.html'))) {
    await page.goto(pathToFileURL(path.join(dir, file)).href);
    await page.screenshot({ path: path.join(dir, file.replace('.html', '.browser.png')) });
  }
  console.log(`photographed with Chromium ${browser.version()}`);
  await browser.close();
})().catch((error) => {
  console.error(error);
  process.exit(1);
});
