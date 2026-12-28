// The locale of who looks at the page. The texts themselves are compared by `crates/mosaic_locale/tests/web.rs`.
import * as v from '../src/env.js';
import * as l from '../src/locale.js';
import { same, test } from './check.js';

const RULES = 'usual en-Latn-US\nusual de-Latn-DE\nparent en-001 GB\nfirst 0 GB DE';
const program = () => l.speech(RULES, [['en', 'n.|,|-|%||||#%\n@001 GB\n'], ['de', 'n,|.|-|%||||# %\n']]);

test('a program has the languages of the browser, and follows them', () => {
  const listeners = [], heard = [];
  Object.defineProperty(globalThis, 'navigator', { value: { languages: ['fr-CH', 'de-CH', 'en'] }, configurable: true });
  globalThis.addEventListener = (type, f) => listeners.push([type, f]);
  const root = {};
  globalThis.document = { documentElement: root, querySelectorAll: () => [] };
  const s = program(), here = l.localeHere(s, tag => ({ $tag: tag }));
  same(here._v, { $tag: 'de-CH' });
  same(l.localeHere(s, () => 0) === here, true);
  // Whoever follows it is marked, once for each change.
  const o = { _up: undefined, _d: 0, _in: [] };
  v.follow(o, here, 1, 4);
  const before = here._v, change = languages => {
    navigator.languages = languages;
    listeners.forEach(([type, f]) => type === 'languagechange' && f());
    heard.push(here._v.$tag);
  };
  change(['de-CH']);
  same(here._v === before, true);
  change(['en-GB', 'de']);
  change(['ja-JP']);
  same(heard, ['de-CH', 'en-GB', 'en-JP']);
  same(root, { lang: 'en-JP', dir: 'ltr' });
  same(listeners.length, 1);
});
test('a locale stays ready', () => {
  const s = program(), first = l.localeOf(s, 'de-AT');
  same(l.localeOf(s, 'de-AT') === first, true);
  same([l.numberText('1234.5', first), l.numberText('1234.5', l.localeOf(s, 'en-GB'))], ['1.234,5', '1,234.5']);
  for (const region of 'AU BE CA DK EE FI GR HU'.split(' ')) l.localeOf(s, 'en-' + region);
  same(s._ready.size, 8);
});
