// Values of styles that the program computes, as the text of CSS. `mosaic_js::css` writes the ones that it knows while building, and says which of these
// functions a value needs.
import { hex } from './color.js';
import { motionOf } from './motion.js';

/** A length that isn't negative. There is a largest one, because browsers don't read `Infinity`. */
export const lengthText = v => (v > 0 ? Math.min(v, 1e9) : 0) + 'px';
/** A greatest or least size. One that isn't a number is none. */
export const limitText = v => v === v ? lengthText(v) : 'initial';
export const partText = v => (v > 0 ? Math.min(v * 100, 1e9) : 0) + '%';

export const stopsText = (stops, scale = 1) => stops.map(s => `,${hex(s.$color)} ${s.$at * scale * 100}%`).join('');
export const centerText = p => `at ${p._0 * 100}% ${p._1 * 100}%`;
/** `background`. `side` is the longer side of the box, if it is known, and 0 where nothing can be asked for it. */
export const paintText = (paint, side) => {
  const layers = [];
  const add = p => {
    if (p._tag === 4) return p._0.forEach(add);
    const { _tag: tag, _0: first } = p, stops = tag === 1 ? p._1 : p._3;
    if (!tag) first & 255 && layers.push(first);
    else if (tag > 4) layers.push(`url(${JSON.stringify(String(first))}) 50%/cover`);
    else if (stops.length === 1) add({ _tag: 0, _0: stops[0].$color });
    else if (stops.length) {
      const radius = p._2 > 0 ? Math.min(p._2, 1e7) : 0, across = Math.max(p._0, 1 - p._0), down = Math.max(p._1, 1 - p._1);
      layers.push(
        tag === 1 ? `linear-gradient(${first}deg${stopsText(stops)})`
          : tag === 2 ? side === 0 || !side && across === down
            // The farthest side is that part of the longer one.
            ? `radial-gradient(circle farthest-side ${centerText(p)}${stopsText(stops, radius / Math.max(across, down))})`
            : `radial-gradient(${side ? radius * side + 'px' : radius * 100 + 'cqmax'} ${centerText(p)}${stopsText(stops)})`
          : `conic-gradient(from ${p._2}deg ${centerText(p)}${stopsText(stops)})`,
      );
    }
  };
  add(paint);
  // Only the last layer can be a color, which can move to another one.
  return layers.map((l, i) => typeof l === 'string' ? l : i < layers.length - 1 ? `linear-gradient(${hex(l)} 0 0)` : hex(l)).join() || '0 0';
};
/** `box-shadow` */
export const shadowText = shadow => shadow.$layers.filter(l => l.$color & 255)
  .map(l => `${l.$inset ? 'inset ' : ''}${l.$x}px ${l.$y}px ${lengthText(l.$blur)} ${l.$spread}px ${hex(l.$color)}`).join() || 'none';

export const families = {
  __proto__: null,
  system: 'system-ui,sans-serif',
  system_mono: 'ui-monospace,Menlo,Consolas,monospace',
  system_serif: 'ui-serif,Georgia,serif',
  system_rounded: 'ui-rounded,system-ui,sans-serif',
};
/** `font`. Space between characters and the kind of digits aren't in it. */
export const fontText = f => {
  const family = f.$family || 'system', size = (v, most) => lengthText(Math.min(v, most));
  return `${f.$italic ? 'italic ' : ''}${Math.min(Math.max(f.$weight, 1), 1e3)} ${size(f.$size, 1e4)}/${size(f.$line, 1e5)} ${families[family.toLowerCase()] || JSON.stringify(family) + ',' + families.system}`;
};

/** The sizes of columns or rows. */
export const sizesText = list => list.map(e =>
  e._tag === 3 ? lengthText(e._0) : e._tag === 2 ? `minmax(0,${e._0 > 0 ? Math.min(e._0, 1e9) : 0}fr)` : 'max-content').join(' ');
/** `grid-template-columns`, unless they are as many as fit. */
export const columnsText = tracks => tracks._tag === 2 && sizesText(tracks._0) || `repeat(${columnCount(tracks)},minmax(0,1fr))`;
/** `grid-template-rows` */
export const rowsText = tracks => sizesText(tracks._0) || 'none';
/** How many columns there are, if that doesn't depend on the space. */
export const columnCount = tracks => tracks._tag ? tracks._0.length || 1 : Math.min(Math.max(tracks._0, 1), 1e3);

/** Time, easing and delay for `transition`. */
export const motionText = motion => {
  const m = motionOf(motion);
  return `${m._ms}ms ${m._ease} ${m._wait}ms`;
};
/** The drawing of an icon that can change. How its lines look is in the style sheet. */
export const setIcon = (svg, path, { $size: size, $path: lines, $mirrors: mirrors }) => {
  svg.setAttribute('viewBox', `0 0 ${size} ${size}`);
  path.setAttribute('d', lines);
  path.toggleAttribute('data-m', !!mirrors);
};
