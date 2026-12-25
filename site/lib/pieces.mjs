// The pieces of the logo. They are what the site is decorated with: each page has one, and the first page shows by them how far
// Mosaic is.

/** The mark: four columns and three and a half rows, thirteen pieces. The names are those of `pieces.json`. */
export const LOGO = [
  ['violet', 'M0 0h1v1H0z'],
  ['green', 'M1 0l1 1v1L1 1z'],
  ['cyan', 'M0 1h1l1 1v1z'],
  ['indigo', 'M3 1L2 2v1l1-1z'],
  ['orchid', 'M3 0h1v1H3z'],
  ['cyan', 'M3 0L2 1v1l1-1z'],
  ['violet', 'M0 1l.5.5V3L0 2.5z'],
  ['green', 'M.5 1.5L1 2v1.5L.5 3z'],
  ['green', 'M3 1h1L3 2z'],
  ['cyan', 'M3 2l.5-.5V3l-.5.5z'],
  ['violet', 'M4 1l-.5.5V3l.5-.5z'],
  ['indigo', 'M0 2.5l1 1H0z'],
  ['green', 'M4 2.5v1H3z'],
];
const JOINTS = 'M0 1h1M3 1h1M1 0v1M3 0v3.5M1 2v1.5M2 1v2M.5 1.5V3M3.5 1.5V3M1 0l1 1 1-1M1 1l1 1 1-1M0 1l2 2 2-2M0 2.5l1 1M4 2.5l-1 1';
export const COLORS = { violet: '#9A63C5', green: '#52B870', cyan: '#2BC0DE', indigo: '#585ADE', orchid: '#BB69C0' };

/** The logo, small, in its own colors. */
export function mark(attributes = 'class=mark aria-hidden=true') {
  const byColor = Object.entries(COLORS).map(([name, color]) => `<path fill="${color}" d="${LOGO.filter(p => p[0] === name).map(p => p[1]).join('')}"/>`);
  return `<svg ${attributes} viewBox="0 0 4 3.5">${byColor.join('')}<path class=seams d="${JOINTS}"/></svg>`;
}

/** The logo as far as it is laid: pieces for which `done(number)` isn't true are faint. */
export function laid(done) {
  return `<svg class="t whole" viewBox="0 0 4 3.5" aria-hidden=true>${LOGO.map(([color, d], i) => `<path class="${color}${done(i) ? '' : ' faint'}" d="${d}"/>`).join('')}<path class=joint d="${JOINTS}"/></svg>`;
}

/** The logo cut to a strip, as wide as a phone. */
export const strip = () => `<svg class=strip viewBox="0 .72 4 1.15" preserveAspectRatio="xMidYMid slice" aria-hidden=true>${LOGO.map(([color, d]) => `<path class=${color} d="${d}"/>`).join('')}<path class=joint d="${JOINTS}"/></svg>`;

/** One piece of the logo alone, for a line of a list. */
export function single(number, done) {
  const [color, d] = LOGO[number];
  const points = [];
  let [x, y] = [0, 0];
  for (const [, command, rest] of d.matchAll(/([MmLlHhVvz])([^MmLlHhVvz]*)/g)) {
    const n = (rest.match(/-?(?:\d+\.\d+|\.\d+|\d+)/g) ?? []).map(Number);
    if (command === 'M' || command === 'L') for (let i = 0; i < n.length; i += 2) points.push([(x = n[i]), (y = n[i + 1])]);
    else if (command === 'l') for (let i = 0; i < n.length; i += 2) points.push([(x += n[i]), (y += n[i + 1])]);
    else if (command === 'H') points.push([(x = n[0]), y]);
    else if (command === 'h') points.push([(x += n[0]), y]);
    else if (command === 'V') points.push([x, (y = n[0])]);
    else if (command === 'v') points.push([x, (y += n[0])]);
  }
  const [xs, ys] = [points.map(p => p[0]), points.map(p => p[1])];
  const [left, top] = [Math.min(...xs), Math.min(...ys)];
  const [width, height] = [Math.max(...xs) - left, Math.max(...ys) - top];
  const size = Math.max(width, height);
  const short = n => String(Number(n.toFixed(3)));
  return `<svg viewBox="${[left - (size - width) / 2, top - (size - height) / 2, size, size].map(short).join(' ')}" aria-hidden=true><path class="${color}${done ? '' : ' faint'}" d="${d}"/></svg>`;
}

// Cuts through a floor of large pieces: a band, a chevron, a corner. Each is drawn in a field of three by two and fills its tile.
const CUTS = [
  (a, b) => [[a, 'M-1-2l5 5h-2l-5-5z']],
  (a, b) => [[a, 'M0 0l1.5 1.5v1.5L0 1.5z'], [b, 'M3 0L1.5 1.5V3L3 1.5z']],
  (a, b) => [[a, 'M0 0h3L0 3z']],
  (a, b) => [[a, 'M4-1L0 3h-2l4-4z'], [b, 'M6-1L2 3h2l4-4z']],
  (a, b) => [[a, 'M0-1l2 2-2 2h-1.5l2-2-2-2z'], [b, 'M0-1h1.5l2 2-2 2H0l2-2z']],
  (a, b) => [[a, 'M0 0h1.5v3H0z'], [b, 'M1.5 0L4.5 3h-3z']],
];
const NAMES = Object.keys(COLORS);

/** The piece of a page. The same number always gives the same one, and neighbors differ in form and color. */
export function piece(number) {
  const parts = CUTS[number % CUTS.length](NAMES[(number * 2 + 2) % 5], NAMES[(number * 2 + 3 + (number % 3)) % 5]);
  return `<svg class="t piece" viewBox="0 0 3 2" preserveAspectRatio="xMidYMid slice" aria-hidden=true>${parts.map(([color, d]) => `<path class="${color} cut" d="${d}"/>`).join('')}</svg>`;
}
