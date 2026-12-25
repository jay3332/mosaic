// dom.mjs <folder> <WxH> <selector> [up]: the elements from what the selector finds, outwards and inwards
const dir = process.env.MOSAIC + '/crates/mosaic_js/tests/browser/'; // The folder of the repository.
const { launch, engine } = await import(dir + 'driver.mjs'), { open, serve } = await import(dir + 'run.mjs');
const [folder, size, selector, up = 4] = process.argv.slice(2), [width, height] = size.split('x').map(Number);
const browser = await launch(), { address, close } = await serve(folder);
const { page } = await open(browser, address, { viewport: { width, height } });
await page.goto(address + '/'); await page.waitForTimeout(1200);
console.log(engine + '\n' + await page.evaluate(([selector, up]) => {
  const el = document.querySelector(selector), out = [];
  const line = (n, depth) => { const s = getComputedStyle(n), b = n.getBoundingClientRect(); out.push('  '.repeat(depth) + n.localName + ' "' + n.className + '" ' + [b.x, b.y, b.width, b.height].map(v => Math.round(v * 10) / 10).join(' ') + ' | ' + ['display','flex','width','min-width','max-width','aspect-ratio'].map(p => s.getPropertyValue(p)).join(' ; ') + ' | ' + n.style.cssText + (n.children.length ? '' : ' ' + n.textContent.slice(0, 30))) };
  const around = []; for (let n = el, i = 0; n && i < up; n = n.parentElement, i++) around.unshift(n);
  around.slice(0, -1).forEach((n, i) => line(n, i));
  const go = (n, d) => { line(n, d); if (d < around.length + 4) [...n.children].forEach(c => go(c, d + 1)) }; go(el, around.length - 1);
  return out.join('\n');
}, [selector, +up]));
await browser.close(); close();
