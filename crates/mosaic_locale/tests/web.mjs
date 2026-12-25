// Asks the functions for browsers what tests/web.rs asks those of the crate.
import { readFileSync } from 'node:fs';
import * as w from '../../mosaic_js/runtime/src/locale.js';

const [what, ...input] = readFileSync(0, 'utf8').split('\0');
const day = text => text.split('-').map(Number), time = text => text.split(':').map(Number);
const width = name => ['long', 'short', 'narrow'].indexOf(name);
const NOW = [2026, 12, 24], DAY = 86400, UNITS = ['minute', 'hour', 'day', 'week', 'month', 'year'];
const kinds = {
  number: w.numberText, percent: w.percentText, money: w.moneyText, compact: w.compactText, compact_form: w.formCompact,
  form: w.form, place: w.formOfPlace,
  read: (...text) => w.typedNumber(text.slice(0, -1).join(' '), text.at(-1)) ?? '',
  date: (style, l) => w.dateText(...NOW, +style, l),
  date2: (style, l) => w.dateText(2027, 5, 3, +style, l),
  day: (style, l) => w.datesText(...NOW, 2026, 12, 26, +style, l),
  month: (style, l) => w.datesText(2026, 9, 3, 2026, 11, 14, +style, l),
  year: (style, l) => w.datesText(...NOW, 2027, 1, 6, +style, l),
  moment: (style, l) => w.momentText(...NOW, 18, 5, +style, l),
  time: (t, l) => w.timeText(...time(t), false, l),
  seconds: (t, l) => w.timeText(...time(t), true, l),
  times: (a, b, l) => w.timesText(...time(a).slice(0, 2), ...time(b).slice(0, 2), l),
  weekday: (i, n, l) => w.weekdayText(+i, width(n), l),
  name: (i, n, l) => w.monthText(+i, width(n), l),
  now: (n, l) => w.agoText(0, ...NOW, ...NOW, width(n), l),
  ago: (amount, unit, n, l) => w.agoIn(l, +amount, UNITS.indexOf(unit), width(n)),
  since: (then, n, l) => {
    then = day(then);
    const seconds = Date.UTC(then[0], then[1] - 1, then[2]) / 1000 - Date.UTC(2026, 11, 24) / 1000;
    return w.agoText(seconds, ...then, ...NOW, width(n), l) + ' / ' + w.daysAgoText(...NOW, ...then, width(n), l);
  },
  length: (length, units, n, l) => w.durationText(+length, +units, width(n), l),
  unit: (number, name, n, l) => w.unitText(number, name, width(n), l),
  list: (n, kind, l) => w.listText(['A', 'B', 'C', 'D'].slice(0, n), kind !== 'conjunction', l),
  week: l => {
    const free = day => w.isWeekend((day + 7) % 7, l), days = [0, 1, 2, 3, 4, 5, 6];
    return [w.firstWeekday(l), days.find(day => free(day) && !free(day - 1)), days.find(day => free(day) && !free(day + 1))].join(' ');
  },
  hours: l => w.has24Hours(l) ? 'h23' : 'h12',
  right: l => String(w.isRightToLeft(l)),
};
const out = [];
/** The languages of a program, from the texts that tests/web.rs makes of them. */
const speech = ([rules, ...tables]) => w.speech(rules, tables.map(text => [text.slice(0, text.indexOf('\n')), text.slice(text.indexOf('\n') + 1)]));
if (what === 'texts') {
  const [keys, ...languages] = input;
  for (const text of languages) {
    const [tag, ...parts] = text.split('\x01'), l = w.localeOf(speech(parts), tag);
    for (const key of keys.split('\t')) {
      const [kind, ...rest] = key.split(' ');
      out.push(kinds[kind](...rest, l));
    }
  }
} else {
  // Programs, each with calls: a function, its arguments as JSON, and the tag at the end, or the tags that somebody wants.
  for (const text of input) {
    const [calls, ...parts] = text.split('\x01'), s = speech(parts);
    for (const call of calls.split('\t')) {
      const [name, tag, ...args] = JSON.parse(call), ofLanguages = ['localeTag', 'localeName', 'moneyDigits'].includes(name);
      out.push(String(name === 'decimal' ? w.decimal(...args) : ofLanguages ? w[name](tag, s) : w[name](...args, w.localeOf(s, tag))));
    }
  }
}
process.stdout.write(out.join('\n') + '\n');
