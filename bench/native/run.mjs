// Builds the same three programs with every toolkit, looks whether they do the same, and measures them from outside.
// See README.md.
import { spawnSync } from 'node:child_process';
import { existsSync, lstatSync, mkdirSync, readFileSync, readdirSync, realpathSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { arch, cpus, release, totalmem } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { parseArgs } from 'node:util';
import { build, command, folder, jobs, missing, programs, toolkits } from './build.mjs';
import { check, list, matching, scrolled, typed } from './check.mjs';
import { prepare, Program, renderer, tidy } from './probe.mjs';
import { median, quantile, report } from './report.mjs';
import { canRead, readText } from './screen.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const mac = process.platform === 'darwin';

const usage = `node run.mjs [options]

  --toolkits a,b    which to compare (default: all that this machine can build)
                    ${Object.keys(toolkits).join(', ')}
  --programs a,b    counter, todo, rows (default: all)
  --only a,b        size, check, speed (default: all)
  --samples n       times each program is measured (default 5). Its start is taken three times each
  --jobs n          how many processes compilers may use (default: as they like)
  --virtual         use a display of its own (Xvfb), even if there is a real one. Only on Linux
  --note text       a sentence about the circumstances for the report
  --out dir         where <system>.json and <system>.md go (default: results)
  --no-build        use dist/ as it is
  --list            say what this machine can build, and what it needs for the rest`;

const { values: options } = parseArgs({
  options: {
    toolkits: { type: 'string' }, programs: { type: 'string' }, only: { type: 'string' }, samples: { type: 'string', default: '5' },
    jobs: { type: 'string', default: '0' }, virtual: { type: 'boolean' }, note: { type: 'string' }, out: { type: 'string', default: join(here, 'results') },
    'no-build': { type: 'boolean' }, list: { type: 'boolean' }, help: { type: 'boolean' },
  },
});
function fail(text) {
  console.error(text);
  process.exit(1);
}
function choose(name, all, chosen = options[name]?.split(',') ?? all) {
  for (const one of chosen) if (!all.includes(one)) fail(`--${name}: there is no "${one}". There are ${all.join(', ')}.`);
  return all.filter(one => chosen.includes(one));
}
if (options.help) {
  console.log(usage);
  process.exit();
}
if (options.list) {
  for (const name in toolkits) console.log(`${name.padEnd(9)} ${missing(name) ?? `can be built, version ${toolkits[name].version()}`}`);
  process.exit();
}
const samples = Number(options.samples);
if (!(samples >= 1)) fail('--samples is a number from 1');
jobs.count = Number(options.jobs);
const parts = choose('only', ['size', 'check', 'speed']);
const wanted = choose('programs', Object.keys(programs));

// ---- Building

const problems = [];
const skipped = {}, versions = {};
const runs = [];
for (const name of choose('toolkits', Object.keys(toolkits))) {
  const { title, has = () => true, version } = toolkits[name], reason = missing(name);
  if (reason) {
    skipped[name] = reason;
    console.log(`${title}: skipped, ${reason}`);
    continue;
  }
  versions[name] = version.call(toolkits[name]);
  for (const program of wanted.filter(has)) {
    try {
      const start = performance.now();
      if (!options['no-build']) {
        build(name, program);
        console.log(`${title} ${program}: built in ${Math.round((performance.now() - start) / 1000)} s`);
      }
      const started = command(name, program);
      if (started) runs.push({ toolkit: name, title, program, name: `${title} ${program}`, command: started, starts: [], sessions: [] });
      else console.log(`${title} ${program}: skipped, it isn't built`);
    } catch (error) {
      problems.push(`${title} ${program} can't be built`);
      console.error(error.message);
    }
  }
}

// ---- Size

function sizeOf(path) {
  const info = lstatSync(path);
  if (!info.isDirectory()) return info.isFile() ? info.size : 0;
  return readdirSync(path).reduce((sum, name) => sum + sizeOf(join(path, name)), 0);
}

/**
 * Libraries that every program with a window loads on Linux, whatever it is made with: for C and C++, the display, fonts
 * and the graphics card.
 */
const everywhere = /\/(ld-linux|lib(c|m|dl|rt|pthread|resolv|util|gcc_s|stdc\+\+|atomic|z|zstd|bz2|lzma|elf|expat|bsd|md|cap|ffi|xml2|icu\w+|edit|tinfo|sensors|X\w*|xcb[\w-]*|xkb\w*|xshmfence|ICE|SM|wayland[\w-]*|decor[\w-]*|GL\w*|EGL\w*|OpenGL|gallium[\w.-]*|glapi|gbm|drm\w*|pciaccess|vulkan\w*|LLVM[\w.-]*|SPIRV[\w-]*|fontconfig|freetype|png16|brotli\w*|dbus-1|systemd))[-.]/;

/** The other libraries of the system that the processes have loaded, which somebody without the toolkit doesn't have. */
function systemLibraries(processes, own) {
  const found = new Map();
  for (const id of processes) {
    let maps;
    try {
      maps = readFileSync(`/proc/${id}/maps`, 'utf8');
    } catch {
      continue;
    }
    for (const [, path] of maps.matchAll(/ (\/\S+)$/gm)) {
      // Everything that contains code: libraries, and programs that belong to them, such as the processes of WebKit.
      if (path.startsWith(own) || path.startsWith('/dev/') || found.has(path) || everywhere.test(path) || !/\.so(\.|$)|\/libexec\/|\/webkit/.test(path) || !existsSync(path)) continue;
      found.set(realpathSync(path), statSync(path).size);
    }
  }
  return Object.fromEntries([...found].sort((a, b) => b[1] - a[1]));
}

// ---- Speed

/** Milliseconds that the cores of this computer have worked, for whatever program. */
const busy = () => cpus().reduce((sum, { times: { idle, ...times } }) => sum + Object.values(times).reduce((a, b) => a + b), 0);
const wait = seconds => new Promise(done => setTimeout(done, seconds * 1000));
/** How fast the list should go by, in points per second. A notch moves it by another distance in every toolkit. */
const pace = 7200;
const reading = canRead();

/** Everything that is measured in one program that has just been started. */
async function session(run, program) {
  const result = {};
  const send = text => program.send(text);
  // Until scroll bars have faded away.
  await wait(5);
  result.idle = await send('idle 5');
  const { processes, ...memory } = await send('usage');
  result.memory = memory;
  result.processes = processes.length;
  if (!mac && !run.libraries) run.libraries = systemLibraries(processes, folder(run.toolkit, run.program));
  if (run.program !== 'rows') return result;

  // The caret blinks from here on.
  await send('move 300 33');
  await send('click');
  result.caret = await send('idle 5');
  // Without the right side of the list, where scroll bars fade in and out.
  await send(`look 0 ${list.y} 700 ${list.height}`);
  const visible = text => matching(text).slice(0, 15).map(row => row.id).join();
  const steps = [...Array.from(typed, (letter, i) => [letter === ' ' ? 'space' : letter, typed.slice(0, i), typed.slice(0, i + 1)]),
    ...Array.from(typed, (_, i) => ['BackSpace', typed.slice(0, typed.length - i), typed.slice(0, typed.length - i - 1)])];
  result.keys = [];
  for (const [key, before, after] of steps) {
    const { last, processor } = await send(`key ${key}`);
    const changes = visible(before) !== visible(after);
    if (changes !== (last !== null)) throw new Error(`the list ${changes ? "didn't change" : 'changed'} from "${before}" to "${after}"`);
    result.keys.push({ time: last, processor });
  }

  await send(`move 300 ${list.y + list.height / 2}`);
  result.notches = [];
  for (const notch of [1, 1, 1, 1, 1, 1, -1, -1, -1, -1, -1, -1]) {
    const { first, last, processor, distance } = await send(`wheel ${notch}`);
    if (first === null) throw new Error("the list didn't move");
    result.notches.push({ first, last, processor, distance: Math.abs(distance) });
  }
  const seconds = 3, { frames, ...scroll } = await send(`scroll ${seconds} ${pace / median(result.notches.map(notch => notch.distance))}`);
  // Lists that glide go on after the last notch, but not at full speed.
  const steady = frames.filter(time => time < seconds * 1000), between = steady.slice(1).map((time, i) => time - steady[i]);
  result.scroll = { ...scroll, frames: frames.length, perSecond: steady.length / seconds, median: median(between), high: quantile(between, 0.95), highest: Math.max(...between) };
  if (reading) {
    const picture = join(here, 'build', `${run.toolkit}-scrolled.png`);
    await send(`picture ${picture}`);
    result.scroll.reached = scrolled(readText(picture), text => { throw new Error(`${text} after scrolling`); });
    rmSync(picture);
  }
  await wait(5);
  delete (result.memoryAfter = await send('usage')).processes;
  return result;
}

function shuffle(items) {
  const result = [...items];
  for (let i = result.length - 1; i > 0; i--) {
    const j = Math.floor(Math.random() * (i + 1));
    [result[i], result[j]] = [result[j], result[i]];
  }
  return result;
}

// ---- What is done

const results = {
  date: new Date().toISOString().slice(0, 16).replace('T', ' ') + ' UTC',
  system: `${mac ? `macOS ${ask('sw_vers', '-productVersion')}` : /PRETTY_NAME="(.*)"/.exec(existsSync('/etc/os-release') ? readFileSync('/etc/os-release', 'utf8') : '')?.[1] ?? 'Linux'}, ${release()}, ${arch()}`,
  processor: `${cpus().length} × ${cpus()[0].model.trim()}`,
  memory: totalmem(), note: options.note ?? null, samples, pace, versions, skipped,
};
function ask(name, ...args) {
  return spawnSync(name, args, { encoding: 'utf8' }).stdout?.trim();
}

const names = [...new Set(runs.map(run => run.toolkit))];
if (parts.includes('size')) for (const run of runs) run.size = sizeOf(folder(run.toolkit, run.program));

if (parts.includes('check') || parts.includes('speed')) {
  try {
    results.display = await prepare(options.virtual);
    results.renderer = renderer();
    const pictures = join(here, 'pictures');
    mkdirSync(pictures, { recursive: true });
    if (parts.includes('check')) {
      if (!reading) fail('Checking needs Tesseract to read what windows show (apt install tesseract-ocr, brew install tesseract), or leave it out with --only size,speed');
      for (const run of runs) {
        const program = await Program.start(run.name, run.command);
        try {
          await check(run.program, program, join(pictures, `${run.toolkit}-${run.program}-last.png`), join(pictures, `${run.toolkit}-${run.program}.png`));
          run.right = true;
          console.log(`${run.name}: right`);
        } catch (error) {
          run.right = false;
          problems.push(`${run.name} is wrong`);
          console.error(error.message);
        }
        await program.close().catch(() => {});
      }
    }
    if (parts.includes('speed')) {
      const right = runs.filter(run => run.right !== false), others = [];
      const attempt = async (run, when, action) => {
        try {
          await action();
        } catch (error) {
          problems.push(`${run.name} ${when}: ${error.message.split('\n')[0]}`);
          console.error(`${run.name} ${when}: ${error.message}`);
        }
      };
      // The first start fills caches of files, fonts and shaders. It isn't measured.
      for (const run of right) await attempt(run, 'at the first start', async () => (await Program.start(run.name, run.command)).close());
      for (let sample = 1; sample <= samples; sample++) {
        for (const run of shuffle(right)) {
          await attempt(run, `in round ${sample}`, async () => {
            for (let i = 1; i <= 3; i++) {
              const program = await Program.start(run.name, run.command);
              run.starts.push(program.started);
              if (i === 3) run.sessions.push(await session(run, program).catch(error => program.stop(error)));
              await program.close();
              const before = busy();
              await wait(1);
              others.push((busy() - before) / 10);
            }
          });
        }
        console.log(`Measured ${sample} of ${samples}`);
      }
      results.others = { median: median(others), highest: Math.max(...others) };
      results.scale = right.flatMap(run => run.starts)[0]?.scale;
    }
  } finally {
    tidy();
  }
}

if (!parts.includes('size') && !parts.includes('speed')) {
  if (problems.length) fail(problems.join('\n'));
  process.exit();
}
const out = resolve(options.out), base = join(out, `${mac ? 'macos' : 'linux'}-${arch()}`);
mkdirSync(out, { recursive: true });
results.toolkits = names;
results.problems = problems;
results.programs = runs.map(({ command, name, ...run }) => run);
writeFileSync(`${base}.json`, `${JSON.stringify(results, null, 1)}\n`);
writeFileSync(`${base}.md`, report(results));
console.log(`Wrote ${base}.md`);
if (problems.length) fail(problems.join('\n'));
