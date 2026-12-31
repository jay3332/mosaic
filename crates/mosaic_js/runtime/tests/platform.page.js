// The router, `draw`, `layout`, services, and a first screen that is in the HTML.
import * as m from 'mosaic';
import { same, test } from './check.js';
import { frames, listen, page, pause, program, until } from './page.js';

const { mark, turn, child, start } = m;
let log = [];
const taken = () => { const l = log; log = []; return l };

test('router patterns', () => {
  const at = (p, path) => m.route([p], path)?.[1] ?? null;
  same([at('/', '/'), at('/', '/a'), at('/notes', '/notes/'), at('/notes', '/notes?x=1#y'), at('/notes', '/notesx')], [[], null, [], [], null]);
  same([at('/notes/:id', '/notes/a%20b'), at('/notes/:id', '/notes/'), at('/a.b/:x/c/:y', '/a.b/1/c/2?q'), at('/a.b', '/axb'), at('/:x', '/%zz')], [['a b'], null, ['1', '2'], null, null]);
  same([m.route(['/a', '/:x'], '/b'), m.route([], '/') ?? null], [[1, ['b']], null]);
  same([m.route(['/', ['/a/:x', '/b/:x'], '/:y/:x'], '/b/c'), m.route([['/a'], '/b'], '/b'), m.route([[]], '/') ?? null], [[1, ['c', 1]], [1, []], null]);
  same([at('/%3Aa', '/:a'), at('/%3Aa', '/b'), at('/100%25/%2A', '/100%25/*')], [[], null, []]);
  same([at('/über/uns', '/%C3%BCber/uns'), at('/A', '/a'), at('/a', '/a/b'), at('/a/:x', '/a')], [[], null, null, null]);
  same([at('/*rest', '/'), at('/*rest', '/a/b%2Fc?q'), at('/f/:id/*rest', '/f/1/a/b/'), at('/f/*rest', '/f'), at('/f/*rest', '/g/a'), at('/f/:id/*rest', '/f')], [[''], ['a/b/c'], ['1', 'a/b'], [''], null, null]);
});
/** A program with the list of the router, in a history of its own. */
const routed = start => {
  let list, o;
  history.replaceState(null, '', start);
  const { addEventListener: real } = globalThis;
  if (routed.last) removeEventListener('popstate', routed.last);
  globalThis.addEventListener = (type, f) => real(type, routed.last = f);
  program(up => { o = child(up), o._n = document.createElement('div'), list = m.visited(), m.followHistory(o, () => list, v => { if (!routed.holds) list = v, mark(o, 1) }); return o });
  globalThis.addEventListener = real;
  return { list: () => list, go: l => turn(() => { list = l, mark(o, 1) }) };
};
test('a page that is kept stays in the history of the browser', async () => {
  const { list, go } = routed('/start'), all = ['/start', '/a', '/b'];
  go(all.slice(0, 2)), go(all);
  try {
    // Back, two back, and forward: each time the browser returns.
    routed.holds = true;
    for (const by of [-1, -2]) history.go(by), await pause(80), same([list(), history.state, location.pathname], [all, all, '/b'], by);
    // The program goes back all the same, and later forward again.
    routed.holds = false, go(all.slice(0, 2)), await until(() => location.pathname === '/a'), await pause(20);
    routed.holds = true, history.forward(), await pause(80), same([list(), history.state, location.pathname], [all.slice(0, 2), all.slice(0, 2), '/a']);
    routed.holds = false;
    const length = history.length;
    go(all), await until(() => location.pathname === '/b'), await pause(20), same([history.state, history.length], [all, length]);
  } finally { routed.holds = false }
});
test('the history of the browser follows the list of the service, and the other way round', async () => {
  const from = location.href, first = m.currentPlace();
  const { list, go } = routed(first), length = history.length;
  go([first, '/a']), same([location.pathname, history.length], ['/a', length + 1]);
  go([first, '/a', '/b']), go([first, '/a', '/c']), same([location.pathname, history.length, history.state], ['/c', length + 2, [first, '/a', '/c']]);
  history.back(), await until(() => location.pathname === '/a'), await until(() => list().length === 2), same(list(), [first, '/a']);
  history.forward(), await until(() => list().length === 3), same(list(), [first, '/a', '/c']);
  go([first]), await until(() => location.pathname + location.search === first), await pause(50), same([list(), history.state], [[first], [first]]);
  // Twice in a row, the second while the browser is still going back.
  go([first, '/x', '/y']), go([first]), go([first, '/z']), await until(() => location.pathname === '/z'), await pause(50), same([history.state, list()], [[first, '/z'], [first, '/z']]);
  go([first]), await until(() => location.href === from);
});
test('places that are no usual addresses', async () => {
  const home = m.currentPlace(), { list, go } = routed('/a%20b/%C3%BC?q=%20#x');
  same([list(), m.route(['/:x/:y'], list()[0])], [['/a%20b/%C3%BC?q=%20#x'], [0, ['a b', 'ü']]]);
  // The program keeps what it said, whatever the browser makes of it.
  go([...list(), '/ä ö/"<>']), same([list().at(-1), location.pathname, m.route(['/:x/:y'], list().at(-1))], ['/ä ö/"<>', '/%C3%A4%20%C3%B6/%22%3C%3E', [0, ['ä ö', '"<>']]]);
  go(['/start']), await until(() => history.state.length === 1), await pause(20);
  for (const odd of ['//other.example/x', 'https://other.example/', '/100%', '', 'http://[', '/\\x']) {
    go(['/start', odd]), same([history.state, m.now._busy], [['/start', odd], 0], odd), go(['/start']), await until(() => history.state.length === 1), await pause(20);
  }
  go([home]);
});
test('an address that changes only behind the # is one more place', async () => {
  const home = m.currentPlace(), { list, go } = routed('/a');
  go(['/a', '/b']), location.hash = 'one', await until(() => list().length === 3), same([list(), history.state], [['/a', '/b', '/b#one'], ['/a', '/b', '/b#one']]);
  // The same once more replaces the entry.
  const a = document.body.appendChild(document.createElement('a'));
  a.href = '#one', a.click(), await pause(50), same([list(), history.state], [['/a', '/b', '/b#one'], ['/a', '/b', '/b#one']]), a.remove();
  history.back(), await until(() => list().length === 2), same(list(), ['/a', '/b']), go(['/a', '/b', '/c']), same([location.pathname, history.state], ['/c', ['/a', '/b', '/c']]);
  go([home]), await until(() => m.currentPlace() === home);
});
test('links inside the app do not load a page', async () => {
  listen();
  page('<div><a id=in href="/notes/1">in</a><a id=hash href="https://example.com/">out</a></div>', (o, find) => { find('#in')._go = href => log.push(href) });
  same([m.isInternal('/a'), m.isInternal('//a.b'), m.isInternal('https://a.b')], [true, false, false]);
  const a = document.createElement('a');
  m.setLink(a, 'https://a.b/'), same(a.href, 'https://a.b/'), m.setLink(a, 'javascript:x'), same(a.hasAttribute('href'), false);
  const row = document.createElement('div'), states = [];
  for (const href of ['', '/a', '/b', '']) m.setLink(row, href, true), states.push(row.getAttribute('tabindex'));
  row.tabIndex = -1, m.setLink(row, '/a', true), states.push(row.getAttribute('tabindex'));
  same(states, [null, '0', '0', null, '-1']);
  await input('click', ...(r => [r.x + 2, r.y + 5])(document.querySelector('#in').getBoundingClientRect())), await frames(), same(taken(), ['/notes/1']);
});
test('a program below the root of its site', async () => {
  const from = m.currentPlace(), out = [];
  m.site._path = '/shop';
  try {
    history.replaceState(null, '', '/shop'), same(m.currentPlace(), '/');
    history.replaceState(null, '', '/shop/books/3?a=1#b'), same(m.currentPlace(), '/books/3?a=1#b');
    const { list, go } = routed('/books/3?a=1#b');
    go(['/books/3?a=1#b', '/']), same([location.pathname, history.state], ['/shop/', ['/books/3?a=1#b', '/']]);
    go(['/books/3?a=1#b', '/']), history.back(), await until(() => list().length === 1), same([list(), location.pathname], [['/books/3?a=1#b'], '/shop/books/3']);
    listen();
    page('<div><a>in</a></div>', (o, find) => { find('a')._go = place => log.push(place) });
    const a = document.querySelector('main a, body a'), stop = e => { out.push(e.defaultPrevented), e.preventDefault() };
    addEventListener('click', stop);
    m.setLink(a, ' /books/4 '), same(a.getAttribute('href'), '/shop/books/4'), a.click(), same(taken(), ['/books/4']);
    // A link whose address changes can lead out of the program, too.
    m.setLink(a, 'https://example.com/'), a.click(), same([taken(), out], [[], [true, false]]);
    removeEventListener('click', stop);
  } finally {
    m.site._path = '';
    history.replaceState(null, '', from);
  }
});

const color = hex => m.parseColor(hex);
/** A canvas of 100 by 100, and the color at a place in it. */
const drawn = async paint => {
  let again;
  const stage = page('<div><canvas style="width:100px;height:100px;display:block"></canvas></div>', o => { again = m.drawing(o._n.firstChild, paint) }), c = stage.querySelector('canvas');
  await frames(3);
  return { again, c, at: (x, y) => '#' + Array.from(c.getContext('2d').getImageData(x * devicePixelRatio, y * devicePixelRatio, 1, 1).data, x => x.toString(16).padStart(2, '0')).join('') };
};
const box = (x, y, w, h) => ({ $x: x, $y: y, $width: w, $height: h }), p = (x, y) => ({ $x: x, $y: y }), solid = hex => ({ _tag: 0, _0: color(hex) }), stroke = (width, hex) => ({ $width: width, $color: color(hex), $cap: 0, $dash: [] });
test('draw: shapes, strokes, position', async () => {
  const { at } = await drawn((c, size) => {
    same(size, { $width: 100, $height: 100 });
    m.fillRect(c, box(0, 0, 50, 50), solid('#ff0000'), 0), m.fillCircle(c, p(75, 25), 20, solid('#00ff00')), m.strokeLine(c, p(0, 75), p(50, 75), stroke(10, '#0000ff'));
    c.save(), m.moveBy(c, p(50, 50)), m.scaleBy(c, 2), m.turnBy(c, 90), m.fillRect(c, box(0, -20, 10, 10), solid('#123456'), 0), c.restore();
    m.strokeArc(c, p(20, 20), 10, -90, 90, stroke(4, '#ffffff'));
  });
  same([at(10, 40), at(75, 25), at(93, 7), at(25, 75), at(25, 85), at(80, 60), at(27, 13), at(13, 13)], ['#ff0000ff', '#00ff00ff', '#00000000', '#0000ffff', '#00000000', '#123456ff', '#ffffffff', '#ff0000ff']);
});
test('draw: paths, gradients, layers, clips', async () => {
  const stops = [{ $color: color('#000000'), $at: 0 }, { $color: color('#ffffff'), $at: 1 }], { at } = await drawn(c => {
    m.fillPath(c, { $commands: [{ _tag: 0, _0: p(0, 0) }, { _tag: 1, _0: p(40, 0) }, { _tag: 1, _0: p(0, 40) }, { _tag: 4 }] }, solid('#ff0000'));
    m.fillRect(c, box(50, 0, 50, 50), { _tag: 1, _0: 90, _1: stops }, 0);
    m.fillRect(c, box(0, 50, 50, 50), { _tag: 4, _0: [{ _tag: 1, _0: 180, _1: [{ $color: 0, $at: 0 }, { $color: 0, $at: 1 }] }, solid('#00ff00')] }, 0);
    c.save(), m.clipTo(c, box(50, 50, 20, 50), 0), m.fillRect(c, box(50, 50, 50, 50), { _tag: 3, _0: .5, _1: .5, _2: 0, _3: stops }, 0), c.restore();
    const ring = { $commands: [[72, 72, 26], [80, 80, 10]].flatMap(([x, y, w]) => [{ _tag: 0, _0: p(x, y) }, { _tag: 1, _0: p(x + w, y) }, { _tag: 1, _0: p(x + w, y + w) }, { _tag: 1, _0: p(x, y + w) }, { _tag: 4 }]) };
    c.save(), m.clipPath(c, ring, 1), m.fillRect(c, box(70, 70, 30, 30), solid('#0000ff'), 0), c.restore(), m.fillPath(c, { $commands: ring.$commands.slice(5).concat({ _tag: 0, _0: p(82, 82) }, { _tag: 1, _0: p(88, 82) }, { _tag: 1, _0: p(88, 88) }, { _tag: 1, _0: p(82, 88) }, { _tag: 4 }) }, solid('#ff00ff'), 1);
  });
  same([at(10, 10), at(30, 30), at(25, 75), at(98, 60), at(75, 75), at(81, 81), at(85, 85), at(99, 99)], ['#ff0000ff', '#00000000', '#00ff00ff', '#00000000', '#0000ffff', '#ff00ffff', '#00000000', '#00000000']);
  const grey = x => parseInt(at(x, 25).slice(1, 3), 16);
  if (!(grey(52) < 20 && grey(98) > 235 && Math.abs(grey(75) - 128) < 8)) throw Error('gradient ' + [grey(52), grey(75), grey(98)]);
});
test('draw: text, and pictures that load later', async () => {
  const picture = document.createElement('canvas');
  picture.width = picture.height = 4, picture.getContext('2d').fillStyle = '#ff00ff', picture.getContext('2d').fillRect(0, 0, 4, 4);
  const address = picture.toDataURL(), font = { $family: 'system', $size: 20, $weight: 400, $italic: false, $tracking: 0, $ligatures: true };
  let width, times = 0;
  const { at, again, c } = await drawn(c => { times++, width = m.measureText(c, 'mm', font), m.drawText(c, 'mm', p(0, 20), font, color('#000000'), 0), m.coverWith(c, address, box(50, 50, 40, 40)) });
  await until(() => at(70, 70) === '#ff00ffff'), same(width > 20 && width < 50, true);
  const n = times;
  again(), again(), await frames(3), same(times, n + 1), c.style.width = '50px', await frames(3), same([times, c.width], [n + 2, 50 * devicePixelRatio]);
});
test('draw: a picture covers its rectangle, and what sticks out is cut', async () => {
  const wide = document.createElement('canvas'), c = Object.assign(wide, { width: 12, height: 4 }).getContext('2d');
  ['#ff0000', '#00ff00', '#0000ff'].forEach((color, i) => { c.fillStyle = color, c.fillRect(i * 4, 0, 4, 4) });
  const { at } = await drawn(c => m.coverWith(c, wide.toDataURL(), box(20, 20, 40, 40)));
  await until(() => at(40, 40) !== '#00000000'), same([at(32, 40), at(48, 40), at(15, 40), at(65, 40)], ['#00ff00ff', '#00ff00ff', '#00000000', '#00000000']);
});
test('draw: many parts of one picture', async () => {
  // Red and blue, and below them green and white.
  const sheet = m.pixelsOf([255, 0, 0, 255, 0, 0, 255, 255, 0, 255, 0, 255, 255, 255, 255, 255], 2);
  const sprite = (rect, more) => ({ $rect: rect, $part: undefined, $mirrored: false, $rotate: 0, $opacity: 1, $tint: 0xffffffff, ...more }), part = n => box(n % 2, n >> 1, 1, 1);
  const [red, blue, green, white, none] = ['#ff0000ff', '#0000ffff', '#00ff00ff', '#ffffffff', '#00000000'];
  let { at } = await drawn(c => {
    m.drawSprites(c, sheet, [0, 1, 2, 3].map(n => sprite(box(n * 20, 0, 20, 10), { $part: part(n) })), true);
    // Later ones cover earlier ones, and nothing is where the sheet has nothing.
    m.drawSprites(c, sheet, [sprite(box(0, 20, 20, 20)), sprite(box(10, 20, 10, 20), { $part: part(3), $tint: 0x00ffffff }), sprite(box(0, 20, 20, 20), { $part: box(2, 0, 1, 1) }), sprite(box(0, 20, 20, 20), { $opacity: 0 })], false);
    m.drawSprites(c, sheet, [sprite(box(30, 20, 20, 20), { $mirrored: true }), sprite(box(60, 20, 20, 20), { $rotate: 90 }), sprite(box(0, 60, 20, 20), { $rotate: -90, $mirrored: true })], false);
    c.save(), m.moveBy(c, p(50, 60)), m.turnBy(c, 90), m.clipTo(c, box(0, 0, 10, 20), 0), m.drawSprites(c, sheet, [sprite(box(0, 0, 20, 20))], false), c.restore();
    m.drawSprites(c, sheet, [sprite(box(70, 60, 20, 20), { $part: part(0), $rotate: 45 })], true), m.drawSprites(c, sheet, [], true);
    // An angle that is no number turns nothing, and a place that is none has nothing.
    m.drawSprites(c, sheet, [sprite(box(90, 0, 10, 10), { $part: part(0), $rotate: NaN }), sprite(box(NaN, 90, 10, 10)), sprite(box(0, 90, Infinity, 10))], false);
  });
  // No color of a neighbor at the edges, though it is enlarged.
  same([0, 19, 20, 39, 40, 59, 60, 79, 81].map(x => at(x, 5)), [red, red, blue, blue, green, green, white, white, none]);
  const corners = (x, y) => [at(x + 2, y + 2), at(x + 17, y + 2), at(x + 2, y + 17), at(x + 17, y + 17)];
  same([corners(0, 20), corners(30, 20), corners(60, 20)], [[red, '#00ffffff', green, '#00ffffff'], [blue, red, white, green], [green, red, white, blue]]);
  // Mirrored first and then turned; and turned with the canvas, which cuts off the lower half.
  same([corners(0, 60), corners(30, 60)], [[red, green, blue, white], [green, red, none, none]]);
  same([at(80, 70), at(80, 57), at(71, 61), at(88, 78)], [red, red, none, none]);
  same([at(91, 1), at(98, 8), at(0, 95), at(50, 95)], [red, red, none, none]);
  // One color with half of its opacity shows where two overlap, and where there is a gap.
  for (const smooth of [true, false]) {
    ({ at } = await drawn(c => { m.moveBy(c, p(-3.3, -2.9)), m.scaleBy(c, 2.7), m.drawSprites(c, sheet, Array.from({ length: 1600 }, (_, n) => sprite(box(n % 40, Math.floor(n / 40), 1, 1), { $part: part(0), $opacity: .5 })), smooth) }));
    same(new Set(Array.from({ length: 900 }, (_, n) => at(n % 30, Math.floor(n / 30)))).size, 1);
  }
});
test('draw: text without ligatures', () => {
  const drawn = (text, align, ligatures) => {
    const out = [], c = { canvas: document.body, measureText: t => ({ width: t.length * 10 }), fillText: (t, x) => out.push(t, x) }, font = { $family: 'system_mono', $size: 20, $weight: 400, $italic: false, $tracking: 0, $ligatures: ligatures };
    m.drawText(c, text, p(100, 20), font, color('#000000'), align);
    return [out, m.measureText(c, text, font)];
  };
  same(drawn('a != b', 0, true), [['a != b', 100], 60]);
  same(drawn('a != b', 0, false), [['a !', 100, '= b', 130], 60]);
  same(drawn('a != b', 1, false), [['a !', 70, '= b', 100], 60]);
  same(drawn('a != b', 2, false), [['a !', 40, '= b', 70], 60]);
  same(drawn('fine -->', 0, false), [['f', 100, 'ine -', 110, '-', 160, '>', 170], 80]);
  same([drawn('plain', 1, false), drawn('א != ב', 0, false)[0], drawn('a != ב', 0, false)[0]], [[['plain', 100], 50], ['א != ב', 100], ['a != ב', 100]]);
});
test('draw: a text has its own direction, and the sides of the page', () => {
  const font = { $family: 'system', $size: 20, $weight: 400, $italic: false, $tracking: 0, $ligatures: true };
  const drawn = (text, align, ligatures = true) => {
    const c = { canvas: document.body, measureText: t => ({ width: t.length * 10 }), fillText: (t, x) => { c.x ??= x } };
    m.drawText(c, text, p(100, 20), { ...font, $ligatures: ligatures }, color('#000000'), align);
    return [c.direction, c.textAlign, c.x];
  };
  const texts = ['Hello!', '(שלום) a', '١٢ a', '+12%', '\u200f12', '«Да»'];
  const directions = () => texts.map(text => drawn(text, 0)[0]);
  same(directions(), ['ltr', 'rtl', 'ltr', 'ltr', 'rtl', 'ltr']);
  same([0, 1, 2, 3].map(align => drawn('שלום', align)[1]), ['left', 'center', 'right', 'left']);
  document.dir = 'rtl';
  try {
    same(directions(), ['ltr', 'rtl', 'ltr', 'ltr', 'rtl', 'ltr']);
    same([0, 1, 2, 3].map(align => drawn('Hello', align)[1]), ['right', 'center', 'left', 'right']);
    same([0, 2].map(align => drawn('a != b', align, false)[2]), [40, 100]);
  } finally {
    document.dir = '';
  }
});
test('draw: the picture fills what is inside of the padding and the border', async () => {
  let size;
  const stage = page('<div><canvas style="box-sizing:border-box;width:100px;height:60px;padding:5px 10px 15px 20px;border:1px solid"></canvas></div>', o => { m.drawing(o._n.firstChild, (c, s) => { size = s }) }), c = stage.querySelector('canvas');
  await frames(3), same([size, c.width, c.height], [{ $width: 68, $height: 38 }, 68 * devicePixelRatio, 38 * devicePixelRatio]);
});

// What the generator writes for a `layout` and its children.
const placed = 'position:relative;display:grid', inside = 'position:absolute;grid-area:1/1';
const placeOf = n => [n.offsetLeft, n.offsetTop, n.offsetWidth, n.offsetHeight];
test('layout: places children, and again when something changes', async () => {
  let again, gap = 10, o, limits;
  const stage = page(`<div style="width:300px"><div style="${placed};padding:5px"><p style="${inside}">first words</p><p style="${inside}">second</p></div></div>`, p => {
    o = p;
    again = m.arranging(o._n.firstChild, 1, (children, l) => {
      let y = 0;
      limits = l;
      for (const c of children) c.$place(gap, y, 100), y += c.$height + gap;
      return { $width: 120, $height: y - gap };
    }), o._u = again;
  }), el = stage.firstChild.firstChild;
  const [a, b] = el.children, line = a.offsetHeight;
  same([placeOf(a), placeOf(b), placeOf(el).slice(2)], [[15, 5, 100, line], [15, line + 15, 100, line], [300, 2 * line + 20]]);
  same(limits, { $width: 290, $height: 1000000000 });
  turn(() => { gap = 20, mark(o, 1) }), same(placeOf(b), [25, line + 25, 100, line]);
  a.textContent = 'much longer words that need more lines than one', await 0, same([b.offsetTop, a.offsetHeight > line], [a.offsetHeight + 25, true]);
  const c = document.createElement('p');
  c.style = inside, el.append(c), await 0, same([c.offsetTop, el.offsetHeight], [b.offsetTop + line + 20, c.offsetTop + 5]);
  stage.firstChild.style.width = '200px', await frames(3), same(limits.$width, 190);
});
test('layout: how wide it is among others, and how high', () => {
  const runs = [], at = (outer, own, arrange) => {
    runs.length = 0;
    const stage = page(`<div style="display:flex;${outer}"><div style="${placed};${own}"><b style="${inside};min-width:40px">w w</b><b style="${inside};display:block;width:60px;min-width:60px"></b></div><i style="flex:none;width:100px;height:50px"></i></div>`,
      o => m.arranging(o._n.firstChild, 0, (children, l) => (runs.push([l.$width, l.$height]), arrange(children, l))));
    return placeOf(stage.firstChild.firstChild).slice(2);
  }, all = m.UNLIMITED, rows = (children, l) => ({ $width: Math.min(l.$width, 200), $height: 20 });
  // As wide as it wants to be with all the room, narrower where there is less, never narrower than what its widest child needs.
  same([at('width:500px;align-items:start', '', rows), runs], [[200, 20], [[all, all], [200, all]]]);
  same([at('width:250px;align-items:start', '', rows), runs], [[150, 20], [[all, all], [150, all]]]);
  same(at('width:120px;align-items:start', '', rows), [60, 20]);
  // But one that is cut can be.
  same(at('width:120px;align-items:start', 'overflow:clip', rows), [20, 20]);
  // What takes all the room that there is: as wide as the widest child.
  same(at('width:500px;align-items:start', '', (children, l) => ({ $width: l.$width, $height: 20 })), [60, 20]);
  // And all the height: as high as the highest child, which is told that height in a last run.
  const high = (children, l) => { children[1].$place(0, 0, 60); children[0].$place(0, 0, 40); return { $width: 60, $height: l.$height } };
  const [, line] = at('width:500px;align-items:start', '', high);
  same([line > 0 && line < 100, runs], [true, [[all, all], [60, all], [60, line]]]);
  // Also if it leaves something free.
  same(at('width:500px;align-items:start', '', (children, l) => (high(children, l), { $width: 60, $height: l.$height - 100 })), [60, line]);
  // A height from outside: once more with that.
  same([at('width:500px;align-items:stretch', 'padding:1px', rows), runs], [[202, 50], [[all, all], [200, all], [200, 48]]]);
});
test('layout: a child that is not placed is hidden, and one without a place is at 0', () => {
  const stage = page(`<div style="${placed}"><p style="${inside}">a</p><p style="${inside}">b</p></div>`, o => m.arranging(o._n, 1, ([a]) => { a.$place(NaN, 3, 50); return { $width: 0, $height: a.$height + 3 } })), [a, b] = stage.firstChild.children;
  same([placeOf(a).slice(0, 3), getComputedStyle(a).visibility, getComputedStyle(b).visibility], [[0, 3, 50], 'visible', 'hidden']);
});
test('layout: what scrolls in a child stays where it is, also while the child is not placed', () => {
  let again, shown = 0, o;
  const stage = page(`<div style="width:200px"><div style="${placed}"><div class="Sy" style="${inside};overflow:hidden auto"><p style="height:1000px"></p></div><p style="${inside}">b</p></div></div>`, p => {
    o = p;
    again = m.arranging(o._n.firstChild, 1, all => { all[shown].$place(0, 0, 200, 100); return { $width: 200, $height: 100 } }), o._u = again;
  }), el = stage.firstChild.firstChild.firstChild, show = i => turn(() => { shown = i, mark(o, 1) });
  el.scrollTop = 300, show(0), same(el.scrollTop, 300);
  show(1), same([el.scrollTop, getComputedStyle(el).visibility], [300, 'hidden']);
  show(0), same(el.scrollTop, 300);
  // It is at its end if there is less in it by then.
  show(1), el.firstChild.style.height = '250px', show(0), same(el.scrollTop, 150);
});
test('layout: what scrolls around it stays where it is', () => {
  let again, o;
  const stage = page(`<div style="height:100px;overflow:auto"><div style="${placed}"><p style="${inside}">a</p></div></div>`, p => {
    o = p, again = m.arranging(o._n.firstChild, 1, ([a]) => { a.$place(0, 0, 200, 300); return { $width: 200, $height: 300 } }), o._u = again;
  }), el = stage.firstChild;
  el.scrollTop = 190, turn(() => mark(o, 1)), same(el.scrollTop, 190);
});
test('layout: natural sizes', () => {
  let found;
  page(`<div style="width:300px"><div style="${placed}"><p style="${inside}">some words that are longer</p></div></div>`, o => m.arranging(o._n.firstChild, 1, ([c]) => { const w = c.$natural_width; found = [w > 100, c.$measure(w / 2).$height / c.$measure().$height, (c.$place(0, 0), c.$width) - w]; return { $width: 1, $height: 1 } }));
  same([found[0], found[1] > 1, Math.abs(found[2]) < 1], [true, true, true]);
});

/** Runs an async function to its end. */
const result = make => { program(up => Object.assign(child(up), { _n: document.createElement('div') })); return beside(make) };
/** The same in the program that is there. A new one ends all tasks of the old one, so nothing would come of them. */
const beside = make => new Promise(done => turn(() => start(m.top._root, function* () { done(yield* make()) }())));
const request = (path, more) => ({ $url: location.origin + '/echo/' + path, $method: 0, $headers: new Map([['x-test', 'h']]), $body: m.noBytes, $timeout: 3000, $redirects: true, $most: 1000, ...more });
const bytes = (text, ...more) => Uint8Array.of(...new TextEncoder().encode(text), ...more);
test('http', async () => {
  const ok = await result(() => m.send(request('200', { $method: 1, $body: Uint8Array.of(0, 255, 195, 13) })));
  same([ok._tag, ok._0.$status, ok._0.$body, ok._0.$headers.get('x-method')], [0, 200, bytes('h:', 0, 255, 195, 13), 'POST']);
  const missing = await result(() => m.send(request('404')));
  same([missing._tag, missing._0.$status, missing._0.$body], [0, 404, bytes('h:')]);
  same((await result(() => m.send(request('slow', { $timeout: 50 }))))._0._tag, 1);
  same((await result(() => m.send(request('', { $url: 'http://127.0.0.1:1/' }))))._0._tag, 3);
  same((await result(() => m.send(request('200', { $method: 6 }))))._0.$headers.get('x-method'), 'OPTIONS');
  // The server says each byte of the header as one character.
  same((await result(() => m.send(request('200', { $headers: new Map([['x-test', '日']]) }))))._0.$body, bytes('\u00e6\u0097\u00a5:'));
});
test('http: answers that lead elsewhere', async () => {
  const { _0: there } = await result(() => m.send(request('moved#a')));
  same([there.$status, there.$url], [200, location.origin + '/echo/200?moved']);
  // Without following, a page isn't told more than that there is one.
  same(await result(() => m.send(request('moved#a', { $redirects: false }))), { _tag: 0, _0: { $status: 0, $headers: new Map, $body: m.noBytes, $url: location.origin + '/echo/moved', $took: 0 } });
  same((await result(() => m.send(request('404', { $redirects: false }))))._0.$status, 404);
});
test('http: as many bytes as are wanted', async () => {
  const body = new Uint8Array(200000).fill(7);
  for (const [most, count] of [[1, 1], [70000, 70000], [200001, 200001], [200002, 200002], [300000, 200002]]) {
    const { _0: got } = await result(() => m.send(request('200', { $method: 1, $body: body, $most: most })));
    same([got.$status, got.$body.constructor.name, got.$body.length, got.$body.at(-1)], [200, 'Uint8Array', count, most === 1 ? 104 : 7]);
  }
  same((await result(() => m.send(request('200', { $method: 5 }))))._0.$body, m.noBytes);
});
test('http: cancelling aborts', async () => {
  let o;
  const real = globalThis.fetch;
  globalThis.fetch = (url, options) => { options.signal.addEventListener('abort', () => log.push('aborted')); return real(url, options) };
  program(up => { o = child(up), o._n = document.createElement('div'); return o });
  turn(() => start(o, function* () { yield* m.send(request('slow')) }())), m.kill(o), m.endRemoved(), globalThis.fetch = real, same(taken(), ['aborted']);
});
/** The parts of an answer up to its end, and how it ended. */
const heard = (path, timeout = 3000) => result(function* () {
  const id = m.newAnswer(), all = [], head = yield* m.openAnswer(id, request('', { $url: `${location.origin}/parts/${path}`, $timeout: 3000 }));
  if (head._tag) return head._0._tag;
  for (;;) {
    const { _tag: isOver, _0: part } = yield* m.hearAnswer(id, timeout);
    if (isOver || !part.length) return m.closeAnswer(id), [head._0.$status, head._0.$body.length, all.join(' '), isOver ? part._tag : 'end'];
    all.push(new TextDecoder().decode(part));
  }
});
test('http: parts', async () => {
  same(await heard('all'), [200, 0, 'one two', 'end']), same(await heard('missing'), [404, 0, 'one two', 'end']);
  // It breaks in the middle, and says nothing for too long.
  same(await heard('short'), [200, 0, 'one two', 0]), same(await heard('on', 300), [200, 0, 'one two', 1]);
  same(await result(function* () { return (yield* m.openAnswer(m.newAnswer(), request('slow', { $timeout: 50 })))._0._tag }), 1);
  same(await result(function* () { return (yield* m.openAnswer(m.newAnswer(), request('', { $url: 'http://127.0.0.1:1/' })))._0._tag }), 3);
  same(m.hasAnswer(1000), false), m.closeAnswer(1000);
});
test('http: how much of a body has left', async () => {
  const seen = [], sent = (path, more, timeout = 3000) => result(function* () {
    const id = m.newAnswer(), body = new Uint8Array(2e6).fill(7);
    seen.push(m.leftOf(id));
    const head = yield* m.openAnswer(id, request(path, { $method: 1, $body: body, $timeout: timeout, $most: 1e7, ...more })), left = m.leftOf(id);
    if (head._tag) return m.closeAnswer(id), [head._0._tag, m.counted.size];
    let count = 0;
    for (let part; (part = (yield* m.hearAnswer(id, 3000))._0).length;) count += part.length;
    return m.closeAnswer(id), [head._0.$status, head._0.$url, head._0.$headers.get('x-method'), left, count, m.counted.size];
  });
  same(await sent('200'), [200, location.origin + '/echo/200', 'POST', 2e6, 2000002, 0]), same((await sent('404')).slice(0, 1), [404]), same(seen, [0, 0]);
  // Followed as `fetch` does it, or not at all, and then nothing is known.
  same((await sent('moved', { $method: 3 })).slice(0, 2), [200, location.origin + '/echo/200?moved']), same((await sent('moved', { $redirects: false })).slice(0, 4), [0, location.origin + '/echo/moved', undefined, 0]);
  same(await sent('slow', {}, 300), [1, 0]), same(await sent('', { $url: 'http://127.0.0.1:1/' }), [3, 0]), same(await sent('200', { $most: 1000 }), [3, 0]);
});
test('http: closing an answer closes its connection', async () => {
  let o, id = m.newAnswer(), parts = 0;
  program(up => { o = child(up), o._n = document.createElement('div'); return o });
  turn(() => start(o, function* () {
    yield* m.openAnswer(id, request('', { $url: location.origin + '/parts/on' }));
    for (;;) yield* m.hearAnswer(id, 60000), parts++;
  }()));
  const last = async () => (await fetch('/parts/closed')).text();
  await until(() => parts === 2), same([m.hasAnswer(id), await last()], [true, 'open']);
  turn(m.kill, o), m.closeAnswer(id), same(m.hasAnswer(id), false);
  for (let i = 0; i < 100 && await last() === 'open'; i++) await pause(20);
  same([await last(), parts], ['closed', 2]);
});
test('storage', async () => {
  m.setKept('k', 'v'), same([m.getKept('k'), m.getKept('nothing'), localStorage.getItem('app.main:k')], ['v', undefined, 'v']), m.removeKept('k'), same(m.getKept('k'), undefined);
  // Many changes are written once: soon, when something is read, or when the page is left.
  const real = Storage.prototype.setItem, writes = [];
  Storage.prototype.setItem = function (...a) { writes.push(a.join('=')), real.apply(this, a) };
  m.setKept('k', '1'), m.setKept('j', '1'), m.setKept('k', '2'), same(writes, []), await pause(20), same([writes.splice(0), localStorage.getItem('app.main:k'), m.kept.size], [['app.main:j=1', 'app.main:k=2'], '2', 0]);
  m.setKept('k', '3'), dispatchEvent(new Event('pagehide')), same(localStorage.getItem('app.main:k'), '3'), m.removeKept('k'), same(localStorage.getItem('app.main:k'), '3'), await pause(20), same([localStorage.getItem('app.main:k'), writes.length], [null, 1]);
  // What doesn't fit is ignored, and that can be read at once.
  Storage.prototype.setItem = real, m.setKept('j', 'x'.repeat(2e7)), same(m.getKept('j'), '1'), m.removeKept('j'), same([m.getKept('j'), m.kept.size], [undefined, 0]);
  // A browser that forbids it.
  const { localStorage: own } = globalThis;
  Object.defineProperty(globalThis, 'localStorage', { configurable: true, get() { throw new DOMException('no', 'SecurityError') } });
  m.setKept('k', 'w'), same(m.getKept('k'), 'w'), await pause(20), m.setKept('l', 'z'), same([m.getKept('k'), m.getKept('l')], ['w', 'z']), m.removeKept('k'), same(m.getKept('k'), undefined);
  Object.defineProperty(globalThis, 'localStorage', { configurable: true, value: own }), m.removeKept('l'), await pause(20), same([m.kept.size, own.length], [0, 0]);
});
test('random numbers that are the same everywhere', () => {
  // The example of the specification, and what the interpreter's generator gives for other seeds.
  const next = m.randomFrom(1), int = (low, high) => low + Math.floor(next() * (high - low + 1));
  same(Array.from({ length: 6 }, () => int(1, 6)), [4, 5, 6, 3, 3, 5]);
  const first = seed => m.randomFrom(seed)();
  same([1234567, 0, -1].map(first), [6457827717110365317n, 16294208416658607535n, 16490336266968443936n].map(x => Number(x >> 11n) / 2 ** 53));
});
test('files', async () => {
  same(await result(() => m.readText('nothing.txt')), { _tag: 1, _0: { _tag: 0 } });
  await result(() => m.writeFile('dir/a.txt', 'häßlich', true)), await result(() => m.writeFile('dir/b', Uint8Array.of(255, 0), true));
  // Three at the same time: one of them makes the file.
  const made = await new Promise(done => {
    let o;
    const all = [];
    program(up => { o = child(up), o._n = document.createElement('div'); return o });
    turn(() => ['one', 'two', 'three'].forEach(text => start(o, function* () { all.push(yield* m.writeFile('dir/new', text, false)), all.length === 3 && done(all) }())));
  });
  same(made.map(r => r._tag && r._0._tag).sort(), [0, 3, 3]), same(await result(() => m.readText('dir/new')), { _tag: 0, _0: 'one' }), same(await result(() => m.writeFile('dir', '', false)), { _tag: 1, _0: { _tag: 3 } }), await result(() => m.removeFile('dir/new'));
  same(await result(() => m.readText('dir/a.txt')), { _tag: 0, _0: 'häßlich' }), same(await result(() => m.readBytes('dir/b')), { _tag: 0, _0: Uint8Array.of(255, 0) });
  same([(await result(() => m.readText('dir/b')))._0._tag, await names('dir')], [2, ['a.txt', 'b']]);
  await result(() => m.removeFile('dir/a.txt')), same(await names('dir'), ['b']);
  // A folder isn't removed like a file.
  same([(await result(() => m.removeFile('dir')))._0._tag, await names('dir')], [2, ['b']]), await clean('dir'), same((await result(() => m.fileEntries('dir')))._tag, 1);
});
/** Names in a folder, and a private file system without something. */
const names = async path => (await result(() => m.fileEntries(path)))._0.map?.(file => file.$name);
const clean = async (...all) => {
  const folder = await m.homeFolder();
  for (const name of all) await folder.removeEntry(name, { recursive: true }).catch(() => {});
};
const tagOf = async make => { const r = await result(make); return r._tag ? r._0._tag : 'ok' };
test('parts of files', async () => {
  await result(() => m.writeFile('p/log', 'one\ntwö\nthree', true));
  const part = async (from, to, whole = false) => { const r = await result(() => m.readPartOf('p/log', from, to, whole)); return r._tag ? r._0 : new TextDecoder().decode(r._0) };
  same([await part(0n, 5n), await part(0n, 5n, true), await part(4n, 5n, true), await part(9n, 11n, true)], ['one\nt', 'one\n', 'twö\n', 'three']);
  same([await part(-9n, 3n), await part(9n, 1n << 30n, true), await part(5n << 30n, 6n << 30n), await part(5n, 5n), await part(5n, 2n, true)], ['one', 'three', '', '', '']);
  same((await part(0n, 3n << 30n))._0, 'a part of a file can have 2 GB at most');
  // A line that is longer than what is read at once.
  await result(() => m.writeFile('p/log', 'x'.repeat(150000) + '\nend', true)), same([(await part(1n, 9n, true)).length, (await part(150001n, 150002n, true))], [150000, 'end']);
  await result(() => m.writeFile('p/none', '', true)), same(await tagOf(() => m.readPartOf('p', 0n, 1n, false)), 2), same((await result(() => m.readPartOf('p/none', 0n, 9n, true)))._0, new Uint8Array);
  await clean('p');
});
test('folders, moving and copying', async () => {
  const append = (path, text) => result(() => m.appendFile(path, new TextEncoder().encode(text))), alter = (...a) => tagOf(() => m.alterFiles(...a)), text = async path => (await result(() => m.readText(path)))._0;
  await append('f/a/one', '1'), await append('f/a/one', '2'), same(await text('f/a/one'), '12');
  const file = (await result(() => m.fileEntry('f/x/../a/one')))._0;
  same([file.$path, file.$name, file.$is_folder, file.$size, Math.abs(Date.now() - file.$changed.$ms) < 60000], ['f/x/../a/one', 'one', false, 2n, true]);
  same([await alter(0, 'f/b/c', ''), await alter(0, 'f/b/c', ''), await alter(0, 'f/a/one', ''), await alter(0, 'f/a/one/x', '')], ['ok', 'ok', 3, 2]);
  same((await result(() => m.fileEntries('/f')))._0.map(f => [f.$path, f.$is_folder, f.$size, f.$changed]), [['/f/a', true, 0n, undefined], ['/f/b', true, 0n, undefined]]);
  same([await tagOf(() => m.fileEntries('f/a/one')), await tagOf(() => m.fileEntry('f/a/one/x')), await tagOf(() => m.fileEntry('f/none')), await tagOf(() => m.fileEntry('.'))], [2, 0, 0, 'ok']);
  same([await alter(1, 'f/a', 'f/b'), await alter(2, 'f/a', 'f/a'), await alter(1, 'f/none', 'f/n'), await alter(1, 'f/a', 'f/a/b/a'), await alter(2, 'f/a', 'f/../f/a/c')], [3, 3, 0, 2, 2]);
  same([await names('f'), await names('f/a')], [['a', 'b'], ['one']]);
  same([await alter(2, 'f/a', 'f/new/copy'), await alter(1, 'f/a', 'f/moved'), await alter(1, 'f/moved/one', 'f/two')], ['ok', 'ok', 'ok']);
  same([await names('f'), await names('f/moved'), await text('f/new/copy/one'), await text('f/two')], [['b', 'moved', 'new', 'two'], [], '12', '12']);
  // Over a file.
  await append('f/three', '3'), same([await alter(3, 'f/none', 'f/two'), await alter(3, 'f/three', 'f/b'), await alter(3, 'f/b', 'f/three'), await alter(3, 'f/three', 'f/a/../three')], [0, 3, 3, 'ok']);
  same([await alter(3, 'f/three', 'f/two'), await alter(3, 'f/two', 'f/new/two'), await text('f/new/two')], ['ok', 'ok', '3']);
  same(await names('f'), ['b', 'moved', 'new']), await clean('f');
  // What is still written to a file comes before it is removed.
  const last = beside(() => m.appendFile('f/end', bytes('1')));
  await beside(() => m.removeFile('f/end')), await last, same(await tagOf(() => m.fileEntry('f/end')), 0);
});
test('a file that is different', async () => {
  let o;
  program(up => { o = child(up), o._n = document.createElement('div'); return o });
  const go = steps => new Promise(done => turn(() => start(o, function* () { done(yield* steps()) }())));
  await go(() => m.writeFile('q', 'one', true));
  const file = (await go(() => m.fileEntry('q')))._0, wait = size => go(() => m.fileDiffers('q', true, size, file.$changed.$ms));
  await wait(file.$size + 1n);
  let over = false;
  const waits = wait(file.$size).then(() => over = true);
  await pause(400), same(over, false), await go(() => m.writeFile('q', 'more', true)), await waits, await clean('q');
});
test('files and values that other pages change', async () => {
  const seen = [], other = document.body.appendChild(document.createElement('iframe')).contentWindow, told = new BroadcastChannel(m.ownName('files'));
  let o;
  program(up => { o = child(up), o._n = document.createElement('div'); return o });
  const go = steps => new Promise(done => turn(() => start(o, function* () { done(yield* steps()) }())));
  const wait = name => { go(function* () { yield* name.includes('/') ? m.fileChanged(name) : m.keptChanged(name), seen.push(name) }) };
  // As another page writes: the file, and then the word about it.
  const write = async (name, text) => {
    const file = await (await (await (await m.homeFolder()).getDirectoryHandle('w', { create: true })).getFileHandle(name, { create: true })).createWritable();
    await file.write(text), await file.close(), told.postMessage('w/' + name);
  };
  await go(() => m.writeFile('w/a', 'mine', true)), wait('w/a'), await pause(100), await go(() => m.writeFile('/w/./a', 'mine again', true)), await go(() => m.readText('w/a')), await pause(100), same(seen, []);
  await write('b', 'x'), await pause(100), same(seen, []), await write('a', 'others'), await pause(200), same(seen, ['w/a']);
  // Between two calls, with and without a look at it.
  await write('a', 'more'), await pause(100), wait('w/a'), await pause(200), same(seen, ['w/a', 'w/a']);
  await write('a', 'most'), await pause(100), await go(() => m.readText('w/a')), wait('w/a'), await pause(200), same(seen.length, 2);
  told.postMessage('w'), await pause(200), same(seen.length, 3);
  m.setKept('k', 'mine'), wait('k'), await pause(50), m.setKept('k', 'mine again'), await pause(100), same(seen.length, 3);
  // Another program of the site has the same names for something else.
  other.localStorage.setItem('app.other:k', 'theirs'), await pause(100), same([seen.length, m.getKept('k')], [3, 'mine again']), other.localStorage.removeItem('app.other:k');
  other.localStorage.setItem('app.main:l', '1'), other.localStorage.setItem('app.main:k', 'others'), await pause(200), same([seen.length, m.getKept('k')], [4, 'others']);
  other.localStorage.setItem('app.main:k', 'more'), await pause(100), wait('k'), await pause(100), same([seen.length, m.getKept('k')], [5, 'more']);
  wait('k'), await pause(50), other.localStorage.clear(), await pause(200), same([seen.length, m.getKept('k')], [6, undefined]);
  // It wasn't there when it was read.
  await go(() => m.readText('w/c')), await write('c', 'x'), await pause(100), wait('w/c'), await pause(200), same(seen.length, 7);
  told.close(), other.frameElement.remove(), await clean('w');
});
test('why nothing is stored', async () => {
  const real = console.warn, said = [], seen = [];
  console.warn = line => said.push(line.split(':')[0]);
  program(up => {
    const o = child(up), here = m.follow(o, m.storageHere(), 1, 1);
    return o._n = document.createElement('p'), (o._u = d => { if (d & 1) seen.push(here._v) })(-1), o;
  });
  same(seen, [undefined]);
  // It is known when the browser has said so, and what has read it follows in a turn of its own.
  m.setKept('j', 'x'.repeat(2e7)), same(seen, [undefined]), await pause(20), same([seen.splice(0), said.splice(0)], [[undefined, 0], ['storage.full']]);
  m.setKept('j', 'x'.repeat(2e7)), await pause(20), same([seen, said.splice(0)], [[], ['storage.full']]);
  m.setKept('j', 'fits'), await pause(20), same([seen.splice(0), said], [[undefined], []]);
  // The last write of a turn counts, as where each is written at once.
  m.setKept('i', 'x'.repeat(2e7)), m.setKept('j', 'too'), await pause(20), same([seen, said.splice(0), m.getKept('i')], [[], ['storage.full'], undefined]);
  m.setKept('i', 'x'), m.setKept('j', 'too'), m.setKept('i', 'x'.repeat(2e7)), await pause(20), same([seen.splice(0), said.splice(0)], [[0], ['storage.full']]);
  m.removeKept('i'), await pause(20), same([seen.splice(0), said], [[undefined], []]);
  const { localStorage: own } = globalThis;
  Object.defineProperty(globalThis, 'localStorage', { configurable: true, get() { throw new DOMException('no', 'SecurityError') } });
  m.setKept('k', 'w'), await pause(20), m.setKept('k', 'v'), await pause(20), same([seen.splice(0), said.splice(0), m.getKept('k')], [[1], ['storage.refused'], 'v']);
  // It may still let the page read.
  Object.defineProperty(globalThis, 'localStorage', { configurable: true, value: { getItem: key => own.getItem(key), setItem() { throw new DOMException('no', 'SecurityError') } } });
  m.setKept('j', 'new'), same([m.getKept('j'), m.getKept('k'), own.getItem('app.main:j')], ['new', 'v', 'too']);
  Object.defineProperty(globalThis, 'localStorage', { configurable: true, value: own });
  m.removeKept('j'), await pause(20), same([seen, said, own.getItem('app.main:k'), own.getItem('app.main:j')], [[undefined], [], 'v', null]), m.removeKept('k'), await pause(20);
  console.warn = real;
});
/** One pixel. */
const PNG = Uint8Array.from(atob('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg=='), c => c.charCodeAt(0));
test('clipboard', async () => {
  same([await result(() => m.writeClipboard('copied')), await result(m.readClipboard)], [true, 'copied']);
  // Nobody has pressed anything, and the browser says no.
  const real = console.warn, own = navigator.clipboard, said = [];
  console.warn = line => said.push(line);
  Object.defineProperty(navigator, 'clipboard', { configurable: true, value: { writeText: async () => { throw new DOMException('Document is not focused.', 'NotAllowedError') } } });
  same([await result(() => m.writeClipboard('more')), said.length, said[0].startsWith('clipboard.refused: '), said[0].endsWith('Document is not focused.')], [false, 1, true, true]);
  // A page without HTTPS has none.
  Object.defineProperty(navigator, 'clipboard', { configurable: true, value: undefined });
  same([await result(() => m.writeClipboard('more')), said.length], [false, 2]);
  same([await result(() => m.writePicture(PNG)), said.length, await result(m.readPicture)], [false, 3, undefined]);
  delete navigator.clipboard, console.warn = real, same(navigator.clipboard, own);
});
test('a picture on the clipboard', async () => {
  same([await result(() => m.writePicture(PNG)), await result(m.readClipboard)], [true, '']);
  // The browser gives a file of its own, with the same pixels.
  const found = await result(m.readPicture), { width, height } = await createImageBitmap(new Blob([found]));
  same([m.isPng(found), width, height], [true, 1, 1]);
  // What isn't one never gets there.
  same([await result(() => m.writePicture(new Uint8Array([1, 2, 3]))), m.isPng(await result(m.readPicture))], [false, true]);
  await result(() => m.writeClipboard('copied')), same(await result(m.readPicture), undefined);
});
test('permission for notifications', async () => {
  const { Notification: real } = globalThis, { warn } = console, said = [];
  console.warn = line => said.push(line.split(':')[0]);
  const answers = async answer => (globalThis.Notification = { requestPermission: async () => answer }, await result(m.askToNotify));
  same([await answers('granted'), await answers('denied'), said], [true, false, []]);
  // This is what a browser gives that doesn't ask, because nobody has pressed anything.
  same([await answers('default'), said.splice(0)], [false, navigator.userActivation?.isActive ? [] : ['notifications.refused']]);
  delete globalThis.Notification, same(await result(m.askToNotify), false);
  globalThis.Notification = real, console.warn = warn;
});
test('a screen that stays on', async () => {
  const log = [], locks = [];
  let isHidden = false, says = () => {};
  Object.defineProperty(document, 'hidden', { get: () => isHidden, configurable: true });
  Object.defineProperty(navigator, 'wakeLock', { configurable: true, value: { request: async () => {
    log.push('asked'), says();
    const lock = new EventTarget;
    lock.release = async () => { log.push('released'), lock.dispatchEvent(new Event('release')) };
    return locks.push(lock), lock;
  } } });
  const see = hidden => { isHidden = hidden, hidden && locks.at(-1).dispatchEvent(new Event('release')), document.dispatchEvent(new Event('visibilitychange')) };
  let end, o;
  const wait = () => new Promise(done => {
    program(up => { end = done, o = child(up), o._n = document.createElement('div'); return o });
    turn(() => start(o, function* () { done(yield* m.keepAwake()) }()));
  });
  let answer = wait();
  await pause(5), same(log.splice(0), ['asked']);
  // The browser ends it with the page out of sight, and it is asked again.
  see(true), await pause(5), same(log.splice(0), []), see(false), await pause(5), same(log.splice(0), ['asked']);
  // The view that wanted it is gone.
  turn(() => m.kill(o)), await pause(5), same(log.splice(0), ['released']), see(true), see(false), await pause(5), same(log, []), end();
  // The battery is low.
  answer = wait(), await pause(5), locks.at(-1).dispatchEvent(new Event('release')), same([await answer, log.splice(0)], [1, ['asked', 'released']]);
  says = () => { throw new DOMException('no', 'NotAllowedError') }, same([await wait(), log.splice(0)], [1, ['asked']]);
  Object.defineProperty(navigator, 'wakeLock', { configurable: true, value: undefined }), same(await wait(), 0);
  delete navigator.wakeLock, delete document.hidden;
});
test('where the device is', async () => {
  const log = [], real = navigator.geolocation, see = hidden => { Object.defineProperty(document, 'hidden', { configurable: true, get: () => hidden }), document.dispatchEvent(new Event('visibilitychange')) };
  let asks, found, failed, ids = 0;
  Object.defineProperty(navigator, 'geolocation', { configurable: true, value: {
    getCurrentPosition: (yes, no) => queueMicrotask(() => asks === 0 ? yes({}) : no({ code: asks })),
    watchPosition: (yes, no, how) => { found = (latitude, timestamp) => yes({ coords: { latitude, longitude: -2, accuracy: 30 }, timestamp }), failed = code => no({ code }), log.push(how.enableHighAccuracy ? 'exact' : 'rough'); return ids++ },
    clearWatch: id => { same(id, ids - 1), log.push('off') },
  } });
  // Nothing at hand is no refusal.
  for (const [code, answer] of [[0, 0], [1, 1], [2, 0], [3, 0]]) asks = code, same(await result(m.mayLocate), answer);
  const two = result(function* () {
    const one = yield* m.locateDevice(false, 10);
    return [one, yield* m.locateDevice(false, one.$at)];
  });
  same(log.splice(0), ['rough']), found(1, 10), found(2, 20), await pause(5), same(log, []), found(2, 20), found(3, 30);
  same((await two).map(at => [at.$what, at.$latitude, at.$longitude, at.$accuracy, at.$at]), [[0, 2, -2, 30, 20], [0, 3, -2, 30, 30]]);
  await pause(5), same(log.splice(0), ['off']);
  // A browser is silent about a device that lies still.
  const long = result(function* () { return yield* m.locateDevice(false, (yield* m.locateDevice(false, 0)).$at) });
  found(4, 40), await pause(5), same((await beside(() => m.locateDevice(false, 1000))).$latitude, 4);
  found(5, 50), same((await long).$latitude, 5), await pause(5), same(log.splice(0), ['rough', 'off']);
  // Out of sight nothing is measured, and neither for a view that is gone.
  const none = result(() => m.locateDevice(true, 0));
  same(log.splice(0), ['exact']), see(true), same(log.splice(0), ['off']), see(false), same(log.splice(0), ['exact']);
  failed(2), same((await none).$what, 3), await pause(5), same(log.splice(0), ['off']);
  result(() => m.locateDevice(false, 0)), same(log.splice(0), ['rough']), turn(() => m.kill(m.top._root)), await pause(5), same(log.splice(0), ['off']);
  Object.defineProperty(navigator, 'geolocation', { configurable: true, value: undefined }), same(await result(m.mayLocate), 2);
  delete navigator.geolocation, delete document.hidden, same(navigator.geolocation, real);
});
test('taps that are felt', () => {
  const felt = [], phone = (vibrate, hasBeenActive) => {
    Object.defineProperty(navigator, 'vibrate', { configurable: true, value: vibrate });
    Object.defineProperty(navigator, 'userActivation', { configurable: true, value: { hasBeenActive } });
  };
  phone(ms => felt.push(ms), true);
  for (const tap of [0, 1, 2, 3, 4]) m.tapDevice(tap);
  same(felt.splice(0), [10, 20, [15, 60, 25], [30, 60, 30], [30, 50, 30, 50, 30]]);
  // Nobody has touched the page, and a browser that has nothing for it.
  phone(ms => felt.push(ms), false), m.tapDevice(0), phone(undefined, true), m.tapDevice(0), same(felt, []);
  delete navigator.vibrate, delete navigator.userActivation;
});
test('texts that are read aloud', async () => {
  const log = [], said = [], { warn, setInterval: real } = { warn: console.warn, setInterval }, warned = [];
  let all = [{ lang: 'en-US', default: true }, { lang: 'fr-CA', default: false }, { lang: 'fr_FR', default: false }], voices, tick;
  const browser = (more, hasBeenActive = true) => {
    voices = Object.assign(new EventTarget, { getVoices: () => all, speak: one => { said.push(one), voices.pending = true }, cancel: () => { log.push('cancel'), voices.speaking = voices.pending = false } }, more);
    Object.defineProperty(globalThis, 'speechSynthesis', { configurable: true, value: more && voices });
    Object.defineProperty(navigator, 'userActivation', { configurable: true, value: { hasBeenActive } });
  };
  globalThis.SpeechSynthesisUtterance = class { constructor(text) { this.text = text } };
  globalThis.setInterval = (f, ms) => (tick = f, real(() => {}, ms)), console.warn = text => warned.push(text.split(':')[0]);
  const read = async (text, language) => { const over = result(() => m.readAloud(text, language)); return await pause(5), over };
  const starts = (text, language) => { const over = result(() => m.readAloud(text, language)); return { over } };
  try {
    browser({});
    // Sentence by sentence, with the voice of the same region.
    let { over } = starts('One. Two.', 'fr-FR');
    await pause(5), same(said.map(one => [one.text.trim(), one.lang]), [['One.', 'fr_FR'], ['Two.', 'fr_FR']]);
    said[0].onstart(), said[0].onend(), said[1].onend(), same(await over, 0);
    // Another region, and then the one that the person has chosen.
    said.length = 0, { over } = starts('Hi', 'en-GB'), await pause(5), same(said[0].lang, 'en-US'), said[0].onerror({ error: 'network' }), same(await over, 4);
    said.length = 0, same([await read('Hallo', 'de'), said], [3, []]);
    // A browser that never tells the end, and one whose voice doesn't begin.
    ({ over } = starts('Hi', 'en')), await pause(5), said[0].onstart(), tick(), voices.pending = false, tick(), same(await over, 0);
    said.length = 0, { over } = starts('Hi', 'en'), await pause(5);
    for (let i = 0; i < 11; i++) tick();
    same(await over, 4);
    // Voices that come later.
    said.length = 0, all = [], browser({}), { over } = starts('Hi', 'en'), await pause(5), same(said, []);
    all = [{ lang: 'en-US' }], voices.dispatchEvent(new Event('voiceschanged')), same(said.length, 1), said[0].onerror({ error: 'not-allowed' }), same([await over, warned.splice(0)], [2, ['speech.refused']]);
    // Nobody wants to hear it any more.
    said.length = 0, log.length = 0;
    let o;
    program(up => { o = child(up), o._n = document.createElement('div'); return o });
    turn(() => start(o, m.readAloud('A long story', 'en'))), await pause(5), same(said.length, 1), turn(() => m.kill(o)), same(log, ['cancel']);
    // Nor when the page is left, or the program has stopped. An error of something else is none of its business.
    said.length = log.length = 0, { over } = starts('A long story', 'en'), await pause(5), dispatchEvent(new Event('error')), same(log, []);
    dispatchEvent(new Event('pagehide')), same([await over, log], [0, ['cancel']]);
    browser({}, false), same([await read('Hi', 'en'), warned.splice(0)], [2, ['speech.refused']]);
    browser(undefined), same(await read('Hi', 'en'), 1);
  } finally {
    globalThis.setInterval = real, console.warn = warn;
    delete globalThis.speechSynthesis, delete globalThis.SpeechSynthesisUtterance, delete navigator.userActivation;
  }
});
test('the theme of a part, for code', async () => {
  // What the generator writes for `theme: chosen` around a component whose code reads `dark` and a token.
  const themes = [['light', false], ['dark', true], ['night', true]].map(([name, dark]) => ({ _name: name, _dark: dark, _accent: name + '-accent' })), [light, dark, night] = themes;
  let chosen, o, part, set, inside, outside;
  const Reader = up => {
    const c = child(up), t = m.follow(c, m.themeOf(c), 1, 1), n = c._n = document.createElement('p');
    return (c._u = d => { if (d & 1) n.textContent = `${t._v._dark} ${t._v._accent}` })(-1), c;
  };
  const start = () => program(up => {
    o = child(up), o._n = document.createElement('div');
    const n1 = o._n.appendChild(document.createElement('div'));
    outside = Reader(o), part = child(o), set = m.provideTheme(part, chosen), inside = Reader(part);
    o._n.append(outside._n), n1.append(inside._n), m.setTheme(n1, chosen);
    o._u = d => { if (d & 1) m.upTo(part, d), set(chosen), m.setTheme(n1, chosen) };
    return o;
  }), shown = () => [outside._n.textContent, inside._n.textContent, inside._n.parentNode.dataset.theme], choose = t => turn(() => { chosen = t, mark(o, 1) });
  m.startThemes(light, dark), start(), same(shown(), ['false light-accent', 'false light-accent', undefined]);
  choose(night), same(shown(), ['false light-accent', 'true night-accent', 'night']);
  // The part doesn't follow the device, unless it has no theme.
  await input('media', { colorScheme: 'dark' }), await pause(50), same(shown(), ['true dark-accent', 'true night-accent', 'night']);
  choose(light), same(shown(), ['true dark-accent', 'false light-accent', 'light']), choose(undefined), same(shown(), ['true dark-accent', 'true dark-accent', undefined]);
  turn(() => m.setDark(false)), await pause(10), same(shown(), ['false light-accent', 'false light-accent', undefined]), turn(() => m.setDark());
  await input('media', { colorScheme: 'light' }), await pause(50);
  // A part in a part that has none takes the one around.
  const inner = child(part), innermost = m.provideTheme(inner, undefined), reader = Reader(inner);
  choose(night), same(reader._n.textContent, 'true night-accent'), turn(() => innermost(light)), same(reader._n.textContent, 'false light-accent');
});
test('the title of the page', () => {
  const { titled, titles, unknown } = m, own = document.title;
  titles._own = 'Own';
  let step = 0, wide = unknown, made;
  const say = (up, read) => { const o = child(up); titled(o, read); return o };
  const stage = program(up => {
    const o = made = child(up);
    o._n = document.createElement('p'), titled(o, () => `Outer ${step}`);
    return o;
  });
  same(document.title, 'Outer 0');
  let a, b;
  turn(() => { a = say(made, () => 'A'), b = say(made, () => wide), say(a, () => step > 1 ? `In A ${step}` : unknown) });
  same([document.title, m.titleIn(a), m.titleIn(b)], ['A', 'A', undefined]);
  turn(() => { step = 2, mark(made, 1) }), same(document.title, 'In A 2');
  turn(() => { wide = 'B', mark(b, 1) }), same(document.title, 'B');
  // One that comes later isn't the last because of that.
  turn(() => { const first = say(made, () => 'First'); made._in.unshift(made._in.pop()); same(made._in[0] === first, true) }), same(document.title, 'B');
  turn(() => { m.kill(b), mark(made, 1) }), same(document.title, 'In A 2');
  turn(() => { m.kill(made), m.top._in = [], mark(m.top, 1) }), same([document.title, titles._all.length], ['Own', 0]);
  stage.remove(), document.title = own;
});
test('small things of the system', () => {
  same([m.platform(), typeof m.language(), m.utcOffset(0) % 900000 + 0, m.utcOffset(NaN), m.utcOffset(1e18), m.randomFloat() < 1], ['web', 'string', 0, 0, 0, true]);
  same([m.randomSecret(32), m.randomSecret(1024)].map(secret => [/^[\w-]+$/.test(secret), secret.length]), [[true, 43], [true, 1366]]);
  same(m.randomSecret(32) === m.randomSecret(32), false);
  same([m.imageFrom([137, 80]), m.imageFrom([60, 255])], ['data:image/png;base64,iVA=', 'data:image/svg+xml;base64,PP8=']);
  same(m.imageFrom(new Uint8Array(20000).fill(1)), `data:image/png;base64,${btoa('\x01'.repeat(20000))}`);
});
test('clocks of other places', () => {
  const winter = Date.UTC(2026, 0, 15), summer = Date.UTC(2026, 6, 15), hours = (zone, at) => m.zoneOffset(zone, at) / 36e5;
  same([hours('Europe/Vienna', winter), hours('Europe/Vienna', summer), hours('America/New_York', summer), hours('Asia/Kolkata', winter)], [1, 2, -4, 5.5]);
  same([hours('UTC', winter), hours('Europe/London', winter), hours('Europe/London', summer)], [0, 0, 1]);
  same(['Europe/Nowhere', '', '+01:00', '../UTC'].map(zone => m.zoneOffset(zone, winter)), [NaN, NaN, NaN, NaN]);
  same([m.zoneOffset('UTC', NaN), m.zoneOffset('UTC', 1e18)], [NaN, NaN]);
});
test('pictures from numbers', async () => {
  const colors = [255, 0, 0, 255, 0, 0, 255, 128, 9, 9, 9, 0, 0, 255, 0, 255], make = (width = 2, bytes = colors) => m.pixelsOf(bytes, width), p = make();
  same([m.samePicture(p, make()), m.samePicture(p, make(1)), m.samePicture(p, make(2, [...colors.slice(1), 1])), m.samePicture(p, 'a.png'), m.samePicture('a.png', p), m.samePicture('a.png', 'a.png')], [true, false, false, false, false, true]);
  same([m.keyOfPicture(p) === m.keyOfPicture(make()), new Set([p, make(1), make(2, [1]), make(2, []), '2,16', '16:'].map(m.keyOfPicture)).size], [true, 6]);
  // What a browser shows: a color without opacity has none.
  const seen = c => [...c.getContext('2d').getImageData(0, 0, c.width, c.height).data], right = [...colors.slice(0, 8), 0, 0, 0, 0, ...colors.slice(12)];
  const img = document.body.appendChild(document.createElement('img'));
  img.className = 'pic', img.style.width = '30px';
  const canvas = m.showPicture(img, p, 'Four pixels');
  same([canvas.localName, canvas.isConnected, img.isConnected, canvas.className, canvas.offsetWidth, canvas.offsetHeight, canvas.role, canvas.ariaLabel], ['canvas', true, false, 'pic', 30, 30, 'img', 'Four pixels']);
  same([seen(canvas), m.showPicture(canvas, make(1), '') === canvas, canvas.width, canvas.height, canvas.role, canvas.ariaLabel, seen(canvas)], [right, true, 1, 4, null, null, right]);
  // Not whole rows: it takes no place, as a file that is broken.
  same([make(3), make(0), make(-1), make(2, []), make(2, colors.slice(1))].map(p => { m.showPicture(canvas, p, ''); return [canvas.width, canvas.height] }), Array(5).fill([0, 0]));
  const back = m.showPicture(canvas, m.imageFrom([137, 80]), 'A file');
  same([back.localName, back.alt, back.src, back.className, canvas.isConnected], ['img', 'A file', 'data:image/png;base64,iVA=', 'pic', false]), back.remove();
  // In a `draw` it is there at once, and in CSS it has an address.
  const c = document.createElement('canvas').getContext('2d'), box = { $x: 0, $y: 0, $width: 2, $height: 2 };
  c.canvas.width = c.canvas.height = 2, m.coverWith(c, p, box), same(seen(c.canvas), right);
  c.reset(), m.fillWith(c, { _tag: 5, _0: p }, box), m.boxPath(c, box, 0), m.fillWith(c, { _tag: 5, _0: p }, box), same(seen(c.canvas), right);
  c.reset(), m.coverWith(c, make(3), box), same(seen(c.canvas), Array(16).fill(0));
  const file = new Image;
  file.src = m.pictureAddress(p), await file.decode(), c.drawImage(file, 0, 0), same([seen(c.canvas), m.pictureAddress('a.png'), m.pictureAddress(make(3))], [right, 'a.png', 'data:,']);
});
test('pictures from one number for each pixel', () => {
  const make = (...values) => m.valuesOf(values, 3), p = make(0, .5, 1, -1, 2, NaN), grays = [0, 128, 255, 0, 255, 0].flatMap(x => [x, x, x, 255]);
  same([...m.canvasOf(p).getContext('2d').getImageData(0, 0, 3, 2).data], grays), same([p._width, p._height, make(1, 2)._height], [3, 2, 0]);
  // Not a number is the same as itself, and the two zeros are two values.
  same([m.samePicture(p, make(0, .5, 1, -1, 2, NaN)), m.samePicture(make(0, 0, 0), make(0, -0, 0)), m.samePicture(m.valuesOf([0, 0, 0, 0], 1), m.pixelsOf([0, 0, 0, 0], 1))], [true, false, false]);
  same(new Set([p, make(0, 0, 0), make(0, -0, 0), make(0, .5, 1), m.pixelsOf([0, 0, 0], 3)].map(m.keyOfPicture)).size, 5);
  // Where a text is wanted it is an address.
  same([String(p).slice(0, 22), String(make(1)), `${m.valuesOf([1], 1)}` === String(m.pixelsOf([255, 255, 255, 255], 1))], ['data:image/png;base64,', 'data:,', true]);
});
const dataOf = async name => new Uint8Array(await (await fetch(`/pictures/${name}`)).arrayBuffer());
const decode = (file, side = 0, most = 2 ** 26) => result(() => m.decodePicture(file, side, most));
test('pixels of files, as native programs read them', async () => {
  const files = { 'png-turned.png': 40, 'png-p3.png': 26, 'png-cicp.png': 28, 'jpeg-p3.jpg': 27, 'webp-p3.webp': 28, 'webp-turned.webp': 41, 'webp-alpha-3-39x34.webp': 65, 'gif-256-31x26.gif': 81 };
  for (let i = 1; i < 9; i++) files[`jpeg-turned-${i}.jpg`] = 31 + i;
  const wrong = [];
  for (const [name, number] of Object.entries(files)) {
    const [found, wanted] = [await decode(await dataOf(name)), await decode(await dataOf(`expected-0${number}.png`))];
    const isSame = !found.$what && found.$width === wanted.$width && found.$data.length === wanted.$data.length, most = isSame && found.$data.reduce((most, x, i) => Math.max(most, Math.abs(x - wanted.$data[i])), 0);
    if (!isSame || most > 8) wrong.push([name, found.$what, found.$why, found.$width, wanted.$width, most]);
  }
  same(wrong, []);
  // The limit is for the size in the file, also for a small picture of it.
  const file = await dataOf('jpeg-turned-6.jpg'), all = await decode(file), height = all.$data.length / 4 / all.$width, small = await decode(file, 20, all.$width * height);
  same([all.$width < height, small.$data.length / 4 / small.$width, small.$width], [true, 20, Math.round(all.$width * 20 / height)]);
  same((await decode(file, 20, all.$width * height - 1)).$what, 3);
});
test('a drawing without the pictures that are outside of it', async () => {
  const file = await result(() => m.encodePicture(new Uint8Array([0, 0, 255, 255]), 1)), own = `data:image/png;base64,${btoa(String.fromCharCode(...file.$data))}`;
  const pixels = async inside => {
    const svg = `<svg xmlns="http://www.w3.org/2000/svg" xmlns:x="http://www.w3.org/1999/xlink" width="2" height="1"><rect width="2" height="1" fill="#f00"/>${inside}</svg>`;
    return [...(await decode(new TextEncoder().encode(svg))).$data];
  };
  const red = [255, 0, 0, 255, 255, 0, 0, 255], [all, other] = ['width="2" height="1"', 'https://example.org/a.png'];
  for (const left of [`<image href="${other}" ${all}/>`, `<g><image x:href="${other}" ${all}/></g>`, `<image href="a.png" x:href="${own}" ${all}/>`, `<image ${all}/>`]) same(await pixels(left), red);
  same(await pixels(`<image href="${own}" ${all} preserveAspectRatio="none"/>`), [0, 0, 255, 255, 0, 0, 255, 255]);
});
test('pixels become a file and come back, whatever their size', async () => {
  for (const [width, height, clear] of [[1500, 1100, false], [2, 2100, true], [40000, 2, true], [1, 1, false]]) {
    const pixels = new Uint8Array(width * height * 4);
    for (let i = 0; i < pixels.length; i += 4) if (!clear || i % 7) pixels.set([i, i >> 8, i >> 5, 255], i);
    const { $what: what, $data: file } = await result(() => m.encodePicture(pixels, width)), back = await decode(file);
    same([what, back.$what, back.$width, back.$data.length, back.$data.findIndex((x, i) => x !== pixels[i])], [0, 0, width, pixels.length, -1]);
  }
  for (const [width, count] of [[0, 0], [3, 16], [-1, 4]]) same((await result(() => m.encodePicture(new Uint8Array(count), width))).$what, 2);
});
test('files that have no pixels', async () => {
  const what = async (...args) => (await decode(...args)).$what, svg = inside => bytes(`<svg xmlns="http://www.w3.org/2000/svg" width="4" height="2">${inside}</svg>`);
  same([await what(bytes('')), await what(bytes('text')), await what(bytes('<html><svg/></html>')), await what(bytes('<p>')), await what(bytes('\0\0\0 ftypavif'))], [1, 1, 1, 1, 1]);
  same([await what(Uint8Array.of(137, 80, 78, 71, 13, 10, 26, 10, 1)), await what(Uint8Array.of(255, 216, 255, 0)), await what(svg('<'))], [2, 2, 2]);
  // 100,000 pixels to each side, says its head.
  const head = Uint8Array.of(137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 1, 134, 160, 0, 1, 134, 160, 8, 2, 0, 0, 0, 0, 0, 0, 0);
  same(await what(head) > 1, true);
  // An SVG loads nothing, and one with parts for which a browser may refuse the pixels is no stop.
  const outside = `${location.origin}/echo/200?drawing`, [red] = [await decode(svg(`<style>@import "${outside}1";</style><rect width="4" height="2" fill="red"/><image href="${outside}2" width="4" height="2"/><use href="${outside}3#a"/>`))];
  same([red.$what, [...red.$data.slice(0, 4)], await what(svg('<foreignObject width="4" height="2"><p xmlns="http://www.w3.org/1999/xhtml">a</p></foreignObject>')) % 2], [0, [255, 0, 0, 255], 0]);
  same(performance.getEntriesByType('resource').filter(entry => entry.name.includes('?drawing')).length, 0);
  // Small files that would become large ones.
  const laughs = nested => `<!DOCTYPE svg [<!ENTITY a0 "ha">${[...Array(9)].map((_, i) => `<!ENTITY a${i + 1} "${nested.replace('0', i).repeat(10)}">`).join('')}]><svg xmlns="http://www.w3.org/2000/svg"><desc>&a9;</desc></svg>`;
  const uses = `<defs><rect id="g0" width="1" height="1"/>${[...Array(19)].map((_, i) => `<g id="g${i + 1}">${`<use href="#g${i}"/>`.repeat(10)}</g>`).join('')}</defs><use href="#g19"/>`;
  const text = `<!DOCTYPE svg [<!ENTITY a "${'a'.repeat(1000)}">]><svg xmlns="http://www.w3.org/2000/svg"><desc>${'&a;'.repeat(1000)}</desc></svg>`;
  const values = '<!DOCTYPE svg [<!ATTLIST g class CDATA "a">]><svg xmlns="http://www.w3.org/2000/svg"/>';
  // What a comment has must not hide what is behind it.
  same([await what(bytes(laughs('&a0;').replace('[', '[<!--<!ENTITY z "-->'))), await what(bytes(text.replace('[', '[<!--<!ENTITY a "">-->')))], [2, 2]);
  same([await what(bytes(laughs('&a0;'))), await what(bytes(laughs('&#38;a0;'))), await what(bytes(text)), await what(bytes(values)), await what(svg(uses)), await what(svg('<g>'.repeat(200) + '</g>'.repeat(200)))], [2, 2, 2, 2, 2, 2]);
  same([await what(svg('<g id="a"><use href="#a"/></g>')), await what(bytes('<!DOCTYPE svg [<!ENTITY ns "http://www.w3.org/2000/svg">]><svg xmlns="&ns;"/>'))], [0, 0]);
  const { getImageData } = CanvasRenderingContext2D.prototype;
  CanvasRenderingContext2D.prototype.getImageData = () => { throw new DOMException('no pixels', 'SecurityError') };
  try { same(await decode(svg('')), m.converted(2, 0, m.noBytes, 'no pixels')) } finally { CanvasRenderingContext2D.prototype.getImageData = getImageData }
});
test('another time zone', () => {
  const { getTimezoneOffset } = Date.prototype;
  let summer = 0, heard = 0;
  // Two places with the same time in winter.
  Date.prototype.getTimezoneOffset = function () { return this.getUTCMonth() > 3 && this.getUTCMonth() < 9 ? -60 - summer : -60 };
  try {
    m.followClocks(() => heard++);
    dispatchEvent(new Event('focus')), same(heard, 0);
    summer = 60, same(heard, 0);
    dispatchEvent(new Event('focus')), document.dispatchEvent(new Event('visibilitychange', { bubbles: true })), same(heard, 1);
  } finally { Date.prototype.getTimezoneOffset = getTimezoneOffset }
});
test('choosing files', async () => {
  const { click } = HTMLInputElement.prototype, dialogs = ['showOpenFilePicker', 'showDirectoryPicker', 'showSaveFilePicker'], real = dialogs.map(name => globalThis[name]);
  for (const name of dialogs) globalThis[name] = undefined;
  let asked;
  HTMLInputElement.prototype.click = function () {
    const files = new DataTransfer;
    files.items.add(new File(['hi'], 'a.png', { lastModified: 5 })), asked = [this.type, this.accept, this.multiple], this.files = files.files, this.dispatchEvent(new Event(asked[2] ? 'change' : 'cancel'));
  };
  const [file] = await result(() => m.openFiles(['png', 'jpg'], true)), path = file.$path;
  same([file, asked], [{ $path: path, $name: 'a.png', $size: 2n, $changed: { $ms: 5 }, $is_folder: false }, ['file', '.png,.jpg', true]]), same([await result(() => m.openFiles([], false)), asked[1]], [[], '']);
  same([/^chosen\/\d+\/a\.png$/.test(path), await result(() => m.readText(path)), (await result(() => m.readPartOf(path, 1n, 9n, false)))._0], [true, { _tag: 0, _0: 'hi' }, Uint8Array.of(105)]);
  // Such a file can't be changed, and a copy of it can.
  same([await tagOf(() => m.writeFile(path, 'x', true)), await tagOf(() => m.removeFile(path)), await tagOf(() => m.alterFiles(1, path, 'g/b.png')), await tagOf(() => m.alterFiles(2, path, 'g/c.png')), await names('g')], [1, 1, 1, 'ok', ['c.png']]);
  same([await result(() => m.pickPlace('b.txt', false)), await tagOf(() => m.readText('chosen/999/a.png'))], [[], 0]);
  // A folder of a browser without handles.
  const inFolder = (path, text) => Object.defineProperty(new File([text], path.split('/').pop()), 'webkitRelativePath', { value: path });
  const [folder] = await m.putChosen(m.foldersFrom([inFolder('all/one', '1'), inFolder('all/in/two', '22')])), entries = (await result(() => m.fileEntries(folder.$path)))._0;
  same([folder.$is_folder, folder.$name, entries.map(f => [f.$path.slice(folder.$path.length), f.$is_folder]), await result(() => m.readText(folder.$path + '/in/two'))], [true, 'all', [['/in', true], ['/one', false]], { _tag: 0, _0: '22' }]);
  same([await tagOf(() => m.writeFile(folder.$path + '/new', 'x', true)), await tagOf(() => m.alterFiles(0, folder.$path + '/new', ''))], [1, 1]);
  // Handles of the browser can do everything. Those of the private file system are the same as the ones of its dialogs.
  const place = await m.homeFolder(), closed = async () => { throw new DOMException('closed', 'AbortError') };
  globalThis.showSaveFilePicker = async () => place.getFileHandle('kept.txt', { create: true }), globalThis.showDirectoryPicker = async () => place.getDirectoryHandle('g'), globalThis.showOpenFilePicker = closed;
  const [kept] = await result(() => m.pickPlace('kept.txt', false)), [own] = await result(() => m.pickPlace('', true));
  same([kept.$name, kept.$size, await tagOf(() => m.writeFile(kept.$path, 'saved', true)), await result(() => m.readText('kept.txt')), await result(() => m.openFiles([], true))], ['kept.txt', 0n, 'ok', { _tag: 0, _0: 'saved' }, []]);
  same([await tagOf(() => m.alterFiles(1, own.$path + '/c.png', own.$path + '/d/e.png')), await names('g/d'), await names(own.$path)], ['ok', ['e.png'], ['d']]);
  // The same folder by two paths, one through the folder around it.
  await result(() => m.writeFile('g/d/deep/x', '1', true)), globalThis.showDirectoryPicker = async () => (await place.getDirectoryHandle('g')).getDirectoryHandle('d');
  const [inner] = await result(() => m.pickPlace('', true)), into = change => result(() => m.alterFiles(change, own.$path + '/d', inner.$path + '/deep/new'));
  same([(await into(2))._0._0, (await into(1))._0._0], ["a folder can't be copied into itself", "a folder can't be moved into itself"]), same([await names('g/d'), await names('g/d/deep')], [['deep', 'e.png'], ['x']]);
  // One that can only be read stays, and there is no copy. When a part of it may be gone, the copy stays.
  same([await tagOf(() => m.alterFiles(1, folder.$path, 'g/moved')), await names('g'), await tagOf(() => m.alterFiles(2, folder.$path, 'g/copy')), await names('g/copy')], [1, ['d'], 'ok', ['in', 'one']]);
  const stuck = m.folderOf('stuck', new Map([['one', m.handleOf(new File(['1'], 'one'))]]));
  stuck.remove = async () => { throw new DOMException('no more', 'InvalidModificationError') };
  const [half] = await m.putChosen([stuck]);
  same([(await result(() => m.alterFiles(1, half.$path, 'g/half')))._0._0, await names('g/half')], ["the folder was copied, but the old one can't be removed: no more", ['one']]);
  dialogs.forEach((name, i) => { globalThis[name] = real[i] }), HTMLInputElement.prototype.click = click, await clean('g', 'kept.txt');
});
test('dropped things that can not be read', async () => {
  const file = name => ({ isFile: true, name, file: done => done(new File(['1'], name)) }), no = (done, refused) => refused(new DOMException('no', 'NotReadableError'));
  const folder = (name, ...all) => ({ isDirectory: true, name, createReader: () => ({ readEntries: done => done(all.splice(0, 1)) }) });
  const shut = { isDirectory: true, name: 'shut', createReader: () => ({ readEntries: no }) }, item = entry => ({ kind: 'file', getAsFile: () => null, webkitGetAsEntry: () => entry });
  const items = [item(shut), item(folder('open', file('a'), { isFile: true, name: 'b', file: no }, shut, file('c'))), { kind: 'file', getAsFile: () => new File([''], 'd'), getAsFileSystemHandle: async () => { throw new Error('no') } }];
  const files = (await m.droppedItems({ getData: () => '', items })).map(item => item._0);
  same([files.map(f => f.$name), (await result(() => m.fileEntries(files[0].$path)))._0.map(f => f.$name)], [['open', 'd'], ['a', 'c']]);
});
test('sharing: where the system has no sheet, the text is copied', async () => {
  const real = navigator.share, shared = [], as = f => Object.defineProperty(navigator, 'share', { configurable: true, value: f });
  as(undefined), same([await result(() => m.shareWith('text', 'title', 'https://a.b/')), await result(m.readClipboard)], [1, 'text\nhttps://a.b/']);
  as(async data => { shared.push(data) }), same([await result(() => m.shareWith('text', 'title', '')), shared], [0, [{ title: 'title', text: 'text', url: undefined }]]);
  as(async () => { throw new DOMException('no', 'AbortError') }), same(await result(() => m.shareWith('text', '', '')), 2), as(real);
});
test('notifications: without permission, or where the system has none', async () => {
  const real = globalThis.Notification;
  globalThis.Notification = undefined, same(await result(() => m.showNotice('a', 'b')), false);
  globalThis.Notification = class { static requestPermission() { return Promise.resolve('granted') } constructor() { throw new TypeError('Illegal constructor') } }, same(await result(() => m.showNotice('a', 'b')), false);
  let shown;
  globalThis.Notification = class { static requestPermission() { return Promise.resolve('granted') } constructor(...x) { shown = x } }, same([await result(() => m.showNotice('a', 'b')), shown], [true, ['a', { body: 'b' }]]), globalThis.Notification = real;
});
test('notifications at a time', async () => {
  const real = globalThis.Notification;
  let log = [], may = 'granted';
  const taken = () => log.splice(0);
  globalThis.Notification = class {
    static requestPermission() { return Promise.resolve(may) }
    constructor(title, { body, tag }) { this.title = title, log.push([title, body, tag]) }
    close() { log.push('closes ' + this.title) }
  };
  const plan = (title, after, id) => result(() => m.planNotice(title, 'text', Date.now() + after, id));
  // One whose time has passed is there at once.
  same([await plan('a', -5, 'x'), taken()], [1, [['a', 'text', 'x']]]);
  same([await plan('b', 30, 'x'), taken()], [1, ['closes a']]), await until(() => log.length), same(taken(), [['b', 'text', 'x']]);
  // Another one takes its place, and one is taken back.
  await plan('c', 30, 'y'), await plan('d', 60, 'y'), await plan('e', 30, 'z'), m.withdrawNotice('z'), m.withdrawNotice('nobody');
  await until(() => log.length), await pause(40), same(taken(), [['d', 'text', 'y']]);
  m.withdrawNotice('y'), m.withdrawNotice('y'), same(taken(), ['closes d']);
  may = 'denied', same([await plan('f', -5, 'f'), taken()], [2, []]);
  globalThis.Notification = undefined, same(await plan('g', -5, 'g'), 2), globalThis.Notification = real;
});
test('notifications that somebody clicks', async () => {
  const real = globalThis.Notification, all = [], log = [];
  let may = 'granted';
  globalThis.Notification = class {
    static requestPermission() { return Promise.resolve(may) }
    constructor(title, { body, tag }) { all.push(Object.assign(this, { title, body, tag })) }
    // Browsers tell of it, whoever closes it.
    close() { this.isGone || (this.isGone = true, this.onclose?.()) }
  };
  const go = (o, place) => log.push(place), taken = () => log.splice(0), shown = async count => (await until(() => all.length === count), all[count - 1]);
  same([await result(() => m.noticeTo('a', 'text', '/tea', go)), all[0].body], [true, 'text']);
  all[0].onclick(), same([taken(), all[0].isGone], [['/tea'], true]);
  // One that leads nowhere, or to another site, only shows the page.
  for (const [i, to] of ['', '//a.b', 'https://a.b', '#part'].entries()) await result(() => m.noticeTo('a', '', to, go)), all[i + 1].onclick();
  await result(() => m.noticeTo('a', '', '/tea')), all[5].onclick(), same(taken(), []);
  // One for later.
  same(await result(() => m.planNotice('b', '', 0, 'b', '/later', go)), 1), all[6].onclick(), same(taken(), ['/later']);
  all.length = 0;
  const ask = (id = '', to = '/tea') => { const answer = beside(() => m.askNotice('c', 'text', to, id, go)); answer.then(number => log.push(number)); return answer };
  // The place comes before the answer.
  let answer = ask('c');
  (await shown(1)).onclick(), same([await answer, all[0].tag, all[0].isGone], [-1, 'c', true]), same(taken(), ['/tea', -1]);
  answer = ask(), (await shown(2)).close(), same(await answer, -2);
  // Another one takes its place, and it is taken back.
  answer = ask('d'), await shown(3);
  const next = ask('d');
  same(await answer, -2), await shown(4), same(all[2].isGone, true), m.withdrawNotice('d'), same([await next, all[3].isGone], [-2, true]);
  taken(), may = 'denied', same(await ask(), -3), may = 'granted', globalThis.Notification = undefined, same(await ask(), -3);
  globalThis.Notification = real;
});

test('a first screen in the HTML is used, and goes on from there', () => {
  // The same program makes the HTML and adopts it.
  const Item = m.template('<li> </li>'), Shell = m.template('<div><h1> </h1><ul></ul><!><b>end</b><!></div>'), Leaf = m.template('<i> </i>');
  let items = ['a', 'b'], shown = true, title = 'T', made;
  const App = up => {
    const o = child(up), n = o._n = Shell(), n1 = n.firstChild, n2 = n1.nextSibling;
    n1.firstChild.data = title;
    const r1 = m.spot(o, undefined, n2, (b, v) => { b._n = Item(), b._n.firstChild.data = v, b._u = (d, w) => b._n.firstChild.data = w }, 0, v => v);
    m.eachKeyed(r1, items, 0);
    const r2 = m.spot(o, n2.nextSibling, undefined, [b => { b._n = Leaf(), b._n.firstChild.data = 'shown' }]);
    m.choose(r2, shown ? 0 : 1, 0);
    const n3 = r2._at.nextSibling, r3 = m.spot(o, n3.nextSibling, undefined, [b => { b._n = Leaf(), b._n.firstChild.data = 'last' }]);
    m.choose(r3, shown ? 0 : 1, 0);
    n1._click = () => { title += '!', mark(o, 1) };
    o._u = d => { if (d & 1) n1.firstChild.data = title; if (d & 2) m.eachKeyed(r1, items, d); if (d & 4) m.choose(r2, shown ? 0 : 1, d), m.choose(r3, shown ? 0 : 1, d) };
    return made = o;
  };
  const clean = html => html.replace(/ _=""/g, ''), stage = program(App), html = stage.innerHTML;
  stage.root = undefined, m.kill(made), m.top._in = [];
  // What the interpreter would write: the first node of each template is marked.
  stage.innerHTML = html.replace('<div>', '<div _>').replaceAll('<li>', '<li _>').replaceAll('<i>', '<i _>');
  const marked = stage.innerHTML, before = [...stage.querySelectorAll('*')];
  m.runAdopted(App, stage);
  same([...stage.querySelectorAll('*')].every((n, i) => n === before[i]) && before.length === stage.querySelectorAll('*').length, true, 'other nodes'), same(clean(stage.innerHTML), html);
  turn(() => { title = 'U', items = ['b', 'c', 'a'], shown = false, mark(made, 7) });
  same(clean(stage.innerHTML), '<div><h1>U</h1><ul><li>b</li><li>c</li><li>a</li></ul><!----><b>end</b><!----></div>');
  turn(() => { shown = true, mark(made, 4) }), same(clean(stage.innerHTML), '<div><h1>U</h1><ul><li>b</li><li>c</li><li>a</li></ul><i>shown</i><!----><b>end</b><i>last</i><!----></div>');
  // Something has changed the page before the program starts: it is made anew.
  title = 'T', items = ['a', 'b'];
  for (const change of [
    n => n.querySelector('li').remove(),
    n => n.querySelector('i').remove(),
    n => n.querySelector('b').after(Object.assign(document.createElement('div'), { innerHTML: '<i _>x</i>' })),
    n => n.querySelector('li').outerHTML = '<p _>a</p>',
    n => n.querySelector('ul').append(n.querySelector('li').cloneNode(true)),
    n => n.textContent = '',
  ]) {
    m.kill(made), m.top._in = [], stage.innerHTML = marked, change(stage);
    m.runAdopted(App, stage), same(clean(stage.innerHTML), html, change), same(m.top._in[0] === made && m.top._in.length, 1);
    turn(() => { items = ['b'], mark(made, 2) }), same(stage.querySelectorAll('li').length, 1), items = ['a', 'b'];
  }
});
