// What the first page says about Mosaic below its beginning, for `landing.mjs` and for `data.mjs`. The programs are files
// in `site/programs`. What the command answers and what pages weigh is asked for and measured while building.

import { mkdtempSync, readFileSync, readdirSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { spawnSync } from 'node:child_process';
import { gzipSync } from 'node:zlib';

/** The first thing that `mosaic` says about one of the programs. It has to begin with `code`, so that the page stays true. */
export function answer({ root, command }, does, name, code) {
  const said = spawnSync(command, [does, `${name}.mos`], { cwd: join(root, 'site/programs'), encoding: 'utf8', env: { ...process.env, NO_COLOR: '1' } }).stdout.trimEnd();
  if (!said.startsWith(`error[${code}]`)) throw new Error(`\`mosaic ${does}\` says something else about site/programs/${name}.mos:\n${said}`);
  return said.split('\n\n')[0];
}

/** A line of an answer: what stands before the part with a color, that part, and the rest. */
export function parts(line) {
  if (/^(maybe|fix|or):|^ *\d+ [+]/.test(line)) return { before: '', marked: line, after: '', kind: 'right' };
  const wrong = /^()((?:error|warning)\[[\w.]+\])(.*)$/.exec(line) ?? /^(\s*\|\s*)(\^+)(.*)$/.exec(line);
  return wrong ? { before: wrong[1], marked: wrong[2], after: wrong[3], kind: 'wrong' } : { before: line, marked: '', after: '' };
}

/** What a browser gets for a program, in bytes, with each file compressed. */
function weigh({ root, command }, file) {
  const out = mkdtempSync(join(tmpdir(), 'mosaic-weigh-'));
  try {
    const made = spawnSync(command, ['build', file, '--target', 'web', '--out', out], { cwd: root, encoding: 'utf8' });
    if (made.status !== 0) throw new Error(`\`mosaic build ${file}\` fails:\n${made.stdout}${made.stderr}`);
    return readdirSync(out, { recursive: true }).filter(name => /\.(html|css|js)$/.test(name) && name !== '404.html')
      .reduce((sum, name) => sum + gzipSync(readFileSync(join(out, name)), { level: 9 }).length, 0);
  } finally {
    rmSync(out, { recursive: true, force: true });
  }
}

const RESULTS = 'bench/web/RESULTS.md';
const OTHERS = { 'Solid 1': 'Solid', Preact: 'Preact', 'Svelte 5': 'Svelte 5', 'Vue Vapor': 'Vue Vapor', 'React 19': 'React 19' };

/** The same counter made with others, in kB, from the first table of the benchmark. */
function counters(root) {
  const rows = readFileSync(join(root, RESULTS), 'utf8').split('\n## Size\n')[1].split('\nJavaScript alone')[0].split('\n').map(row => row.split('|').map(cell => cell.trim()));
  if (rows.find(row => row[2]?.startsWith('hello'))?.[4] !== 'counter, gzip') throw new Error(`${RESULTS} has another table of sizes`);
  return Object.entries(OTHERS).map(([row, name]) => ({ name, size: Number(rows.find(r => r[1] === row)[4]) }));
}

export function features(context) {
  const { root } = context;
  const program = name => ({ program: readFileSync(join(root, 'site/programs', `${name}.mos`), 'utf8').trimEnd() });
  const one = bytes => Math.round(bytes / 100) / 10;
  return {
    topics: [
      {
        title: 'Promises are proved.',
        text: 'A `spec` says what must hold. Here, nothing may stick out of a row. `mosaic prove` looks at every width and every text, and this is what it says about a row with a note: which word breaks the promise, and what repairs it. The prover is new and still being tried.',
        link: ['Write down a promise', 'guide/specs'],
        // Without the lines that point at a part of the one above: they don't fit on a phone.
        shown: [{ answer: answer(context, 'prove', 'promise', 'spec.refuted').split('\n').filter(line => !/^ *\| +(-+ |\^+$)/.test(line)).join('\n') }],
      },
      {
        title: 'Fast code, same result.',
        text: 'A kernel has a plain formula. Beside it stand faster versions: one for many numbers at once, and one that Mosaic writes for the graphics card, for where that is faster. The prover compares what you wrote with the formula for all 65,536 inputs. Below is its answer when somebody takes the wrong kind of addition.',
        link: ['Read about kernels', 'reference/language/kernels'],
        shown: [program('light'), { answer: answer(context, 'prove', 'wrong_light', 'kernel.refuted') }],
      },
      {
        title: 'The window never waits.',
        text: 'What takes long runs in the background: on another core in a native program, in a worker on a page. Work on a long list is shared among several. When the text changes, the count begins again by itself.',
        link: ['Compute in the background', 'guide/async#compute-for-a-long-time'],
        shown: [program('words')],
      },
      {
        title: 'Use what is there.',
        text: 'Packages from npm, libraries in C and crates in Rust are declared in a few lines and called like any other function. It works the other way round, too: `mosaic build --lib` makes elements for any web page out of your components, or a library for programs in C.',
        link: ['Mosaic and other languages', 'guide/other-languages'],
        shown: [program('marked')],
      },
    ],
    sizes: {
      title: 'Small pages.',
      text: `There is no virtual DOM. The compiler knows which text depends on which value, and a page gets only what it uses. A larger program needs more: the to-do list of the examples, which also stores its items and moves them, has ${Math.round(weigh(context, 'examples/todo.mos') / 1000)} kB.`,
      link: ['How the others were measured', `https://github.com/jay3332/mosaic/blob/main/${RESULTS}`],
      caption: 'A counter with two buttons: HTML, CSS and JavaScript in kB, compressed with gzip',
      bars: [{ name: 'Mosaic', size: one(weigh(context, 'site/programs/counter.mos')) }, ...counters(root).map(({ name, size }) => ({ name, size: one(size * 1000) }))],
    },
    more: [
      { title: 'Tests without waiting', text: 'They click and type like a person, on a screen that nobody sees, with a clock that you move.', link: ['Write a test', 'guide/tests'] },
      { title: 'Drawing and shaders', text: 'Paint your own views with a few calls, or color every pixel with a shader, written in Mosaic as well.', link: ['Draw something', 'guide/drawing'] },
      { title: 'Made for agents, too', text: '`mosaic tree` says in words what is on the screen, and `mosaic try` uses the program.', link: ['Set up an agent', 'agents/'] },
      { title: 'Usable by everybody', text: 'Missing labels and weak contrast are mistakes that the check finds. The library works with the keyboard and with screen readers.', link: ['See the components', 'reference/'] },
      { title: 'One command', text: 'Formatter, tests, documentation, packages and a server for editors are all in `mosaic`.', link: ['What it can do', 'reference/command'] },
      { title: 'Written down exactly', text: 'A formal specification says what each program does, and how each view is laid out.', link: ['Read the specification', 'spec/'] },
    ],
  };
}
