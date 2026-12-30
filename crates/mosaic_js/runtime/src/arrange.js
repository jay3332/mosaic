// `layout`: children are placed by the program. The element is a grid with `position: relative`, and its children have `position: absolute; grid-area: 1/1`,
// which puts them relative to its content box.
import { isMirrored } from './event.js';
import { sizeOf } from './scroll.js';
import { now, turn, turnInFrame } from './tree.js';

/** The size that `px.unlimited` is. */
export const UNLIMITED = 1000000000;
export const childOf = el => {
  // What is written here is `!important`, so everything else is from the program. `flex-grow` does nothing here: the style sheet says with it that the
  // view has a width of its own, which it keeps whatever is in it.
  const style = el.style, looks = getComputedStyle(el), wants = {}, own = el._own ||= {}, hasWidth = +looks.flexGrow;
  for (const name of ['width', 'height']) if (!style.getPropertyPriority(name)) own[name] = style[name];
  const set = (name, value) => style.setProperty(name, value ?? own[name], value ? 'important' : '');
  const last = ['width', 'height'].map(name => style.getPropertyPriority(name) ? style[name] : null);
  const by = word => {
    if (wants[word] === undefined) set('width', hasWidth ? null : word), set('height'), wants[word] = parseFloat(looks.width) || 0;
    return wants[word];
  };
  const measure = width => {
    set('width', width !== undefined ? Math.max(width, 0) + 'px' : hasWidth ? null : by('max-content') + 'px');
    set('height');
    const [w, h] = sizeOf(el);
    return { $width: w, $height: h };
  };
  // Whether its limits, or its padding and border, can make it higher or lower than the program says.
  const isLimited = height => !/^(auto|0px)$/.test(looks.minHeight) || looks.maxHeight !== 'none'
    || height < ['paddingTop', 'paddingBottom', 'borderTopWidth', 'borderBottomWidth'].reduce((sum, name) => sum + parseFloat(looks[name]), 0);
  const child = {
    $width: 0,
    $height: 0,
    $place(x, y, width, height) {
      const size = measure(width);
      if (height !== undefined) {
        set('height', (size.$height = Math.max(height, 0)) + 'px');
        if (isLimited(size.$height)) size.$height = sizeOf(el)[1];
      }
      // NaN is no place.
      style.insetInline = (x || 0) + 'px auto';
      // The sides are those of the child, and its place is from where the children begin.                                   //?WAYS
      if (isMirrored(el) !== isMirrored(el.parentNode)) style.insetInline = `auto ${x || 0}px`;   //?WAYS
      style.top = (y || 0) + 'px';
      child.$width = size.$width;
      child.$height = size.$height;
      child._placed = true;
    },
    $measure: measure,
    get $natural_width() { return by('max-content') },
    get _least() { return by('min-content') },
    // As large as it was, so that what scrolls in it stays where it is until it is placed again.
    _leave() { set('width', last[0]), set('height', last[1]) },
    _el: el,
    _placed: false,
  };
  return child;
};
/** The size of the content box. */
export const roomIn = el => {
  const s = getComputedStyle(el), side = (size, names) => Math.max(0, names.reduce((sum, name) => sum - parseFloat(s[name]), parseFloat(size) || 0));
  return [side(s.width, ['paddingLeft', 'paddingRight', 'borderLeftWidth', 'borderRightWidth']), side(s.height, ['paddingTop', 'paddingBottom', 'borderTopWidth', 'borderBottomWidth'])];
};
/**
 * Runs `arrange(children, limits)` when it has to: when the space that there is changes, when something in a child does, and when the function that this
 * gives is called, because something that the program reads has changed. `fixed` is 1 when nothing around it asks how wide the content is, 2 when the height comes from outside, 3 for both.
 */
export const arranging = (el, fixed, arrange) => {
  let width, height, sizes = new Map;
  const run = () => {
    if (!el.isConnected) return;
    // To measure a child takes its height away for a moment, which leaves what scrolls in it at its start. What scrolls around it has less to scroll then.
    const scrolls = [...el.querySelectorAll('.Sy,.Sx,.Sb')];
    for (let n = el.parentElement; n; n = n.parentElement) scrolls.push(n);
    const scrolled = scrolls.filter(n => n.scrollTop || n.scrollLeft).map(n => [n, n.scrollLeft, n.scrollTop]);
    const style = el.style, all = Array.from(el.children, childOf), widest = f => Math.max(0, ...all.map(f));
    const go = (w, h) => {
      for (const c of all) c._placed = false, c.$width = c.$height = 0;
      return arrange(all, { $width: w, $height: h });
    };
    const room = () => { [width, height] = roomIn(el) };
    if (!(fixed & 1)) {
      const wide = go(UNLIMITED, UNLIMITED).$width, least = getComputedStyle(el).overflowX === 'clip' ? 0 : widest(c => c._least);
      style.gridTemplateColumns = `minmax(${least}px,${wide < UNLIMITED / 2 ? Math.max(wide, least) : widest(c => c.$natural_width)}px)`;
    }
    style.gridTemplateRows = '0';
    room();
    let own;
    if (!(fixed & 2)) {
      own = Math.max(0, go(width, UNLIMITED).$height);
      // As high as there is room: then the highest child counts, and all are placed again in that.
      const ends = own < UNLIMITED / 2;
      if (!ends) own = widest(c => c._placed ? c.$measure(c.$width).$height : 0);
      style.gridTemplateRows = own + 'px';
      room();
      if (!ends) own = undefined;
    }
    if (own === undefined || Math.abs(own - height) > .1) go(width, height);
    for (const c of all) c._placed || c._leave(), c._el.style.visibility = c._placed ? '' : 'hidden';
    for (const [n, left, top] of scrolled) if (n.scrollTop !== top || n.scrollLeft !== left) n.scrollTo({ left, top, behavior: 'instant' });
    for (const c of all) sizes.set(c._el, sizeOf(c._el));
    width = el.offsetWidth;
    height = el.offsetHeight;
  };
  const isOther = child => {
    const [w, h] = sizeOf(child), [oldW, oldH] = sizes.get(child) || [];
    return Math.abs(oldW - w) > .1 || Math.abs(oldH - h) > .1;
  };
  const hasOther = () => el.offsetWidth !== width || el.offsetHeight !== height;
  const observer = new ResizeObserver(entries => {
    if (entries.some(({ target }) => target === el ? hasOther() : isOther(target))) turnInFrame(run);
  });
  const observe = () => { for (const child of el.children) observer.observe(child) };
  observer.observe(el);
  const changes = new MutationObserver(() => { turn(run), observe() });
  // What the observers say in the end.                                                              //?LOOKED
  el._arrange = () => (changes.takeRecords().length || hasOther() || [...el.children].some(isOther)) && (turn(run), observe(), true);   //?LOOKED
  changes.observe(el, { subtree: true, childList: true, characterData: true, attributeFilter: ['class', 'dir'] });
  const again = () => now._first.push([0, run]);
  again();
  now._first.push([0, observe]);
  return again;
};
