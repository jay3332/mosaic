// Opens pages written by the `css_pages` example of `mosaic_layout` in a browser and compares the boxes.
// See README.md in this directory.
const { launch } = require('./browser.js');
const { spawnSync } = require('child_process');
const fs = require('fs');
const os = require('os');
const path = require('path');

// Text and borders are laid out in steps of 1/64 px, and Chromium rounds borders to whole pixels.
const TOLERANCE = 0.6;

// Trees that have shown a mistake once. They are always compared too.
const ONCE_WRONG = [
  5141258, 5152127, // an empty grid with `.fit` and limits, beside something with `.baseline`
  5019964, 5027692, // the baseline of a scroll that scrolls sideways
];

const options = { trees: 400, seed: 0, show: 5, list: 0, jobs: 2, grids: 0, browser: 'chromium', workspace: path.join(__dirname, '../..') };
for (let i = 2; i < process.argv.length; i += 2) {
  const name = process.argv[i].replace(/^--/, '');
  if (!(name in options)) {
    console.error(`unknown option ${process.argv[i]}; options are ${Object.keys(options).map(o => '--' + o).join(' ')}`);
    process.exit(2);
  }
  options[name] = typeof options[name] === 'number' ? Number(process.argv[i + 1]) : process.argv[i + 1];
}

// Runs in the page: gives every window its size and returns the trees with boxes that differ.
function check(tolerance) {
  const expected = JSON.parse(document.getElementById('expected').textContent);
  const windows = [...document.querySelectorAll('.window')];
  const wrong = [];
  let compared = 0;
  // Every view has the class `m`, and so has the container inside of a scroll.
  const isView = element => element.classList.contains('m') && !('in' in element.dataset);
  const viewsIn = element => [...element.querySelectorAll('.m')].filter(isView);
  const scrollerOf = view => [view, view.firstElementChild].find(at => at?.matches('.Sy, .Sx, .Sb'));
  const round = list => list.map(v => Math.round(v * 100) / 100).join(' ');
  const outline = (view, w) => {
    let depth = 0;
    for (let at = view.parentElement; at !== w; at = at.parentElement) depth += isView(at);
    const scroll = scrollerOf(view), words = scroll || view.querySelector('.m') ? [] : [...view.querySelectorAll('i')].map(i => i.offsetWidth);
    const picture = view.localName === 'img' ? `${view.naturalWidth}x${view.naturalHeight}` : view.localName === 'svg' ? 'svg' : '';
    const helpers = [];
    for (let at = view.firstElementChild; at && (view.classList.contains('limit') || scroll) && !isView(at); at = at.firstElementChild) helpers.push(at);
    const inner = helpers.map(at => ` [${at.className} ${at.style.cssText}]`).join('');
    const text = words.length ? ` words ${words.join(' ')} high ${view.querySelector('i').offsetHeight}` : '';
    return `${'  '.repeat(depth)}<${view.getAttribute('class')}> ${picture} ${view.getAttribute('style')}${inner}${text}`;
  };
  // Chromium counts in steps of 1/64 px, so a line that exactly fits can become a few steps too long, for example where a width is divided
  // among columns, and then it wraps. The same goes for a column of a grid with as many as fit. True for a text, flow or grid with other lines or
  // columns than expected because of less than 1/10 px.
  const wrappedByRounding = (view, { got, want }, resultOf) => {
    const lost = Math.abs(want[2] - got[2]);
    if (!(lost > 1 / 256 && lost < 0.1)) return false;
    if (view.classList.contains('flow') || view.classList.contains('fit')) {
      const boxes = [...view.children].map(resultOf);
      const step = (i, which, axis) => boxes[i][which][axis] - boxes[i - 1][which][axis];
      return boxes.some((_, i) => i > 0 && [0, 1].some(axis => Math.abs(step(i, 'got', axis) - step(i, 'want', axis)) > 1));
    }
    const words = [...view.querySelectorAll(':scope > i')].map(word => word.offsetWidth);
    const css = getComputedStyle(view);
    const inset = ['paddingLeft', 'paddingRight', 'borderLeftWidth', 'borderRightWidth'].reduce((sum, name) => sum + parseFloat(css[name]), 0);
    const lines = width => {
      let count = 1, used = -4;
      for (const word of words) {
        if (used > 0 && used + 4 + word > width - inset + 1 / 64) { count++; used = word; } else used += 4 + word;
      }
      return count;
    };
    return words.length > 1 && lines(got[2]) !== lines(want[2]);
  };
  for (let size = 0; size < 3; size++) {
    windows.forEach((w, i) => {
      w.style.width = `${expected[i].windows[size].width}px`;
      w.style.height = `${expected[i].windows[size].height}px`;
    });
    windows.forEach((w, i) => {
      const { scrolls } = expected[i].windows[size];
      [...w.querySelectorAll('.Sy, .Sx, .Sb')].forEach((scroller, j) => {
        scroller.scrollTo({ left: scrolls[j * 2], top: scrolls[j * 2 + 1], behavior: 'instant' });
      });
    });
    windows.forEach((w, i) => {
      const { width, height, boxes, skip } = expected[i].windows[size];
      if (skip) return;
      const views = viewsIn(w);
      const origin = (views[0].classList.contains('L') ? views[0] : w).getBoundingClientRect();
      let bad = views.length * 4 === boxes.length ? 0 : 1;
      const results = views.map((view, j) => {
        compared++;
        const r = view.getBoundingClientRect();
        const got = [r.left - origin.left, r.top - origin.top, r.width, r.height];
        const want = boxes.slice(j * 4, j * 4 + 4);
        const same = got.every((v, k) => Math.abs(v - want[k]) <= tolerance);
        if (!same) bad++;
        return { got, want, same };
      });
      if (bad && !wrong.some(t => t.seed === expected[i].seed)) {
        const lines = views.map((view, j) => {
          const { got, want, same } = results[j];
          return `${same ? ' ' : '!'} ${outline(view, w)}\n        ${same ? round(got) : `browser ${round(got)}   engine ${round(want)}`}`;
        });
        const rounding = views.some((view, j) => wrappedByRounding(view, results[j], other => results[views.indexOf(other)]));
        wrong.push({ rounding, seed: expected[i].seed, width, height, rtl: w.dir === 'rtl', views: views.length, bad, lines });
      }
    });
  }
  return { wrong, compared, trees: windows.length };
}

async function main() {
  const directory = fs.mkdtempSync(path.join(process.env.MOSAIC_TMP || os.tmpdir(), 'mosaic-css-'));
  const write = (seed, trees) => {
    const args = ['run', '--quiet', '--release', '-p', 'mosaic_layout', '--example', 'css_pages', '--', directory, String(seed), String(trees), '100'];
    if (options.grids) args.push('grids');
    const run = spawnSync('cargo', args, { cwd: options.workspace, encoding: 'utf8', maxBuffer: 1 << 26, stdio: ['ignore', 'pipe', 'inherit'] });
    if (run.status !== 0) process.exit(2);
    return run.stdout.trim().split('\n');
  };
  const pages = write(options.seed, options.trees);
  // One tree alone is there to be looked at.
  if (options.trees > 1) {
    const others = ONCE_WRONG.filter(seed => seed < options.seed || seed >= options.seed + options.trees);
    pages.push(...others.flatMap(seed => write(seed, 1)));
  }
  const browser = await launch(options.browser);
  let wrong = [];
  let compared = 0, trees = 0, version;
  const work = async () => {
    const page = await browser.newPage();
    ({ version } = page);
    for (let file = pages.pop(); file; file = pages.pop()) {
      await page.goto('file://' + file);
      await page.run(() => Promise.all([...document.images].map(i => i.decode())).then(() => {}));
      const result = await page.run(check, TOLERANCE);
      wrong.push(...result.wrong);
      compared += result.compared;
      trees += result.trees;
      fs.unlinkSync(file);
    }
    await page.close();
  };
  await Promise.all(Array.from({ length: Math.min(options.jobs, browser.pages) }, work));
  await browser.close();
  fs.rmSync(directory, { recursive: true });

  const rounded = wrong.filter(tree => tree.rounding);
  wrong = wrong.filter(tree => !tree.rounding);
  wrong.sort((a, b) => a.views - b.views || a.seed - b.seed);
  for (const tree of wrong.slice(0, options.show)) {
    console.log(`\nseed ${tree.seed}, window ${tree.width}x${tree.height}${tree.rtl ? ' rtl' : ''}: ${tree.bad} of ${tree.views} views differ`);
    console.log(tree.lines.join('\n'));
  }
  if (options.list && wrong.length) console.log('differing seeds ' + wrong.map(t => t.seed).join(' '));
  if (rounded.length) console.log(`lines that exactly fit wrapped because the browser rounds, seeds ${rounded.map(t => t.seed).join(' ')}`);
  console.log(`${version}: ${trees} trees, ${compared} boxes, ${wrong.length} trees differ`);
  process.exit(wrong.length ? 1 : 0);
}

main().catch(error => { console.error(error); process.exit(1); });
