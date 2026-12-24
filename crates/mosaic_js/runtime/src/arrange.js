// `layout`: children are placed by the program. The element is `position: relative`, and its children are `position: absolute`.
import { now, turn } from './tree.js';

/** The size that `px.unlimited` is. */
export const UNLIMITED = 1000000000;
export const childOf = (el, sizes) => {
  const style = el.style, natural = () => {
    let s = sizes.get(el);
    if (!s) {
      style.width = 'max-content';
      style.height = '';
      sizes.set(el, s = [el.offsetWidth ? parseFloat(getComputedStyle(el).width) : 0]);
    }
    return s[0];
  };
  const measure = width => {
    style.height = '';
    style.width = width === undefined ? natural() + 'px' : Math.max(width, 0) + 'px';
    const { width: w, height: h } = getComputedStyle(el);
    return { $width: parseFloat(w) || 0, $height: parseFloat(h) || 0 };
  };
  const child = {
    _el: el,
    $width: 0,
    $height: 0,
    $place(x, y, width, height) {
      const size = measure(width);
      if (height !== undefined) style.height = (size.$height = Math.max(height, 0)) + 'px';
      // `width` and `height` in the style count as fixed, unless the child has limits of its own.
      style.insetInlineStart = x + 'px';
      style.top = y + 'px';
      style.visibility = '';
      child.$width = size.$width;
      child.$height = size.$height;
      child._placed = true;
    },
    $measure: measure,
    get $natural_width() { return natural() },
    _placed: false,
  };
  return child;
};
/**
 * Runs `arrange(children, limits)` when it has to: when the width that there is changes, when a child wants another size, and when the function that this
 * gives is called, because something that the program reads has changed. `fixed` says whether width and height come from outside: 1, 2, or 3 for both.
 */
export const arranging = (el, fixed, arrange) => {
  let width = -1, height = -1, wanted = new Map;
  const run = () => {
    if (!el.isConnected) return;
    if (!(fixed & 1)) el.style.width = '';
    if (!(fixed & 2)) el.style.height = '';
    const style = getComputedStyle(el), space = names => names.reduce((sum, name) => sum + parseFloat(style[name]), 0),
      aside = space(['paddingLeft', 'paddingRight', 'borderLeftWidth', 'borderRightWidth']), above = space(['paddingTop', 'paddingBottom', 'borderTopWidth', 'borderBottomWidth']);
    width = parseFloat(style.width) - aside || el.parentNode.clientWidth - aside;
    height = parseFloat(style.height);
    const limits = { $width: Math.max(width, 0), $height: fixed & 2 ? height - above : UNLIMITED };
    const children = Array.from(el.children, child => childOf(child, new Map)), size = arrange(children, limits);
    children.forEach(c => {
      if (!c._placed) c._el.style.visibility = 'hidden';
      wanted.set(c._el, [c.$width, c.$height]);
    });
    if (!(fixed & 1)) el.style.width = size.$width + aside + 'px';
    if (!(fixed & 2)) el.style.height = size.$height + above + 'px';
    width = el.offsetWidth;
    height = el.offsetHeight;
  };
  const observer = new ResizeObserver(entries => {
    if (entries.some(({ target }) => target === el ? el.offsetWidth !== width || fixed & 2 && el.offsetHeight !== height : wanted.get(target)?.[1] !== parseFloat(getComputedStyle(target).height))) turn(run);
  });
  const again = () => now._first.push(() => {
    run();
    for (const child of el.children) observer.observe(child);
  });
  observer.observe(el);
  again();
  return again;
};
