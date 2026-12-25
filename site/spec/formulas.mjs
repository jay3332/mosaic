// Makes the formulas that Typst writes smaller, and lets long ones go on in the next line.

import { element, is, text, walk } from './tree.mjs';

// The sign that `code` in `notation.typ` puts in front of program text.
const PROGRAM = '\u{E000}';
// Between these a line may end, as in a printed text. A long group in brackets is opened for the same reason.
const RELATIONS = new Set([...'=≠<>≤≥∈⊢⊣:,;⇒⇐⇓⟶→↦⩽∼≃⇝+−·∧∨∪']);
const LONG = 20;
const PIECE = 7;

/** Changes all formulas in a list of nodes. */
export function tidyFormulas(nodes) {
  walk(nodes, node => {
    if (is(node, 'math')) tidy(node);
  });
  divideIn(nodes);
  keepSigns(nodes);
}

function tidy(math) {
  walk([math], node => {
    // `<mi>a</mi>` is shown in italics by itself. The letters that Typst writes are italic ones of their own, U+1D44E for an `a`.
    // They would be copied and searched for as these.
    if (is(node, 'mi') && node.children.length === 1) node.children = [plainLetter(node.children[0])];
    if (is(node, 'mtext') && text(node).startsWith(PROGRAM)) node.children = [element('code', {}, text(node).slice(PROGRAM.length))];
    for (const name of ['lspace', 'rspace', 'width']) {
      if (node.attrs[name]) node.attrs[name] = node.attrs[name].replace(/^(\d*\.\d+)(?=em$)/, number => String(+(+number).toFixed(3)));
    }
    node.children = node.children.filter(child => !is(child, 'mrow') || child.children.length > 0).map(primeBeside);
  });
  walk([math], tellWords);
}

/** `x′` as an exponent would be raised twice, since the sign in the fonts is raised already. So it stands beside the letter. */
function primeBeside(node) {
  const parts = node.children;
  if (!(is(node, 'msup') || is(node, 'msubsup')) || !is(parts.at(-1), 'mo') || !/^[′″‴]$/.test(text(parts.at(-1)))) return node;
  const base = is(node, 'msup') ? parts[0] : element('msub', {}, parts.slice(0, 2));
  return element('mrow', {}, [base, parts.at(-1)]);
}

/**
 * In MathML a text counts as space. In `low + high`, `+` would then be all there is, and get no space beside it. So the texts of such
 * a row are names instead, and a sign after a text is told that it stands between two things.
 */
function tellWords(row) {
  const parts = row.children.filter(child => !is(child, 'mspace'));
  const isText = node => is(node, 'mtext');
  const signs = parts.filter(node => !isText(node));
  if (signs.length === 1 && is(signs[0], 'mo') && parts.length > 1) {
    for (const node of parts.filter(isText)) {
      // A name can't contain an element, so program text stays as it is.
      if (typeof node.children[0] !== 'string') continue;
      node.tag = 'mi';
      if ([...text(node)].length === 1) node.attrs.mathvariant = 'normal';
    }
  } else if (is(signs[0], 'mo') && signs[0] !== parts[0] && '+−±|'.includes(text(signs[0]))) {
    signs[0].attrs.form = 'infix';
  }
}

const ITALIC = [[0x1d434, 0x1d467], [0x210e, 0x210e], [0x1d6e2, 0x1d6f2], [0x1d6f4, 0x1d714]];

function plainLetter(letter) {
  const code = letter.codePointAt(0);
  const italic = String.fromCodePoint(code) === letter && ITALIC.some(([from, to]) => code >= from && code <= to);
  return italic ? letter.normalize('NFKC') : letter;
}

/** Browsers don't break formulas in a line, and a long one would be wider than a phone. So it becomes several, with places for a break. */
function divideIn(nodes) {
  for (let i = 0; i < nodes.length; i++) {
    const node = nodes[i];
    if (typeof node === 'string') continue;
    if (!is(node, 'math')) {
      divideIn(node.children);
    } else if (node.attrs.display !== 'block' && text(node).length > LONG) {
      const pieces = divide(node).flatMap((piece, n) => (n ? [element('wbr'), piece] : [piece]));
      nodes.splice(i, 1, ...pieces);
      i += pieces.length - 1;
    }
  }
}

function divide(math) {
  const flat = node => (is(node, 'mrow') && text(node).length > LONG ? node.children.flatMap(flat) : [node]);
  const parts = math.children.flatMap(flat);
  const pieces = [[]];
  let length = 0;
  parts.forEach((part, i) => {
    pieces.at(-1).push(part);
    length += text(part).length;
    const rest = parts.slice(i + 1).map(text).join('').length;
    const last = is(part, 'mspace') ? parts[i - 1] : part;
    const breaks = (is(last, 'mo') && RELATIONS.has(text(last)) && !is(parts[i + 1], 'mspace')) || (is(part, 'mspace') && is(last, 'mtext'));
    if (!breaks || length < PIECE || rest < PIECE) return;
    // At the end of a row, a sign such as `−` would count as one that stands behind its operand.
    if (is(last, 'mo')) last.attrs.form = 'infix';
    pieces.push([]);
    length = 0;
  });
  return pieces.map(children => element('math', { ...math.attrs }, children));
}

/** A line may end next to a formula, also before a comma or after a bracket that belongs to it. This keeps them together. */
function keepSigns(nodes) {
  for (let i = 0; i < nodes.length; i++) {
    const node = nodes[i];
    if (typeof node === 'string') continue;
    if (!is(node, 'math')) {
      keepSigns(node.children);
      continue;
    }
    if (node.attrs.display === 'block') continue;
    const before = typeof nodes[i - 1] === 'string' ? /[([{“‘]*$/.exec(nodes[i - 1])[0] : '';
    const after = typeof nodes[i + 1] === 'string' ? /^[.,;:!?)\]}”’…]*/.exec(nodes[i + 1])[0] : '';
    if (!before && !after) continue;
    if (before) nodes[i - 1] = nodes[i - 1].slice(0, -before.length);
    if (after) nodes[i + 1] = nodes[i + 1].slice(after.length);
    nodes[i] = element('span', { class: 'whole' }, [before, node, after].filter(Boolean));
  }
}
