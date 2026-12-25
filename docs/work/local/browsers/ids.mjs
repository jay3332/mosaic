const dir = process.env.MOSAIC + '/crates/mosaic_js/tests/browser/'; // The folder of the repository.
const { launch, engine } = await import(dir + 'driver.mjs'), { open, serve } = await import(dir + 'run.mjs');
const browser = await launch(), { address, close } = await serve(process.argv[2]);
const { page } = await open(browser, address, { viewport: { width: 1100, height: 800 } });
await page.goto(address + '/'); await page.waitForTimeout(500);
console.log(engine, await page.evaluate(() => [...document.querySelectorAll('[id]')].map(n => { const b = n.getBoundingClientRect(); return n.id + ' "' + n.className + '" ' + [b.x, b.y, b.width, b.height].map(v => Math.round(v * 10) / 10).join(' ') }).join('\n')));
await browser.close(); close();
