// What browsers do with a part in a shadow root: `node trial.mjs chromium firefox webkit`. It only tells what it finds.
import { createRequire } from 'node:module';
import { createServer } from 'node:http';
import { readFileSync } from 'node:fs';

const playwright = createRequire(import.meta.url)('playwright'), read = name => readFileSync(new URL(name, import.meta.url), 'utf8').trim();
const css = read('part.css'), html = read('part.html');
const script = `
const css = ${JSON.stringify(css)}, html = ${JSON.stringify(html)};
globalThis.heard = [];
const sheet = new CSSStyleSheet;
sheet.replaceSync(css);
const name = n => !n ? String(n) : n === document ? 'document' : n === window ? 'window' : n instanceof ShadowRoot ? 'root of ' + n.host.id : n.id || n.localName;
customElements.define('x-part', class extends HTMLElement {
  connectedCallback() {
    heard.push('in ' + this.id + ' ' + this.isConnected);
    if (this.shadowRoot) return;
    const root = this.attachShadow({ mode: 'open' });
    root.adoptedStyleSheets = [sheet];
    root.innerHTML = '<m-body class="root C" dir=ltr lang=en data-dark=0>' + html + '</m-body>';
    this.style.display ||= 'block';
    for (const type of ['pointerdown', 'pointermove', 'pointerup', 'pointercancel', 'pointerover', 'pointerout', 'focusin', 'focusout', 'keydown', 'click', 'lostpointercapture'])
      root.addEventListener(type, e => note('root', e, root));
  }
  disconnectedCallback() { heard.push('out ' + this.id + ' ' + this.isConnected) }
});
const note = (who, e, root) => {
  const path = e.composedPath(), roots = path.filter(n => n instanceof ShadowRoot).map(name);
  heard.push([e.type, 'at', who === 'root' ? name(root) : who, 'target', name(e.target), 'related', name(e.relatedTarget), 'roots', roots.join('+') || 'none'].join(' '));
};
for (const type of ['pointerdown', 'pointerup', 'pointercancel', 'focusin', 'focusout', 'keydown', 'click']) document.addEventListener(type, e => note('document, first', e), true);
document.addEventListener('keydown', e => note('document', e));
`;
const page = (style = '', head = '', body = '', at = '') => `<!doctype html><html lang=en ${at}><meta charset=utf-8>${head}<style>body { margin: 20px } ${style}</style>
<body><x-part id=one></x-part><input id=field><x-part id=two></x-part><p id=text>Text of the page</p>${body}<script src=/script.js></script>`;

const hostile = `* { all: unset } button { color: red; font-size: 40px; background: lime } * { --n: 7; --ring: red; --a: red; --j: red; --d: red } p { margin: 50px }
html { font: italic 40px/3 serif; letter-spacing: 9px; word-spacing: 9px; color: red; text-align: right; text-transform: uppercase; white-space: nowrap; cursor: wait; visibility: visible; direction: rtl; text-indent: 40px; word-break: break-all; hyphens: auto; text-shadow: 2px 2px red; writing-mode: horizontal-tb; quotes: none; font-variant: small-caps; -webkit-text-stroke: 1px red; user-select: none; tab-size: 1; zoom: 1 }
style, script, head, meta, title, link { display: none } body { display: block; margin: 20px } x-part { display: block; width: 560px } * { transition: all 9s !important; animation: none !important; box-sizing: content-box } m-body, .m, .root, .a { display: none !important }`;

const server = createServer((request, answer) => {
  const [path, query = ''] = request.url.split('?'), wanted = new URLSearchParams(query);
  if (path === '/script.js') return answer.writeHead(200, { 'content-type': 'text/javascript' }).end(script);
  const headers = { 'content-type': 'text/html' };
  if (wanted.has('policy')) headers['content-security-policy'] = "default-src 'self'; style-src 'self'; script-src 'self'";
  answer.writeHead(200, headers).end(page(wanted.has('hostile') ? hostile : 'x-part { width: 560px }' + (wanted.get('css') || ''), wanted.get('head') || '', '', wanted.get('at') || ''));
});
await new Promise(done => server.listen(0, '127.0.0.1', done));
const home = `http://127.0.0.1:${server.address().port}/`;

for (const engine of process.argv.slice(2)) {
  const say = (what, value) => console.log(`${engine} | ${what}: ${typeof value === 'string' ? value : JSON.stringify(value)}`);
  const attempt = async (what, f) => { try { say(what, await f()) } catch (e) { say(what, 'FAILED ' + String(e.message).split('\n')[0]) } };
  const browser = await playwright[engine].launch();
  say('version', browser.version());
  const open = async (query = '', options = {}) => {
    const p = await (await browser.newContext({ viewport: { width: 800, height: 600 }, ...options })).newPage();
    p.on('pageerror', e => say('error', e.message));
    await p.goto(home + (query && '?' + new URLSearchParams(query)));
    return p;
  };
  const taken = async p => (await p.evaluate(() => heard.splice(0))).map(line => '\n    ' + line).join('');
  const middle = async (p, id, inside) => p.evaluate(([id, inside]) => {
    const host = document.getElementById(id), el = inside ? host.shadowRoot.getElementById(inside) : host, { x, y, width, height } = el.getBoundingClientRect();
    return [x + width / 2, y + height / 2];
  }, [id, inside]);

  let p = await open();
  await taken(p);
  // A press that begins inside and ends outside, with and without a captured pointer.
  for (const captured of [false, true]) await attempt(`press, ${captured ? 'captured' : 'free'}`, async () => {
    await p.evaluate(captured => {
      const button = one.shadowRoot.getElementById('star2');
      button.onpointerdown = captured ? e => button.setPointerCapture(e.pointerId) : null;
    }, captured);
    await p.mouse.move(...await middle(p, 'one', 'star2'));
    await taken(p);
    await p.mouse.down();
    await p.mouse.move(...await middle(p, 'text'), { steps: 2 });
    await p.mouse.up();
    return taken(p);
  });
  await attempt('press, over another part', async () => {
    await p.mouse.move(...await middle(p, 'one', 'star3'));
    await taken(p);
    await p.mouse.down();
    await p.mouse.move(...await middle(p, 'two', 'star3'));
    await p.mouse.up();
    return taken(p);
  });
  await attempt('focus', async () => {
    const steps = [`one.shadowRoot.getElementById('star1').focus()`, `one.shadowRoot.getElementById('star2').focus()`, `two.shadowRoot.getElementById('star2').focus()`, `field.focus()`, `field.blur()`];
    let all = '';
    for (const step of steps) {
      await p.evaluate(step => { eval(step) }, step);
      all += `\n  ${step} active ${await p.evaluate(() => name(document.activeElement) + ', inside ' + [one, two].map(x => name(x.shadowRoot.activeElement)))}` + await taken(p);
    }
    return all;
  });
  await attempt('keys', async () => {
    await p.evaluate(() => { one.shadowRoot.addEventListener('keydown', e => e.key === 'q' && e.stopPropagation()); one.shadowRoot.getElementById('star1').focus(); heard.length = 0 });
    await p.keyboard.press('a');
    await p.keyboard.press('q');
    return taken(p);
  });
  await attempt('put elsewhere', async () => {
    await p.evaluate(() => { globalThis.kept = two; document.body.prepend(kept); heard.push('after prepend'); kept.remove(); heard.push('after remove'); document.body.append(kept) });
    const moved = await p.evaluate(() => { if (!document.body.moveBefore) return ' no moveBefore'; heard.push('moveBefore'); document.body.moveBefore(two, one); return ' moveBefore' });
    return moved + await taken(p);
  });
  await attempt('a focused view is taken out', async () => {
    await p.evaluate(() => { one.shadowRoot.getElementById('star1').focus(); heard.length = 0; one.shadowRoot.getElementById('star1').disabled = true });
    await p.waitForTimeout(100);
    const disabled = await taken(p);
    await p.evaluate(() => { one.shadowRoot.getElementById('star2').focus(); heard.length = 0; const kept = one; kept.remove(); document.body.prepend(kept) });
    await p.waitForTimeout(100);
    return '\n  disabled' + disabled + '\n  removed' + await taken(p);
  });

  // `popover` in a root: over the page, seen by the sheet, and a wall that takes the presses.
  p = await open();
  await attempt('popover', () => p.evaluate(async () => {
    one.style.cssText = 'display:block;overflow:hidden;height:60px;transform:translateX(5px);contain:paint';
    const root = one.shadowRoot, body = root.querySelector('m-body'), add = (style, text) => {
      const el = document.createElement('div');
      el.popover = 'manual', el.style.cssText = 'margin:0;padding:0;border:0;' + style, el.textContent = text, el.className = 'm d';
      body.append(el), el.showPopover();
      return el;
    };
    const wall = add('position:fixed;inset:0;width:auto;height:auto;max-width:none;max-height:none;background:none', '');
    const layer = add('position:fixed;inset:300px auto auto 300px;width:200px;height:100px;background:lime', 'layer');
    await new Promise(requestAnimationFrame);
    const at = (x, y) => [name(document.elementFromPoint(x, y)), name(root.elementFromPoint(x, y)), root.elementFromPoint(x, y) === wall ? 'wall' : root.elementFromPoint(x, y) === layer ? 'layer' : 'other'].join('/');
    const { x, y, width } = layer.getBoundingClientRect(), color = getComputedStyle(layer).color, result = { layer: [x, y, width], color, inLayer: at(310, 310), onPage: at(700, 580), open: root.querySelectorAll(':popover-open').length };
    wall.remove();
    return { ...result, withoutWall: at(700, 580) };
  }));

  // Hostile styles, as pictures.
  await attempt('hostile styles', async () => {
    const pictures = [];
    // The third is the plain page with the part at the place where the hostile one has it.
    for (const query of ['', { hostile: 1 }, { css: 'html{direction:rtl} x-part{display:block}' }]) {
      const p = await open(query);
      await p.waitForTimeout(200);
      pictures.push(await p.locator('#one').screenshot());
      say('place', await p.evaluate(() => { const r = one.getBoundingClientRect(); return [r.x, r.y, r.width, r.height] }));
      if (query.hostile) say('hostile, computed', await p.evaluate(() => {
        const of = (el, ...names) => names.map(n => n + ' ' + getComputedStyle(el).getPropertyValue(n)).join('; '), r = one.shadowRoot;
        return [of(r.querySelector('m-body'), 'direction', 'unicode-bidi', 'color', 'font', 'letter-spacing', '--n', '--ring', '--a', 'cursor', 'visibility', 'zoom'), of(r.getElementById('star1'), 'color', 'font-size', '--n', 'transition-duration')];
      }));
    }
    const p = await open();
    const compare = pictures => p.evaluate(async urls => {
      const [a, b] = await Promise.all(urls.map(async url => {
        const image = new Image;
        image.src = url;
        await image.decode();
        const c = Object.assign(document.createElement('canvas'), { width: image.width, height: image.height }).getContext('2d');
        c.drawImage(image, 0, 0);
        return c.getImageData(0, 0, image.width, image.height);
      }));
      const where = [];
      let different = a.data.length === b.data.length ? 0 : -1;
      if (!different) for (let i = 0; i < a.data.length; i += 4) if (a.data[i] !== b.data[i] || a.data[i + 1] !== b.data[i + 1] || a.data[i + 2] !== b.data[i + 2]) different++, where.push([i / 4 % a.width, Math.floor(i / 4 / a.width), a.data[i], b.data[i]].join(' '));
      return [different, [a.width, a.height, b.width, b.height], where.slice(0, 30)];
    }, pictures.map(x => 'data:image/png;base64,' + x.toString('base64')));
    const [plain, other, moved] = pictures, found = await compare([plain, other]), beside = await compare([moved, other]);
    return `${found[0]} different pixels, sizes ${found[1]}, at the same place ${beside[0]}: ${JSON.stringify(found[2])} ${JSON.stringify(beside[2])}`;
  });
  await attempt('height', async () => {
    const p = await open({ css: '#one{height:400px}' });
    return p.evaluate(() => [one, two].map(x => [x, x.shadowRoot.querySelector('m-body'), x.shadowRoot.getElementById('all')].map(el => el.getBoundingClientRect().height)));
  });

  // Dark: what the page says, and what a probe with `light-dark()` in the root sees.
  for (const colorScheme of ['light', 'dark']) for (const [what, query] of Object.entries({
    nothing: {}, 'html dark': { css: ':root{color-scheme:dark}' }, 'html light dark': { css: ':root{color-scheme:light dark}' }, 'html only light': { css: ':root{color-scheme:only light}' },
    'meta dark': { head: '<meta name=color-scheme content=dark>' }, 'meta light dark': { head: '<meta name=color-scheme content="light dark">' }, 'around dark': { css: '#one{color-scheme:dark}' },
  })) await attempt(`system ${colorScheme}, ${what}`, async () => {
    const p = await open(query, { colorScheme });
    return p.evaluate(() => {
      const probe = document.createElement('i');
      probe.style.cssText = 'color:light-dark(#010101,#020202)';
      one.shadowRoot.append(probe);
      return `html ${getComputedStyle(document.documentElement).colorScheme}, element ${getComputedStyle(one).colorScheme}, probe ${getComputedStyle(probe).color === 'rgb(2, 2, 2)' ? 'dark' : 'light'}, text of the page ${getComputedStyle(document.documentElement).color}`;
    });
  });
  await attempt('policy', async () => {
    const p = await open({ policy: 1 });
    return p.evaluate(() => getComputedStyle(one.shadowRoot.getElementById('all')).padding + ', set by a script ' + one.style.display);
  });
  // A tooltip of the page for `title`, and what `title` as a field of the class does.
  await attempt('field title', () => p.evaluate(() => {
    customElements.define('x-title', class extends HTMLElement { get title() { return 'mine' } set title(x) { heard.push('title ' + x) } static observedAttributes = ['title']; attributeChangedCallback(...a) { heard.push(a.slice(0, 3).join()) } });
    heard.length = 0;
    const el = document.createElement('x-title');
    el.title = 'a', el.setAttribute('title', 'b');
    return heard.splice(0).join(' ') + '; ' + el.title + '; ' + el.getAttribute('title');
  }));
  await browser.close();
}
server.close(), server.closeAllConnections();
