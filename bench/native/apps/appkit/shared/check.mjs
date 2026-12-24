// Does the steps of `bench/web/programs.mjs` in the native programs, with events of the mouse and the keyboard, and
// compares what they say after each one with what they should. `node check.mjs [--pictures folder] [kit or program ...]`
import { mkdir } from 'node:fs/promises';
import { isDeepStrictEqual } from 'node:util';
import { steps as webSteps } from '../../../../web/programs.mjs';
import { build, kits, programs, start } from './programs.mjs';

const args = process.argv.slice(2);
const at = args.indexOf('--pictures'), folder = at < 0 ? undefined : args.splice(at, 2)[1];
if (folder) await mkdir(folder, { recursive: true });
const pick = all => { const some = all.filter(name => args.includes(name)); return some.length ? some : all; };

// What the programs should do, in as few words as possible.

function counter() {
  let count = 0;
  return {
    do: { less: () => { if (count) count--; }, more: () => count++ },
    says: () => ({ count: String(count), less: count > 0 }),
  };
}

function rows(makeRows) {
  const all = makeRows(10_000, (id, label) => [String(id), label]);
  let filter = '';
  const shown = () => all.filter(([, label]) => label.includes(filter.toLowerCase()));
  return {
    shown,
    do: { filter: text => { filter = text; } },
    says: (first, count) => ({ filter, summary: `${shown().length} of ${all.length}`, rows: shown().slice(first, first + count) }),
  };
}

function todo() {
  let items = [], filter = 'all', draft = '', editing, editor;
  const filters = { all: () => true, open: item => !item.done, done: item => item.done };
  const shown = () => items.filter(filters[filter]);
  const remove = gone => { items = items.filter(item => item !== gone); };
  const add = () => { if (draft.trim()) { items.push({ text: draft.trim(), done: false }); draft = ''; } };
  const leave = action => (...values) => { editing = undefined; action(...values); };
  return {
    do: {
      add, draft: leave(text => { draft = text; }), all: () => { filter = 'all'; }, open: () => { filter = 'open'; }, done: () => { filter = 'done'; },
      clear: () => { items = items.filter(filters.open); }, toggle: index => { const item = shown()[index]; item.done = !item.done; },
      edit: index => { editing = shown()[index]; editor = editing.text; }, remove: index => remove(shown()[index]), editor: text => { editor = text; },
      Enter: () => {
        if (!editing) return add();
        const item = editing;
        editing = undefined;
        if (editor.trim()) item.text = editor.trim(); else remove(item);
      },
      Escape: () => { editing = undefined; },
    },
    says: () => ({
      draft, canAdd: !!draft.trim(), left: `${items.filter(filters.open).length} left`, empty: !shown().length, canClear: items.some(filters.done),
      filters: ['all', 'open', 'done'].filter(name => name === filter), items: shown().map(item => (item === editing ? { editor } : { text: item.text, done: item.done })),
    }),
  };
}

const models = { counter, rows, todo };

// What a program says, out of its elements for accessibility.

const text = element => element?.value || element?.label || element?.title || '';
const isOn = element => element.selected || element.value === '1';

const read = {
  counter: find => ({ count: text(find('count')[0]), less: find('less')[0].enabled }),
  rows: find => ({
    filter: find('filter')[0].value, summary: text(find('shown')[0]),
    rows: find('number').map((number, index) => [text(number), text(find('label')[index])]),
  }),
  todo: find => ({
    draft: find('draft')[0].value, canAdd: find('add')[0].enabled, left: text(find('left')[0]), empty: !!find('empty').length, canClear: !!find('clear').length,
    filters: ['all', 'open', 'done'].filter(name => isOn(find(name)[0])),
    items: find('toggle', 'editor').map(element => (element.id === 'editor' ? { editor: element.value } : { text: element.title || element.label, done: element.value === '1' })),
  }),
};

const steps = {
  counter: webSteps.counter,
  rows: [['type', 'red ch'], ['type in capitals', 'BLUE'], ['find nothing', 'nothing'], ['find one kind', 'fancy orange keyboard'], ['delete the filter', '']]
    .map(([name, text]) => [name, 'type', 'filter', undefined, text]),
  // In a window, a click on a text doesn't take the keyboard away from a field. A click into another field does.
  todo: webSteps.todo.map(([name, action, target, ...more]) => (target === 'left' ? [name, 'type', 'draft', undefined, ''] : [name, action, target, ...more])),
};
const keys = { Enter: { text: '\r', code: 36 }, Escape: { text: '\x1b', code: 53 }, Delete: { text: '\x7f', code: 51 } };

async function check(kit, program) {
  // A new copy each time, because it counts.
  const { build: makeRows } = await import(`../../../../web/shared/data.js?${kit}`);
  const model = models[program](makeRows), app = start(kit, program, 'steps', { seconds: 100 });
  let elements = [], failed = false;
  const send = async step => {
    app.send({ wait: 40, ...step });
    ({ elements } = await app.next());
    // Rows outside of the part that scrolls may be there already.
    elements = elements.filter(({ id, y, height }) => !['number', 'label'].includes(id) || (y + height > 0 && y < 504));
  };
  /** From top to bottom, which is where the window has them. */
  const find = (...ids) => elements.filter(element => ids.includes(element.id)).sort((a, b) => b.y - a.y);
  /** In the middle, but on the box of a check box: its text may end before its frame does. */
  const press = element => send({ do: 'click', x: element.x + (element.id === 'toggle' ? 10 : element.width / 2), y: element.y + element.height / 2 });

  /** Compares, and gives a slow machine some time before it counts as a mistake. */
  async function compare(name, first = 0) {
    let is, should;
    for (let tries = 0; tries < 10; tries++) {
      is = read[program](find);
      should = model.says(first, is.rows?.length);
      const enough = program !== 'rows' || is.rows.length >= Math.min(15, model.shown().length - first);
      if (enough && isDeepStrictEqual(is, should)) return;
      await send({ do: 'wait', wait: 50 * (tries + 1) });
    }
    throw new Error(`${name}: says\n  ${JSON.stringify(is)}\nand should say\n  ${JSON.stringify(should)}`);
  }

  try {
    await app.next();
    await send({ do: 'wait' });
    await compare('start');
    let number = 0;
    for (const [name, action, target, index, value] of steps[program]) {
      if (action === 'press') await send({ do: 'key', ...keys[value] });
      else {
        const element = find(target)[index ?? 0];
        if (!element) throw new Error(`${name}: there is no "${target}"`);
        if (action === 'click') await press(element);
        else {
          if (!element.focused) await press(element);
          await send({ do: 'all' });
          if (value) await send({ do: 'type', text: value });
          else await send({ do: 'key', ...keys.Delete });
        }
      }
      model.do[action === 'press' ? value : target](action === 'type' ? value : index);
      await compare(name);
      if (program === 'rows' && model.shown().length > 520) {
        // It stays there, because the next filter has to go back to the first row.
        await send({ do: 'scroll', y: 32 * 500 });
        await compare(`${name}, further down`, 500);
      }
      if (folder) await send({ do: 'picture', path: `${folder}/${program}-${String(++number).padStart(2, '0')}-${kit}.png` });
    }
  } catch (error) {
    failed = true;
    console.log(`${kit}/${program}: ${error.message}`);
  }
  await app.stop();
  if (!failed) console.log(`${kit}/${program}: ${steps[program].length} steps, all as they should be`);
  return failed;
}

if (!process.env.NO_BUILD) await build(pick(kits), pick(Object.keys(programs)));
let failures = 0;
for (const program of pick(Object.keys(programs))) for (const kit of pick(kits)) failures += await check(kit, program);
process.exit(failures ? 1 : 0);
