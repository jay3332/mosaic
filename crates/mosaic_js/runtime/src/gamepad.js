// Gamepads, as `pad_port` in std/core/gamepad.mos asks for them. What happens to one is the library's `PadNews`, whose `what` is a case of `PadChange`:
// 0 came, 1 gone, 2 down, 3 up, 4 unsupported, 5 refused. Buttons are the numbers of the browsers' standard layout, and 17 to 20 are the left stick when it points
// up, down, left or right.
import { focusNear, stopsIn } from './focus.js';
import { frontLayers } from './layer.js';
import { scrollFor } from './scroll.js';
import { wait } from './task.js';

/**
 * `_known`: those that the program has heard of, by the browser's number: `{ _number, _id, _held, _to }`, with one bit for each button that is down, and where
 * the left stick points, or 0. `_news`: what it hears with its next calls. `_isOff`: the browser has said that there are none here.
 */
export const pads = { _known: new Map, _news: [], _isOff: false };
export const padNews = (what, pad = 0, code = 0, name = '', canRumble = false) => ({ $what: what, $pad: pad, $code: code, $name: name, $can_rumble: canRumble });
/** Those that are connected. Pages inside of others may need to be allowed to ask, and some browsers have none on pages without `https`. */
export const padsHere = () => {
  try {
    return [...navigator.getGamepads()].filter(pad => pad?.connected);
  } catch {
    return;
  }
};
/** The cases of `PadKind`: 0 xbox, 1 playstation, 2 nintendo, 3 other. Browsers write the numbers of the maker in the name, each in its way. */
export const padKind = id => /vendor: 054c|^0?54c-|playstation|dualshock|dualsense/i.test(id) ? 1 : /vendor: 057e|^0?57e-|nintendo|joy-con/i.test(id) ? 2
  : /vendor: 045e|^0?45e-|xbox|xinput/i.test(id) ? 0 : 3;
export const padName = id => id === 'xinput' ? 'Xbox Controller'
  : id.replace(/^[0-9a-f]{1,4}-[0-9a-f]{1,4}-/i, '').replace(/\s*\([^()]*(standard gamepad|vendor:)[^()]*\)/i, '').replace(/ extended gamepad$/i, '').trim() || 'Gamepad';
/** A trigger counts from the half on. */
export const heldOn = pad => pad.buttons.slice(0, 17).reduce((bits, { pressed, value }, i) => bits | (i === 6 || i === 7 ? value >= .5 : pressed) << i, 0);
/** Where the left stick points. It has to come back a little further before it doesn't. */
export const pointsTo = ([x = 0, y = 0], old) => {
  const across = Math.abs(x), along = Math.abs(y);
  return Math.max(across, along) < (old ? .4 : .5) ? 0 : across > along ? x < 0 ? 19 : 20 : y < 0 ? 17 : 18;
};
/** Notes what is different from the last look. Gives how many are connected. */
export const lookAtPads = () => {
  const { _known: known, _news: news } = pads, here = padsHere();
  if (!here) {
    if (!pads._isOff) pads._isOff = true, news.push(padNews(4));
    return 0;
  }
  known.forEach((old, at) => {
    if (!here.some(pad => pad.index === at && pad.id === old._id)) known.delete(at), news.push(padNews(1, old._number));
  });
  for (const pad of here) {
    let own = known.get(pad.index);
    if (!own) {
      let number = 1;
      while ([...known.values()].some(other => other._number === number)) number++;
      known.set(pad.index, own = { _number: number, _id: pad.id, _held: 0, _to: 0 });
      news.push(padNews(0, number, padKind(pad.id), padName(pad.id), !!pad.vibrationActuator?.playEffect));
    }
    const { _number: number, _held: before, _to: from } = own, held = own._held = heldOn(pad), to = own._to = pointsTo(pad.axes, from);
    for (let i = 0; i < 17; i++) if ((before ^ held) >> i & 1) news.push(padNews(held >> i & 1 ? 2 : 3, number, i));
    if (from !== to) {
      if (from) news.push(padNews(3, number, from));
      if (to) news.push(padNews(2, number, to));
    }
  }
  return here.length;
};
/** What happens next. No event tells of buttons, so while one is connected, this looks once per frame, and only as long as somebody waits. */
export function* nextPad() {
  lookAtPads();
  return pads._news.shift() ?? (yield wait(done => {
    let frame;
    const look = () => {
      cancelAnimationFrame(frame);
      const count = lookAtPads();
      if (pads._news.length) return leave(), done(pads._news.shift());
      if (count) frame = requestAnimationFrame(look);
    };
    const leave = () => {
      cancelAnimationFrame(frame);
      removeEventListener('gamepadconnected', look);
    };
    addEventListener('gamepadconnected', look);
    if (pads._known.size) frame = requestAnimationFrame(look);
    return leave;
  }));
}
/** The gamepad of the browser that has a number of the program, if it is still there. */
export const padBy = number => padsHere()?.find(pad => pads._known.get(pad.index)?._number === number);
export const padAxes = number => {
  const pad = padBy(number), [leftX = 0, leftY = 0, rightX = 0, rightY = 0] = pad?.axes ?? [], pulled = i => pad?.buttons[i]?.value ?? 0;
  return { $left_x: leftX, $left_y: leftY, $right_x: rightX, $right_y: rightY, $left_trigger: pulled(6), $right_trigger: pulled(7), $held: pad ? heldOn(pad) : 0 };
};
/** Browsers take up to five seconds. */
export const shakePad = (number, strong, weak, ms) => {
  padBy(number)?.vibrationActuator?.playEffect?.('dual-rumble', { duration: Math.min(ms, 5000), strongMagnitude: strong, weakMagnitude: weak })?.catch(() => {});
};

/** By the numbers that the library has for them. */
export const PAD_KEYS = ['ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight', 'Enter', 'Escape', 'Tab', 'Tab'];
/** The nearest of some elements on the side of an arrow. What is aside of the way counts twice, and of those that are equally far it is the one in the middle: `distance` in the scene's `by_place.rs`. */
export const nearestOnSide = (list, from, key) => {
  const sidesOf = el => {
    const { left, right, top, bottom } = el.getBoundingClientRect(), along = key < 2 ? [top, bottom] : [left, right];
    return [...key % 2 ? along : [-along[1], -along[0]], ...key < 2 ? [left, right] : [top, bottom]];
  };
  const [a, b, c, d] = sidesOf(from), gap = (a, b, c, d) => Math.max(a - d, c - b, 0);
  let best, least = Infinity;
  for (const el of list) {
    const [e, f, g, h] = sidesOf(el), far = gap(a, b, e, f) + 2 * gap(c, d, g, h) + Math.abs(c + d - g - h) / 2000;
    if (e >= (a + b) / 2 && far < least) best = el, least = far;
  }
  return best;
};
/**
 * Presses a key where the focus is and lets it go. True if something has used it. Browsers do nothing by themselves for a key that a program makes, so this does:
 * it follows links, presses buttons, goes on with Tab, and an arrow that nobody uses goes to the nearest view on that side in `roots`, or scrolls.
 */
export const pressForPad = (key, repeated, roots) => {
  const at = () => document.activeElement || document.body, el = at(), name = PAD_KEYS[key];
  const send = (type, repeat) => at().dispatchEvent(new KeyboardEvent(type, { key: name, code: name, shiftKey: key === 7, repeat, bubbles: true, cancelable: true, composed: true }));
  const isUsed = !send('keydown', repeated);
  let does = isUsed;
  if (!isUsed && key === 4 && el === at() && /^(a|button)$/.test(el.localName)) does = true, repeated || el.click();
  send('keyup', false);
  if (does || key === 4 || key === 5) return does;
  const stops = stopsIn(roots), i = stops.indexOf(el);
  const next = key === 6 ? stops[(i + 1) % stops.length] : key === 7 ? stops.at(Math.max(i, 0) - 1) : el === document.body ? stops[0] : nearestOnSide(stops.filter(stop => stop !== el), el, key);
  if (next) {
    focusNear(next, { focusVisible: true });
    if (key > 5) next.select?.();
    return true;
  }
  const [scroll, step] = scrollFor(name) || [];
  scroll?.scrollBy(step);
  return !!scroll;
};
/** `pad_port.type`: in a moment of its own, because views hear of keys outside of a turn. */
export function* typeForPad(key, repeated) {
  return yield wait(done => {
    const id = setTimeout(() => {
      const front = frontLayers();
      done(pressForPad(key, repeated, front[0] ? front : [document.body]));
    });
    return () => clearTimeout(id);
  });
}
