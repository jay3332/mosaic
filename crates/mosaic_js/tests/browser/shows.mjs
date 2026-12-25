// What a generated program shows, as assistive technology sees it.
// `node shows.mjs <folder> <width>x<height> [actions]`: opens a program, does what a person would do, and prints the accessibility tree of Chromium at the start
// and after each action, one line of JSON each: `[role, name, value, states, [x, y, width, height]]` for each item. The actions are those of `mosaic_interp::tools`,
// such as `type "New item" "Buy milk"; press enter; click checkbox "Buy milk"`. Input is real: the mouse and keys of the browser.
import { createRequire } from 'node:module';
import { open, serve } from './run.mjs';

const { chromium } = createRequire(import.meta.url)('playwright');
/** What Mosaic calls the roles of Chromium that have another name there. `null` is for what isn't an item. */
const ROLES = {
  textbox: 'text_field', searchbox: 'search_field', radiogroup: 'radio_group', spinbutton: 'stepper', progressbar: 'progress', combobox: 'combo_box', listbox: 'list_box',
  listitem: 'list_item', treeitem: 'tree_item', row: 'table_row', columnheader: 'column_header', tablist: 'tab_list', tabpanel: 'tab_panel', menubar: 'menu_bar',
  menuitem: 'menu_item', menuitemcheckbox: 'menu_item', alertdialog: 'alert_dialog', contentinfo: 'footer', complementary: 'aside', gridcell: 'cell', splitter: 'separator',
  StaticText: 'text', img: 'image', SvgRoot: 'image', Canvas: 'image', ComboBoxGrouping: 'combo_box', paragraph: null, ListMarker: null, LineBreak: null, LabelText: null, RootWebArea: null,
  InlineTextBox: null, generic: null, none: null, Section: null, Iframe: null,
};
const KEYS = {
  enter: 'Enter', tab: 'Tab', space: 'Space', escape: 'Escape', backspace: 'Backspace', delete: 'Delete', up: 'ArrowUp', down: 'ArrowDown', left: 'ArrowLeft',
  right: 'ArrowRight', home: 'Home', end: 'End', page_up: 'PageUp', page_down: 'PageDown', shift: 'Shift', control: 'Control', alt: 'Alt', meta: 'Meta',
};
const STATES = ['checked', 'selected', 'expanded', 'disabled', 'level', 'pressed', 'multiselectable'];

/** `click button "Save" 2` as `[verb, words]`, where texts in quotes are `{ text }`. */
const read = actions => (actions.match(/(?:"(?:\\.|[^"\\])*"|[^";\n])+/g) || []).map(line =>
  (line.match(/"(?:\\.|[^"\\])*"|[^\s"]+/g) || []).map(word => word[0] === '"' ? { text: JSON.parse(word) } : word)).filter(words => words.length);

const session = async (browser, address, [width, height]) => {
  const { page, problems } = await open(browser, address, { viewport: { width, height } });
  await page.goto(address + '/');
  const cdp = await page.context().newCDPSession(page);
  await cdp.send('Accessibility.enable'), await cdp.send('DOM.enable');
  const ask = async (id, functionDeclaration) => {
    try {
      const { object: { objectId } } = await cdp.send('DOM.resolveNode', { backendNodeId: id });
      const { result } = await cdp.send('Runtime.callFunctionOn', { objectId, returnByValue: true, functionDeclaration });
      return result.value;
    } catch { return null }
  };
  const boxOf = id => ask(id, `function () {
    let from = this;
    if (this.nodeType === 3) from = document.createRange(), from.selectNodeContents(this);
    const { x, y, width, height } = from.getBoundingClientRect();
    return [x, y, width, height].map(v => Math.round(v * 10) / 10);
  }`);
  /** A number for the view that a piece of text belongs to. */
  const textOf = id => ask(id, `function () {
    let from = this.nodeType === 3 ? this.parentElement : this;
    while (getComputedStyle(from).display === 'inline') from = from.parentElement;
    return from.numberOfText ??= window.numberOfTexts = (window.numberOfTexts ?? 0) + 1;
  }`);
  /** Chromium tells these to assistive technology, but not here. */
  const attributes = async id => await ask(id, 'function () { return { current: this.ariaCurrent, text: this.ariaValueText } }') || {};
  /** All items, in the order of the tree: `{ id, role, name, value, states }`. What is described only by its value has that as its description. */
  const items = async () => {
    const { nodes } = await cdp.send('Accessibility.getFullAXTree'), byId = new Map(nodes.map(n => [n.nodeId, n])), out = [];
    const visit = n => {
      if (!n) return;
      const kind = n.role?.value, role = kind in ROLES ? ROLES[kind] : kind;
      if (!n.ignored && role) {
        const all = Object.fromEntries((n.properties || []).map(p => [p.name, p.value.value]));
        if (role === 'image' || role === 'group') all.valuetext = n.description?.value;
        out.push({ id: n.backendDOMNodeId, role, name: n.name?.value || '', value: String(all.valuetext || (n.value?.value ?? '')), states: Object.fromEntries(STATES.filter(s => s in all).map(s => [s, String(all[s])])) });
      }
      n.childIds?.forEach(id => visit(byId.get(id)));
    };
    visit(nodes[0]);
    return out;
  };
  /** Until nothing moves and no frame is needed. */
  const rest = async () => {
    await page.waitForTimeout(60);
    await page.evaluate(() => Promise.race([Promise.allSettled(document.getAnimations().map(a => a.finished)), new Promise(done => setTimeout(done, 1500))]));
    await page.waitForTimeout(60);
  };
  const find = async words => {
    const nth = words.length > 1 && typeof words.at(-1) === 'string' && /^\d+$/.test(words.at(-1)) ? +words.at(-1) : 1;
    const role = words.find(word => typeof word === 'string' && !/^[\d#]/.test(word)), text = words.find(word => word.text !== undefined)?.text;
    const known = (await items()).filter(item => (!role || item.role === role) && (text === undefined || item.name === text));
    // A control is meant rather than a text with the same words.
    const found = role ? known : [...known.filter(item => item.role !== 'text' && item.role !== 'heading'), ...known];
    if (!found[nth - 1]) throw new Error(`nothing is ${JSON.stringify(words)}`);
    await cdp.send('DOM.scrollIntoViewIfNeeded', { backendNodeId: found[nth - 1].id }).catch(() => {});
    const [x, y, w, h] = await boxOf(found[nth - 1].id);
    return { x: x + w / 2, y: y + h / 2, id: found[nth - 1].id };
  };
  const press = keys => {
    const parts = keys.split('+').map(key => KEYS[key] || key);
    return page.keyboard.press(parts.join('+'));
  };
  const act = async ([verb, ...words]) => {
    const { mouse, keyboard } = page, last = words.at(-1);
    if (verb === 'click' || verb === 'double_click') {
      const { x, y } = await find(words);
      await mouse.click(x, y, { clickCount: verb === 'click' ? 1 : 2 });
    } else if (verb === 'hover') {
      const { x, y } = await find(words);
      await mouse.move(x, y);
    } else if (verb === 'focus') await cdp.send('DOM.focus', { backendNodeId: (await find(words)).id });
    else if (verb === 'type') {
      if (words.length > 1) {
        const { x, y } = await find(words.slice(0, -1));
        await mouse.click(x, y), await keyboard.press('ControlOrMeta+a');
        if (!last.text) await keyboard.press('Delete');
      }
      await keyboard.type(last.text);
    } else if (verb === 'press') await press(last.text ?? last);
    else if (verb === 'shortcut') await keyboard.press('Control+' + (last.text ?? last));
    else if (verb === 'drag') {
      const { x, y } = await find(words.slice(0, -1)), [dx, dy = 0] = last.split(',').map(Number);
      await mouse.move(x, y), await mouse.down(), await mouse.move(x + dx / 2, y + dy / 2, { steps: 4 }), await mouse.move(x + dx, y + dy, { steps: 4 }), await mouse.up();
    } else if (verb === 'scroll') {
      const { x, y } = await find(words.slice(0, -1)), by = last.split(',').map(Number), [dx, dy] = by.length > 1 ? by : [0, by[0]];
      await mouse.move(x, y), await mouse.wheel(dx, dy), await page.waitForTimeout(200);
    } else if (verb === 'wait') await page.waitForTimeout(parseFloat(last) * (last.endsWith('ms') ? 1 : 1000));
    else if (verb === 'resize') {
      const [width, height] = last.split('x').map(Number);
      await page.setViewportSize({ width, height });
    } else throw new Error(`"${verb}" isn't an action`);
  };
  const look = async () => {
    await rest();
    const all = [];
    let before;
    for (const { id, role, name, value, states } of await items()) {
      const about = await attributes(id), box = await boxOf(id), text = role === 'text' ? await textOf(id) : 0;
      if (about.current && about.current !== 'false') states.selected = 'true';
      if (text && text === before) {
        // Parts of one text, such as the colors of a program.
        const last = all.at(-1), [x, y, width, height] = last[4], left = Math.min(x, box[0]), top = Math.min(y, box[1]);
        last[1] += name;
        last[4] = [left, top, Math.max(x + width, box[0] + box[2]) - left, Math.max(y + height, box[1] + box[3]) - top];
      } else all.push([role, name, about.text || value, states, box]);
      before = text;
    }
    return all;
  };
  return { page, problems, act, look, close: () => page.close() };
};

/** `{ steps, problems }`: what is shown at the start and after each action. */
export const shows = async (browser, folder, size, actions = '') => {
  const { address, close } = await serve(folder), all = await session(browser, address, size.split('x').map(Number)), steps = [await all.look()];
  try {
    for (const action of read(actions)) await all.act(action), steps.push(await all.look());
  } catch (error) { all.problems.push(String(error)) }
  if (process.env.PICTURE) await all.page.screenshot({ path: process.env.PICTURE });
  await all.close(), close();
  return { steps, problems: all.problems };
};

if (process.argv[1] && import.meta.filename.endsWith(process.argv[1].split('/').at(-1))) {
  const [folder, size, actions] = process.argv.slice(2), browser = await chromium.launch();
  const { steps, problems } = await shows(browser, folder, size, actions);
  for (const step of steps) console.log(JSON.stringify(step));
  for (const problem of problems) console.error(problem);
  await browser.close();
  process.exitCode = problems.length ? 1 : 0;
}
