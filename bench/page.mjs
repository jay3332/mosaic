// Writes README.md out of the files in results/, each of which `run.mjs` has written on one machine.
//
//   node bench/page.mjs
import { spawnSync } from 'node:child_process';
import { mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { programs as native } from './native/build.mjs';
import { megabytes, report as nativeReport, spread } from './native/report.mjs';
import { reasons, rounds } from './results.mjs';
import { operations } from './web/programs.mjs';
import { report as webReport, titles } from './web/report.mjs';

const here = fileURLToPath(new URL('.', import.meta.url));

/** A report as a part of this page: headings two levels lower, links from here, and nothing in HTML, which the site doesn't show. */
const within = (text, folder) => text.replace(/^# .*\n+/, '').replace(/^#/gm, '###').replace(/\]\((?!https?:|#)([^)]+)\)/g, (_, to) => `](${join(folder, to).replaceAll('\\', '/')})`)
  .replace(/ ?<su[bp]>(.*?)<\/su[bp]>/g, ' ($1)').replace(/<br>\n/g, '\n\n').trim();

const quotient = value => `${value.toFixed(2)}×`;
/** Where Mosaic's page takes more than another one, and by so much that the spreads don't touch. */
export function slowerPages({ clock, programs }) {
  const found = [];
  for (const [program, { control, ...of }] of Object.entries(programs)) {
    const numbers = [
      ['size with Brotli', one => one.size && { ratio: one.size.brotli / of.vanilla.size.brotli }],
      ['start', one => one.start?.[clock].total], ['first paint', one => one.start?.paint],
      ...operations[program].map(({ name, title }) => [title, one => one.speed?.[name]?.[clock].total]),
      ...['ready', 'rows1k', 'cycles5'].map((name, i) => [`memory ${['at the start', 'with 1,000 rows', 'after 5 cycles'][i]}`, one => one.memory?.[name].bytes]),
    ];
    for (const [title, read] of numbers) {
      const range = one => {
        const { ratio, ratioQ1 = ratio, ratioQ3 = ratio } = read(one) ?? {};
        return ratio === undefined ? undefined : { ratio, low: ratioQ1, high: ratioQ3 };
      };
      const mine = of.mosaic && range(of.mosaic);
      const less = mine ? Object.entries(of).map(([name, one]) => ({ name, ...range(one) })).filter(({ name, high }) => name !== 'mosaic' && high < mine.low).sort((a, b) => a.ratio - b.ratio) : [];
      const said = ({ ratio, low, high }) => low === high ? quotient(ratio) : `${quotient(ratio)} (${quotient(low)} – ${quotient(high)})`;
      if (less.length) found.push(`\`${program}\`, ${title}: ${said(mine)}. Less take ${less.map(one => `${titles[one.name]}, ${said(one)}`).join('; ')}`);
    }
  }
  return found;
}

const starts = read => run => run.starts.map(read), sessions = read => run => run.sessions.map(read);
const numbers = [
  ['size in MB', run => [megabytes(run.size)], 1], ['first picture in ms', starts(one => one.first), 0], ['memory in MB', sessions(one => megabytes(one.idle?.memory)), 1],
  ['processor time when idle, in ms per second', sessions(one => one.idle?.cpu), 2], ['processor time for a key in ms', sessions(one => one.type?.process?.mean), 2],
  ['from a key until the list has changed, in ms', sessions(one => one.type?.shown?.median), 1], ['processor time for a refresh while scrolling, in ms', sessions(one => one.scroll?.process?.median), 2],
];
/** The same for programs with a window: every round of the other one took less than every round of Mosaic. */
export function slowerPrograms({ programs }) {
  return Object.keys(native).flatMap(program => numbers.flatMap(([title, read, places]) => {
    const [mine, ...others] = programs.filter(run => run.program === program).sort((a, b) => (b.toolkit === 'mosaic') - (a.toolkit === 'mosaic'))
      .map(run => ({ ...run, values: read(run).filter(value => Number.isFinite(value)) }));
    if (mine?.toolkit !== 'mosaic') return [];
    const less = others.filter(({ values }) => values.length && Math.max(...values) < Math.min(...mine.values));
    return less.length ? [`${native[program]}, ${title}: ${spread(mine.values, places)}. Less take ${less.map(one => `${one.title}, ${spread(one.values, places)}`).join('; ')}`] : [];
  }));
}
const list = (lines, otherwise) => lines.length ? lines.map(line => `- ${line}.`).join('\n') : otherwise;

function comparison({ native, large = [] }) {
  const folder = mkdtempSync(join(tmpdir(), 'mosaic-bench-'));
  try {
    const files = [native, ...large].map((one, i) => {
      writeFileSync(join(folder, `${i}.json`), JSON.stringify(one));
      return join(folder, `${i}.json`);
    });
    const { status, stdout, stderr } = spawnSync(process.execPath, [join(here, 'native/compare.mjs'), ...files], { encoding: 'utf8', maxBuffer: 1 << 26 });
    if (status) throw new Error(stderr);
    return stdout;
  } finally {
    rmSync(folder, { recursive: true });
  }
}

/** One machine. Its numbers never stand in one table with those of another. */
function section(result) {
  const { date, machine, versions, web, native } = result, why = reasons(result);
  const parts = [`## ${machine.system}, ${machine.arch}, ${machine.cores} cores${machine.card ? `, ${machine.card}` : ''}`,
    `Measured on ${date} with ${versions.mosaic}, commit ${versions.commit}. Node ${versions.node}, ${[versions.rust, versions.c, versions.chromium && `Chromium ${versions.chromium}`].filter(Boolean).join(', ')}.`];
  if (web && !why.web.length) {
    parts.push('### Pages', '**Where Mosaic takes more than another tool.** 1× is the hand-written page.', list(slowerPages(web), 'Nowhere by more than the spread.'), within(webReport(web), 'web'));
  }
  if (native && !why.native.length) {
    parts.push('### Programs with a window', '**Where Mosaic takes more than another toolkit**, in every round.', list(slowerPrograms(native), 'Nowhere.').replace(/ ?<sub>(.*?)<\/sub>/g, ' ($1)'), within(nativeReport(native), 'native/results'));
    if (native.toolkits.some(name => /^slint/.test(name))) parts.push('### Against Slint, number by number', within(comparison(result), 'native'));
  }
  return parts.join('\n\n');
}

const command = 'node bench/run.mjs';
export function page(results) {
  const shown = results.filter(result => Object.values(reasons(result)).some(why => why && !why.length)).sort((a, b) => b.date.localeCompare(a.date));
  const parts = new Set(shown.flatMap(result => Object.entries(reasons(result)).filter(([, why]) => why && !why.length).map(([part]) => part)));
  const missing = [
    ...parts.has('web') ? [] : [`Pages: ${rounds} rounds on a computer that does nothing else.`],
    ...parts.has('native') ? [] : [`Programs with a window: ${rounds} rounds on a computer that does nothing else, with a graphics card and a display.`],
  ];
  return `${[
    '# Benchmarks',
    'Mosaic against other tools: pages against hand-written ones, Solid, Svelte, Vue, Preact and React, and programs with a window against SwiftUI, AppKit, GTK, Qt, Flutter, Electron, Tauri, Slint, egui and Iced.',
    ...missing.length ? [`**${shown.length ? 'Some numbers are' : 'There are no numbers here yet.** These are'} still missing${shown.length ? ':**' : ':'}`, missing.map(line => `- ${line}`).join('\n')] : [],
    '## Repeat them',
    `On Linux or macOS, with Node 22, Rust and Python:

\`\`\`sh
git clone https://github.com/jay3332/mosaic
cd mosaic
${command} --list            # what can be measured here, what is missing, and how to get it
${command} --short --fetch   # a few minutes, after everything was built: does it work?
${command} --fetch           # everything, for several hours
\`\`\`

Nothing is downloaded without \`--fetch\`, and \`--list\` says what that would be. The results are one file in \`bench/results\`, with the date, the versions, and of the computer only its system, its kind of processor, how many cores it has, and its graphics card if that was used. Then \`node bench/page.mjs\` writes this page.`,
    '## How to read them',
    `- Each computer has a part of its own. Don't compare numbers of two of them.
- Every number that was taken more than once has its spread beside it. If two spreads touch, nobody knows who is faster. Sizes are the same each time.
- Only full runs are here, with ${rounds} rounds, on a computer that did nothing else. Those on computers that are shared with others, such as GitHub's, only show that the command works.
- Every page and every program is used before it is measured. One that does something wrong isn't timed.
- How each number is taken: [pages](web/README.md#what-is-measured), [programs with a window](native/README.md), [large projects](large/README.md#what-is-measured).`,
    ...shown.map(section),
  ].join('\n\n')}\n`;
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const results = readdirSync(join(here, 'results')).filter(name => name.endsWith('.json')).map(name => ({ name, ...JSON.parse(readFileSync(join(here, 'results', name), 'utf8')) }));
  for (const { name, ...result } of results) for (const [part, why] of Object.entries(reasons(result))) if (why?.length) console.log(`${name}, ${part}: not on the page, because ${why.join(', and ')}`);
  writeFileSync(join(here, 'README.md'), page(results));
  console.log('Wrote bench/README.md');
}
