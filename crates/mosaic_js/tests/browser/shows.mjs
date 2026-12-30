// What a generated program shows, as assistive technology sees it.
// `node shows.mjs <folder> <width>x<height> [actions]`: opens a program, does what a person would do, and prints the accessibility tree of the browser at the start
// and after each action, one line of JSON each: `[role, name, value, states, [x, y, width, height]]` for each item. The actions are those of `mosaic_interp::tools`,
// such as `type "New item" "Buy milk"; press enter; click checkbox "Buy milk"`. Input is real: the mouse and keys of the browser. `MOSAIC_ENGINE` says which browser.
import { engine, launch } from './driver.mjs';
import { open, serve } from './run.mjs';

/** What Mosaic calls the roles of browsers that have another name there. `null` is for what isn't an item. */
const ROLES = {
  textbox: 'text_field', searchbox: 'search_field', radiogroup: 'radio_group', spinbutton: 'stepper', progressbar: 'progress', combobox: 'combo_box', listbox: 'list_box',
  listitem: 'list_item', treeitem: 'tree_item', row: 'table_row', columnheader: 'column_header', tablist: 'tab_list', tabpanel: 'tab_panel', menubar: 'menu_bar',
  menuitem: 'menu_item', menuitemcheckbox: 'menu_item', alertdialog: 'alert_dialog', contentinfo: 'footer', complementary: 'aside', gridcell: 'cell', splitter: 'separator',
  StaticText: 'text', img: 'image', SvgRoot: 'image', Canvas: 'image', ComboBoxGrouping: 'combo_box', paragraph: null, ListMarker: null, LineBreak: null, LabelText: null, RootWebArea: null,
  InlineTextBox: null, generic: null, none: null, Section: null, Iframe: null, presentation: null, '': null,
};
const KEYS = {
  enter: 'Enter', tab: 'Tab', space: 'Space', escape: 'Escape', backspace: 'Backspace', delete: 'Delete', up: 'ArrowUp', down: 'ArrowDown', left: 'ArrowLeft',
  right: 'ArrowRight', home: 'Home', end: 'End', page_up: 'PageUp', page_down: 'PageDown', shift: 'Shift', control: 'Control', alt: 'Alt', meta: 'Meta',
};
/** ARIA has no value for them, so it is their description. */
const DESCRIBED = ['image', 'group', 'column_header'];
const STATES = ['checked', 'selected', 'expanded', 'disabled', 'level', 'pressed', 'multiselectable'];

/** `click button "Save" 2` as `[verb, words]`, where texts in quotes are `{ text }`. */
const read = actions => (actions.match(/(?:"(?:\\.|[^"\\])*"|[^";\n])+/g) || []).map(line =>
  (line.match(/"(?:\\.|[^"\\])*"|[^\s"]+/g) || []).map(word => word[0] === '"' ? { text: JSON.parse(word) } : word)).filter(words => words.length);

/** The number of the `Text` that a node is in, or 0. */
const TEXT_OF = `function () {
  const text = (this.nodeType === 3 ? this.parentNode : this).closest('.tx');
  return text ? text.textId ||= window.texts = (window.texts || 0) + 1 : 0;
}`;
/** Where a node is. Letters are higher than some lines, and a `Text` may show only some of its lines. */
const BOX_OF = `node => {
  const box = of => { const { left, top, right, bottom } = of.getBoundingClientRect(); return [left, top, right, bottom] };
  let around = node;
  if (node.nodeType === 3) {
    around = document.createRange(), around.selectNodeContents(node);
    const text = node.parentNode.closest('.tx');
    if (text) {
      const [left, top, right, bottom] = box(around), [l, t, r, b] = box(text);
      if (left < r && l < right && top < b && t < bottom) around = { getBoundingClientRect: () => ({ left: Math.max(left, l), top: Math.max(top, t), right: Math.min(right, r), bottom: Math.min(bottom, b) }) };
    }
  }
  const [left, top, right, bottom] = box(around);
  return [left, top, right - left, bottom - top].map(v => Math.round(v * 10) / 10);
}`;
/** The tree of Chromium, which it gives as a whole. */
const treeOf = async page => {
  const cdp = await page.context().newCDPSession(page);
  await cdp.send('Accessibility.enable'), await cdp.send('DOM.enable');
  const ask = async (id, functionDeclaration) => {
    try {
      const { object: { objectId } } = await cdp.send('DOM.resolveNode', { backendNodeId: id });
      const { result } = await cdp.send('Runtime.callFunctionOn', { objectId, returnByValue: true, functionDeclaration });
      return result.value;
    } catch { return null }
  };
  const boxOf = id => ask(id, `function () { return (${BOX_OF})(this) }`);
  /** Chromium tells the first two to assistive technology, but not here. */
  const attributes = async id => await ask(id, `function () {
    return { isText: !!this.matches?.('.tx'), current: this.ariaCurrent, text: this.ariaValueText || this.dataset?.value, isSaid: !!(this.parentNode?.closest?.('.away')) };
  }`) || {};
  const textOf = id => ask(id, TEXT_OF);
  /** All items, in the order of the tree: `{ id, role, name, value, states }`. What is described only by its value has that as its description. */
  const items = async () => {
    const { nodes } = await cdp.send('Accessibility.getFullAXTree'), byId = new Map(nodes.map(n => [n.nodeId, n])), out = [];
    const visit = n => {
      if (!n) return;
      const kind = n.role?.value, role = kind in ROLES ? ROLES[kind] : kind;
      if (!n.ignored && role) {
        const all = Object.fromEntries((n.properties || []).map(p => [p.name, p.value.value]));
        if (DESCRIBED.includes(role)) all.valuetext = n.description?.value;
        out.push({ id: n.backendDOMNodeId, role, name: n.name?.value || '', value: String(all.valuetext || (n.value?.value ?? '')), states: Object.fromEntries(STATES.filter(s => s in all).map(s => [s, String(all[s])])) });
      }
      n.childIds?.forEach(id => visit(byId.get(id)));
    };
    visit(nodes[0]);
    return out;
  };
  return {
    items, boxOf, attributes, textOf,
    reach: id => cdp.send('DOM.scrollIntoViewIfNeeded', { backendNodeId: id }).catch(() => {}), focus: id => cdp.send('DOM.focus', { backendNodeId: id }),
  };
};
/** Items that have no name but the one that is written for them. What is in them is read by itself. */
const UNNAMED = ['list_item', 'table_row'];
/** The same from the others. They say which role and label an element has, and the rest is in its attributes. */
const treeByElements = page => {
  const items = async (tries = 5) => {
    const found = await page.evaluate(`() => {
      const out = [], all = window.seen = [], boxOf = ${BOX_OF};
      const visit = (n, isDisabled) => {
        if (n.nodeType === 3) {
          if ((n.data.trim() || n.data && n.parentNode.closest('.tx')) && getComputedStyle(n.parentNode).visibility === 'visible') all.push(n.parentNode), out.push([null, n.data, {}, boxOf(n)]);
        }
        if (n.nodeType !== 1 || n.ariaHidden === 'true' || n.inert || /^(SCRIPT|STYLE)$/.test(n.tagName) || getComputedStyle(n).display === 'none') return;
        const of = name => n.getAttribute('aria-' + name), states = {}, set = (name, value) => { if (value !== null && value !== undefined) states[name] = String(value) };
        isDisabled ||= n.matches(':disabled') || of('disabled') === 'true';
        set('checked', of('checked') ?? (/^(checkbox|radio)$/.test(n.type) ? n.checked : null)), set('selected', of('selected')), set('expanded', of('expanded'));
        set('pressed', of('pressed')), set('level', of('level') ?? /^H(\\d)$/.exec(n.tagName)?.[1]), set('disabled', isDisabled || null);
        if (of('current') && of('current') !== 'false') states.selected = 'true';
        // Nothing else can have a role.
        if (!/^(DIV|SPAN|P|I|BR)$/.test(n.tagName) || n.hasAttribute('role')) {
          const value = of('valuetext') ?? (n.dataset.value || of('valuenow')) ?? (/^(INPUT|TEXTAREA)$/.test(n.tagName) ? n.value : '');
          if (getComputedStyle(n).visibility === 'visible') all.push(n), out.push([n, value, states, boxOf(n), of('description') || '', of('label') || of('labelledby') ? '' : n.textContent]);
        }
        n.childNodes.forEach(c => visit(c, isDisabled));
      };
      visit(document.body, false);
      return out;
    }`);
    let said;
    try {
      said = await page.said(found.map(([element]) => element).filter(element => element));
    } catch (error) {
      // Something went away in between.
      if (!tries || !/stale element/.test(error)) throw error;
      return items(tries - 1);
    }
    return found.map(([element, value, states, box, about, content], id) => {
      if (!element) return { id, box, role: 'text', name: value, value: '', states };
      const [kind, label] = said.shift(), role = kind in ROLES ? ROLES[kind] : kind;
      // Engines don't agree on these. Safari gives a cell no name, and Firefox a row all that is in it.
      const name = UNNAMED.includes(role) && content ? '' : role === 'cell' && content ? label || content : label;
      return { id, box, role, name, value: DESCRIBED.includes(role) ? about : value, states };
    }).filter(({ role }) => role);
  };
  return {
    items, boxOf: id => page.evaluate(id => { const { x, y, width, height } = seen[id].getBoundingClientRect(); return [x, y, width, height] }, id), attributes: id => page.evaluate(`id => ({ isText: seen[id].matches(".tx"), isSaid: !!seen[id].closest(".away") })`, id),
    textOf: id => page.evaluate(`id => (${TEXT_OF}).call(seen[id])`, id),
    reach: id => page.evaluate(id => seen[id].scrollIntoView({ block: 'nearest', inline: 'nearest', behavior: 'instant' }), id), focus: id => page.evaluate(id => seen[id].focus(), id),
  };
};

const session = async (browser, address, [width, height]) => {
  const { page, problems } = await open(browser, address, { viewport: { width, height } });
  await page.goto(address + '/');
  const { items, boxOf, attributes, textOf, reach, focus } = engine === 'chromium' ? await treeOf(page) : treeByElements(page);
  /** Until nothing moves and no frame is needed. */
  const rest = async () => {
    await page.waitForTimeout(60);
    await page.evaluate(() => Promise.race([Promise.allSettled(document.getAnimations().map(a => a.finished)), new Promise(done => setTimeout(done, 1500))]).then(() => {}));
    await page.waitForTimeout(60);
  };
  // Scenes get their pictures, and things in them their places, when they come into sight.
  await page.evaluate(async () => {
    const all = [...document.querySelectorAll('.scene>canvas')], later = ms => new Promise(done => setTimeout(done, ms));
    for (const c of all) {
      c.scrollIntoView({ block: 'center', behavior: 'instant' });
      for (let i = 0; i < 200 && c.width === 300 && c.height === 150; i++) await later(50);
    }
    all[0] && document.querySelectorAll('*').forEach(el => { if (el.scrollTop) el.scrollTop = 0 });
  });
  const find = async words => {
    const nth = words.length > 1 && typeof words.at(-1) === 'string' && /^\d+$/.test(words.at(-1)) ? +words.at(-1) : 1;
    const role = words.find(word => typeof word === 'string' && !/^[\d#]/.test(word)), text = words.find(word => word.text !== undefined)?.text;
    const known = (await items()).filter(item => (!role || item.role === role) && (text === undefined || item.name === text));
    // A control is meant rather than a text with the same words.
    const found = role ? known : [...known.filter(item => item.role !== 'text' && item.role !== 'heading'), ...known];
    if (!found[nth - 1]) throw new Error(`nothing is ${JSON.stringify(words)}`);
    await reach(found[nth - 1].id);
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
    } else if (verb === 'focus') await focus((await find(words)).id);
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
  let isLater = false;
  const look = async () => {
    await rest();
    const all = [];
    let last = 0;
    for (const { id, box, role: kind, name, value, states } of await items()) {
      // The name of a `Text` stands for its words, which is what ARIA has only for pictures.
      const about = await attributes(id), role = kind === 'image' && about.isText ? 'text' : kind;
      // What appears in a page that was there already is said, which begins with a text that nobody sees. A page that opens says nothing by itself.
      if (about.isSaid && isLater) continue;
      const at = box || await boxOf(id), text = role === 'text' ? await textOf(id) : 0;
      if (about.current && about.current !== 'false') states.selected = 'true';
      // Each part of a `Text` that looks different is a text for a browser.
      if (text && text === last) {
        const [, before, , , [x, y, w, h]] = all.at(-1), left = Math.min(x, at[0]), top = Math.min(y, at[1]);
        all.at(-1)[1] = before + name, all.at(-1)[4] = [left, top, Math.max(x + w, at[0] + at[2]) - left, Math.max(y + h, at[1] + at[3]) - top];
      } else all.push([role, name, about.text || value, states, at]);
      last = text;
    }
    isLater = true;
    return all;
  };
  return { page, problems, act, look, close: () => page.close() };
};

/** The clock begins where the one of the interpreter does. */
const CLOCK = `{
  const Real = Date, start = Date.now();
  Date = class extends Real { constructor(...list) { list.length ? super(...list) : super(Date.now()) } static now() { return Real.now() - start } };
}`;
/** What isn't the fault of the page: a picture from the net where there is none, and advice of Chromium for a machine that has no graphics card. */
const OUTSIDE = /Failed to load resource: net::|willReadFrequently/;
/** `{ steps, problems }`: what is shown at the start and after each action. */
export const shows = async (browser, folder, size, actions = '') => {
  const { address, close } = await serve(folder, CLOCK), all = await session(browser, address, size.split('x').map(Number)), steps = [await all.look()];
  try {
    for (const action of read(actions)) await all.act(action), steps.push(await all.look());
  } catch (error) { all.problems.push(String(error)) }
  if (process.env.PICTURE) await all.page.screenshot({ path: process.env.PICTURE });
  await all.close(), close();
  return { steps, problems: all.problems.filter(problem => !OUTSIDE.test(problem)) };
};

if (process.argv[1] && import.meta.filename.endsWith(process.argv[1].split('/').at(-1))) {
  const [folder, size, actions] = process.argv.slice(2), browser = await launch();
  const { steps, problems } = await shows(browser, folder, size, actions);
  for (const step of steps) console.log(JSON.stringify(step));
  for (const problem of problems) console.error(problem);
  await browser.close();
  process.exitCode = problems.length ? 1 : 0;
}
