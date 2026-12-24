// What CSS.md promises about elements and states, with the real sheet.
import * as m from 'mosaic';
import { same, test } from './check.js';
import { frames, listen, page } from './page.js';

const style = (css, use) => async () => {
  const sheet = document.head.appendChild(document.createElement('style'));
  sheet.textContent = '@layer { .C { display: flex; flex-direction: column } .R { display: flex; align-items: center } .R > * { flex: 0 1 auto } } #stage { font: 10px/20px monospace } ' + css;
  try {
    await use();
  } finally {
    sheet.remove();
  }
};
const box = el => { const r = el.getBoundingClientRect(), s = document.querySelector('#stage').getBoundingClientRect(); return [r.x - s.x, r.y - s.y, r.width, r.height] };
const middle = el => { const r = el.getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2] };

test('any element with the class of a container is laid out like a <div>', style('.t { width: 300px } .t > * { padding: 3px !important; gap: 5px } .u { width: 40px; height: 10px }', () => {
  const inside = '<div class=u></div><div class=u></div>', expected = box(page(`<div class="C t"><div class=C>${inside}</div><p>x</p></div>`).querySelector('p'));
  for (const tag of ['fieldset', 'button', 'ul', 'h2', 'nav', 'main', 'a', 'section', 'article', 'aside']) {
    const stage = page(`<div class="C t"><${tag} class=C>${inside}</${tag}><p>x</p></div>`);
    same([tag, box(stage.querySelector('p')), [...stage.querySelectorAll('.u')].map(box)], [tag, expected, [[3, 3, 40, 10], [3, 18, 40, 10]]]);
  }
}));
test('text keeps its spaces and line breaks, also in a button', style('', () => {
  const stage = page('<div class=R><p>a  b</p><button><span>a  b</span></button><p>a\nb\n</p><span>a  b</span></div>'), [a, b, c] = stage.querySelectorAll('p, button');
  same([a.offsetWidth, b.offsetWidth, c.offsetHeight, a.offsetWidth > 20], [a.offsetWidth, a.offsetWidth, 40, true]);
}));
test('a text without characters is one line high', style('.e:empty::before { content: "\\200b" }', () => {
  const p = page('<div class=C><p class=e> </p></div>').querySelector('p');
  p.firstChild.data = '', same(box(p).slice(2), [p.parentNode.offsetWidth, 20]);
}));
test('.ellipsis', style('.o { display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 1; overflow: hidden; word-break: break-all; min-width: 0 } .w { width: 100px }', () => {
  const long = 'one two three four five six', stage = page(`<div class=C><div class="R w"><p class=o>${long}</p></div><div class="R w"><div class=C><p class=o>${long}</p></div><button style="flex:none">x</button></div>
    <div class=R><p class=o>ab</p><p>ab</p></div><p class=o>one\ntwo</p></div>`), [a, b, c, d, e] = stage.querySelectorAll('p');
  same([box(a).slice(2), b.offsetWidth < 100, b.offsetHeight, c.offsetWidth, e.offsetHeight], [[100, 20], true, 20, d.offsetWidth, 20]);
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
test('component classes win over those for layout, except for `fill`', style('@layer { .C > .x { min-width: 7px } .R > .fl { width: auto !important; flex: 1 1 0% } } .d { min-width: 30px; width: 60px }', () => {
  const [a, b] = page('<div><div class=C><p class="x d"></p></div><div class=R style="width: 90px"><p class="fl d"></p></div></div>').querySelectorAll('p');
  same([a.offsetWidth, getComputedStyle(a).minWidth, b.offsetWidth], [60, '30px', 90]);
}));
test('a text field is 160px wide by itself, and gives way', style('.cut { display: grid; grid-template-columns: minmax(0, 1fr) } .cut > input { display: block; box-sizing: content-box; width: 160px; min-width: 100%; max-width: 100%; margin: 0; padding: inherit; border: 0 }', () => {
  const [a, b] = page('<div><div class=R><div class=cut><input></div></div><div class=R style="width: 90px"><div class=C><div class=cut><input></div></div><b style="flex: none; width: 50px"></b></div></div>').querySelectorAll('input');
  same([a.offsetWidth, b.offsetWidth], [160, 40]);
}));
test('what scrolls is a block with a column in it, and everything is where it is with one element for both', style(`#stage { height: 200px; display: flex; flex-direction: column } .f { flex: 1 1 0%; min-height: 0 } .s { overflow: hidden auto }
  .p { padding: 12px !important; gap: 8px } .d { flex-direction: column; align-items: stretch } .t { position: sticky; top: var(--kt, 0px); height: 20px } .n { flex: none; height: 50px } .g { flex: 1 1 0% } .a { align-items: end }`, () => {
  const texts = '<p class="m n">one</p><p class="m t">two</p>' + '<p class="m n">more</p>'.repeat(6), few = '<p class="m n">one</p><p class="m g">rest</p>';
  for (const [content, more] of [[texts, ''], [few, ''], [texts, ' a']]) {
    const at = html => {
      page(html);
      const scroll = document.querySelector('.s'), out = [];
      for (const y of [0, 90, 1000]) scroll.scrollTop = y, out.push([...document.querySelectorAll('p')].map(p => { const { x, y, width, height } = p.getBoundingClientRect(); return [x, y, width, height].map(Math.round).join() }), scroll.scrollHeight);
      return out;
    };
    const one = at(`<div class="m f s d p${more}" style="display:flex;--kt:-12px">${content}</div>`), two = at(`<div class="m f s"><div class="m p d${more}" style="display:flex;min-height:100%">${content}</div></div>`);
    same(two, one);
  }
}));
