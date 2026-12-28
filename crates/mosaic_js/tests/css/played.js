// Plays the views of `page.html` in the folder in which this runs, and looks at them at many moments. `views.js` says what they are.
'use strict';
const { chromium } = require('playwright'), fs = require('fs');

// Runs in the page.
function compare({ less, isMirrored }) {
  document.dir = isMirrored ? 'rtl' : 'ltr';
  const wrong = [], counts = { sheet: 0, script: 0, still: 0, moments: 0 };
  const curve = ([time, x1, y1, x2, y2], t) => {
    if (t >= time) return 1;
    const at = (a, b, s) => 3 * a * s * (1 - s) ** 2 + 3 * b * s * s * (1 - s) + s ** 3;
    let low = 0, high = 1;
    for (let i = 0; i < 40; i++) at(x1, x2, (low + high) / 2) < t / time ? low = (low + high) / 2 : high = (low + high) / 2;
    return at(y1, y2, low);
  };
  // Small steps of the equation of the specification, which know nothing of its solutions.
  const springs = {};
  const spring = ([k, c, m], t) => {
    const path = springs[[k, c, m]] ||= (() => {
      const list = [], h = 1e-5;
      let x = 1, v = 0;
      for (let i = 0; i < 4e5; i++) {
        if (i % 100 === 0) list.push(x);
        v -= (k * x + c * v) / m * h, x += v * h;
      }
      let end = list.length;
      while (Math.abs(list[end - 1]) < .001) end--;
      return { list, end };
    })();
    return t >= path.end ? 1 : 1 - path.list[Math.round(t)];
  };
  const lengthOf = (kind, numbers) => {
    if (kind === 1) return numbers[0];
    spring(numbers, 0);
    return springs[numbers.slice(0, 3)].end;
  };
  // Those that are over already start again.
  const all = [...document.querySelectorAll('div')];
  all.forEach(el => { el.style.animation = 'none'; });
  all.forEach(el => getComputedStyle(el).animationName);
  all.forEach(el => { el.style.animation = ''; });
  all.forEach((el, i) => {
    const [own, plain, [kind, numbers], delay, repeats, isEnter, share, script] = views[i];
    const far = [plain[0], plain[1] + share[0] * 20, plain[2] + share[1] * 40, plain[3], plain[4]];
    const wait = numbers.at(-1) + delay;
    let length = lengthOf(kind, numbers), [animation] = el.getAnimations();
    if (script) {
      if (animation) return wrong.push(`${i}: played twice`);
      const m = script._motion, look = { ...script._look };
      const now = { opacity: getComputedStyle(el).opacity, transform: getComputedStyle(el).transform };
      if (less) delete look.transform;
      animation = el.animate(isEnter ? [look, {}] : [now, look], { easing: m._ease, duration: m._ms, delay: m._wait, fill: 'both' });
    }
    const moves = far.some((v, i) => v !== [1, 0, 0, 1, 0][i]) && (!less || !repeats && far[0] !== 1);
    if (!animation && moves) return wrong.push(`${i}: isn't played`);
    if (animation && !moves && !script) return wrong.push(`${i}: is played`);
    counts[script ? 'script' : animation ? 'sheet' : 'still']++;
    animation?.pause();
    // Springs are cut to hundredths of a second.
    const duration = animation?.effect.getTiming().duration;
    if (moves && Math.abs(duration - length) > (kind === 2 ? 12 : 0)) return wrong.push(`${i}: takes ${duration} and not ${length}`);
    length = duration;
    const css = getComputedStyle(el);
    for (const t of [0, 30, 95, 140, 210, 333, 480, 900, 2500]) {
      if (animation) animation.currentTime = t;
      let since = Math.max(t - wait, 0), turn = Math.floor(since / length);
      if (repeats) since -= turn * length;
      // Everything jumps at the end of a round, and nobody can say on which side of it a moment is.
      if (repeats && (since < 2 || length - since < 2) && t > wait) continue;
      if (repeats === 2 && turn % 2) since = length - since;
      const p = t < wait ? 0 : kind === 1 ? curve(numbers, since) : spring(numbers, since), away = !moves ? 0 : isEnter ? 1 - p : p;
      const only = less ? 0 : away, [opacity, x, y, scale, rotate] = far, dir = isMirrored ? -1 : 1;
      const wanted = new DOMMatrix().translate((own[1] + x * only) * dir, own[2] + y * only).rotate(own[4] + rotate * only).scale(own[3] * (1 + (scale - 1) * only));
      const [tx, ty = 0] = css.translate === 'none' ? [0] : css.translate.split(' ').map(parseFloat), size = css.scale === 'none' ? 1 : +css.scale;
      const got = new DOMMatrix().translate(tx, ty).rotate(css.rotate === 'none' ? 0 : parseFloat(css.rotate)).scale(size).multiply(new DOMMatrix(css.transform));
      const limited = Math.min(Math.max(own[0] * (1 + (opacity - 1) * away), 0), 1);
      // There are 60 points of a spring in a second, and straight lines between them.
      const most = .02 + (Math.abs(rotate) * Math.PI / 180 + Math.abs(1 - scale)) * .012;
      const off = ['a', 'b', 'c', 'd'].some(name => Math.abs(wanted[name] - got[name]) > most) || ['e', 'f'].some(name => Math.abs(wanted[name] - got[name]) > .1 + (Math.abs(x) + Math.abs(y)) * .012) || Math.abs(css.opacity - limited) > .015;
      counts.moments++;
      if (off) return wrong.push(`${i} at ${t}: ${css.opacity} ${got}, but should be ${limited} ${wanted}; ${JSON.stringify(views[i])}`);
    }
  });
  return { wrong, counts };
}

(async () => {
  const browser = await chromium.launch(), scripts = fs.readFileSync('views.js', 'utf8');
  for (const less of [false, true]) {
    for (const isMirrored of [false, true]) {
      const page = await browser.newPage({ reducedMotion: less ? 'reduce' : 'no-preference' });
      await page.goto(`file://${process.cwd()}/page.html`);
      await page.evaluate(scripts);
      const { wrong, counts } = await page.evaluate(compare, { less, isMirrored });
      wrong.slice(0, 8).forEach(line => console.log(line));
      console.log(`${less ? 'less motion, ' : ''}${isMirrored ? 'right to left' : 'left to right'}: ${JSON.stringify(counts)}, ${wrong.length || 'none'} differ`);
      if (wrong.length) process.exitCode = 1;
      await page.close();
    }
  }
  await browser.close();
})();
