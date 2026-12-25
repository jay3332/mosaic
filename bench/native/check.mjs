// Whether a program does what it should: it is used like a person would, and what its window shows is read.
import { copyFileSync } from 'node:fs';
import { build } from '../web/shared/data.js';
import { likeness, readLine, readNumber, readText } from './screen.mjs';

export const rows = build(10000, (id, label) => ({ id, label }));
export const matching = text => rows.filter(row => row.label.includes(text));
/** The part of the window with the list, its first row, and the height of a row. */
export const list = { y: 96, height: 504, row: 32 };
const typed = 'red chair';

class User {
  constructor(program, path, best) {
    this.program = program;
    this.path = path;
    this.best = best;
  }

  /** Keeps the last picture for people to look at. */
  keep() {
    copyFileSync(this.path, this.best);
  }

  fail(text) {
    throw new Error(`${this.program.name}: ${text}. Its window showed:\n${this.lines?.map(line => `  ${Math.round(line.y)}: ${line.text}`).join('\n')}`);
  }

  async look() {
    await this.program.send({ do: 'picture', path: this.path });
    return this.lines = readText(this.path);
  }

  async click(x, y) {
    await this.program.send({ do: 'click', x: Math.round(x), y: Math.round(y) });
    // Buttons that change their color slowly must be done with it before the next picture.
    await this.program.send({ do: 'wait', wait: 300 });
  }

  /** Clicks on a word, in the line that `where` accepts. */
  async clickWord(word, where = () => true) {
    const found = this.lines.filter(where).flatMap(line => line.words).find(one => likeness(one.text.replace(/\W/g, ''), word) >= 0.75);
    if (!found) this.fail(`there is no "${word}"`);
    await this.click(found.x, found.y);
  }

  async type(text) {
    await this.program.send({ do: 'type', text });
  }

  async press(key, times = 1) {
    for (let i = 0; i < times; i++) await this.program.send({ do: 'key', name: key });
  }
}

async function counter(user) {
  await user.look();
  const buttons = user.lines.find(line => /More/.test(line.text)) ?? user.fail('there is no button "More"');
  const more = { ...buttons.words.find(word => /More/.test(word.text)) }, less = { ...(buttons.words.find(word => /Less/.test(word.text)) ?? user.fail('there is no button "Less"')) };
  const expect = async (count, after) => {
    await user.look();
    const shown = readNumber(user.path, more.y - 90, more.y - 25);
    if (shown !== count) user.fail(`it showed ${shown} instead of ${count} ${after}`);
  };
  const clicks = async (at, times) => {
    for (let i = 0; i < times; i++) await user.click(at.x, at.y);
  };
  await expect(0, 'at the start');
  await clicks(less, 1);
  await expect(0, 'after "Less", which is disabled then');
  await clicks(more, 3);
  await expect(3, 'after "More" three times');
  user.keep();
  await clicks(less, 1);
  await expect(2, 'after "Less"');
  await clicks(less, 3);
  await expect(0, 'after "Less" three times more');
}

async function todo(user) {
  const buttons = line => /Edit|Delete/.test(line.text);
  const isItem = text => line => buttons(line) && likeness(line.text.replace(/\W*\w?\W*(Edit|Delete).*$/, '').replace(/^\W*(\w{1,2}\W+)?(?=\w{3})/, ''), text) >= 0.6;
  const expect = async (items, open, done, after) => {
    await user.look();
    const found = user.lines.filter(buttons), left = user.lines.map(line => /(\w+) left/.exec(line.text)?.[1]).find(Boolean);
    if (found.length !== items.length || !items.every((text, i) => isItem(text)(found[i]))) user.fail(`the items were not ${JSON.stringify(items)} ${after}`);
    if (Number(left?.replace(/[oO]/, '0')) !== open) user.fail(`it said "${left} left" instead of ${open} ${after}`);
    if (user.lines.some(line => /Nothing here/.test(line.text)) !== !items.length) user.fail(`"Nothing here" was ${items.length ? '' : 'not '}there ${after}`);
    if (user.lines.some(line => /Clear done/.test(line.text)) !== done > 0) user.fail(`"Clear done" was ${done ? 'not ' : ''}there ${after}`);
  };
  await expect([], 0, 0, 'at the start');
  const field = { ...(user.lines.find(line => /needs doing/.test(line.text))?.words[1] ?? user.fail('there is no "What needs doing?"')) };

  await user.click(field.x, field.y);
  await user.type('buy milk');
  await user.press('Return');
  await expect(['buy milk'], 1, 0, 'after adding the first with Enter');
  await user.type('   ');
  await user.press('Return');
  await expect(['buy milk'], 1, 0, 'after Enter with nothing but spaces');
  await user.press('BackSpace', 3);
  await user.type(' call mum ');
  await user.look();
  await user.clickWord('Add', line => Math.abs(line.y - field.y) < 12);
  await expect(['buy milk', 'call mum'], 2, 0, 'after adding the second with "Add"');
  await user.click(field.x, field.y);
  await user.type('water plants');
  await user.press('Return');
  await expect(['buy milk', 'call mum', 'water plants'], 3, 0, 'after adding the third');

  // A click on the text is the same as one on the box next to it.
  const second = user.lines.find(isItem('call mum'));
  await user.click(second.words.find(word => /\w{3}/.test(word.text)).x, second.y);
  await expect(['buy milk', 'call mum', 'water plants'], 2, 1, 'after a click on the second');
  user.keep();
  const filters = line => line.y > field.y + 15 && !buttons(line) && !/Clear/.test(line.text);
  await user.clickWord('Open', filters);
  await expect(['buy milk', 'water plants'], 2, 1, 'with the filter "Open"');
  await user.clickWord('Done', filters);
  await expect(['call mum'], 2, 1, 'with the filter "Done"');
  await user.clickWord('All', filters);
  await expect(['buy milk', 'call mum', 'water plants'], 2, 1, 'with the filter "All"');

  await user.clickWord('Edit', isItem('buy milk'));
  await user.press('End');
  await user.type(' now');
  await user.press('Return');
  await expect(['buy milk now', 'call mum', 'water plants'], 2, 1, 'after changing the first');
  await user.clickWord('Edit', isItem('buy milk now'));
  await user.press('End');
  await user.type(' xxxx');
  await user.press('Escape');
  await expect(['buy milk now', 'call mum', 'water plants'], 2, 1, 'after Escape while editing');
  await user.clickWord('Edit', isItem('water plants'));
  await user.press('End');
  await user.type(' xxxx');
  await user.click(field.x, field.y);
  await expect(['buy milk now', 'call mum', 'water plants'], 2, 1, 'after leaving the field while editing');
  await user.clickWord('Edit', isItem('buy milk now'));
  await user.press('End');
  await user.press('BackSpace', 12);
  await user.press('Return');
  await expect(['call mum', 'water plants'], 1, 1, 'after Enter in an empty field');

  await user.clickWord('Delete', isItem('water plants'));
  await expect(['call mum'], 0, 1, 'after "Delete"');
  await user.clickWord('Clear');
  await expect([], 0, 0, 'after "Clear done"');
}

/** How far the list is scrolled, from the rows that can be read. */
export function scrolled(lines, fail) {
  // Rows that are cut off can't be read.
  const whole = lines.filter(line => line.y > list.y + 12 && line.y < list.y + list.height - 12), offsets = [];
  for (const { text, y } of whole) {
    const [, id, label] = /^(\d+) (.+)$/.exec(text) ?? [], row = rows[id - 1];
    if (row && likeness(label, row.label) > 0.75) offsets.push((id - 0.5) * list.row - (y - list.y));
  }
  if (!offsets.length) fail('no row could be read');
  const offset = offsets.sort((a, b) => a - b)[offsets.length >> 1];
  const right = whole.filter(({ text, y }) => {
    const row = rows[Math.round((offset + y - list.y) / list.row - 0.5)];
    return row && likeness(text.replace(/^\d+ /, ''), row.label) > 0.75;
  });
  if (right.length < whole.length - 2 || right.length < 12) fail(`only ${right.length} of ${whole.length} rows were right`);
  return Math.round(offset);
}

async function rowsProgram(user) {
  const expect = async (text, after) => {
    await user.look();
    const wanted = matching(text), line = user.lines.find(line => line.y < list.y && /\bof \w/.test(line.text)), numbers = /(\w+) of (\w+)/;
    // A single digit in front may be missing until the line is read by itself.
    const found = line && (numbers.exec(line.text) ?? numbers.exec(readLine(user.path, line.y)));
    // Tesseract takes some digits for letters that look like them.
    const count = found ? found.slice(1).map(word => word.replace(/[AOlISB]/g, letter => ({ A: 4, O: 0, l: 1, I: 1, S: 5, B: 8 })[letter])).join(' of ') : 'nothing';
    if (count !== `${wanted.length} of ${rows.length}`) user.fail(`it said "${count}" instead of "${wanted.length} of ${rows.length}" ${after}`);
    for (let i = 0; i < 15; i++) {
      const line = user.lines.find(line => Math.abs(line.y - (list.y + (i + 0.5) * list.row)) < 8)?.text ?? '';
      const right = i < wanted.length ? `${wanted[i].id} ${wanted[i].label}` : '';
      if (likeness(line, right) < 0.8) user.fail(`row ${i + 1} was "${line}" instead of "${right}" ${after}`);
    }
  };
  await expect('', 'at the start');
  await user.program.send({ do: 'look', x: 0, y: list.y, width: 800, height: list.height });
  await user.program.send({ do: 'move', x: 300, y: list.y + list.height / 2 });
  const { moved } = await user.program.send({ do: 'wheel', notches: 1 });
  await user.look();
  const offset = scrolled(user.lines, text => user.fail(`${text} after scrolling`));
  if (Math.abs(offset - moved) > 4) user.fail(`the picture moved by ${moved} and the rows by ${offset}`);
  user.keep();
  await user.program.send({ do: 'wheel', notches: -3 });
  await expect('', 'after going back to the start');

  await user.click(300, 33);
  for (let i = 1; i <= typed.length; i++) {
    await user.press(typed[i - 1] === ' ' ? 'space' : typed[i - 1]);
    if (i % 4 === 1) await expect(typed.slice(0, i), `with the filter "${typed.slice(0, i)}"`);
  }
  await user.press('BackSpace', typed.length - 1);
  await expect(typed[0], `after going back to "${typed[0]}"`);

  await user.program.send({ do: 'move', x: 300, y: list.y + list.height / 2 });
  await user.program.send({ do: 'wheel', notches: 40 });
  await user.click(300, 33);
  await user.press('BackSpace');
  await expect('', 'after emptying the field in a list that was scrolled, which should go back to its start');
  await user.type('BLUE');
  await expect('blue', 'with the filter "BLUE" in capitals');
  await user.type('zz');
  await expect('bluezz', 'with a filter that nothing matches');
}

const steps = { counter, todo, rows: rowsProgram };

/**
 * Uses a program that has just been started, and throws an error if something isn't right. The last picture is then
 * in `path`, and one of the program while it is used in `best`.
 */
export const check = (name, program, path, best) => steps[name](new User(program, path, best));
