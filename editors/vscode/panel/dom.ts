// Small helpers for elements. Whatever a program says becomes text, never HTML.

export function get<E extends HTMLElement>(id: string): E {
  const element = document.getElementById(id);
  if (!element) throw new Error(`the page has no #${id}`);
  return element as E;
}

type Child = string | Node | undefined;

export function make<K extends keyof HTMLElementTagNameMap>(
  name: K,
  properties: Partial<HTMLElementTagNameMap[K]> = {},
  ...children: Child[]
): HTMLElementTagNameMap[K] {
  const element = Object.assign(document.createElement(name), properties);
  if (element instanceof HTMLButtonElement) element.type = 'button';
  element.append(...children.filter(child => child !== undefined));
  return element;
}

/** Puts these into a list, if it has others. */
export function fill(select: HTMLSelectElement, options: readonly (readonly [value: string, name: string])[]): void {
  const old = [...select.options];
  if (old.length === options.length && options.every(([value, name], i) => old[i]?.value === value && old[i].text === name)) return;
  select.replaceChildren(...options.map(([value, name]) => make('option', { value }, name)));
}

/** Messages of the compiler have code between backticks. */
export function withCode(text: string): Node[] {
  return text.split(/`([^`]+)`/).map((part, i) => (i % 2 ? make('code', {}, part) : new Text(part)));
}
