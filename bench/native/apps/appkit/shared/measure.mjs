// Measures the programs. The README next to this folder says what each number is.
// node measure.mjs [--no-build] [--rounds 5] [--keep file] [kit or program ...]
import { readdir, stat, writeFile } from 'node:fs/promises';
import { cpus, loadavg } from 'node:os';
import { app, build, kits, native, programs, run, start, usage } from './programs.mjs';

const args = process.argv.slice(2);
const option = (name, fallback) => { const at = args.indexOf(name); return at < 0 ? fallback : args.splice(at, 2)[1]; };
const flag = name => { const at = args.indexOf(name); return at >= 0 && !!args.splice(at, 1); };
const rounds = Number(option('--rounds', 5)), file = option('--keep', `${native}appkit/results.json`), isBuilt = flag('--no-build');
const unknown = args.filter(name => !kits.includes(name) && !(name in programs));
if (unknown.length || !(rounds > 0)) throw new Error(`Unknown: ${unknown.join(' ') || '--rounds'}`);
const pick = all => { const some = all.filter(name => args.includes(name)); return some.length ? some : all; };
const chosenKits = pick(kits), chosen = pick(Object.keys(programs));
const pairs = chosen.flatMap(program => chosenKits.map(kit => [kit, program]));

const sleep = seconds => new Promise(resolve => setTimeout(resolve, seconds * 1000));
const sorted = values => [...values].sort((a, b) => a - b);
const median = values => { const all = sorted(values), half = all.length >> 1; return all.length % 2 ? all[half] : (all[half - 1] + all[half]) / 2; };
const spread = values => ({ median: median(values), p95: sorted(values)[Math.ceil(values.length * 0.95) - 1], max: Math.max(...values) });
const shuffled = values => values.map(value => [Math.random(), value]).sort(([a], [b]) => a - b).map(([, value]) => value);

async function size(path) {
  if (!(await stat(path)).isDirectory()) return (await stat(path)).size;
  const parts = await Promise.all((await readdir(path)).map(name => size(`${path}/${name}`)));
  return parts.reduce((sum, part) => sum + part, 0);
}

const problems = new Set(), results = Object.fromEntries(pairs.map(pair => [pair.join('/'), {}]));

/** The next line of a program, looked at: numbers of a window that is hidden or has another size are worth nothing. */
async function next(kit, program, running) {
  const line = await running.next(), name = `${kit}/${program}`;
  if (!line.visible) problems.add(`${name}: the window was covered`);
  if (line.active) problems.add(`${name}: the program had the keyboard`);
  if (line.width !== 800 || line.height !== 600) problems.add(`${name}: the window was ${line.width} by ${line.height}`);
  results[name].screen = { width: line.width, height: line.height, scale: line.scale, hz: line.hz };
  return line;
}

async function measureStart() {
  const samples = Object.fromEntries(pairs.map(pair => [pair.join('/'), []]));
  // The first round fills the system's caches and doesn't count.
  for (let round = 0; round <= rounds; round++) {
    for (const [kit, program] of shuffled(pairs)) {
      const running = start(kit, program, 'start'), { ms, cpu, frames } = await next(kit, program, running);
      if (round) samples[`${kit}/${program}`].push({ ms, cpu, frames });
      await running.end;
    }
  }
  for (const [name, all] of Object.entries(samples)) results[name].start = { ms: spread(all.map(({ ms }) => ms)), cpu: spread(all.map(({ cpu }) => cpu)), samples: all };
}

async function measureIdle() {
  const all = pairs.map(([kit, program], place) => ({ kit, program, running: start(kit, program, 'idle', { env: { PLACE: String(place) } }) }));
  try {
    await Promise.all(all.map(({ kit, program, running }) => next(kit, program, running)));
    await sleep(3);
    const look = () => Promise.all(all.map(({ running }) => usage(running.pid))), before = await look(), begun = performance.now();
    await sleep(5);
    const after = await look(), seconds = (performance.now() - begun) / 1000;
    all.forEach(({ kit, program }, index) => {
      results[`${kit}/${program}`].idle = { memory: after[index].memory, cpuPerSecond: (after[index].cpu - before[index].cpu) / seconds, wakeupsPerSecond: (after[index].wakeups - before[index].wakeups) / seconds };
    });
  } finally {
    await Promise.all(all.map(({ running }) => running.stop()));
  }
}

async function measureFrames() {
  const kept = {};
  const same = (what, name, value) => {
    kept[what] ??= value;
    if (JSON.stringify(kept[what]) !== JSON.stringify(value)) problems.add(`${name}: what it did while ${what} isn't what the others did`);
  };
  for (const kit of shuffled(chosenKits)) {
    const name = `${kit}/rows`, scrolling = start(kit, 'rows', 'scroll');
    try {
      await next(kit, 'rows', scrolling);
      const { busy, process, late, points, interval, ms } = await next(kit, 'rows', scrolling);
      same('scrolling', name, points);
      await sleep(2);
      const { memory, highest } = await usage(scrolling.pid);
      results[name].scroll = { busy: spread(busy), process: spread(process), frames: busy.length, late, points, interval, ms, memory, highest };
    } finally {
      await scrolling.stop();
    }
    const typing = start(kit, 'rows', 'type');
    await next(kit, 'rows', typing);
    const { busy, process, rows } = await next(kit, 'rows', typing);
    same('typing', name, rows);
    results[name].type = { busy: spread(busy), process: spread(process), keys: busy.length };
    await typing.end;
  }
}

if (!isBuilt) await build(chosenKits, chosen);
const load = [loadavg()[0]], begun = performance.now();
for (const [kit, program] of pairs) {
  const path = app(kit, program, 'plain');
  results[`${kit}/${program}`].size = { bundle: await size(path), program: await size(`${path}/Contents/MacOS/${programs[program]}`) };
}
await measureStart();
await measureIdle();
if (chosen.includes('rows')) await measureFrames();
load.push(loadavg()[0]);
if (Math.max(...load) > cpus().length / 5) problems.add(`the computer was busy (load ${load.map(value => value.toFixed(1)).join(' and ')} on ${cpus().length} cores)`);
const [system, chip, swift, power] = await Promise.all([['sw_vers', '-productVersion'], ['sysctl', '-n', 'machdep.cpu.brand_string'], ['swiftc', '--version'], ['pmset', '-g', 'batt']]
  .map(async ([name, ...rest]) => (await run(name, rest)).stdout.trim().split('\n')[0]));
await writeFile(file, `${JSON.stringify({ date: new Date().toISOString(), system, chip, swift, power, load, rounds, problems: [...problems], results }, null, 2)}\n`);

const table = (title, columns, rows) => {
  if (!rows.length) return;
  const lines = [[title, ...columns], ...rows], widths = lines[0].map((_, column) => Math.max(...lines.map(line => line[column].length)));
  console.log(`\n${lines.map(line => line.map((cell, column) => (column ? cell.padStart(widths[column]) : cell.padEnd(widths[column]))).join('   ')).join('\n')}`);
};
const kB = bytes => (bytes / 1000).toFixed(0), MB = bytes => (bytes / 1e6).toFixed(1), three = ({ median, p95, max }) => [median, p95, max].map(value => value.toFixed(2));
const names = Object.keys(results);
table('program', ['bundle kB', 'program kB', 'first frame ms', 'its CPU ms', 'idle MB', 'idle CPU ms/s', 'wakeups/s'], names.map(name => {
  const { size, start, idle } = results[name];
  return [name, kB(size.bundle), kB(size.program), start.ms.median.toFixed(0), start.cpu.median.toFixed(0), MB(idle.memory), idle.cpuPerSecond.toFixed(2), idle.wakeupsPerSecond.toFixed(1)];
}));
const framed = names.filter(name => results[name].type);
for (const [key, title] of [['type', 'a key'], ['scroll', 'a frame of scrolling']]) {
  table(title, ['main thread ms', '95 %', 'most', 'all threads CPU ms', '95 %', 'most'], framed.map(name => [name, ...three(results[name][key].busy), ...three(results[name][key].process)]));
}
table('after scrolling', ['late frames', 'of', 'every ms', 'MB', 'most MB'], framed.map(name => {
  const { late, frames, interval, memory, highest } = results[name].scroll;
  return [name, String(late), String(frames), interval.toFixed(1), MB(memory), MB(highest)];
}));
console.log(`\n${system}, ${chip}, ${results[names[0]].screen.hz} Hz, scale ${results[names[0]].screen.scale}; ${((performance.now() - begun) / 1000).toFixed(0)} s; everything is in ${file.replace(native, 'bench/native/apps/')}`);
for (const problem of problems) console.log(`Not valid: ${problem}`);
process.exit(problems.size ? 1 : 0);
