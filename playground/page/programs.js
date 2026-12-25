// The programs to choose from: those that somebody has written here, small ones for one idea each, and larger ones.
import { get, icon, make, setIcon, withCode } from './dom.js';
import { getPrograms } from './keep.js';
import { examples } from '../made/programs.js';

/** @typedef {{ name: string, title: string, about: string, text: string, isSmall: boolean }} Example */

export class ProgramMenu {
  #menu = get('programs');
  #button = get('programs-button');

  /**
   * @param {object} asks
   * @param {(example: Example) => void} asks.open
   * @param {(id: string) => void} asks.openKept
   * @param {(id: string) => void} asks.drop
   * @param {() => void} asks.empty
   * @param {() => { id?: string, example?: string }} asks.now
   */
  constructor(asks) {
    this.asks = asks;
    this.#menu.addEventListener('beforetoggle', (/** @type {any} */ { newState }) => {
      if (newState === 'open') this.#fill();
    });
    this.#menu.addEventListener('toggle', (/** @type {any} */ { newState }) => {
      const isOpen = newState === 'open';
      this.#button.ariaExpanded = String(isOpen);
      if (isOpen) (this.#menu.querySelector('[aria-current=true]') ?? this.#menu.querySelector('button'))?.focus();
      setIcon(this.#button, isOpen ? 'chevron_up' : 'chevron_down');
    });
    this.#menu.addEventListener('keydown', (/** @type {KeyboardEvent} */ event) => {
      const { key } = event, all = [...this.#menu.querySelectorAll('li > button:first-child')], at = all.indexOf(document.activeElement);
      const next = key === 'ArrowDown' ? at + 1 : key === 'ArrowUp' ? at - 1 : key === 'Home' ? 0 : key === 'End' ? all.length - 1 : undefined;
      if (next === undefined) return;
      event.preventDefault();
      all[(next + all.length) % all.length].focus();
    });
    this.#button.ariaExpanded = 'false';
  }

  close() {
    if (this.#menu.matches(':popover-open')) this.#menu.hidePopover();
  }

  #fill() {
    const now = this.asks.now(), kept = getPrograms();
    /** @param {string} title @param {any[]} items @param {string} [name] */
    const section = (title, items, name = '') => make(`section${name}`, {}, make('h2', {}, title), make('ul', {}, items));
    /** @param {string} title @param {string} about @param {boolean} isNow @param {() => void} open */
    const entry = (title, about, isNow, open) => make('button', { 'aria-current': isNow ? 'true' : undefined, onclick: () => {
      this.close();
      open();
    } }, make('span', {}, title), make('small', {}, withCode(about)));
    /** @param {Example} example */
    const item = example => make('li', {}, entry(example.title, example.about, !now.id && now.example === example.name, () => this.asks.open(example)));
    this.#menu.replaceChildren(
      kept.length ? section('Yours, kept in this browser', kept.map(({ id, title, time, text }) => make('li', {},
        entry(title, `${when(time)}, ${text.split('\n').length} lines`, now.id === id, () => this.asks.openKept(id)),
        make('button.quiet.square.small', { 'aria-label': `Delete ${title}, ${when(time)}`, title: 'Delete', onclick: () => {
          this.asks.drop(id);
          this.#fill();
          this.#menu.querySelector('button')?.focus();
        } }, icon('trash')))), '.yours') : '',
      make('div.columns', {},
        make('div', {}, section('One idea at a time', examples.filter(({ isSmall }) => isSmall).map(item)), section('From the beginning', [make('li', {}, entry('Empty', 'Nothing at all', false, this.asks.empty))])),
        section('Larger programs', examples.filter(({ isSmall }) => !isSmall).map(item))));
  }
}

/** @param {number} time */
export const when = time => {
  const date = new Date(time), days = Math.round((new Date().setHours(0, 0, 0, 0) - new Date(time).setHours(0, 0, 0, 0)) / 864e5);
  const clock = date.toLocaleTimeString('en', { hour: '2-digit', minute: '2-digit', hour12: false });
  return days === 0 ? `Today ${clock}` : days === 1 ? `Yesterday ${clock}` : date.toLocaleDateString('en', { day: 'numeric', month: 'long', year: date.getFullYear() === new Date().getFullYear() ? undefined : 'numeric' });
};
