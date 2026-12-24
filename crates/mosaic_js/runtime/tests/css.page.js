// What CSS.md promises about elements and states, with the real sheet.
import * as m from 'mosaic';
import { same, test } from './check.js';
import { frames, listen, page } from './page.js';

// The stage is what the body of a program is: a column, here with a text of its own size.
const style = (css, use) => async () => {
  const sheet = document.head.appendChild(document.createElement('style'));
  sheet.textContent = '#stage { display: flex; flex-direction: column; font: 10px/20px monospace } ' + css;
  try {
    await use();
  } finally {
    sheet.remove();
  }
};
const box = el => { const r = el.getBoundingClientRect(), s = document.querySelector('#stage').getBoundingClientRect(); return [r.x - s.x, r.y - s.y, r.width, r.height] };
const middle = el => { const r = el.getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2] };

test('any element with the class of a container is laid out like a <div>', style('.t { width: 300px } .t > * { padding: 3px; gap: 5px } .u { width: 40px; height: 10px }', () => {
  const inside = '<div class="m w h u"></div><div class="m w h u"></div>', expected = box(page(`<div class="m w C t"><div class="m C">${inside}</div><p class=m>x</p></div>`).querySelector('p'));
  for (const tag of ['fieldset', 'button', 'ul', 'h2', 'nav', 'main', 'a', 'section', 'article', 'aside']) {
    const stage = page(`<div class="m w C t"><${tag} class="m C">${inside}</${tag}><p class=m>x</p></div>`);
    same([tag, box(stage.querySelector('p')), [...stage.querySelectorAll('.u')].map(box)], [tag, expected, [[3, 3, 40, 10], [3, 18, 40, 10]]]);
  }
}));
test('text keeps its spaces and line breaks, also in a button', style('', () => {
  const stage = page('<div class="m R"><p class=m>a  b</p><button class=m><span>a  b</span></button><p class=m>a\nb\n</p><span class=m>a  b</span></div>'), [a, b, c] = stage.querySelectorAll('p, button');
  same([a.offsetWidth, b.offsetWidth, c.offsetHeight, a.offsetWidth > 20], [a.offsetWidth, a.offsetWidth, 40, true]);
}));
test('a text without characters is one line high', style('.e:empty::before { content: "\\200b" }', () => {
  const p = page('<div class="m C"><p class="m e"> </p></div>').querySelector('p');
  p.firstChild.data = '', same(box(p).slice(2), [p.parentNode.offsetWidth, 20]);
}));
test('text that is cut', style('.w { width: 100px }', () => {
  const long = 'one two three four five six', cut = text => `<p class="m cut"><span class=ell>${text}</span></p>`;
  const stage = page(`<div class="m C"><div class="m R w">${cut(long)}</div><div class="m R w"><div class="m C">${cut(long)}</div><button class=m style="flex:none">x</button></div>
    <div class="m R">${cut('ab')}<p class=m>ab</p></div>${cut('one\ntwo')}</div>`), [a, b, c, d, e] = stage.querySelectorAll('p');
  same([box(a).slice(2), b.offsetWidth < 100, b.offsetHeight, c.offsetWidth, e.offsetHeight], [[100, 20], true, 20, d.offsetWidth, 20]);
}));
test('a layer that is not open is not there, whatever its class says', style('', () => {
  const stage = page('<div><div class="m C L" popover=manual>a</div><dialog class="m C L">b</dialog></div>'), layers = [...stage.querySelectorAll('.L')], shown = () => layers.map(el => getComputedStyle(el).display);
  same(shown(), ['none', 'none']), layers[0].showPopover(), layers[1].showModal(), same(shown(), ['flex', 'flex']), layers[0].hidePopover(), layers[1].close(), same(shown(), ['none', 'none']);
  layers[1].popover = 'manual', layers[1].showPopover(), same(shown(), ['none', 'flex']);
}));
test('the tokens of a part with a theme, and what is inherited', style(`:root { --paper: rgb(255, 255, 255); --ink: rgb(1, 1, 1); --face: 10px/20px monospace; color-scheme: light }
  @media (prefers-color-scheme: dark) { :root:not([data-dark="0"]) { --paper: rgb(0, 0, 0); --ink: rgb(2, 2, 2); color-scheme: dark } } [data-dark="1"] { --paper: rgb(0, 0, 0); --ink: rgb(2, 2, 2); color-scheme: dark }
  body { color: var(--ink) } [data-theme=light] { --paper: rgb(255, 255, 255); --ink: rgb(1, 1, 1); --face: 10px/20px monospace; color: var(--ink); font: var(--face); --ring: var(--ink); color-scheme: light }
  [data-theme=night] { --paper: rgb(0, 0, 9); --ink: rgb(3, 3, 3); --face: 14px/30px serif; color: var(--ink); font: var(--face); --ring: var(--ink); color-scheme: dark } .p { background: var(--paper) } .red { color: rgb(9, 0, 0) }`, async () => {
  const stage = page('<div class="m C"><p class="m p">a</p><div class="m C red"><div class="m C p"><p class="m p">b</p><div class="m L p" popover=manual>c</div></div></div></div>'), part = stage.querySelector('.C .C .C'), [a, b] = stage.querySelectorAll('p'), layer = stage.querySelector('.L');
  const look = el => { const s = getComputedStyle(el); return [s.backgroundColor, s.color, s.fontSize, s.colorScheme].join(' ').replaceAll('rgb', '') }, looks = theme => (m.setTheme(part, theme), [a, b, layer].map(look));
  layer.showPopover();
  const day = '(255, 255, 255) (1, 1, 1) 10px light', night = '(0, 0, 9) (3, 3, 3) 14px dark', red = '(255, 255, 255) (9, 0, 0) 10px light';
  same([looks(), looks({ _name: 'night' }), looks({ _name: 'light' }), looks()], [[day, red, red], [day, night, night], [day, day, day], [day, red, red]]);
  // What the device or the user asks for changes only the rest.
  await input('media', { colorScheme: 'dark' });
  const dark = '(0, 0, 0) (2, 2, 2) 10px dark';
  same([looks({ _name: 'light' }), looks({ _name: 'night' })], [[dark, day, day], [dark, night, night]]), m.setDark(false), same(looks({ _name: 'night' })[0], day), await input('media', { colorScheme: 'light' });
  m.setDark(true), same(looks({ _name: 'light' }), [dark, day, day]), m.setDark();
}));
test('hovered, pressed and focused end at a layer', style('#a { width: 100px; height: 40px } .L { left: 200px; top: 200px } #i { width: 50px; height: 50px; display: block } #a:hover:not(:has(.L:hover)) { order: 1 } #a:active:not(:has(.L:active), [data-held] *, :has([data-held])) { z-index: 1 } #a:focus-within:not(:has(.L:focus-within)) { flex-grow: 1 }', async () => {
  listen();
  const stage = page('<div><div id=a tabindex=0><div class=L popover=manual><button id=i></button></div></div></div>'), a = stage.querySelector('#a'), i = stage.querySelector('#i'), look = () => { const s = getComputedStyle(a); return [s.order, s.zIndex, s.flexGrow] };
  stage.querySelector('.L').showPopover();
  await input('move', ...middle(a)), await input('down'), await frames(), same(look(), ['1', '1', '1']);
  await input('up'), await input('move', ...middle(i)), await input('down'), await frames(), same([document.activeElement.id, look()], ['i', ['0', 'auto', '0']]);
  await input('up'), await input('move', 700, 500);
}));
test('disabled, for the view and what is in it', style('.d:is(:disabled, [aria-disabled=true], :disabled *, [aria-disabled=true] *) { order: 1 }', () => {
  const stage = page('<div><fieldset disabled class=d><button class=d></button><p class=d></p></fieldset><div class=d aria-disabled=true><p class=d></p></div><p class=d></p></div>');
  same([...stage.querySelectorAll('.d')].map(el => getComputedStyle(el).order), ['1', '1', '1', '1', '1', '0']);
}));
test('a radial gradient that is a part of the longer side', style('.v { position: relative; isolation: isolate; width: 200px; height: 100px } .g { position: absolute; inset: 0; z-index: -1; container-type: size } .g::before { content: ""; position: absolute; inset: 0; width: 50cqmax }', () => {
  const g = page('<div class=v><i class=g></i></div>').querySelector('.g');
  same(getComputedStyle(g, '::before').width, '100px');
}));
test('component classes win over those for layout, except for `fill`', style('.d { width: 60px; min-width: 30px; padding: 5px } .l { width: 90px } .n { --fl: 1 }', () => {
  const [a, b] = page('<div><div class="m C"><p class="m w pic d"></p></div><div class="m w R l"><p class="m w fl d n"></p></div></div>').querySelectorAll('p');
  same([a.offsetWidth, getComputedStyle(a).minWidth, getComputedStyle(a).paddingTop, b.offsetWidth], [60, '30px', '5px', 90]);
}));
test('a text field is 160px wide by itself, gives way, and covers the padding of its view', style('.d { padding-block: 8px; padding-inline: 12px } .d > input { margin-block: -8px; margin-inline: -12px }', () => {
  const [a, b, c] = page('<div><div class="m R"><div class="m cut"><input></div></div><div class="m w R" style="width: 90px"><div class="m C"><div class="m cut"><input></div></div><b class="m w" style="width: 50px"></b></div><div class="m R"><div class="m cut d"><input></div></div></div>').querySelectorAll('input');
  same([a.offsetWidth, b.offsetWidth, box(c)[2] - 160, box(c), c.offsetHeight - a.offsetHeight], [160, 40, 24, box(c.parentNode), 16]);
}));
test('what scrolls is a block with a column in it, and everything is where it is with one element for both', style(`#stage { height: 200px } .p { padding: 12px } .g { gap: 8px } .h { height: 50px } .a { align-items: end } .t { height: 20px }`, () => {
  const texts = '<p class="m h">one</p><p class="m h kt t">two</p>' + '<p class="m h">more</p>'.repeat(6), few = '<p class="m h">one</p><p class="m fy">rest</p>';
  for (const [content, more] of [[texts, ''], [few, ''], [texts, ' al a']]) {
    const at = html => {
      page(html);
      const scroll = document.querySelector('.Sy'), out = [];
      for (const y of [0, 90, 1000]) scroll.scrollTop = y, out.push([...document.querySelectorAll('p')].map(p => { const { x, y, width, height } = p.getBoundingClientRect(); return [x, y, width, height].map(Math.round).join() }), scroll.scrollHeight);
      return out;
    }, fills = content === few ? ' fy' : '';
    const one = at(`<div class="m scroll s fy"><div class="C Y Sy p g${more}" style="--kt:-12px">${content}</div></div>`), two = at(`<div class="m Sy s fy"><div class="m C Y p g${more}${fills}">${content}</div></div>`);
    same(two, one);
  }
}));
