// Asks the functions for browsers what tests/web.rs asks those of the crate.
import { readFileSync } from 'node:fs';
import * as w from '../web/locale.js';

const [keys, ...tables] = readFileSync(0, 'utf8').split('\0');
const day = text => { const [year, month, day] = text.split('-').map(Number); return { year, month, day } };
const time = text => { const [hour, minute, second] = text.split(':').map(Number); return { hour, minute, second } };
const width = name => ['long', 'short', 'narrow'].indexOf(name);
const NOW = day('2026-12-24');
const kinds = {
  number: w.number, percent: w.percent, money: w.money, compact: w.compact, compact_form: w.formCompact,
  form: w.form, place: w.formOfPlace,
  read: (l, ...text) => w.readNumber(l, text.join(' ')) ?? '',
  date: (l, style) => w.date(l, NOW, +style),
  date2: (l, style) => w.date(l, day('2027-5-3'), +style),
  day: (l, style) => w.dates(l, NOW, day('2026-12-26'), +style),
  month: (l, style) => w.dates(l, day('2026-9-3'), day('2026-11-14'), +style),
  year: (l, style) => w.dates(l, NOW, day('2027-1-6'), +style),
  moment: (l, style) => w.moment(l, NOW, time('18:5:0'), +style),
  time: (l, t) => w.time(l, time(t)),
  seconds: (l, t) => w.time(l, time(t), true),
  times: (l, a, b) => w.times(l, time(a), time(b)),
  weekday: (l, i, n) => w.weekday(l, +i, width(n)),
  name: (l, i, n) => w.month(l, +i, width(n)),
  now: (l, n) => w.ago(l, 0, NOW, NOW, width(n)),
  ago: (l, amount, unit, n) => w.agoIn(l, +amount, ['minute', 'hour', 'day', 'week', 'month', 'year'].indexOf(unit), width(n)),
  since: (l, then, n) => {
    then = day(then);
    return w.ago(l, (w.days(then) - w.days(NOW)) * 86400, then, NOW, width(n)) + ' / ' + w.daysAgo(l, NOW, then, width(n));
  },
  length: (l, length, units, n) => w.duration(l, +length, +units, width(n)),
  unit: (l, number, name, n) => w.unit(l, number, name, width(n)),
  list: (l, n, kind) => w.listedText(l, ['A', 'B', 'C', 'D'].slice(0, n), kind !== 'conjunction'),
  week: l => [w.firstWeekday(l), ...w.weekend(l)].join(' '),
  hours: l => w.has24Hours(l) ? 'h23' : 'h12',
  right: l => String(w.isRightToLeft(l)),
};
const out = [];
for (const text of tables) {
  const at = text.indexOf('\n'), l = w.locale(text.slice(at + 1), text.slice(0, at));
  for (const key of keys.split('\t')) {
    const [kind, ...rest] = key.split(' ');
    out.push(kinds[kind](l, ...rest));
  }
}
process.stdout.write(out.join('\n') + '\n');
