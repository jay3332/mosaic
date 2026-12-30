// Texts in the language of somebody: numbers, dates, times, units and lists. The twin of `crates/mosaic_locale`, over the same tables: `tests/web.rs` there compares
// every function for all languages. A program has only those that it calls, and of the tables only what these read.
//
// Those for the standard library have its arguments, with the locale in place of its tag, or the languages of the program. Numbers come as decimal text, days of
// the week as 0 for Monday to 6, and widths as 0 for long, 1 for short and 2 for narrow.
import { setContext } from './env.js';
import { fixed } from './number.js';
import { turn } from './tree.js';

// Languages

/** The languages of a program: `rules` as `mosaic_locale::data::packed` makes them, and the tag and the table of each. The first one is its own. */
export const speech = (rules, tables) => ({ _rules: rules.split('\n').map(line => line.split(' ')), _tables: tables, _ready: new Map, _here: undefined });
/** What stands in front of the lists of a kind that have the name: `['de']` for `near` and `gsw`. */
export const listed = (s, kind, name) => s._rules.filter(([own, , ...names]) => own === kind && names.includes(name)).map(line => line[1]);

/** `AT` in `de-AT`, `419` in `es-419`. */
export const regionOf = tag => /^[^-]*(?:-(?!\d{3}(?!\w))\w{3,})*-([a-z]{2}|\d{3})(?!\w)/i.exec(tag)?.[1];
/** `h23` for `hc` in `en-u-hc-h23`. */
export const extension = (tag, key) => (tag.split('-u-')[1] ?? '').match(`(?:^|-)${key}-(\\w{3,})`)?.[1];
/** The region where somebody lives, also as `-u-rg-chzzzz`. */
export const homeOf = tag => extension(tag, 'rg')?.slice(0, 2).toUpperCase() ?? regionOf(tag);

/** Reads a tag as systems write it. Nothing if there is no language in it. */
export const readTag = (s, text) => {
  text = text.split(/[.@]/)[0].replaceAll('_', '-');
  const [plain] = text.split('-u-'), written = regionOf(plain.toUpperCase());
  let [language, ...parts] = plain.split('-'), script;
  if (!/^[a-z]{2,3}$/i.test(language)) return;
  language = language.toLowerCase();
  const old = s._rules.find(([kind, name]) => kind === 'old' && name === language);
  if (old) [language, script] = old[2].split('-');
  for (const part of parts) if (/^[a-z]{4}$/i.test(part)) script = part[0].toUpperCase() + part.slice(1).toLowerCase();
  // Chinese in Taiwan is written with other characters than elsewhere.
  script ??= listed(s, 'script', written).find(tag => tag.startsWith(language + '-'))?.slice(language.length + 1);
  // The first one of a language has its usual script: `zh-Hans-CN`, `zh-Hant-TW`.
  const usual = s._rules.filter(line => line[0] === 'usual').map(line => line[1].split('-')).filter(line => line[0] === language);
  const own = script ? usual.find(line => line[1] === script) : usual[0];
  return {
    _base: script && usual[0]?.[1] !== script ? language + '-' + script : language,
    // English is that of the United States.
    _region: written === own?.[2] ? undefined : written,
    _written: written,
    _home: extension(text, 'rg')?.slice(0, 2).toUpperCase(),
    _hours: extension(text, 'hc')?.toLowerCase(),
    _first: extension(text, 'fw')?.toLowerCase(),
  };
};
/** The region, those that it follows, and at last the language alone: `AU`, `001`, nothing. */
export const chainOf = (s, tag) => {
  const out = [], up = tag._base + '-';
  for (let region = tag._region; region && out.length < 5;) {
    out.push(region);
    region = listed(s, 'parent', region).find(tag => tag.startsWith(up))?.slice(up.length);
  }
  return [...out, ''];
};
/** The tag with the region of a person, and with what they have set for hours and weeks. */
export const inRegion = (own, chosen, wanted) => {
  const first = get => wanted.map(get).find(value => value), set = (key, value) => value ? `-${key}-${value}` : '';
  const home = first(tag => tag._home ?? tag._written), days = first(tag => tag._first), hours = first(tag => tag._hours);
  // Portuguese as in Portugal stays that for somebody in France: only weeks and hours are French.
  const stays = home && own._region && home !== own._region && !(chosen?._base === own._base && chosen._written === home);
  const more = set('fw', days) + set('hc', hours) + (stays && home.length === 2 ? `-rg-${home.toLowerCase()}zzzz` : ''), region = stays ? own._region : home ?? own._region;
  return own._base + (region ? '-' + region : '') + (more && '-u' + more);
};
/** The tag and the table of the nearest language that the program has, for some in the order of a person's preference. */
export const nearLanguage = (s, wanted) => {
  wanted = wanted.map(tag => readTag(s, tag)).filter(tag => tag);
  const known = s._tables.map(([tag, table]) => [readTag(s, tag), table]);
  for (const tag of wanted) {
    const chain = chainOf(s, tag), best = base => {
      let found, least = 1 / 0;
      for (const one of known) {
        // The nearest region, and of those the more general one.
        const own = chainOf(s, one[0]), distance = chain.findIndex(region => own.includes(region)) * 9 + own.length;
        if (one[0]._base === base && distance < least) found = one, least = distance;
      }
      return found;
    };
    const found = best(tag._base) ?? listed(s, 'near', tag._base).map(best).find(one => one);
    if (found) return [inRegion(found[0], tag, wanted), found[1]];
  }
  return [inRegion(known[0][0], undefined, wanted), known[0][1]];
};

/** `Locale.of` */
export const localeTag = (wanted, s) => nearLanguage(s, [wanted])[0];
/** The locale for a tag. The last ones stay ready. */
export const localeOf = (s, tag) => {
  let l = s._ready.get(tag);
  if (!l) {
    if (s._ready.size > 7) s._ready.delete(s._ready.keys().next().value);
    s._ready.set(tag, l = read(s, ...nearLanguage(s, [tag])));
  }
  return l;
};
/** Who looks at the page, as a context that follows the browser. `make` gives what the program has for a tag. The page is in the same language. */
export const localeHere = (s, make) => {
  const ask = () => nearLanguage(s, navigator.languages)[0];
  if (!s._here) {
    let tag = ask();
    s._here = { _v: make(tag), _subs: undefined };
    startPage(s, tag);   //?DIRECTION
    addEventListener('languagechange', () => {
      if (tag === (tag = ask())) return;
      startPage(s, tag);   //?DIRECTION
      turn(() => setContext(s._here, make(tag)));
    });
  }
  return s._here;
};
/** Lets the page run in the direction of a language. `surroundings` watches `dir`. */
export const startPage = (s, tag) => {
  const root = document.documentElement;
  root.lang = tag;
  root.dir = isRightToLeft(localeOf(s, tag)) ? 'rtl' : 'ltr';
  // The sides of drawn texts.
  document.querySelectorAll('canvas').forEach(el => el._again?.());
};
/** What a language is called by those who speak it: `Deutsch`, `Français (Belgique)`. */
export const localeName = (tag, s) => {
  [tag] = nearLanguage(s, [tag])[0].split('-u-');
  const named = tag => s._rules.find(line => line[0] === 'name' && line[1] === tag)?.slice(2).join(' '), region = regionOf(tag);
  return named(tag) ?? (region && named(tag.slice(0, -1 - region.length))) ?? tag;
};

/** Reads the table of a language for a tag such as `de-AT` or `en-US-u-fw-mon-hc-h23`. */
export const read = (s, tag, table) => {
  const l = { _speech: s, _tag: tag, _parts: {}, _names: {}, _hours: undefined }, [head, ...groups] = table.split(/^@/m);
  const cycle = extension(tag, 'hc'), region = regionOf(tag);
  for (const line of head.split('\n')) l._parts[line[0]] = line.slice(1).split('|');
  const change = region => {
    const [first, ...lines] = groups.find(group => /[^<\n]*/.exec(group)[0].split(' ').includes(region))?.split('\n') ?? [];
    if (first === undefined) return false;
    const above = first.split('<')[1];
    if (above) change(above);
    for (const line of lines) {
      const at = line.indexOf('='), part = line[0], name = line.slice(1, at), value = line.slice(at + 1);
      if (at < 1) continue;
      if (!name) l._parts[part] = value.split('|');
      else if (!/^\d+$/.test(name)) l._names[part + name] = value;
      else if (+name < l._parts[part]?.length) l._parts[part][name] = value;
    }
    return true;
  };
  // Somebody in a region that isn't there wants what is usual in the world, not what is usual in the United States.
  const known = !region || change(region);
  if (!known) change('001');
  if (cycle) l._hours = cycle === 'h23' || cycle === 'h24';
  else if (!known || extension(tag, 'rg')) l._hours = !listed(s, 'twelve', homeOf(tag)).length;
  return l;
};
export const field = (l, part, index) => l._parts[part]?.[index] ?? '';
export const named = (l, part, name) => l._names[part + name]
  ?? l._parts[part]?.find(field => field.startsWith(part === 'c' ? name : name + '='))?.slice(name.length + (part !== 'c'));

// Region

/** Whether hours go to 24. */
export const has24Hours = l => l._hours ?? field(l, 't', 0) !== 'h';
/** The day that weeks begin with. */
export const firstWeekday = l => {
  const set = ['mon', 'tue', 'wed', 'thu', 'fri', 'sat', 'sun'].indexOf(extension(l._tag, 'fw')), region = homeOf(l._tag);
  return set >= 0 ? set : +(region ? listed(l._speech, 'first', region)[0] ?? 0 : field(l, 'f', 0));
};
/** Whether most people are free on a day. */
export const isWeekend = (day, l) => {
  const region = homeOf(l._tag), [first, last] = region ? (listed(l._speech, 'weekend', region)[0] ?? '5-6').split('-') : [field(l, 'f', 1), field(l, 'f', 2)];
  // It can begin on Sunday and end on Monday.
  return ((day - first) % 7 + 7) % 7 <= (last - first + 7) % 7;
};
/** Whether lines begin on the right. */
export const isRightToLeft = l => {
  const [language, script] = l._tag.split('-');
  return script?.length === 4 ? /Arab|Hebr|Thaa|Syrc|Nkoo|Adlm/.test(script) : /^(ar|arc|ckb|dv|fa|he|ks|ps|sd|ug|ur|yi)$/.test(language);
};

// Plural

export const FORMS = ['zero', 'one', 'two', 'few', 'many', 'other'];
export const LETTERS = 'zo2fm';
/** What rules ask about a number, by the letters that CLDR uses. 1.2 with the power 6 is 1200000. */
export const operands = (number, power) => {
  let [whole, part = ''] = number.replace('-', '').split('.');
  whole = (whole + part.slice(0, power).padEnd(power, '0')).replace(/^0+/, ''), part = part.slice(power);
  const short = part.replace(/0+$/, ''), last = digits => +digits.slice(0, 15);
  // Of long numbers the last digits count, and that they are long.
  const i = +whole.slice(-15) + (whole.length > 15 ? 1e15 : 0);
  return { i, n: short ? NaN : i, v: part.length, w: short.length, f: last(part), t: last(short), e: power, c: power };
};
/** The form for a number by rules such as `o:i=1&v=0;f:n%10=2..4&n%100!=12..14`, where `&` is stronger than `/`, "or". */
export const formBy = (rules, number, power = 0) => {
  if (!isPlain(number)) return 'other';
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
export const form = (number, l) => formBy(field(l, 'p', 0), number);
/** The form for a place in an order: 1st, 2nd. */
export const formOfPlace = (number, l) => formBy(field(l, 'o', 0), number);
/** The form for a number that is written with `compact`. */
export const formCompact = (number, l) => {
  const short = shortParts(l, number);
  return formBy(field(l, 'p', 0), short._number, short._power);
};
/** The one of the texts between `~` that goes with a number. */
export const chooseForm = (l, texts, number, power) => {
  if (!texts.includes('~')) return texts;
  const rules = field(l, 'p', 0), wanted = formBy(rules, number, power);
  const forms = FORMS.filter((name, i) => i > 4 || rules.split(';').some(rule => rule[0] === LETTERS[i]));
  return texts.split('~')[forms.indexOf(wanted)] ?? '';
};

// Numbers

/** Decimal text rounded to so many digits after the point, or before it if negative. Halves go away from zero. */
export const roundText = (number, digits) => {
  let [, sign, whole, part = ''] = /(-?)(\d*)\.?(\d*)/.exec(number);
  const all = whole + part, keep = whole.length + digits;
  let kept = keep < 0 ? '0' : '0' + all.slice(0, keep).padEnd(keep, '0');
  if (keep >= 0 && all[keep] >= '5') kept = kept.replace(/([0-8])(9*)$/, (_, last, nines) => +last + 1 + '0'.repeat(nines.length));
  kept = kept.padEnd(1 + whole.length + Math.max(digits, 0), '0');
  const text = kept.slice(0, whole.length + 1).replace(/^0+(?=\d)/, '') + (digits > 0 ? '.' + kept.slice(whole.length + 1) : '');
  return /[1-9]/.test(text) ? sign + text : text;
};
/** Times ten to the power. */
export const shift = (number, power) => {
  if (!isPlain(number)) return number;
  const [, sign, whole, part = ''] = /(-?)(\d*)\.?(\d*)/.exec(number), at = whole.length + power;
  const digits = '0'.repeat(Math.max(1 - at, 0)) + (whole + part).padEnd(at, '0'), point = Math.max(at, 1);
  return sign + digits.slice(0, point).replace(/^0+(?=\d)/, '') + (digits.length > point ? '.' + digits.slice(point) : '');
};
/** Without zeros at the end: `1.50` is `1.5`. */
export const shorten = number => number.includes('.') ? number.replace(/\.?0+$/, '') : number;
/** Whether it is a number in the plain form. `Infinity`, `NaN` and any other text are written as they are. */
export const isPlain = number => /^-?\d+(\.\d+)?$/.test(number);
export const unsigned = number => number.replace(/^-/, '');

export const ownDigits = (l, text) => {
  const zero = field(l, 'n', 4).codePointAt(0);
  return zero ? text.replace(/\d/g, digit => String.fromCodePoint(zero + +digit)) : text;
};
export const moneyMark = (l, own, usual) => field(l, '$', own) || field(l, 'n', usual);
/** Digits with the marks and the digits of the language. */
export const digitsOf = (l, number, money, compact) => {
  if (!isPlain(number)) return number === 'Infinity' ? '∞' : number;
  const point = money ? moneyMark(l, 2, 0) : field(l, 'n', 0), group = money ? moneyMark(l, 3, 1) : field(l, 'n', 1);
  const second = (money && field(l, '$', 4) || field(l, 'n', 5)) === '2' ? 2 : 3;
  // Some languages write 1234 and 12 345.
  const least = compact ? 2 : +field(l, 'n', 6) || 1;
  let [whole, part] = number.split('.');
  if (whole.length >= 3 + least) whole = whole.replace(second === 2 ? /\B(?=(\d\d)*\d{3}$)/g : /\B(?=(\d{3})+$)/g, () => group);
  return ownDigits(l, part ? whole + point + part : whole);
};
/** Puts a number into a pattern such as `# %` or `¤ #;¤ -#`, whose second half is for negative ones. */
export const fill = (l, pattern, negative, digits) => {
  const [positive, own] = pattern.split(';'), minus = field(l, 'n', 2);
  const put = text => text.replaceAll('%', () => field(l, 'n', 3)).replace('#', () => digits);
  return !negative ? put(positive) : own ? put(own.replaceAll('-', () => minus)) : minus + put(positive);
};
export const isNegative = number => number[0] === '-';

/** A number as text with at most so many digits after the point. */
export const decimal = (value, digits) => shorten(fixed(value, Math.max(0, Math.min(digits, 100))));
/** `1234.5` as `1,234.5`. */
export const numberText = (number, l) => (isNegative(number) ? field(l, 'n', 2) : '') + digitsOf(l, unsigned(number));
/** The part `0.456` as `45.6%`. */
export const percentText = (number, l) => {
  number = shift(number, 2);
  return fill(l, field(l, 'n', 7), isNegative(number), digitsOf(l, unsigned(number)));
};
/** How many digits after the point a price has. */
export const moneyDigits = (currency, s) => +(listed(s, 'digits', currency)[0] ?? 2);
/** `12.50` as `€12.50`, for `EUR`. */
export const moneyText = (number, currency, l) => {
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
export const shortPattern = (l, magnitude) => {
  if (magnitude < 3) return ['', 0];
  let index = Math.min(magnitude, 14) - 3, more = 0;
  // A field without anything continues the one before with a digit more.
  while (index > 0 && !field(l, 'k', index)) index--, more++;
  const text = field(l, 'k', index);
  return /^[1-9]/.test(text) ? [text.slice(1), +text[0] + more] : ['', 0];
};
export const shortParts = (l, number) => {
  if (!isPlain(number)) return { _number: number, _power: 0, _pattern: '' };
  const whole = unsigned(number).split('.')[0].replace(/^0+/, '').length;
  // Rounding can make a digit more, 999,999 is a million, so there is a second try.
  for (let magnitude = whole - 1; ;) {
    const [pattern, before] = shortPattern(l, magnitude), power = pattern ? Math.min(magnitude, 14) + 1 - before : 0;
    const keep = whole ? +(magnitude - power < 1) : 2, rounded = roundText(number, keep - power);
    const now = unsigned(rounded).split('.')[0].length - 1;
    if (now <= magnitude || magnitude < 0) return { _number: shorten(shift(rounded, -power)), _power: power, _pattern: pattern };
    magnitude = now;
  }
};
/** `1234567` as `1.2M`. */
export const compactText = (number, l) => {
  const short = shortParts(l, number), digits = unsigned(short._number);
  const pattern = short._pattern ? chooseForm(l, short._pattern, digits, short._power) : '#';
  return fill(l, pattern, isNegative(short._number), digitsOf(l, digits, false, true));
};

/** Reads a number as people write it: `1.234,5` in German is `1234.5`. Nothing if it isn't one. */
export const typedNumber = (text, l) => {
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
  // `1.234,5` and `1.234.567` in English: the marks of others, who use them the other way round.
  if (/^[^,]*\.[^,]*[.,][^,]*$/.test(plain)) plain = plain.replace(/[.,]/g, c => c === '.' ? ',' : '.');
  // A mark that has other than three digits behind it can't be one between thousands.
  if (/^[^.,]*,[^.,]*$/.test(plain) && !/,.{3}$/.test(plain)) plain = plain.replace(',', '.');
  const [whole, ...parts] = plain.split('.'), part = parts.join('.');
  const second = field(l, 'n', 5) === '2' ? 2 : 3;
  if (!/^\d*$/.test(part) || !(whole + part)) return undefined;
  if (!/^\d*$/.test(whole) && !RegExp(`^\\d+([, ]\\d{${second}})*[, ]\\d{3}$`).test(whole)) return undefined;
  return sign + (whole.replace(/[, ]/g, '') || '0') + (part && '.' + part);
};

// Dates and times

export const keptIn = (value, least, greatest) => Math.max(least, Math.min(value, greatest));
/** A day that nobody has checked. One that is in no month still has names for everything. */
export const dateOf = (year, month, day) => ({ _year: year, _month: keptIn(month, 1, 12), _day: keptIn(day, 1, 31) });
export const timeOf = (hour, minute, second) => ({ _hour: keptIn(hour, 0, 23), _minute: keptIn(minute, 0, 59), _second: keptIn(second, 0, 59) });
/** The number of days since 1970-01-01. */
export const daysOf = date => {
  const month = date._month, y = date._year - (month < 3);
  return y * 365 + Math.floor(y / 4) - Math.floor(y / 100) + Math.floor(y / 400) + Math.floor((153 * ((month + 9) % 12) + 2) / 5) + date._day - 719469;
};
export const weekdayOf = date => ((daysOf(date) + 3) % 7 + 7) % 7;
export const either = (l, part, other, index) => field(l, part, index) || field(l, other, index);
export const partOfDay = (l, time) => {
  const parts = field(l, 't', 7);
  if (!parts) return field(l, 't', 5 + (time._hour >= 12));
  return parts.split('~').findLast(part => parseInt(part) <= time._hour).replace(/^\d+/, '');
};
export const FIELDS = {
  y: (l, t, n) => n === 2 ? [((t._year % 100) + 100) % 100, 2] : [t._year, 1],
  M: (l, t, n) => n < 3 ? [t._month, n] : field(l, n === 3 ? 's' : 'm', t._month - 1),
  L: (l, t, n) => n < 3 ? [t._month, n] : n === 3 ? either(l, 'S', 's', t._month - 1) : either(l, 'M', 'm', t._month - 1),
  d: (l, t, n) => [t._day, n],
  E: (l, t, n) => field(l, n === 4 ? 'w' : 'x', weekdayOf(t)),
  c: (l, t, n) => n === 4 ? either(l, 'W', 'w', weekdayOf(t)) : either(l, 'X', 'x', weekdayOf(t)),
  H: (l, t, n) => [t._hour, n],
  h: (l, t, n) => [t._hour % 12 || 12, n],
  K: (l, t, n) => [t._hour % 12, n],
  m: (l, t, n) => [t._minute, n],
  s: (l, t, n) => [t._second, n],
  a: (l, t) => field(l, 't', 5 + (t._hour >= 12)),
  B: partOfDay,
};
/** Fills a pattern such as `d. MMMM y`. With `then`, whatever begins with a letter that was there already is of that. */
export const pattern = (l, text, now, then) => {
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
export const putTwo = (text, first, second) => text.replace(/[#@]/g, c => c === '#' ? first : second);

/** One that isn't there is `medium`. */
export const styleOf = style => style >>> 0 > 10 ? 1 : style;
export const dateIn = (l, date, style) => pattern(l, field(l, 'd', styleOf(style)), date);
export const timeIn = (l, time, seconds) => pattern(l, field(l, 't', 1 + 2 * has24Hours(l) + seconds), time);
/** A date in one of the styles, which count in the order of the enum `DateStyle`. */
export const dateText = (year, month, day, style, l) => dateIn(l, dateOf(year, month, day), style);
/** A time: `6:05 PM`, `18:05`. */
export const timeText = (hour, minute, second, seconds, l) => timeIn(l, timeOf(hour, minute, second), seconds);
/** `December 24, 2026 at 6:05 PM` */
export const momentText = (year, month, day, hour, minute, style, l) => {
  style = styleOf(style);
  return putTwo(field(l, 'd', 11 + (style < 4 ? style : 1)), timeIn(l, timeOf(hour, minute, 0), false), dateText(year, month, day, style, l));
};
/** From one day to another: `Dec 24 – 26, 2026`. */
export const datesText = (year, month, day, toYear, toMonth, toDay, style, l) => {
  const first = dateOf(year, month, day), last = dateOf(toYear, toMonth, toDay);
  style = styleOf(style);
  const difference = first._year !== last._year ? 0 : first._month !== last._month && style < 10 ? 1 : first._day !== last._day && style < 8 ? 2 : 3;
  if (difference > 2) return dateIn(l, first, style);
  const index = style < 8 ? style * 3 + 3 - difference : style < 10 ? 10 + style * 2 - difference : 29, text = field(l, 'r', index);
  if (text) return pattern(l, text, first, last);
  if (!difference) style = [0, 1, 2, 3, 2, 1, 3, 1, 8, 9, 10][style];
  return putTwo(field(l, 'r', 0), dateIn(l, first, style), dateIn(l, last, style));
};
/** From one time to another on the same day: `9:00 – 11:30 AM`. */
export const timesText = (hour, minute, toHour, toMinute, l) => {
  const first = timeOf(hour, minute, 0), last = timeOf(toHour, toMinute, 0), one = timeIn(l, first, false);
  if (first._hour === last._hour && first._minute === last._minute) return one;
  const text = field(l, 'R', has24Hours(l) ? 2 : +(partOfDay(l, first) === partOfDay(l, last)));
  return text ? pattern(l, text, first, last) : putTwo(field(l, 'r', 0), one, timeIn(l, last, false));
};
/** The name of a day where it stands alone. */
export const weekdayText = (day, width, l) => {
  day = (day % 7 + 7) % 7;
  return width ? width === 1 ? either(l, 'X', 'x', day) : field(l, 'y', day) : either(l, 'W', 'w', day);
};
/** The name of a month from 1 to 12 where it stands alone. */
export const monthText = (month, width, l) => either(l, 'MS'[width] ?? 'S', 'ms'[width] ?? 's', keptIn(month, 1, 12) - 1);

// Words

/** Without what is behind the point, and only as large as it can be exactly. */
export const whole = value => keptIn(Math.trunc(value) || 0, -Number.MAX_SAFE_INTEGER, Number.MAX_SAFE_INTEGER);
export const agoField = (l, width, index) => field(l, width ? 'A' : 'a', index);
/** `3 hours ago` for -3 and unit 1, `in 3 hours` for 3. Units are minutes, hours, days, weeks, months and years. */
export const agoIn = (l, amount, unit, width) => {
  const digits = String(Math.abs(amount));
  return chooseForm(l, agoField(l, width, 6 + 2 * unit + (amount > 0)), digits).replace('#', () => numberText(digits, l));
};
/** `today`, `yesterday`, `in 3 days`, `2 weeks ago` */
export const daysAgo = (l, then, now, width) => {
  const count = daysOf(then) - daysOf(now), sign = Math.sign(count), name = Math.abs(count) < 3 && agoField(l, width, 3 + count);
  if (name) return name;
  // A month is over when its day comes again.
  const [first, last] = count < 0 ? [then, now] : [now, then];
  const months = (last._year - first._year) * 12 + last._month - first._month - (last._day < first._day);
  return months >= 12 ? agoIn(l, sign * Math.trunc(months / 12), 5, width) : months ? agoIn(l, sign * months, 4, width)
    : count * sign > 6 ? agoIn(l, sign * Math.trunc(count * sign / 7), 3, width) : agoIn(l, count, 2, width);
};
export const daysAgoText = (year, month, day, nowYear, nowMonth, nowDay, width, l) => daysAgo(l, dateOf(year, month, day), dateOf(nowYear, nowMonth, nowDay), width);
/** How long ago something was, or how soon it will be. `seconds` are negative for the past, and the days are those of the person. */
export const agoText = (seconds, year, month, day, nowYear, nowMonth, nowDay, width, l) => {
  const then = dateOf(year, month, day), now = dateOf(nowYear, nowMonth, nowDay), minutes = Math.trunc(Math.abs(whole(seconds)) / 60), sign = seconds < 0 ? -1 : 1;
  return !minutes ? agoField(l, width, 0) : minutes < 60 ? agoIn(l, sign * minutes, 0, width)
    // An evening is "3 hours ago" also when midnight was in between.
    : minutes < 720 || daysOf(then) === daysOf(now) ? agoIn(l, sign * Math.trunc(minutes / 60), 1, width) : daysAgo(l, then, now, width);
};

/** How long something takes, with at most so many units: `2 hr, 5 min`. */
export const durationText = (milliseconds, units, width, l) => {
  const sizes = [86400, 3600, 60, 1], part = 'hHJ'[width] ?? 'J', length = Math.abs(whole(Math.round(Math.abs(milliseconds)))), texts = [];
  const add = (unit, digits) => texts.push((milliseconds < 0 && length && !texts.length ? field(l, 'n', 2) : '')
    + chooseForm(l, field(l, part, 4 + unit), digits).replace('#', () => numberText(digits, l)));
  if (length && length < 1000) add(4, String(length));
  else if (length < 9950 && length % 1000) add(3, String(Math.floor((length + 50) / 100) / 10));
  else {
    let seconds = Math.floor((length + 500) / 1000), first;
    // Rounding can reach the next unit: 59 minutes and 59 seconds are an hour, if there is only one unit.
    for (; ;) {
      first = sizes.findIndex(size => seconds >= size), first = first < 0 ? 3 : first;
      const last = sizes[Math.min(first + Math.max(units, 1) - 1, 3)], rounded = Math.floor((seconds + last / 2) / last) * last;
      if (rounded === seconds) break;
      seconds = rounded;
    }
    for (let i = first; i < 4; i++) {
      const count = Math.floor(seconds / sizes[i]);
      seconds %= sizes[i];
      if (count || i === first && !length) add(i, String(count));
    }
  }
  return joinTexts(l, texts, part, 0);
};

/** A number with a unit by its name in the table: `80 km/h` for `kmh`. */
export const unitText = (amount, name, width, l) =>
  chooseForm(l, named(l, width ? 'u' : 'U', name) ?? '#', unsigned(amount)).replace('#', () => numberText(amount, l));

/** A list in a sentence: `A, B, and C`, or with `or`. */
export const listText = (items, or, l) => joinTexts(l, items, 'l', or ? 4 : 0);
/** Joins with four fields: between two, after the first, in the middle, and before the last. */
export const joinTexts = (l, items, part, at) => {
  if (items.length < 2) return items[0] ?? '';
  const two = (first, second, between) => between.includes('@') ? putTwo('#' + between, first, second) : first + between + second;
  const last = items.at(-1), before = items.slice(0, -1), between = field(l, part, at + (before.length > 1 ? 3 : 0));
  const all = before.reduce((out, item, i) => two(out, item, field(l, part, at + (i > 1 ? 2 : 1))));
  return two(all, last, part === 'l' ? thatSounds(l, between, last) : between);
};
/** In Spanish, "y" and "o" change before the same sound, and in Hebrew "and" has a hyphen before other letters. */
export const thatSounds = (l, between, next) => {
  const language = l._tag.split('-')[0];
  if (language === 'es' && / y $/.test(between) && /^(i|hi(?![ae]))/i.test(next)) return between.replace(' y ', ' e ');
  if (language === 'es' && / o $/.test(between) && /^(h?o|8|11( |$))/i.test(next)) return between.replace(' o ', ' u ');
  return language === 'he' && / ו$/.test(between) && /^[^\u0591-\u05f4\ufb1d-\ufb4f]/.test(next) ? between + '-' : between;
};
