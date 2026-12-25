// Builds the same three programs with every toolkit, looks whether they do the same, and measures them.
// See README.md.
import { spawnSync } from 'node:child_process';
import { existsSync, lstatSync, mkdirSync, readFileSync, readdirSync, realpathSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { arch, cpus, release } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { parseArgs } from 'node:util';
import { Worker } from 'node:worker_threads';
import { build, command, folder, jobs, missing, programs, toolkits, version } from './build.mjs';
import { check, matching, scrolled } from './check.mjs';
import { prepare, Program, renderer, tidy, usage } from './probe.mjs';
import { mean, median, quantile, report } from './report.mjs';
import { canRead, readText } from './screen.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const mac = process.platform === 'darwin';

const usual = Object.keys(toolkits).filter(name => !toolkits[name].isVariant);
const others = name => Object.keys(toolkits).filter(other => other.startsWith(`${name}-`)).join(', ');

const help = `node run.mjs [options]

  --toolkits a,b    which to compare (default: all that this machine can build)
                    ${usual.join(', ')}
                    or in other ways: ${others('mosaic')}, and slint-<renderer>[-<style>][-x11|-least][-<opt-level>] with the
                    renderers femtovg, skia, skia-software, software, the styles material, cupertino, cosmic, and the levels s, z
  --programs a,b    counter, todo, rows (default: all)
  --only a,b        size, check, start, idle, scroll, type (default: all). The last four together are called speed
  --samples n       rounds (default 5). In each, every program is started three times and measured once
  --add             adds the rounds to those in the file of results, so that they can be taken in several short pieces
  --jobs n          how many processes compilers may use (default: as they like)
  --virtual         use a display of its own (Xvfb), even if there is a real one. Only on Linux
  --note text       a sentence about the circumstances for the report
  --out dir         where <system>.json and <system>.md go (default: results)
  --no-build        use dist/ as it is
  --list            say what this machine can build, and what it needs for the rest`;

const { values: options } = parseArgs({
  options: {
    toolkits: { type: 'string' }, programs: { type: 'string' }, only: { type: 'string' }, samples: { type: 'string', default: '5' },
    add: { type: 'boolean' }, jobs: { type: 'string', default: '0' }, virtual: { type: 'boolean' }, note: { type: 'string' }, out: { type: 'string', default: join(here, 'results') },
    'no-build': { type: 'boolean' }, list: { type: 'boolean' }, help: { type: 'boolean' },
  },
});
function fail(text) {
  console.error(text);
  process.exit(1);
}
function choose(name, all, usual = all, chosen = options[name]?.split(',') ?? usual) {
  for (const one of chosen) if (!all.includes(one)) fail(`--${name}: there is no "${one}". There are ${usual.join(', ')}, and --help has the rest.`);
  return all.filter(one => chosen.includes(one));
}
if (options.help) {
  console.log(help);
  process.exit();
}
if (options.list) {
  for (const name of usual) console.log(`${name.padEnd(9)} ${missing(name) ?? `can be built, version ${toolkits[name].version()}`}`);
  process.exit();
}
const samples = Number(options.samples);
if (!(samples >= 1)) fail('--samples is a number from 1');
jobs.count = Number(options.jobs);
const speeds = ['start', 'idle', 'scroll', 'type'];
options.only = options.only?.split(',').flatMap(part => part === 'speed' ? speeds : part).join();
const parts = choose('only', ['size', 'check', ...speeds]), isMeasured = speeds.some(part => parts.includes(part));
const wanted = choose('programs', Object.keys(programs));

// ---- Building

const problems = [];
const skipped = {}, versions = {};
const together = names => [...new Set(names.filter(Boolean))].join(', ');
const runs = [];
for (const name of choose('toolkits', Object.keys(toolkits), usual)) {
  const { title, has = () => true } = toolkits[name], reason = missing(name);
  if (reason) {
    skipped[name] = reason;
    console.log(`${title}: skipped, ${reason}`);
    continue;
  }
  for (const program of wanted.filter(has)) {
    try {
      const start = performance.now();
      if (!options['no-build']) {
        await build(name, program);
        console.log(`${title} ${program}: built in ${Math.round((performance.now() - start) / 1000)} s`);
      }
      const started = command(name, program);
      if (started) runs.push({ toolkit: name, title, program, name: `${title} ${program}`, command: started, hasProbe: !!toolkits[name].measured, starts: [], sessions: [] });
      else console.log(`${title} ${program}: skipped, it isn't built`);
    } catch (error) {
      problems.push(`${title} ${program} can't be built`);
      console.error(error.message);
    }
  }
  versions[name] = together(runs.filter(run => run.toolkit === name).map(run => version(name, run.program)));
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
const reading = canRead();

/**
 * Counts how often everything here stood still. What shares out a computer may stop this script together with all that it has started, and
 * a program that is stopped looks like one that needs nothing. In a thread of its own, because this one waits for other programs.
 */
const stops = new Int32Array(new SharedArrayBuffer(4));
if (isMeasured) {
  new Worker(`
    const { workerData } = require('node:worker_threads');
    let last = performance.now();
    setInterval(() => {
      const now = performance.now();
      if (now - last > 500) Atomics.add(workerData, 0, 1);
      last = now;
    }, 50);
  `, { eval: true, workerData: stops }).unref();
}

/** Does it again if everything stood still meanwhile. */
async function undisturbed(action) {
  for (let i = 0; i < 5; i++) {
    const before = Atomics.load(stops, 0), [ended] = await Promise.allSettled([action()]);
    // The thread may notice it a moment later.
    await wait(0.1);
    if (Atomics.load(stops, 0) > before) continue;
    if (ended.status === 'rejected') throw ended.reason;
    return ended.value;
  }
  throw new Error('everything was stopped meanwhile, five times');
}

/** Starts a program in a mode, does something with it, and ends it, whatever happens. */
async function running(run, mode, action = () => {}) {
  const program = await Program.start(run.name, run.command, mode, run.hasProbe);
  try {
    return await action(program);
  } finally {
    await program.stop();
  }
}

/** Numbers of a window that is hidden or has another size are worth nothing. */
function look(run, line) {
  if (line.visible === false) throw new Error('its window was covered');
  if (line.active) throw new Error('it had the keyboard');
  if (line.width !== 800 || line.height !== 600) throw new Error(`its window had ${line.width} × ${line.height} points`);
  return line;
}

/** What the program uses per second while nothing happens. */
async function rest(program) {
  const before = usage(program.id), from = performance.now();
  await wait(5);
  const after = usage(program.id), seconds = (performance.now() - from) / 1000;
  const wakeups = mac ? after.wakeups - before.wakeups : Object.entries(after.wakeups).reduce((sum, [thread, count]) => sum + count - (before.wakeups[thread] ?? 0), 0);
  return { ...after, cpu: (after.cpu - before.cpu) / seconds, wakeups: wakeups / seconds };
}

const start = run => running(run, 'start', program => look(run, program.started));

const idle = run => running(run, 'idle', async program => {
  // Until scroll bars have faded away, and GTK's caret has stopped, which is in the first field from the start.
  await wait(12);
  const { processes, ...result } = await rest(program);
  result.processes = processes.length;
  if (!mac && !run.libraries) run.libraries = systemLibraries(processes, folder(run.toolkit, run.program));
  if (run.program === 'rows' && !run.hasProbe) {
    // The caret blinks from here on. In GTK, that is after a key, not after a click.
    await program.send({ do: 'click', x: 300, y: 33 });
    for (const name of ['a', 'BackSpace']) await program.send({ do: 'key', name });
    const { cpu, wakeups } = await rest(program);
    result.caret = { cpu, wakeups };
  }
  return result;
});

const summed = values => ({ median: median(values), highest: Math.max(...values), values });
const summary = values => values.length ? { mean: mean(values), median: median(values), high: quantile(values, 0.95), slowest: quantile(values, 0.99), highest: Math.max(...values) } : null;

const scroll = run => running(run, 'scroll', async program => {
  const { event, busy, process: each, shown, first, pictures, ...result } = await program.next('scroll');
  if (run.hasProbe) look(run, result);
  result.of ??= each.length;
  result.process = summary(each);
  if (busy) result.busy = summary(busy);
  if (first) result.first = summary(first);
  if (pictures) {
    // Lists that glide go on after the last notch, but not at full speed.
    const steady = pictures.filter(time => time < result.ms), between = steady.slice(1).map((time, i) => time - steady[i]), middle = median(between);
    result.between = summary(between);
    result.uneven = quantile(between.map(time => Math.abs(time - middle)), 0.99);
    result.perSecond = steady.length / result.ms * 1000;
    result.perPicture = each.reduce((a, b) => a + b, 0) / steady.length;
  }
  if (!run.hasProbe && reading) {
    const picture = join(here, 'build', `${run.toolkit}-scrolled.png`);
    await program.send({ do: 'picture', path: picture });
    result.points = scrolled(readText(picture), text => { throw new Error(`${text} after scrolling`); });
    rmSync(picture);
  }
  await wait(5);
  const { memory, own, highest } = usage(program.id);
  return { ...result, memory, own, highestMemory: highest };
});

/** The filter before and after each key of BENCH=type. */
const filters = Array.from({ length: 3 }, () => [...Array.from('red chair', (_, i) => 'red chair'.slice(0, i)), ...Array.from('red chair', (_, i) => 'red chair'.slice(0, 9 - i))]).flat();
const inWindow = filters.map(text => matching(text).slice(0, 15).map(row => row.id).join());

const type = run => running(run, 'type', async program => {
  const { process: each, busy, shown, ...line } = await program.next('type');
  if (run.hasProbe) look(run, line);
  const result = { process: summary(each) };
  if (busy) result.busy = summary(busy);
  if (shown) {
    // Not every key changes what the window shows, but which ones do is known.
    const changing = shown.filter((_, i) => inWindow[i] !== inWindow[(i + 1) % inWindow.length]);
    result.shown = summary(changing.filter(time => time !== null));
    result.missed = changing.filter(time => time === null).length;
    result.of = changing.length;
  }
  return result;
});

function shuffle(items) {
  const result = [...items];
  for (let i = result.length - 1; i > 0; i--) {
    const j = Math.floor(Math.random() * (i + 1));
    [result[i], result[j]] = [result[j], result[i]];
  }
  return result;
}

// ---- What is done

/** A round can be in pieces: a part goes to the first round that hasn't got it. */
function put(run, part, result) {
  let session = run.sessions.find(session => !session[part]);
  if (!session) run.sessions.push(session = {});
  session[part] = result;
}

const base = join(resolve(options.out), `${mac ? 'macos' : 'linux'}-${arch()}`);
const results = {
  date: new Date().toISOString().slice(0, 16).replace('T', ' ') + ' UTC',
  system: `${mac ? `macOS ${ask('sw_vers', '-productVersion')}` : /PRETTY_NAME="(.*)"/.exec(existsSync('/etc/os-release') ? readFileSync('/etc/os-release', 'utf8') : '')?.[1] ?? 'Linux'}, ${release()}, ${arch()}`,
  processor: `${cpus().length} × ${cpus()[0].model.trim()}`,
  // Toolkits that ask for the fonts of the system at their start take longer where there are more.
  fonts: (!mac && ask('fc-list')?.split('\n').length) || null,
  note: options.note ?? null, versions, skipped,
  // Without what doesn't change a number. The folder for the results also belongs to whoever measures.
  commands: [['node run.mjs', ...Object.entries(options).filter(([name, value]) => value !== undefined && !['out', 'note', 'jobs'].includes(name)).map(([name, value]) => value === true ? `--${name}` : `--${name} ${value}`)].join(' ')],
};
function ask(name, ...args) {
  return spawnSync(name, args, { encoding: 'utf8' }).stdout?.trim();
}

if (parts.includes('size')) for (const run of runs) run.size = sizeOf(folder(run.toolkit, run.program));

if (parts.includes('check') || isMeasured) {
  try {
    results.display = await prepare(options.virtual);
    results.renderer = renderer();
    const pictures = join(here, 'pictures');
    mkdirSync(pictures, { recursive: true });
    if (parts.includes('check')) {
      if (!reading) fail('Checking needs Tesseract to read what windows show (apt install tesseract-ocr, brew install tesseract), or leave it out with --only size,speed');
      for (const run of runs) {
        try {
          if (run.hasProbe) {
            // They have a check of their own, which asks the program instead of reading its window.
            const { status, stdout, stderr } = spawnSync(process.execPath, [join(here, 'apps/appkit/shared/check.mjs'), '--pictures', pictures, run.toolkit, run.program], { encoding: 'utf8', env: { ...process.env, NO_BUILD: '1' } });
            if (status) throw new Error(`${run.name}: ${stdout}${stderr}`.trim());
          } else {
            await running(run, 'steps', program => check(run.program, program, join(pictures, `${run.toolkit}-${run.program}-last.png`), join(pictures, `${run.toolkit}-${run.program}.png`)));
          }
          run.right = true;
          console.log(`${run.name}: right`);
        } catch (error) {
          run.right = false;
          problems.push(`${run.name} is wrong`);
          console.error(error.message);
        }
      }
    }
    if (isMeasured) {
      const right = runs.filter(run => run.right !== false), others = [];
      const attempt = async (run, when, measure, keep = () => {}) => {
        try {
          keep(await undisturbed(() => measure(run)));
        } catch (error) {
          problems.push(`${run.name} ${when}: ${error.message.split('\n')[0]}`);
          console.error(`${run.name} ${when}: ${error.message}`);
        }
      };
      // The first start fills caches of files, fonts and shaders. It isn't measured.
      for (const run of right) await attempt(run, 'at the first start', run => running(run, 'start'));
      for (let sample = 1; sample <= samples; sample++) {
        // Three starts of the same program right after each other would all meet the processor at the same speed.
        if (parts.includes('start')) for (let i = 0; i < 3; i++) for (const run of shuffle(right)) {
          await attempt(run, `at a start in round ${sample}`, start, started => run.starts.push(started));
        }
        for (const run of shuffle(right)) {
          for (const [part, measure] of Object.entries({ idle, scroll, type })) {
            if (parts.includes(part) && (part === 'idle' || run.program === 'rows')) await attempt(run, `(${part}) in round ${sample}`, measure, result => put(run, part, result));
          }
          others.push(await undisturbed(async () => {
            const before = busy();
            await wait(1);
            return (busy() - before) / 10;
          }));
        }
        console.log(`Measured ${sample} of ${samples}`);
      }
      if (others.length) results.others = summed(others);
      results.scale = right.flatMap(run => run.starts)[0]?.scale;
    }
  } finally {
    tidy();
  }
}

if (!parts.includes('size') && !isMeasured) {
  if (problems.length) fail(problems.join('\n'));
  process.exit();
}
mkdirSync(dirname(base), { recursive: true });
results.programs = runs.map(({ command, name, ...run }) => run);
// Only now, because another run may have added its rounds meanwhile.
const earlier = options.add && existsSync(`${base}.json`) ? JSON.parse(readFileSync(`${base}.json`, 'utf8')) : null;
if (earlier) {
  for (const run of earlier.programs) {
    const now = results.programs.find(other => other.toolkit === run.toolkit && other.program === run.program);
    if (!now) {
      results.programs.push(run);
      continue;
    }
    now.starts.unshift(...run.starts);
    const all = [...run.sessions, ...now.sessions];
    now.sessions = [];
    for (const session of all) for (const part in session) put(now, part, session[part]);
    for (const what of ['size', 'libraries', 'right']) now[what] ??= run[what];
  }
  results.since = earlier.since ?? earlier.date;
  results.commands = [...new Set([...earlier.commands, ...results.commands])];
  results.skipped = { ...earlier.skipped, ...results.skipped };
  // Rounds with another version count too, but the report has to say so.
  for (const [name, all] of Object.entries(earlier.versions)) versions[name] = together([...all.split(', '), ...(versions[name] ?? '').split(', ')]);
  for (const what of ['display', 'renderer', 'scale', 'fonts', 'note']) results[what] ??= earlier[what];
  const others = [...earlier.others?.values ?? [], ...results.others?.values ?? []];
  if (others.length) results.others = summed(others);
}
results.toolkits = Object.keys(toolkits).filter(name => results.programs.some(run => run.toolkit === name));
results.problems = [...earlier?.problems ?? [], ...problems];
// Rounds that were added may have only some of the programs and parts, so not all of them are there equally often.
const rounds = results.programs.flatMap(run => [Math.floor(run.starts.length / 3), ...['idle', 'scroll', 'type'].map(part => run.sessions.filter(session => session[part]).length)]).filter(Boolean);
results.samples = rounds.length ? [Math.min(...rounds), Math.max(...rounds)] : [0, 0];
writeFileSync(`${base}.json`, `${JSON.stringify(results, null, 1)}\n`);
writeFileSync(`${base}.md`, report(results));
console.log(`Wrote ${base}.md`);
if (problems.length) fail(problems.join('\n'));
