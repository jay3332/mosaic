import type { Choices, Prop } from '../../../playground/compiler/index.js';
import type { Chosen } from '../src/messages';
import { fill, make } from './dom';

/** Themes of the library. A program that has none of its own has nothing to choose. */
const PLAIN = ['BaseDark', 'TerminalTheme', 'TerminalThemeDark'];

interface Row {
  readonly control: HTMLInputElement | HTMLSelectElement;
  readonly reset?: HTMLButtonElement;
}

/** The form with what can be chosen for one program: the properties of its component, and theme, language and stand-ins. */
export class ChoicesForm {
  readonly #form: HTMLElement;
  readonly #choose: (chosen: Partial<Chosen>) => void;
  readonly #rows = new Map<string, Row>();
  /** What the rows are for. Others are only made if it is different, so that nobody loses the place while writing. */
  #made = '';
  #component = '';
  #chosen: Chosen = {};

  constructor(form: HTMLElement, choose: (chosen: Partial<Chosen>) => void) {
    this.#form = form;
    this.#choose = choose;
    form.addEventListener('submit', event => event.preventDefault());
  }

  /** The next choice can come before the program has this one. */
  #change(what: Partial<Chosen>): void {
    this.#chosen = { ...this.#chosen, ...what };
    this.#choose(what);
  }

  /** Whether there is something to choose. */
  show(component: string | null, choices: Choices, wrong: readonly { name: string; why: string }[], chosen: Chosen): boolean {
    this.#chosen = chosen;
    this.#component = component ?? '';
    // Nobody can write a function.
    const props = choices.props.filter(prop => prop.value !== undefined);
    const { languages, services } = choices;
    const themes = choices.themes.filter(theme => !PLAIN.includes(theme));
    const made = JSON.stringify([component, themes, languages, services, props.map(({ name, type, kind, options }) => [name, type, kind, options])]);
    if (made !== this.#made) {
      this.#made = made;
      this.#rows.clear();
      this.#form.replaceChildren();
      for (const prop of props) this.#addProp(prop);
      if (themes.length > 1) this.#addList('theme', 'Theme', 'As the app says', themes, theme => ({ theme }));
      if (languages.length > 1) this.#addList('locale', 'Language', 'As the editor', languages, locale => ({ locale }));
      for (const { name, by } of services) {
        this.#addList(`with ${name}`, name, 'Not chosen', by, player => ({ with: changed(this.#chosen.with, name, player) }));
      }
    }
    for (const prop of props) this.#setProp(prop, wrong.find(({ name }) => name === prop.name)?.why);
    this.#setList('theme', chosen.theme);
    this.#setList('locale', chosen.locale);
    for (const { name } of services) this.#setList(`with ${name}`, chosen.with?.[name]);
    return this.#rows.size > 0;
  }

  #add(key: string, name: string, about: string, row: Row): void {
    this.#rows.set(key, row);
    row.control.title = about;
    row.control.ariaLabel = name;
    this.#form.append(make('label', {}, make('span', { title: about }, name), row.control), row.reset ?? make('span'));
  }

  #addList(key: string, name: string, first: string, others: readonly string[], change: (value: string | undefined) => Partial<Chosen>): void {
    const control = make('select', { onchange: () => this.#change(change(control.value || undefined)) });
    fill(control, [['', first], ...others.map(other => [other, other] as const)]);
    this.#add(key, name, '', { control });
  }

  #setList(key: string, value: string | undefined): void {
    const control = this.#rows.get(key)?.control;
    if (!control) return;
    control.value = value ?? '';
    // It was chosen for another program, which has it.
    if (control instanceof HTMLSelectElement && control.selectedIndex < 0) control.value = '';
  }

  #addProp(prop: Prop): void {
    const { name, kind, type, options = [] } = prop;
    const give = (value: unknown) => {
      const { props } = this.#chosen;
      this.#change({ props: changed(props, this.#component, changed(props?.[this.#component], name, value)) });
    };
    let control: Row['control'];
    if (kind === 'case') {
      const list = make('select', { onchange: () => give(list.value) });
      fill(list, options.map(option => [option, option]));
      control = list;
    } else {
      const field = make('input', { type: kind === 'bool' ? 'checkbox' : kind === 'number' ? 'number' : 'text', spellcheck: false });
      if (kind === 'number' && !/^int/.test(type)) field.step = 'any';
      field.oninput = () => {
        const value = read(field, kind, type);
        field.ariaInvalid = String(value === undefined);
        if (value !== undefined) give(value);
      };
      control = field;
    }
    const reset = make('button', { title: `Take back what was chosen for ${name}`, ariaLabel: `Take back what was chosen for ${name}`, onclick: () => {
      give(undefined);
      control.focus();
    } }, '×');
    this.#add(`prop ${name}`, name, `${name}: ${type}`, { control, reset });
  }

  /** @param why Why it couldn't have the value that was chosen. */
  #setProp({ name, kind, type, value, is_given, is_made_up }: Prop, why: string | undefined): void {
    const { control, reset } = this.#rows.get(`prop ${name}`) ?? {};
    if (!control || !reset) return;
    const isChosen = !!is_given || why !== undefined;
    reset.classList.toggle('unused', !isChosen);
    reset.disabled = !isChosen;
    control.classList.toggle('made-up', !!is_made_up);
    // Somebody is writing there, and `1.` is no worse than `1`.
    if (control !== document.activeElement || kind === 'case' || kind === 'bool' || !is_given) {
      if (kind === 'bool') (control as HTMLInputElement).checked = value === true;
      else control.value = kind === 'json' ? JSON.stringify(value) : String(value ?? '');
      control.ariaInvalid = 'false';
    }
    control.title = why ?? `${name}: ${type}`;
    if (why !== undefined) control.ariaInvalid = 'true';
  }
}

/** With another value for a name, or without it. */
function changed<T>(all: Readonly<Record<string, T>> | undefined, name: string, value: T | undefined): Record<string, T> {
  const { [name]: _, ...others } = all ?? {};
  return value === undefined ? others : { ...others, [name]: value };
}

/** What is in the field, or nothing if it isn't a value. */
function read(field: HTMLInputElement, kind: Prop['kind'], type: string): unknown {
  if (kind === 'bool') return field.checked;
  if (kind === 'text') return field.value;
  if (kind === 'number') return Number.isFinite(field.valueAsNumber) ? field.valueAsNumber : undefined;
  // Quotes are only needed around a text such as `null`.
  if (type === 'string?' && !/^("|null$)/.test(field.value)) return field.value;
  try {
    return JSON.parse(field.value);
  } catch {
    return undefined;
  }
}
