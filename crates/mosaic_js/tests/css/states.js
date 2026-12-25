// Runs twice for `states.rs`. First it brings the pages in this folder into their states, and writes down what the browser says about hovering, pressing and
// focus, and how everything looks. Then it compares that with pages that never change.
const { chromium } = require('playwright');
const fs = require('fs');
const path = require('path');

// The machine may be busy.
const PATIENCE = 300_000;

// Everything that the style sheet sets, and that somebody could see.
const PROPERTIES = `display position box-sizing width height min-width min-height max-width max-height aspect-ratio
flex-grow flex-shrink flex-basis flex-direction flex-wrap align-items align-self align-content justify-content justify-items justify-self
grid-template-columns grid-template-rows grid-auto-rows grid-row-start grid-row-end grid-column-start grid-column-end row-gap column-gap
padding-top padding-right padding-bottom padding-left margin-top margin-right margin-bottom margin-left
border-top-width border-right-width border-bottom-width border-left-width border-top-style border-right-style border-bottom-style border-left-style
border-top-color border-right-color border-bottom-color border-left-color
border-top-left-radius border-top-right-radius border-bottom-right-radius border-bottom-left-radius
box-shadow opacity filter backdrop-filter overflow-x overflow-y cursor mix-blend-mode isolation
translate rotate scale transform transform-origin z-index top right bottom left
color font-family font-size font-weight font-style line-height letter-spacing font-variant-numeric font-variant-ligatures text-align text-decoration-line white-space word-break
-webkit-line-clamp user-select pointer-events transition-duration transition-timing-function transition-delay animation-name contain --ring outline-color`.split(/\s+/);
// What an element needs around another one that has the gradient.
const HOLDER = 'position isolation top right bottom left'.split(' ');
// What a view has when others of its elements do the rest.
const LOOK = PROPERTIES.slice(PROPERTIES.indexOf('border-top-width')).filter(name => !name.startsWith('overflow') && name !== 'contain' && !HOLDER.includes(name));

// Runs in the page: shows the layers, which the browser then places in the window and not in what is around them.
function open() {
  for (const el of document.querySelectorAll('[popover]:not(:popover-open)')) el.showPopover();
}

// Runs in the page.
function look(properties) {
  open();
  // Where the program computes a value, there is no other text for one that does nothing.
  const round = text => text.replace(/-?\d+\.\d+/g, n => +(+n).toFixed(2)).replace('blur(0px)', 'none').replace(/^span 1$/, 'auto').replace(/(?<=gradient\(.*) 0%(?=,)/, '').replace(/ 100%(?=\))/g, '');
  // The browser gives the text of a custom property as it was written.
  const probe = document.head.appendChild(document.createElement('i'));
  const colorOf = text => { probe.style.color = '', probe.style.color = text; return text && getComputedStyle(probe).color; };
  // There can be a transition for each property, all the same, and one that takes no time is none.
  const once = text => [...new Set(text.split(/, (?![^(]*\))/))].join(', ');
  const short = (name, text, css) => name === '--ring' ? colorOf(text) : name === 'outline-color' ? /^rgba.*, 0\)$/.test(colorOf(text)) ? 'clear' : '' : name.endsWith('-gap') ? text.replace('normal', '0px') : text === { translate: '0px', rotate: '0deg', scale: '1' }[name] ? 'none' : !name.startsWith('transition') ? text : once(css.transitionDuration) === '0s' ? '' : once(text);
  // All columns are `1 / -1`, or as many as there are.
  const columns = (name, text, css, el) => !name.startsWith('grid-column') || css.gridColumnStart !== '1' || css.gridColumnEnd !== '-1' ? text : name.endsWith('end') ? 'auto' : `span ${getComputedStyle(el.parentElement).gridTemplateColumns.split(' ').length}`;
  return [...document.querySelectorAll('[data-v]')].map(view => {
    const all = [view];
    if (!['Image', 'Icon'].includes(view.dataset.k)) {
      for (let at = view; (at = at.querySelector(':scope > :not(.g, .C.Z:not(.Y))')) && !('v' in at.dataset);) all.push(at);
    }
    // A picture can be the view itself, or be in it. Its corners are inside of the border. At the edge is `0%` or `0px`, depending on how it was written.
    const drawn = view.querySelector(':scope > .over') ?? view, shape = getComputedStyle(drawn), px = parseFloat;
    const corners = view.dataset.k !== 'Image' ? '' : [['top', 'left'], ['top', 'right'], ['bottom', 'right'], ['bottom', 'left']].map(([y, x]) => {
      const [a, b = a] = shape[`border-${y}-${x}-radius`].split(' ').map(px);
      return [a - px(shape[`border-${x}-width`]), b - px(shape[`border-${y}-width`])].map(v => Math.max(0, Math.round(v * 100) / 100)).join(' ');
    }).join();
    const picture = !['Image', 'Icon'].includes(view.dataset.k) ? '' : ['object-fit', 'object-position', 'fill', 'stroke', 'stroke-width', 'stroke-linecap'].map(name => shape.getPropertyValue(name).replace(/\b0%/g, '0px')).join(' ') + corners;
    const r = view.getBoundingClientRect(), box = [r.left, r.top, r.width, r.height].map(v => Math.round(v * 10) / 10);
    // A container contains its width too, without a word about it in `contain`.
    const value = (name, css, el) => name === 'contain' && css.containerType === 'inline-size' ? css.containerType : columns(name, css.getPropertyValue(name), css, el);
    const styles = all.map(el => { const css = getComputedStyle(el); return properties.map(name => short(name, round(value(name, css, el)), css)); });
    const g = view.querySelector(':scope > .g');
    const covers = !g || ['x', 'y', 'width', 'height'].every(side => Math.abs(g.getBoundingClientRect()[side] - r[side]) < .1);
    const hasBorder = !g && ['top', 'right', 'bottom', 'left'].some(side => getComputedStyle(view)[`border-${side}-width`] !== '0px');
    const paint = css => ['color', 'image', 'size', 'position', ...hasBorder ? ['origin'] : [], 'repeat'].map(name => round(css.getPropertyValue('background-' + name))).join(' ').replace(/ none auto .*/, '');
    // A single color can be on either element.
    const own = paint(getComputedStyle(view)), inside = g && paint(getComputedStyle(g, '::before')), isEmpty = own === 'rgba(0, 0, 0, 0)';
    return { kind: view.dataset.k, box, styles, parent: view.parentElement.closest('[data-v]')?.dataset.v, hasGradient: !!g, covers, isOne: drawn === view, isAlone: view.parentElement.matches('.C.Z:not(.Y)'), picture, background: g && isEmpty ? inside : own };
  });
}

// Runs in the page: the field in a view is what a program disables. The browser has rules of its own for that.
function disable(views) {
  document.querySelectorAll('[data-v]').forEach((el, i) => el.querySelectorAll(':scope > input, :scope > textarea').forEach(field => { field.disabled = views.includes(i); }));
}

// Runs in the page: what the program would do for a state.
function apply(k) {
  const scene = scenes[k], all = [...document.querySelectorAll('[data-v]')];
  open();
  document.activeElement?.blur();
  if (scene.dark === null) delete document.documentElement.dataset.dark; else document.documentElement.dataset.dark = scene.dark;
  for (const name of ['disabled', 'selected', 'checked']) all.forEach((el, i) => el.setAttribute('aria-' + name, scene[name].includes(i)));
  disable(scene.disabled);
  for (const [name, id] of [['over', scene.over], ['held', scene.held]]) all.forEach((el, i) => { if (i === id) el.dataset[name] = ''; else delete el.dataset[name]; });
  all.forEach((el, i) => elements[i].forEach(([view], j) => {
    const slots = scene.slots[i][j];
    for (const [name, slot, test, leaves] of views[view].toggles) {
      if (slot < 0) continue;
      const [v, end] = slots[slot], known = leaves[end];
      el.classList.toggle(name, scene.ends && known !== undefined ? known : !!test(v));
    }
    for (const [slot, read, name, , unset, leaves, optional] of views[view].values) {
      const [v, end] = slots[slot], known = leaves[end];
      if (v === undefined && !optional) throw Error(`a value of view ${view} can be none, but isn't said to`);
      const text = scene.ends && known !== undefined ? known ?? unset : v === undefined ? unset : read(v);
      el.style.setProperty(name, text);
      if (text !== '' && !el.style.getPropertyValue(name)) throw Error(`the browser doesn't know ${name}: ${text}`);
    }
  }));
}

// Runs in the page: brings everything to an end that takes time, and gives the facts and the looks.
function settle(k, properties) {
  const all = [...document.querySelectorAll('[data-v]')], finish = () => document.getAnimations().forEach(a => a.finish());
  // A view can be narrow only because it is wide. Then there is nothing to compare.
  let changes = true;
  for (let round = 0; changes && round < 6; round++) {
    finish();
    changes = false;
    all.forEach((el, i) => elements[i].forEach(([view, root]) => {
      for (const [name, slot, test] of views[view].toggles) {
        if (slot >= 0) continue;
        const on = test(all[root].getBoundingClientRect().width);
        changes ||= on !== el.classList.contains(name);
        el.classList.toggle(name, on);
      }
    }));
  }
  finish();
  // The focus scrolls.
  for (const el of document.querySelectorAll('html, body, body *')) el.scrollTo(0, 0);
  // Something in a layer isn't in the views around the layer.
  const around = selector => {
    const list = [], found = [...document.querySelectorAll(selector)];
    for (let at = found.at(-1); at; at = at.parentElement) {
      if (at.dataset.v) list.push(+at.dataset.v);
      if (at.dataset.k === 'Layer') break;
    }
    return list;
  };
  const active = document.activeElement ?? document.body, view = active.closest('[data-v]');
  // Chromium also gives the focus to an element that scrolls and is only a part of a view. The view doesn't have it then.
  const isView = active === view || active.matches('input, textarea');
  const visible = isView && active.matches('body :focus-visible') ? [+view.dataset.v] : [], focused = isView ? around('body :focus') : [];
  // A gesture leaves the press to the view that has it, and what is dragged is over one view only.
  const held = document.querySelector('[data-held]'), over = document.querySelector('[data-over]'), hovered = around(':hover');
  const pressed = around(':active').filter(i => !held || all[i] === held || !all[i].contains(held) && !held.contains(all[i]));
  if (over && !hovered.includes(+over.dataset.v)) hovered.push(+over.dataset.v);
  const facts = { isSettled: !changes, hovered, pressed, focused, visible, widths: all.map(el => el.getBoundingClientRect().width) };
  return { facts, look: look(properties) };
}

const media = scene => ({ colorScheme: scene.device ? 'dark' : 'light', reducedMotion: scene.less ? 'reduce' : 'no-preference' });

async function record(browser, folder, files) {
  const facts = {}, looks = {};
  for (const file of files) {
    const seed = /\d+/.exec(file)[0], page = await browser.newPage();
    const errors = [];
    page.on('pageerror', e => errors.push(e));
    await page.goto('file://' + path.join(folder, file), { timeout: PATIENCE });
    await page.addScriptTag({ content: `${open}\n${look}\n${disable}\n${apply}\n${settle}` });
    if (errors.length) throw errors[0];
    facts[seed] = [], looks[seed] = [];
    for (let k = 0, count = await page.evaluate(() => scenes.length); k < count; k++) {
      const scene = await page.evaluate(k => { const { slots, ...rest } = scenes[k]; return rest; }, k);
      await page.setViewportSize({ width: scene.width, height: 700 });
      await page.emulateMedia(media(scene));
      await page.mouse.move(1, 699);
      await page.evaluate(k => apply(k), k).catch(e => { throw Error(`page ${seed}, state ${k}: ${e.message}`) });
      for (let i = 0; i < scene.tabs; i++) await page.keyboard.press('Tab');
      if (scene.mouse) {
        const [target, x, y, down] = scene.mouse, r = await page.evaluate(i => { const r = document.querySelector(`[data-v="${i}"]`).getBoundingClientRect(); return [r.left, r.top, r.width, r.height]; }, target);
        await page.mouse.move(Math.min(Math.max(r[0] + r[2] * x, 0), scene.width - 1), Math.min(Math.max(r[1] + r[3] * y, 0), 699));
        if (down) await page.mouse.down();
      }
      const result = await page.evaluate(([k, properties]) => settle(k, properties), [k, PROPERTIES]);
      if (scene.mouse?.[3]) await page.mouse.up();
      facts[seed].push(result.facts), looks[seed].push({ scene, look: result.look });
    }
    await page.close();
  }
  fs.writeFileSync('facts.json', JSON.stringify(facts));
  fs.writeFileSync('looks.json', JSON.stringify(looks));
}

/** Opens a file. A machine without free memory loses pages, so there are a few attempts. */
async function openFile(browser, page, file, scene) {
  for (let attempt = 0; ; attempt++) {
    try {
      await page.setViewportSize({ width: scene.width, height: 700 });
      await page.emulateMedia(media(scene));
      await page.goto('file://' + file, { timeout: PATIENCE });
      return page;
    } catch (error) {
      if (attempt === 3) throw error;
      await page.close().catch(() => {});
      await new Promise(done => setTimeout(done, 2000));
      page = await browser.newPage();
    }
  }
}

async function compare(browser, folder, files) {
  const looks = JSON.parse(fs.readFileSync('looks.json', 'utf8')), facts = JSON.parse(fs.readFileSync('facts.json', 'utf8'));
  const show = Number(process.env.MOSAIC_SHOW || 5), wrong = [];
  const seen = { hovered: 0, pressed: 0, focused: 0, visible: 0 };
  let states = 0, compared = 0, page;
  for (const [i, file] of files.entries()) {
    // One that lives for long needs more and more memory.
    if (i % 20 === 0) {
      await page?.close();
      page = await browser.newPage();
    }
    const [seed, k] = file.match(/\d+/g), { scene, look: got } = looks[seed][k];
    if (!facts[seed][k].isSettled) continue;
    page = await openFile(browser, page, path.join(folder, file), scene);
    await page.addScriptTag({ content: `${open}\n${look}` });
    await page.evaluate(disable, scene.disabled);
    const want = await page.evaluate(properties => look(properties), PROPERTIES);
    const lines = [];
    // Which elements there are depends on what a program can do, and not only on what it does.
    const scrolls = list => ['overflow-x', 'overflow-y'].some(name => ['auto', 'scroll'].includes(list[PROPERTIES.indexOf(name)]));
    const form = view => view.styles.map(scrolls).join() + view.isOne + view.isAlone, hasSameForm = i => form(want[i]) === form(got[i]);
    want.forEach((view, i) => {
      const { kind, hasGradient } = got[i], isSame = hasSameForm(i) && (!view.parent || hasSameForm(view.parent));
      const mayDiffer = (name, element, value) =>
        // In the window it has another parent.
        kind === 'Layer' && name.startsWith('flex-')
        // Nothing of the view changes.
        || value === '' && name.startsWith('transition')
        || !isSame && (element || !LOOK.includes(name))
        || hasGradient && HOLDER.includes(name)
        // It is never less than the frame, which only counts if the height isn't more.
        || kind === 'Image' && name === 'min-height'
        || name === 'isolation' && value === 'isolate';
      compared++;
      const say = (what, a, b) => lines.push(`  view ${i}: ${what} is ${a} and should be ${b}`);
      if (view.box.some((v, j) => Math.abs(v - got[i].box[j]) > .6)) say('box', got[i].box, view.box);
      view.styles.forEach((styles, j) => styles.forEach((v, n) => {
        const name = PROPERTIES[n], old = got[i].styles[j]?.[n];
        if (v === old || mayDiffer(name, j, old)) return;
        // It moves nothing, and lets a view cover those before it in a Box. `seams.js` looks at who covers whom.
        const position = styles => styles?.[PROPERTIES.indexOf('position')];
        if (HOLDER.includes(name) && position(styles) === 'static' && position(got[i].styles[j]) === 'relative' && ['relative', '0px'].includes(old)) return;
        say(`${name} of element ${j}`, old, v);
      }));
      if (view.picture !== got[i].picture) say('the picture', got[i].picture, view.picture);
      const background = hasGradient ? view.background.replace(/ (border|padding)-box/, '') : view.background;
      if (!got[i].covers) say('the place of the gradient', 'another', 'that of the view');
      if (background !== got[i].background) say('background', got[i].background, background);
    });
    states++;
    for (const name in seen) seen[name] += facts[seed][k][name].length;
    if (lines.length) wrong.push({ seed, k, size: want.length, lines, scene });
  }
  wrong.sort((a, b) => a.size - b.size || a.lines.length - b.lines.length);
  for (const { seed, k, lines, scene, size } of wrong.slice(0, show)) {
    console.log(`\npage ${seed}, state ${k}, ${size} views: ${JSON.stringify(scene)}\n  ${JSON.stringify(facts[seed][k])}`);
    console.log(lines.slice(0, process.env.MOSAIC_LINES || 12).join('\n'));
  }
  console.log(`${states} states, ${compared} views, ${JSON.stringify(seen)}, ${wrong.length} states differ`);
  return wrong.length || !states ? 1 : 0;
}

async function main() {
  const folder = process.cwd(), names = fs.readdirSync(folder), frozen = names.filter(name => name.startsWith('frozen')), browser = await chromium.launch({ timeout: PATIENCE });
  const result = frozen.length ? await compare(browser, folder, frozen) : await record(browser, folder, names.filter(name => name.startsWith('page')));
  await browser.close();
  process.exit(result || 0);
}

main().catch(error => { console.error(error); process.exit(1); });
