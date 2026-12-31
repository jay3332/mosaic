// `Font.measure`: how much room a text takes. The browser that will lay it out says so, for a line box that nobody sees. A canvas doesn't give the same: it
// shapes words one by one, and has no setting for digits of equal width.
import { setContext } from './env.js';
import { appendRuler } from './part.js';
import { stop } from './stop.js';
import { fontText } from './style.js';
import { turn } from './tree.js';

/** `_v` is how often fonts have arrived: a cell that everything follows that has measured something. Answers are kept in `_new`, and the older ones in `_old`. */
export const ruler = { _v: 0, _subs: undefined, _box: undefined, _look: '', _new: new Map, _old: new Map };
/** The fact `fonts` of the surroundings. */
export const fontsHere = () => {
  makeRuler();
  return ruler;
};
export const makeRuler = () => {
  if (ruler._box) return;
  if (!globalThis.document) stop('text.unmeasured', 'only a browser knows how large a text is, and this program runs without one');
  const box = ruler._box = document.createElement('div');
  // Out of reach for everything else in the page, and the other way round.
  box.style.cssText = 'position:fixed;top:0;left:0;visibility:hidden;contain:layout style;margin:0;padding:0;border:0;text-align:start';
  box.ariaHidden = 'true';
  box.append(document.createElement('span'));
  box.firstChild.append('');
  document.fonts.addEventListener('loadingdone', () => {
    ruler._new = new Map, ruler._old = new Map;
    turn(() => setContext(ruler, ruler._v + 1));
  });
};
/** How many of the last answers are kept at least. There are twice as many at most. */
export const ANSWERS = 4096;
/** The size of a `Text` without a size of its own. `width` can be `undefined`, and `most` lines are 0 for all. */
export const textSize = (text, font, width, most) => {
  makeRuler();
  const look = `${fontText(font)};${font.$tracking},${font.$tabular},${font.$ligatures},${width}`, key = `${look},${most};${text}`;
  let size = ruler._new.get(key);
  if (size) return size;
  size = ruler._old.get(key) || layText(text, look, font, width, most);
  if (ruler._new.size >= ANSWERS) ruler._old = ruler._new, ruler._new = new Map;
  ruler._new.set(key, size);
  return size;
};
export const layText = (text, look, font, width, most) => {
  // Lines are apart here, whatever their height is, to see which is which. Where they break doesn't depend on that.
  const { _box: box } = ruler, { style } = box, span = box.firstChild, line = Math.max(font.$line, font.$size, 1);
  // `body` is there now at the latest, and gives the box what every text inherits.
  if (!box.isConnected) document.body.append(box);
  // Programs measure many texts with one font.
  if (ruler._look !== look) {
    ruler._look = look;
    style.font = fontText({ ...font, $line: line });
    style.letterSpacing = font.$tracking + 'px';
    style.fontVariantNumeric = font.$tabular ? 'tabular-nums' : 'normal';
    style.fontVariantLigatures = font.$ligatures ? 'normal' : 'none';
    style.width = (width ?? Infinity) === Infinity ? 'max-content' : (width > 0 ? width : 0) + 'px';
  }
  // An empty text is one line high.
  span.firstChild.data = text || '\u200b';
  const { top, height, left: near, right: far } = box.getBoundingClientRect(), all = Math.max(Math.round(height / line) || 0, 1), shown = most > 0 ? Math.min(all, most) : all, edges = [];
  // A line with words of both directions has several rectangles.
  for (const { top: y, bottom, left, right } of span.getClientRects()) {
    const i = Math.floor(((y + bottom) / 2 - top) / line), edge = edges[i] ||= [left, right];
    edge[0] = Math.min(edge[0], left), edge[1] = Math.max(edge[1], right);
  }
  // Spaces for which a line has no room hang over its end, which is on the left in some languages, and don't make it wider.
  if (edges.some(([left, right]) => left < near || right > far)) for (const found of text.matchAll(/[ \t]+/g)) {
    const { index } = found, { length } = found[0], spaces = document.createRange();
    spaces.setStart(span.firstChild, index), spaces.setEnd(span.firstChild, index + length);
    const { top: y, bottom, left, right } = spaces.getBoundingClientRect(), edge = edges[Math.floor(((y + bottom) / 2 - top) / line)];
    if (edge && right > far) edge[1] = Math.min(edge[1], left);
    if (edge && left < near) edge[0] = Math.max(edge[0], right);
  }
  let widest = 0;
  if (text) edges.slice(0, shown).forEach(([left, right]) => { widest = Math.max(widest, right - left) });
  // Browsers count in 64ths. Rounded up, the text still fits into a view of this width.
  return { $width: Math.ceil(widest * 64) / 64, $height: shown * Math.max(font.$line, 0), $lines: shown };
};
