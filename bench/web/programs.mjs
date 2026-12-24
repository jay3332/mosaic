// The four programs: where to find things on their pages, the steps that must give the same page in every variant, and
// the operations that are timed.

/** How a page is found its way around in. A variant can override these in `bench.json` next to its `index.html`. */
const selectors = {
  hello: { text: 'body' },
  counter: { count: '#count', less: '#less', more: '#more' },
  rows: {
    run: '#run', runlots: '#runlots', add: '#add', update: '#update', clear: '#clear', swaprows: '#swaprows',
    row: '#tbody > *', id: ':scope > :nth-child(1)', label: ':scope > :nth-child(2) > a', remove: ':scope > :nth-child(3) > a',
    selected: '.danger, [aria-selected=true]',
  },
  todo: {
    draft: '#new', add: '#add', all: '#show-all', open: '#show-open', done: '#show-done', left: '#left', empty: '#empty', clear: '#clear-done',
    item: '#list > *', toggle: '.toggle', text: '.text', edit: '.edit', remove: '.delete', editor: '.editor',
  },
};

/**
 * Steps of the comparison, done with real mouse and keyboard input:
 * [name, what to do: 'click' | 'type' | 'press', selector, index of the row or item, text or key].
 */
const click = (name, target, index) => [name, 'click', target, index];
const press = (name, key) => [name, 'press', undefined, undefined, key];
const type = (name, target, text) => [name, 'type', target, undefined, text];

const steps = {
  hello: [],
  counter: [click('more', 'more'), click('more again', 'more'), click('less', 'less'), click('less to zero', 'less'), click('less when disabled', 'less')],
  rows: [
    click('swap without rows', 'swaprows'), click('create 1,000', 'run'), click('select row 2', 'label', 1), click('update every 10th', 'update'),
    click('swap rows', 'swaprows'), click('select row 5', 'label', 4), click('remove row 4', 'remove', 3), click('remove the selected row', 'remove', 3),
    click('append 1,000', 'add'), click('swap again', 'swaprows'), click('update again', 'update'), click('select row 3', 'label', 2),
    click('replace all', 'run'), click('clear', 'clear'), click('append to nothing', 'add'), click('create 10,000', 'runlots'),
    click('update 10,000', 'update'), click('back to 1,000', 'run'), click('clear at the end', 'clear'),
  ],
  todo: [
    type('type', 'draft', 'Buy milk'), press('add with Enter', 'Enter'), type('type another', 'draft', '  Call Ana '), click('add with the button', 'add'),
    type('type only spaces', 'draft', '   '), press('add nothing', 'Enter'), type('type a third', 'draft', 'Water plants'), press('add the third', 'Enter'),
    click('toggle 1', 'toggle', 0), click('show open', 'open'), click('toggle while filtered', 'toggle', 1), click('show done', 'done'),
    click('show all', 'all'), click('open again', 'toggle', 2), click('edit 2', 'edit', 1), type('type in the editor', 'editor', 'Call Ana and Bo'),
    press('save', 'Enter'), click('edit 1', 'edit', 0), type('type a change', 'editor', 'Nothing'), press('cancel', 'Escape'),
    click('edit 3', 'edit', 2), type('type to abandon', 'editor', 'Nobody'), click('leave the editor', 'left'), click('edit 2 again', 'edit', 1),
    type('empty it', 'editor', ' '), press('save nothing', 'Enter'), click('delete the last', 'remove', 1), click('clear done', 'clear'),
  ],
};

/**
 * Timed operations in the order they are run in. Those with `prepare` bring the page to the right state first.
 * `once` ones are done once per page, because they take long.
 */
const operations = {
  hello: [],
  counter: [{ name: 'click100', title: '100 clicks' }],
  rows: [
    { name: 'create1k', title: 'create 1,000 rows', click: 'run', rows: 1000 },
    { name: 'replace1k', title: 'replace all 1,000 rows', click: 'run', rows: 1000 },
    { name: 'update10th', title: 'update every 10th of 1,000', click: 'update', rows: 1000 },
    { name: 'select', title: 'select a row', click: 'label', index: 1, rows: 1000 },
    { name: 'swap', title: 'swap rows 2 and 999', click: 'swaprows', rows: 1000 },
    { name: 'remove', title: 'remove a row', click: 'remove', index: 3, rows: 999 },
    { name: 'append1k', title: 'append 1,000 to 1,000', prepare: ['run'], click: 'add', rows: 2000 },
    { name: 'clear1k', title: 'clear 1,000 rows', prepare: ['run'], click: 'clear', rows: 0 },
    { name: 'create10k', title: 'create 10,000 rows', once: true, click: 'runlots', rows: 10000 },
    { name: 'afterwards', untimed: true, once: true, click: 'clear', rows: 0 },
  ],
  todo: [
    { name: 'add100', title: 'add 100 items' },
    { name: 'toggle100', title: 'toggle 100 items' },
    { name: 'filter30', title: 'change the filter 30 times' },
    { name: 'edit100', title: 'edit 100 items' },
    { name: 'delete100', title: 'delete 100 items' },
  ],
};

/** Runs in the page. Puts there what the harness calls. */
function install([program, selectors]) {
  const all = name => document.querySelectorAll(selectors[name]);
  const find = (name, index) => {
    if (index === undefined) return document.querySelector(selectors[name]);
    const root = document.querySelectorAll(selectors[program === 'rows' ? 'row' : 'item'])[index];
    return root?.querySelector(selectors[name]);
  };
  const text = element => element?.textContent.trim();
  const isOn = element => element.checked ?? ['aria-pressed', 'aria-checked', 'aria-selected'].some(name => element.getAttribute(name) === 'true');
  const isDisabled = element => element.disabled ?? element.getAttribute('aria-disabled') === 'true';

  /** What the page says, whatever it is made of. */
  const contents = {
    hello: () => text(find('text')),
    counter: () => ({ count: text(find('count')), less: isDisabled(find('less')) }),
    rows: () => Array.from(all('row'), row => [text(row.querySelector(selectors.id)), text(row.querySelector(selectors.label)), row.matches(selectors.selected)]),
    todo: () => ({
      draft: find('draft').value, canAdd: !isDisabled(find('add')), left: text(find('left')), empty: !!find('empty'), canClear: !!find('clear'),
      shown: ['all', 'open', 'done'].filter(name => isOn(find(name))),
      items: Array.from(all('item'), item => {
        const editor = item.querySelector(selectors.editor);
        return editor ? { editing: editor.value, focused: editor === document.activeElement }
          : { text: text(item.querySelector(selectors.text)), done: isOn(item.querySelector(selectors.toggle)) };
      }),
    }),
  };

  /** The page as HTML, without what tools leave behind: comments, empty texts, white space between elements, scope classes. */
  function normal(node, depth) {
    let html = '', run = '';
    const parts = [];
    const endRun = () => { if (run) parts.push([false, run]); run = ''; };
    for (const child of node.childNodes) {
      if (child.nodeType === 3) run += child.data;
      else if (child.nodeType === 1 && child.localName !== 'script') {
        endRun();
        const attributes = [];
        for (let { name, value } of child.attributes) {
          if (/^(data-(v-|s-|hk|svelte)|_hk)/.test(name)) continue;
          if (child.localName === 'input' && (name === 'value' || name === 'checked')) continue;
          if (name === 'class') value = value.split(/\s+/).filter(part => part && !/^(svelte|s)-[\w-]+$/.test(part)).join(' ');
          if ((name === 'class' || name === 'style') && !value) continue;
          if (name === 'disabled') value = '';
          attributes.push(value ? `${name}="${value}"` : name);
        }
        if (child.localName === 'input') attributes.push(child.type === 'checkbox' ? `:checked=${child.checked}` : `:value="${child.value}"`);
        if (child === document.activeElement) attributes.push(':focused');
        parts.push([true, `<${[child.localName, ...attributes.sort()].join(' ')}>${normal(child, depth + 1)}</${child.localName}>`]);
      }
    }
    endRun();
    const mixed = parts.some(([isElement]) => isElement);
    for (const [isElement, part] of parts) if (isElement || !mixed || part.trim()) html += isElement ? '\n' + '  '.repeat(depth) + part : part.replace(/\s+/g, ' ');
    return html;
  }

  /** Lets work that was put off until after the current event happen, as it would between two real ones. */
  const settle = async () => { for (let i = 0; i < 8; i++) await null; };
  const setValue = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set;
  const enter = (input, value) => {
    setValue.call(input, value);
    input.dispatchEvent(new InputEvent('input', { bubbles: true, data: value }));
  };
  /** Checks every step while warming up. Timed runs don't pay for that. */
  let checking = true;
  const expect = (what, read, wanted) => {
    if (!checking) return;
    const is = read();
    if (is !== wanted) throw new Error(`${what} is ${is}, not ${wanted}`);
  };

  const actions = {
    async click100() {
      const more = find('more'), before = Number(text(find('count')));
      for (let i = 1; i <= 100; i++) {
        more.click();
        await settle();
        expect('The count', () => text(find('count')), String(before + i));
      }
    },
    async add100() {
      for (let i = 1; i <= 100; i++) {
        enter(find('draft'), `Item ${i}`);
        await settle();
        find('add').click();
        await settle();
        expect('The number of items', () => all('item').length, i);
      }
    },
    async toggle100() {
      for (let i = 0; i < 100; i++) {
        find('toggle', i).click();
        await settle();
        expect('The number left', () => text(find('left')), `${99 - i} left`);
      }
    },
    async filter30() {
      for (let i = 0; i < 10; i++) {
        for (const [name, count] of [['open', 0], ['done', 100], ['all', 100]]) {
          find(name).click();
          await settle();
          expect('The number shown', () => all('item').length, count);
        }
      }
    },
    async edit100() {
      for (let i = 0; i < 100; i++) {
        find('edit', i).click();
        await settle();
        const editor = find('editor');
        enter(editor, `Changed ${i}`);
        await settle();
        editor.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
        await settle();
        expect('The text', () => text(find('text', i)), `Changed ${i}`);
      }
    },
    async delete100() {
      for (let i = 99; i >= 0; i--) {
        find('remove', 0).click();
        await settle();
        expect('The number of items', () => all('item').length, i);
      }
    },
  };

  /** Does something at the start of a frame, and waits until that frame is painted. Marks tell the two moments. */
  const inFrame = (action, name) => new Promise((resolve, reject) => requestAnimationFrame(async () => {
    const { port1, port2 } = new MessageChannel();
    port1.onmessage = () => {
      if (name) performance.mark('bench end');
      port1.close();
      resolve();
    };
    port2.postMessage(0);
    if (name) performance.mark(`bench ${name}`);
    try { await action(); } catch (error) { reject(error); }
  }));

  let marks = [];
  window.bench = {
    snapshot: () => ({ exact: normal(document.querySelector('#main') ?? document.body, 0), content: JSON.stringify(contents[program]()) }),
    act(name, timed) {
      checking = !timed;
      return inFrame(actions[name], timed && name);
    },
    click(target, index, name) {
      const element = find(target, index);
      if (!element) throw new Error(`There is no "${target}" (${selectors[target]})`);
      return inFrame(() => element.click(), name);
    },
    count: () => all('row').length,
    find,
    /** Remembers rows, to find out later whether elements stayed with their data. */
    mark: () => { marks = [...all('row')]; },
    positions: indexes => indexes.map(index => [...all('row')].indexOf(marks[index])),
  };
}

export { install, operations, selectors, steps };
