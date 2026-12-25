// Borders that can be moved, with the pointer and with the arrow keys.
import { getItem, setItem } from './keep.js';

/**
 * @param {HTMLElement} border
 * @param {object} options
 * @param {string} options.name Under which its place is kept.
 * @param {() => { at: number, from: number, to: number }} options.look Where it is and where it can be, all in percent of its surroundings.
 * @param {(at: number) => void} options.move
 * @param {() => void} options.reset With a double click.
 */
export const makeSplit = (border, { name, look, move, reset }) => {
  const isUpright = border.ariaOrientation === 'vertical', around = /** @type {HTMLElement} */ (border.parentElement);
  /** @param {number} to @param {boolean} [isKept] */
  const set = (to, isKept = true) => {
    const { from, to: most } = look(), at = Math.round(Math.min(Math.max(to, from), most) * 10) / 10;
    move(at);
    border.ariaValueNow = String(Math.round(at));
    if (isKept) setItem(`split:${name}`, String(at));
  };
  const say = () => {
    const { at, from, to } = look();
    Object.assign(border, { ariaValueNow: String(Math.round(at)), ariaValueMin: String(from), ariaValueMax: String(to) });
  };
  border.addEventListener('pointerdown', event => {
    if (event.button) return;
    border.setPointerCapture(event.pointerId);
    border.classList.add('held');
  });
  border.addEventListener('pointermove', ({ clientX, clientY }) => {
    if (!border.classList.contains('held')) return;
    const { left, top, width, height } = around.getBoundingClientRect();
    set(isUpright ? (clientX - left) / width * 100 : (clientY - top) / height * 100);
  });
  border.addEventListener('lostpointercapture', () => border.classList.remove('held'));
  border.addEventListener('dblclick', () => {
    setItem(`split:${name}`, undefined);
    reset();
    say();
  });
  border.addEventListener('keydown', event => {
    const { at, from, to } = look(), { key } = event;
    const next = key === (isUpright ? 'ArrowLeft' : 'ArrowUp') ? at - 4 : key === (isUpright ? 'ArrowRight' : 'ArrowDown') ? at + 4 : key === 'Home' ? from : key === 'End' ? to : undefined;
    if (next === undefined) return;
    event.preventDefault();
    set(next);
  });
  const kept = Number(getItem(`split:${name}`));
  if (kept) set(kept, false);
  else say();
};
