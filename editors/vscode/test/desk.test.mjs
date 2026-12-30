// The language server, the feed of the extension and the page of the panel together, as somebody uses them who writes a program.
import assert from 'node:assert/strict';
import { after, afterEach, before, test } from 'node:test';
import { Desk } from './desk.mjs';
import { begin, skip as noBrowser } from './editor.mjs';
import { missing, program } from './program.mjs';

const options = { skip: missing || noBrowser };
let editor, desk;
before(async () => {
  if (!options.skip) editor = await begin();
});
afterEach(async () => {
  await desk?.end();
  desk = undefined;
});
after(async () => {
  await editor?.end();
});

const wait = ms => new Promise(done => setTimeout(done, ms));
const until = (what, value) => desk.page.waitForFunction(what, value, { timeout: 20_000 });
const shows = component => until(component => heard.findLast(({ type }) => type === 'shown')?.component === component, component);
const list = () => desk.page.locator('#component option').allTextContents();
const lines = () => desk.page.locator('#over .line').allTextContents();

test('a program is written from the first letter on', options, async () => {
  desk = await Desk.begin(program, editor, { 'mosaic.toml': 'name = "small"\n', 'src/main.mos': '' });
  const { page } = desk;
  desk.open('src/main.mos', '');
  await until(() => /main\.mos has nothing to show/.test(document.querySelector('#empty').textContent));
  const text = `import std.ui.{Button}

component Counter {
  state count = 0
  Button(on click { count += 1; print("now $count") }, width: 300px, height: 100px) { "Add" }
}
`;
  for (const letter of text) {
    desk.write(letter);
    await wait(5);
  }
  await shows('main.Counter');
  await page.mouse.click(100, 80);
  await until(() => document.querySelector('#printed').textContent.includes('now 1'));
  // Half of a line is wrong for a moment, and the program goes on where it was.
  desk.move('src/main.mos', '  Button');
  for (const letter of '  Text("So far $count")\n') {
    desk.write(letter);
    await wait(30);
  }
  // Two views need something around them.
  await until(() => document.querySelector('#over .line'));
  desk.move('src/main.mos', '  Text');
  desk.write('  Column {\n');
  desk.move('src/main.mos', desk.text('src/main.mos').lastIndexOf('}'));
  desk.write('  }\n');
  await until(() => !document.querySelector('#over .line'));
  await wait(600);
  assert.deepEqual(await lines(), []);
  await page.mouse.click(100, 100);
  await until(() => document.querySelector('#printed').textContent.includes('now 2'));
  assert.deepEqual(page.problems, []);
});

test('files change, get other names and go, in the editor and outside of it', options, async () => {
  const main = 'import parts.row.{Row}\n\nexport component Main {\n  Row("a")\n}\n';
  const row = 'export component Row {\n  property name: string\n  Text(name)\n}\n';
  desk = await Desk.begin(program, editor, { 'mosaic.toml': 'name = "two"\n', 'src/main.mos': main, 'src/parts/row.mos': row });
  desk.open('src/main.mos', main, 'Row("a")');
  await shows('main.Main');
  desk.open('src/parts/row.mos', row, 'Row');
  await shows('parts.row.Row');
  // With another name it is shown at once, although the other file doesn't know it yet.
  desk.write('Line', 3);
  await shows('parts.row.Line');
  assert.match(await desk.page.locator('#around').textContent(), /Without main\.mos/);
  desk.move('src/main.mos', 'Row("a")');
  await until(() => /no item/.test(document.querySelector('#over .line')?.textContent));
  desk.move('src/parts/row.mos', 'Line');
  desk.write('Row', 4);
  desk.close('src/parts/row.mos');
  desk.move('src/main.mos', 'Row("a")');
  await shows('main.Main');
  await desk.outside('src/parts/row.mos', `${row}\nexport component More {\n  Text("more")\n}\n`);
  await until(() => document.querySelector('#component').options.length === 3);
  await desk.outside('src/parts', null);
  await until(() => /no module/.test(document.querySelector('#over .line')?.textContent));
  assert.equal(await desk.page.locator('#window.is-there').count(), 1, 'the last picture is still there');
  await desk.outside('src/parts/row.mos', row, true);
  await until(() => !document.querySelector('#over .line') && document.querySelector('#component').options.length === 2);
  assert.deepEqual(await list(), ['Main', 'parts.row.Row']);
  assert.deepEqual(desk.page.problems, []);
});
