// The functions of this crate for browsers, over the same tables: each gives the same text as its twin in `src`, which
// `tests/web.rs` compares for all languages. Every one stands alone, so that a program gets only those that it calls.
//
// Numbers come in as decimal text, dates as `{ year, month, day }`, times as `{ hour, minute, second }`, days of the week as 0
// for Monday to 6, and widths as 0 for long, 1 for short and 2 for narrow.
import { shared } from './shared.js';

/** Reads the table of a language for a tag such as `de-AT` or `en-US-u-fw-mon-hc-h23`. */
export const locale = (table, tag) => {
  const l = { tag, parts: {}, names: {}, hours: undefined }, [head, ...groups] = table.split(/^@/m);
  const cycle = extension(tag, 'hc'), region = regionOf(tag);
  for (const line of head.split('\n')) l.parts[line[0]] = line.slice(1).split('|');
  const change = region => {
    const [first, ...lines] = groups.find(group => /[^<\n]*/.exec(group)[0].split(' ').includes(region))?.split('\n') ?? [];
    if (first === undefined) return false;
    const above = first.split('<')[1];
    if (above) change(above);
    for (const line of lines) {
      const at = line.indexOf('='), part = line[0], field = line.slice(1, at), value = line.slice(at + 1);
      if (at < 1) continue;
      if (!field) l.parts[part] = value.split('|');
      else if (!/^\d+$/.test(field)) l.names[part + field] = value;
      else if (+field < l.parts[part]?.length) l.parts[part][field] = value;
    }
    return true;
  };
  // Somebody in a region that isn't there wants what is usual in the world, not what is usual in the United States.
  const known = !region || change(region);
  if (!known) change('001');
  if (cycle) l.hours = cycle === 'h23' || cycle === 'h24';
  else if (!known || extension(tag, 'rg')) l.hours = listed('twelve', home(tag)) === undefined;
  return l;
};

const regionOf = tag => /^\w+(?:-\w{4})?-([A-Z]{2}|\d{3})(?!\w)/.exec(tag)?.[1];
const extension = (tag, key) => /** `h23` for `hc` in `en-u-hc-h23` */ (tag.split('-u-')[1] ?? '').match(`(?:^|-)${key}-(\\w{3,})`)?.[1];
/** The region where somebody lives, also as `-u-rg-chzzzz`. */
const home = tag => extension(tag, 'rg')?.slice(0, 2).toUpperCase() ?? regionOf(tag);
/** The rest of the key in the line of the shared table whose list has the name: `5` for `first-` and `EG`. */
const listed = (key, name) => shared.split('\n').map(line => line.split(' '))
  .find(([start, ...names]) => start.startsWith(key) && names.includes(name))?.[0].slice(key.length);
const field = (l, part, index) => l.parts[part]?.[index] ?? '';
const named = (l, part, name) => l.names[part + name]
  ?? l.parts[part]?.find(field => field.startsWith(part === 'c' ? name : name + '='))?.slice(name.length + (part !== 'c'));

// Region

/** Whether hours go to 24. */
export const has24Hours = l => l.hours ?? field(l, 't', 0) !== 'h';
/** The day that weeks begin with. */
export const firstWeekday = l => {
  const set = ['mon', 'tue', 'wed', 'thu', 'fri', 'sat', 'sun'].indexOf(extension(l.tag, 'fw')), region = home(l.tag);
  return set >= 0 ? set : +(region ? listed('first-', region) ?? 0 : field(l, 'f', 0));
};
/** The first and the last day of the weekend. */
export const weekend = l => {
  const region = home(l.tag);
  return region ? (listed('weekend-', region) ?? '5-6').split('-').map(Number) : [+field(l, 'f', 1), +field(l, 'f', 2)];
};
/** Whether lines begin on the right. */
export const isRightToLeft = l => {
  const [language, script] = l.tag.split('-');
  return script?.length === 4 ? /Arab|Hebr|Thaa|Syrc|Nkoo|Adlm/.test(script) : /^(ar|arc|ckb|dv|fa|he|ks|ps|sd|ug|ur|yi)$/.test(language);
};

// Plural

const FORMS = ['zero', 'one', 'two', 'few', 'many', 'other'], LETTERS = 'zo2fm';
/** What rules ask about a number, by the letters that CLDR uses. 1.2 with the power 6 is 1200000. */
const operands = (number, power) => {
  let [whole, part = ''] = number.replace('-', '').split('.');
  whole = (whole + part.slice(0, power).padEnd(power, '0')).replace(/^0+/, ''), part = part.slice(power);
  const short = part.replace(/0+$/, ''), read = digits => +digits.slice(0, 15);
  // Of long numbers the last digits count, and that they are long.
  const i = +whole.slice(-15) + (whole.length > 15 ? 1e15 : 0);
  return { i, n: short ? NaN : i, v: part.length, w: short.length, f: read(part), t: read(short), e: power, c: power };
};
/** The form for a number by rules such as `o:i=1&v=0;f:n%10=2..4&n%100!=12..14`, where `&` is stronger than `/`, "or". */
const formBy = (rules, number, power = 0) => {
  if (!hasDigits(number)) return 'other';
  const all = operands(number, power);
  const holds = text => {
    const [, letter, modulo, not, list] = /(\w)%?(\d*)(!?)=(.*)/.exec(text), value = modulo ? all[letter] % modulo : all[letter];
    return !not === list.split(',').some(range => {
      const [low, high = low] = range.split('..');
      return value >= +low && value <= +high;
    });
  };
  const found = rules && rules.split(';').find(rule => rule.slice(2).split('/').some(all => all.split('&').every(holds)));
  return found ? FORMS[LETTERS.indexOf(found[0])] : 'other';
};
/** `one`, `few`, … for this many. The number is as it is shown. */
export const form = (l, number) => formBy(field(l, 'p', 0), number);
/** The form for a place in an order: 1st, 2nd. */
export const formOfPlace = (l, number) => formBy(field(l, 'o', 0), number);
/** The form for a number that is written with `compact`. */
export const formCompact = (l, number) => {
  const short = shortParts(l, number);
  return formBy(field(l, 'p', 0), short.number, short.power);
};
/** The one of the texts between `~` that goes with a number. */
const chooseForm = (l, texts, number, power) => {
  if (!texts.includes('~')) return texts;
  const rules = field(l, 'p', 0), wanted = formBy(rules, number, power);
  const forms = FORMS.filter((name, i) => i > 4 || rules.split(';').some(rule => rule[0] === LETTERS[i]));
  return texts.split('~')[forms.indexOf(wanted)] ?? '';
};

// Numbers

/** Decimal text rounded to so many digits after the point, or before it if negative. Halves go away from zero. */
const round = (number, digits) => {
  let [, sign, whole, part = ''] = /(-?)(\d*)\.?(\d*)/.exec(number);
  const all = whole + part, keep = whole.length + digits;
  let kept = keep < 0 ? '0' : '0' + all.slice(0, keep).padEnd(keep, '0');
  if (keep >= 0 && all[keep] >= '5') kept = kept.replace(/([0-8])(9*)$/, (_, last, nines) => +last + 1 + '0'.repeat(nines.length));
  kept = kept.padEnd(1 + whole.length + Math.max(digits, 0), '0');
  const text = kept.slice(0, whole.length + 1).replace(/^0+(?=\d)/, '') + (digits > 0 ? '.' + kept.slice(whole.length + 1) : '');
  return /[1-9]/.test(text) ? sign + text : text;
};
/** Times ten to the power. */
const shift = (number, power) => {
  if (!hasDigits(number)) return number;
  const [, sign, whole, part = ''] = /(-?)(\d*)\.?(\d*)/.exec(number), at = whole.length + power;
  const digits = '0'.repeat(Math.max(1 - at, 0)) + (whole + part).padEnd(at, '0'), point = Math.max(at, 1);
  return sign + digits.slice(0, point).replace(/^0+(?=\d)/, '') + (digits.length > point ? '.' + digits.slice(point) : '');
};
/** Without zeros at the end: `1.50` is `1.5`. */
export const shorten = number => number.includes('.') ? number.replace(/\.?0+$/, '') : number;
/** Not `Infinity` or `NaN`. */
const hasDigits = number => /^-?\d/.test(number);
const unsigned = number => number.replace(/^-/, '');

const ownDigits = (l, text) => {
  const zero = field(l, 'n', 4).codePointAt(0);
  return zero ? text.replace(/\d/g, digit => String.fromCodePoint(zero + +digit)) : text;
};
const moneyMark = (l, own, usual) => field(l, '$', own) || field(l, 'n', usual);
/** Digits with the marks and the digits of the language. */
const digitsOf = (l, number, money, compact) => {
  if (!hasDigits(number)) return number === 'Infinity' ? '∞' : number;
  const point = money ? moneyMark(l, 2, 0) : field(l, 'n', 0), group = money ? moneyMark(l, 3, 1) : field(l, 'n', 1);
  const second = (money && field(l, '$', 4) || field(l, 'n', 5)) === '2' ? 2 : 3;
  // Some languages write 1234 and 12 345.
  const least = compact ? 2 : +field(l, 'n', 6) || 1;
  let [whole, part] = number.split('.');
  if (whole.length >= 3 + least) whole = whole.replace(second === 2 ? /\B(?=(\d\d)*\d{3}$)/g : /\B(?=(\d{3})+$)/g, () => group);
  return ownDigits(l, part ? whole + point + part : whole);
};
/** Puts a number into a pattern such as `# %` or `¤ #;¤ -#`, whose second half is for negative ones. */
const fill = (l, pattern, negative, digits) => {
  const [positive, own] = pattern.split(';'), minus = field(l, 'n', 2);
  const put = text => text.replaceAll('%', () => field(l, 'n', 3)).replace('#', () => digits);
  return !negative ? put(positive) : own ? put(own.replaceAll('-', () => minus)) : minus + put(positive);
};
const isNegative = number => number[0] === '-';

/** `1234.5` as `1,234.5`. */
export const number = (l, number) => (isNegative(number) ? field(l, 'n', 2) : '') + digitsOf(l, unsigned(number));
/** The part `0.456` as `45.6%`. */
export const percent = (l, number) => {
  number = shift(number, 2);
  return fill(l, field(l, 'n', 7), isNegative(number), digitsOf(l, unsigned(number)));
};
/** How many digits after the point a price has. */
export const moneyDigits = currency => +(listed('digits-', currency) ?? 2);
/** `12.50` as `€12.50`, for `EUR`. */
export const money = (l, number, currency) => {
  const symbol = named(l, 'c', currency) ?? currency, negative = isNegative(number);
  let digits = digitsOf(l, unsigned(number), true);
  // Some have a pattern of their own: `€#` in the English of Europe, `#$#` for 5$00.
  const own = symbol.split('#');
  if (own[2] !== undefined) return fill(l, own[0] + '#', negative, digits.replace(moneyMark(l, 2, 0), () => own[1]));
  if (own[1] !== undefined) return fill(l, symbol, negative, digits);
  let pattern = field(l, '$', 0);
  // Letters need a space where a sign doesn't: $5, but CHF 5.
  const next = pattern.indexOf('¤') < pattern.indexOf('#') ? symbol.at(-1) : symbol[0];
  const letters = !/[$£¥֏؋৳฿៛\u20a0-\u20cf￥￦\xa0]/.test(next);
  if (letters) pattern = field(l, '$', 1) || pattern;
  let text = fill(l, pattern, negative, '#');
  if (letters) text = text.replace('¤#', '¤\xa0#').replace('#¤', '#\xa0¤');
  return text.replace('#', () => digits).replace('¤', () => symbol);
};

/** The pattern for numbers with so many digits after the first, and how many digits stand before its point. */
const shortPattern = (l, magnitude) => {
  if (magnitude < 3) return ['', 0];
  let index = Math.min(magnitude, 14) - 3, more = 0;
  // A field without anything continues the one before with a digit more.
  while (index > 0 && !field(l, 'k', index)) index--, more++;
  const text = field(l, 'k', index);
  return /^[1-9]/.test(text) ? [text.slice(1), +text[0] + more] : ['', 0];
};
const shortParts = (l, number) => {
  if (!hasDigits(number)) return { number, power: 0, pattern: '' };
  const whole = unsigned(number).split('.')[0].replace(/^0+/, '').length;
  // Rounding can make a digit more, 999,999 is a million, so there is a second try.
  for (let magnitude = whole - 1; ;) {
    const [pattern, before] = shortPattern(l, magnitude), power = pattern ? Math.min(magnitude, 14) + 1 - before : 0;
    const keep = whole ? +(magnitude - power < 1) : 2, rounded = round(number, keep - power);
    const now = unsigned(rounded).split('.')[0].length - 1;
    if (now <= magnitude || magnitude < 0) return { number: shorten(shift(rounded, -power)), power, pattern };
    magnitude = now;
  }
};
/** `1234567` as `1.2M`. */
export const compact = (l, number) => {
  const short = shortParts(l, number), digits = unsigned(short.number);
  const pattern = short.pattern ? chooseForm(l, short.pattern, digits, short.power) : '#';
  return fill(l, pattern, isNegative(short.number), digitsOf(l, digits, false, true));
};

/** Reads a number as people write it: `1.234,5` in German is `1234.5`. Nothing if it isn't one. */
export const readNumber = (l, text) => {
  const point = field(l, 'n', 0), group = field(l, 'n', 1), zero = (field(l, 'n', 4) || '0').codePointAt(0);
  let sign = '', plain = '';
  for (const c of text.trim()) {
    const digit = c.codePointAt(0) - zero;
    if (/\d/.test(c)) plain += c;
    else if (digit >= 0 && digit < 10) plain += digit;
    else if (/[-−\u2010-\u2013]/.test(c) && !plain && !sign) sign = '-';
    else if (c === '+' && !plain || /[\u200e\u200f\u061c]/.test(c)) continue;
    else if (/[ \xa0\u202f\u2009'’]/.test(c)) plain += ' ';
    else if (point.startsWith(c)) plain += '.';
    else if (group.startsWith(c)) plain += ',';
    else if (/[.,٫]/.test(c)) plain += '.';
    else return undefined;
  }
  // A mark that has other than three digits behind it can't be one between thousands.
  if (/^[^.,]*,[^.,]*$/.test(plain) && !/,.{3}$/.test(plain)) plain = plain.replace(',', '.');
  const [whole, ...parts] = plain.split('.'), part = parts.join('.');
  const second = field(l, 'n', 5) === '2' ? 2 : 3;
  if (!/^\d*$/.test(part) || !(whole + part)) return undefined;
  if (!/^\d*$/.test(whole) && !RegExp(`^\\d+([, ]\\d{${second}})*[, ]\\d{3}$`).test(whole)) return undefined;
  return sign + (whole.replace(/[, ]/g, '') || '0') + (part && '.' + part);
};

// Dates and times

/** The number of days since 1970-01-01. */
export const days = ({ year, month, day }) => {
  const y = year - (month < 3);
  return y * 365 + Math.floor(y / 4) - Math.floor(y / 100) + Math.floor(y / 400) + Math.floor((153 * ((month + 9) % 12) + 2) / 5) + day - 719469;
};
const weekdayOf = date => ((days(date) + 3) % 7 + 7) % 7;
const either = (l, part, other, index) => field(l, part, index) || field(l, other, index);
/** The styles of dates, as numbers: this is the order that patterns have. */
export const STYLES = ['short', 'medium', 'long', 'full', 'day', 'day_short', 'weekday_and_day', 'weekday_and_day_short', 'month', 'month_short', 'year'];

const partOfDay = (l, time) => {
  const parts = field(l, 't', 7);
  if (!parts) return field(l, 't', 5 + (time.hour >= 12));
  return parts.split('~').findLast(part => parseInt(part) <= time.hour).replace(/^\d+/, '');
};
const FIELDS = {
  y: (l, t, n) => n === 2 ? [((t.year % 100) + 100) % 100, 2] : [t.year, 1],
  M: (l, t, n) => n < 3 ? [t.month, n] : field(l, n === 3 ? 's' : 'm', t.month - 1),
  L: (l, t, n) => n < 3 ? [t.month, n] : n === 3 ? either(l, 'S', 's', t.month - 1) : either(l, 'M', 'm', t.month - 1),
  d: (l, t, n) => [t.day, n],
  E: (l, t, n) => field(l, n === 4 ? 'w' : 'x', weekdayOf(t)),
  c: (l, t, n) => n === 4 ? either(l, 'W', 'w', weekdayOf(t)) : either(l, 'X', 'x', weekdayOf(t)),
  H: (l, t, n) => [t.hour, n],
  h: (l, t, n) => [t.hour % 12 || 12, n],
  K: (l, t, n) => [t.hour % 12, n],
  m: (l, t, n) => [t.minute, n],
  s: (l, t, n) => [t.second, n],
  a: (l, t) => field(l, 't', 5 + (t.hour >= 12)),
  B: partOfDay,
};
/** Fills a pattern such as `d. MMMM y`. With `then`, whatever begins with a letter that was there already is of that. */
const pattern = (l, text, now, then) => {
  const seen = new Set();
  return text.replace(/'([^']*)'|([A-Za-z])\2*/g, (run, quoted, letter) => {
    if (letter === undefined) return quoted;
    const same = letter === 'L' ? 'M' : letter === 'c' ? 'E' : letter;
    if (then && seen.has(same)) now = then;
    seen.add(same);
    const out = FIELDS[letter](l, now, run.length);
    return typeof out === 'string' ? out : ownDigits(l, String(out[0]).padStart(out[1], '0'));
  });
};
/** Puts two texts in the places of `#` and `@`. */
const putTwo = (text, first, second) => text.replace(/[#@]/g, c => c === '#' ? first : second);

/** A date in one of the styles, as its number. */
export const date = (l, date, style) => pattern(l, field(l, 'd', style), date);
/** A time: `6:05 PM`, `18:05`. */
export const time = (l, time, seconds) => pattern(l, field(l, 't', 1 + 2 * has24Hours(l) + !!seconds), time);
/** `December 24, 2026 at 6:05 PM` */
export const moment = (l, day, hour, style) => putTwo(field(l, 'd', 11 + (style < 4 ? style : 1)), time(l, hour), date(l, day, style));
/** From one day to another: `Dec 24 – 26, 2026`. */
export const dates = (l, first, last, style) => {
  const difference = first.year !== last.year ? 0 : first.month !== last.month && style < 10 ? 1 : first.day !== last.day && style < 8 ? 2 : 3;
  if (difference > 2) return date(l, first, style);
  const index = style < 8 ? style * 3 + 3 - difference : style < 10 ? 10 + style * 2 - difference : 29, text = field(l, 'r', index);
  if (text) return pattern(l, text, first, last);
  if (!difference) style = [0, 1, 2, 3, 2, 1, 3, 1, 8, 9, 10][style];
  return putTwo(field(l, 'r', 0), date(l, first, style), date(l, last, style));
};
/** From one time to another on the same day: `9:00 – 11:30 AM`. */
export const times = (l, first, last) => {
  if (first.hour === last.hour && first.minute === last.minute) return time(l, first);
  const text = field(l, 'R', has24Hours(l) ? 2 : +(partOfDay(l, first) === partOfDay(l, last)));
  return text ? pattern(l, text, first, last) : putTwo(field(l, 'r', 0), time(l, first), time(l, last));
};
/** The name of a day where it stands alone. */
export const weekday = (l, day, width) => width > 1 ? field(l, 'y', day) : width ? either(l, 'X', 'x', day) : either(l, 'W', 'w', day);
/** The name of a month from 1 to 12 where it stands alone. */
export const month = (l, month, width) => width ? either(l, 'S', 's', month - 1) : either(l, 'M', 'm', month - 1);

// Words

const agoField = (l, width, index) => field(l, width ? 'A' : 'a', index);
/** `3 hours ago` for -3 and unit 1, `in 3 hours` for 3. Units are minutes, hours, days, weeks, months and years. */
export const agoIn = (l, amount, unit, width) => {
  const digits = String(Math.abs(amount));
  return chooseForm(l, agoField(l, width, 6 + 2 * unit + (amount > 0)), digits).replace('#', () => number(l, digits));
};
/** `today`, `yesterday`, `in 3 days`, `2 weeks ago` */
export const daysAgo = (l, then, now, width) => {
  const count = days(then) - days(now), sign = Math.sign(count), name = Math.abs(count) < 3 && agoField(l, width, 3 + count);
  if (name) return name;
  // A month is over when its day comes again.
  const [first, last] = count < 0 ? [then, now] : [now, then];
  const months = (last.year - first.year) * 12 + last.month - first.month - (last.day < first.day);
  return months >= 12 ? agoIn(l, sign * Math.trunc(months / 12), 5, width) : months ? agoIn(l, sign * months, 4, width)
    : count * sign > 6 ? agoIn(l, sign * Math.trunc(count * sign / 7), 3, width) : agoIn(l, count, 2, width);
};
/** How long ago something was, or how soon it will be. `seconds` is negative for the past, and the days are those of the person. */
export const ago = (l, seconds, then, now, width) => {
  const minutes = Math.trunc(Math.abs(seconds) / 60), sign = seconds < 0 ? -1 : 1;
  return !minutes ? agoField(l, width, 0) : minutes < 60 ? agoIn(l, sign * minutes, 0, width)
    // An evening is "3 hours ago" also when midnight was in between.
    : minutes < 720 || days(then) === days(now) ? agoIn(l, sign * Math.trunc(minutes / 60), 1, width) : daysAgo(l, then, now, width);
};

/** How long something takes, with at most so many units: `2 hr, 5 min`. */
export const duration = (l, milliseconds, units, width) => {
  const SIZES = [86400, 3600, 60, 1], part = 'hHJ'[width], length = Math.abs(milliseconds), texts = [];
  const add = (unit, digits) => texts.push((milliseconds < 0 && !texts.length ? field(l, 'n', 2) : '')
    + chooseForm(l, field(l, part, 4 + unit), digits).replace('#', () => number(l, digits)));
  if (length && length < 1000) add(4, String(length));
  else if (length < 9950 && length % 1000) add(3, String(Math.floor((length + 50) / 100) / 10));
  else {
    let seconds = Math.floor((length + 500) / 1000), first;
    // Rounding can reach the next unit: 59 minutes and 59 seconds are an hour, if there is only one unit.
    for (; ;) {
      first = SIZES.findIndex(size => seconds >= size), first = first < 0 ? 3 : first;
      const last = SIZES[Math.min(first + Math.max(units, 1) - 1, 3)], rounded = Math.floor((seconds + last / 2) / last) * last;
      if (rounded === seconds) break;
      seconds = rounded;
    }
    for (let i = first; i < 4; i++) {
      const count = Math.floor(seconds / SIZES[i]);
      seconds %= SIZES[i];
      if (count || i === first && !length) add(i, String(count));
    }
  }
  return join(l, texts, part, 0);
};

/** A number with a unit by its name in the table: `80 km/h` for `kmh`. */
export const unit = (l, amount, name, width) =>
  chooseForm(l, named(l, width ? 'u' : 'U', name) ?? '#', unsigned(amount)).replace('#', () => number(l, amount));

/** A list in a sentence: `A, B, and C`, or with `or`. */
export const listedText = (l, items, or) => join(l, items, 'l', or ? 4 : 0);
/** Joins with four fields: between two, after the first, in the middle, and before the last. */
const join = (l, items, part, at) => {
  if (items.length < 2) return items[0] ?? '';
  const two = (first, second, between) => between.includes('@') ? putTwo('#' + between, first, second) : first + between + second;
  const last = items.at(-1), before = items.slice(0, -1), between = field(l, part, at + (before.length > 1 ? 3 : 0));
  const all = before.reduce((out, item, i) => two(out, item, field(l, part, at + (i > 1 ? 2 : 1))));
  return two(all, last, part === 'l' ? thatSounds(l, between, last) : between);
};
/** In Spanish, "y" and "o" change before the same sound, and in Hebrew "and" has a hyphen before other letters. */
const thatSounds = (l, between, next) => {
  const language = l.tag.split('-')[0];
  if (language === 'es' && / y $/.test(between) && /^(i|hi(?![ae]))/i.test(next)) return between.replace(' y ', ' e ');
  if (language === 'es' && / o $/.test(between) && /^(h?o|8|11( |$))/i.test(next)) return between.replace(' o ', ' u ');
  return language === 'he' && / ו$/.test(between) && /^[^\u0591-\u05f4\ufb1d-\ufb4f]/.test(next) ? between + '-' : between;
};
