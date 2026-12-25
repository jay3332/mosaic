// Reads and writes the HTML that Typst makes, as a tree: a text is a string, an element is `{ tag, attrs, children }`.
//
// This isn't a reader for any HTML. Typst closes what it opens, and anything else is an error here, so that no page is broken.

const ENTITIES = { amp: '&', lt: '<', gt: '>', quot: '"', apos: "'", nbsp: '\u00a0' };
const EMPTY = new Set(['area', 'base', 'br', 'col', 'embed', 'hr', 'img', 'input', 'link', 'meta', 'source', 'track', 'wbr']);

const decode = text =>
  text.replace(/&(?:#x([0-9a-f]+)|#(\d+)|(\w+));/gi, (all, hex, decimal, name) => {
    if (name && !(name in ENTITIES)) throw new Error(`HTML of the specification: unknown entity ${all}`);
    return name ? ENTITIES[name] : String.fromCodePoint(parseInt(hex ?? decimal, hex ? 16 : 10));
  });
const encode = text => text.replace(/&/g, '&amp;').replace(/</g, '&lt;');

/** An element. `children` can be a single one. */
export const element = (tag, attrs = {}, children = []) => ({ tag, attrs, children: [children].flat() });

/** The children of everything: `parse('<p>a</p>')` is `[{ tag: 'p', … }]`. */
export function parse(html) {
  const top = element('');
  const open = [top];
  const piece = /<!--[^]*?-->|<!doctype[^>]*>|<style>[^]*?<\/style>|<\/([\w-]+)>|<([\w-]+)((?:\s+[\w:-]+(?:="[^"]*")?)*)\s*(\/?)>|[^<]+/giy;
  while (piece.lastIndex < html.length) {
    const at = piece.lastIndex;
    const match = piece.exec(html);
    if (!match) throw new Error(`HTML of the specification: can't read ${JSON.stringify(html.slice(at, at + 60))}`);
    const [all, closed, tag, attrs, alone] = match;
    if (closed) {
      const last = open.pop();
      if (last.tag !== closed) throw new Error(`HTML of the specification: <${last.tag}> is closed by </${closed}>`);
    } else if (tag) {
      const node = element(tag);
      for (const [, name, value] of attrs.matchAll(/([\w:-]+)(?:="([^"]*)")?/g)) node.attrs[name] = decode(value ?? '');
      open.at(-1).children.push(node);
      if (!alone && !EMPTY.has(tag)) open.push(node);
    } else if (all[0] !== '<') {
      open.at(-1).children.push(decode(all));
    }
  }
  if (open.length > 1) throw new Error(`HTML of the specification: <${open.at(-1).tag}> isn't closed`);
  return top.children;
}

export function write(node) {
  if (typeof node === 'string') return encode(node);
  if (Array.isArray(node)) return node.map(write).join('');
  const attrs = Object.entries(node.attrs).map(([name, value]) => ` ${name}="${encode(value).replace(/"/g, '&quot;')}"`).join('');
  if (EMPTY.has(node.tag)) return `<${node.tag}${attrs}>`;
  // Only the elements of formulas may be closed like this.
  if (node.tag === 'mspace') return `<mspace${attrs}/>`;
  return `<${node.tag}${attrs}>${write(node.children)}</${node.tag}>`;
}

/** The text in a node or a list of them. */
export const text = node => (typeof node === 'string' ? node : (node.children ?? node).map(text).join(''));

/** Whether a node is this element, with this class if there is one. */
export const is = (node, tag, name) =>
  node?.tag === tag && (name === undefined || (node.attrs.class ?? '').split(' ').includes(name));

/** Every element in a list of nodes, from the outside in. The visitor may change the children of what it gets. */
export function walk(nodes, visit) {
  for (const node of [...nodes]) {
    if (typeof node === 'string') continue;
    visit(node);
    walk(node.children, visit);
  }
}
