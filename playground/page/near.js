// Cards next to a line of the editor: always above or below it, never over it.
import { get } from './dom.js';

/** Between a card and the edge of the window. */
const EDGE = 8;
/** Between a card and its line. */
const GAP = 4;

/**
 * Puts a card above or below a line. It is as high as it wants to be, or as there is room.
 * @param {HTMLElement} card It has `position: fixed`, and `--room` in its `max-height`.
 * @param {{ left: number, top: number, bottom: number }} line
 * @param {{ side?: 'above' | 'below', isOnlyThere?: boolean, top?: number }} [options] `side`: where it goes if there is enough room, or in any case with `isOnlyThere`.
 *   `top`: how far up it may go. That is the end of the bar, if nothing is said.
 * @returns {{ isAbove: boolean, isWhole: boolean }} `isWhole`: whether there is enough room for all of it.
 */
export const putNear = (card, line, { side = 'below', isOnlyThere = false, top = get('program').getBoundingClientRect().top + GAP } = {}) => {
  const { style } = card, above = line.top - GAP - top, below = innerHeight - EDGE - line.bottom - GAP;
  style.removeProperty('--room');
  const { width, height } = card.getBoundingClientRect();
  const isAbove = isOnlyThere ? side === 'above' : side === 'above' ? above >= height || above >= below : below < height && above > below, room = Math.max(isAbove ? above : below, 0);
  style.setProperty('--room', `${room}px`);
  style.left = `${Math.max(Math.min(line.left, innerWidth - EDGE - width), EDGE)}px`;
  // It grows away from the line.
  style.top = isAbove ? 'auto' : `${line.bottom + GAP}px`;
  style.bottom = isAbove ? `${innerHeight - line.top + GAP}px` : 'auto';
  return { isAbove, isWhole: room >= height };
};

/** Puts a card beside another one, where there is room for it. Gives whether there is. @param {HTMLElement} card @param {HTMLElement} other @param {number} least */
export const putBeside = (card, other, least) => {
  const { style } = card, { left, right, top, bottom } = other.getBoundingClientRect(), after = innerWidth - EDGE - right - GAP, before = left - EDGE - GAP;
  if (Math.max(after, before) < least) return false;
  const isAfter = after >= least;
  style.setProperty('--width', `${isAfter ? after : before}px`);
  style.left = isAfter ? `${right + GAP}px` : 'auto';
  style.right = isAfter ? 'auto' : `${innerWidth - left + GAP}px`;
  const isHung = other.style.bottom === 'auto';
  style.top = isHung ? `${top}px` : 'auto';
  style.bottom = isHung ? 'auto' : `${innerHeight - bottom}px`;
  style.setProperty('--room', `${isHung ? innerHeight - EDGE - top : bottom - EDGE}px`);
  return true;
};
