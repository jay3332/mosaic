// Files change outside of the editor, folders come and go, a click with Alt leads to a line, and two panels come back. It prints what the panel says after each
// step: the component, whether it stays, how many there are to choose, and the lines over the picture. Look at `two.png` and `reload.png` in `$W` afterwards.
import { mkdirSync, readFileSync, renameSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { begin, command, example, line, out, preview } from './editor.mjs';

const folder = example('board');
const at = path => join(folder, 'src', path);
const { browser, page } = await begin(folder, 'columns.mos');
await line(page, 45);
const panel = await preview(page);

async function step(name) {
  await page.waitForTimeout(2500);
  const says = await panel.evaluate(() => {
    const list = document.querySelector('#component');
    const lines = [...document.querySelectorAll('#over .line, #empty, #around:not([hidden])')].map(line => line.textContent.trim());
    return [list.value, document.querySelector('#stay').ariaPressed, list.options.length, ...lines].join(' | ');
  });
  console.log(name.padEnd(20), says);
}

await step('opened');
const details = readFileSync(at('details.mos'), 'utf8');
writeFileSync(at('details.mos'), `${details}\nexport component Outside {\n  Text("x")\n}\n`);
await step('changed outside');
rmSync(at('details.mos'));
await step('deleted outside');
writeFileSync(at('details.mos'), details);
await step('back');
mkdirSync(at('parts'));
writeFileSync(at('parts/one.mos'), 'export component One {\n  Text("1")\n}\n');
await step('a new folder');
renameSync(at('parts'), at('others'));
await step('folder renamed');
rmSync(at('others'), { recursive: true });
await step('folder deleted');

const picture = await panel.locator('#window').boundingBox();
await page.keyboard.down('Alt');
await page.mouse.move(picture.x + 60, picture.y + 28);
await page.waitForTimeout(500);
await page.mouse.click(picture.x + 60, picture.y + 28);
await page.keyboard.up('Alt');
await page.waitForTimeout(1000);
console.log('Alt+click'.padEnd(20), await page.locator('[id="status.editor.selection"]').textContent());

const tabs = () => page.locator('.tab .label-name').allTextContents();
await command(page, 'Mosaic: Open Another Preview for');
await page.waitForTimeout(5000);
console.log('two panels'.padEnd(20), await tabs());
await page.screenshot({ path: join(out, 'two.png') });
await page.reload();
await page.waitForTimeout(9000);
console.log('loaded again'.padEnd(20), await tabs());
await page.screenshot({ path: join(out, 'reload.png') });
await browser.close();
