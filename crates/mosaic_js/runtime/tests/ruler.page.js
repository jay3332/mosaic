// `Font.measure`: the browser says how large a text is, as it will lay out a `Text`, with the real sheet.
import * as m from 'mosaic';
import { dice, same, stops, test } from './check.js';
import { frames, page, program } from './page.js';

const font = more => ({ $family: 'system', $size: 14, $line: 20, $weight: 400, $tracking: 0, $italic: false, $tabular: false, $ligatures: true, ...more });
/** A `Text` in a row that is as wide as it can be. */
const laid = (text, f, width, most) => {
  const stage = page('<div style="position:absolute;display:flex;align-items:start"><div></div></div>', () => {}), row = stage.firstChild, el = row.firstChild, { style } = el;
  row.style.width = width === undefined ? 'max-content' : width + 'px';
  style.font = m.fontText(f), style.letterSpacing = f.$tracking + 'px', style.minWidth = 0;
  if (f.$tabular) style.fontVariantNumeric = 'tabular-nums';
  if (!f.$ligatures) style.fontVariantLigatures = 'none';
  if (most) style.overflow = 'clip', style.maxHeight = most + 'lh';
  el.append(text || '\u200b');
  return el.getBoundingClientRect();
};
const near = (a, b, note) => { if (!(Math.abs(a - b) <= 1 / 32)) throw Error(`${note}: ${a} and not ${b}`) };
const words = 'the quick Brown fox AVATAR To. office affluent flow != => 1,234 "quoted" — dash… ö ß Ł naïve こんにちは 漢字 שלום مرحبا 👍 👨‍👩‍👧 WAVE http://example.org/a-long/address?of=something'.split(' ');

test('a text has the size of a `Text`', () => {
  const { below, pick, chance } = dice(5);
  for (let i = 0; i < 400; i++) {
    const text = Array.from({ length: below(12) }, () => pick(words)).join(chance(.1) ? '\n' : ' ') + pick(['', '', '', ' ', '   ', '\n', '\t']), most = chance(.3) ? 1 + below(3) : 0, width = chance(.3) ? undefined : 20 + below(400) + pick([0, .3]),
      size = pick([11, 12.5, 14, 17.3, 32]), f = font({ $family: pick(['system', 'system_mono', 'system_serif', 'Nowhere']), $size: size, $line: Math.round(size * pick([1, 1.2, 1.5])), $weight: pick([400, 600, 700]), $tracking: pick([0, 0, .3, -.5, 2]), $italic: chance(.2), $tabular: chance(.2), $ligatures: chance(.8) });
    const found = m.textSize(text, f, width, most), wanted = laid(text, f, width, most), note = JSON.stringify([text, f, width, most, found]);
    near(found.$height, wanted.height, note);
    same(found.$height, found.$lines * f.$line, note);
    if (width === undefined && !most) near(found.$width, wanted.width, note);
    // The lines are the same again in the width of the widest one, if no letter is wider than the text may be.
    if (!most && !(found.$width > width)) same(m.textSize(text, f, Math.ceil(found.$width * 64) / 64, 0).$lines, found.$lines, note);
    if (wanted.width + 1 / 32 < found.$width && !(found.$width > width)) throw Error('wider than the element: ' + note);
  }
});
test('spaces that hang over the end of a line do not count', () => {
  for (const f of [font(), font({ $size: 30, $line: 31, $weight: 700, $tracking: 1.5 })]) {
    // The second one runs from the right.
    for (const name of ['small', 'שלום']) for (const spaces of [' ', '     ']) {
      const word = m.textSize(name, f, undefined, 0).$width, { $width: width, $lines: lines } = m.textSize(name + spaces + name, f, word + .5, 0);
      same(lines, 2), near(width, word, f.$size + name + spaces);
    }
    same(m.textSize('', f, undefined, 0).$width, 0);
  }
});
test('numbers that make no sense', () => {
  const measure = (line, width) => { const size = m.textSize('a few words', font({ $line: line }), width, 0); return [size.$width, size.$height, size.$lines] };
  const none = measure(20, 0), free = measure(20);
  same([none[2] > 3, free[2]], [true, 1]);
  [-20, -Infinity, NaN].forEach(width => same(measure(20, width), none, width));
  same(measure(20, Infinity), free);
  // Lines without a height are still lines.
  for (const line of [0, -20, 1, 3]) for (const width of [undefined, 40]) {
    const [wide, , lines] = measure(20, width), found = measure(line, width);
    same(found, [wide, lines * Math.max(line, 0), lines], line);
    near(found[1], laid('a few words', font({ $line: Math.max(line, 0) }), width, 0).height, line);
  }
});
test('a line has the same width in a drawing', () => {
  const { below, pick, chance } = dice(7), c = document.createElement('canvas').getContext('2d'), latin = words.filter(w => /^[ -ÿŁ—…]+$/.test(w));
  for (let i = 0; i < 300; i++) {
    const text = Array.from({ length: below(8) }, () => pick(latin)).join(' '), f = font({ $family: pick(['system', 'system_mono', 'system_serif']), $size: pick([11, 12.5, 14, 17.3, 32]), $weight: pick([400, 700]), $tracking: pick([0, 0, .3, -.5, 2]), $italic: chance(.2) });
    near(m.measureText(c, text, f), m.textSize(text, f, undefined, 0).$width, JSON.stringify([text, f]));
  }
});
test('answers are kept until fonts arrive', async () => {
  let seen = 0, o;
  const stage = page('<p> </p>', p => {
    o = p;
    const here = m.follow(o, m.fontsHere(), 1, 1);
    o._u = d => { if (d & 1) seen = here._v };
  });
  const f = font(), first = m.textSize('kept', f, undefined, 0), before = await input('layouts');
  for (let i = 0; i < 100; i++) same(m.textSize('kept', f, undefined, 0) === first, true);
  same(await input('layouts') - before <= 1, true);
  // As many as there are places for, and it is still there, because it was asked for in between.
  for (let i = 0; i < m.ANSWERS * 3; i++) {
    m.textSize('t' + i, f, undefined, 0);
    if (i % 1000 === 0) same(m.textSize('kept', f, undefined, 0) === first, true);
  }
  same([m.ruler._new.size <= m.ANSWERS, m.ruler._old.size <= m.ANSWERS], [true, true]);
  document.fonts.dispatchEvent(new Event('loadingdone'));
  same([seen, stage.isConnected, m.textSize('kept', f, undefined, 0) === first], [1, true, false]);
});
test('nobody sees what is measured', () => {
  page('<p>a</p>', () => {});
  const height = document.documentElement.scrollHeight;
  m.textSize('a very long line\n'.repeat(500), font(), undefined, 0);
  same([document.documentElement.scrollHeight, m.ruler._box.ariaHidden, getComputedStyle(m.ruler._box).visibility], [height, 'true', 'hidden']);
});
