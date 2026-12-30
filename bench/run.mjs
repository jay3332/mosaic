// Measures Mosaic against others, on pages and in windows, with one command. README.md says more.
import { spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { arch, availableParallelism, homedir, hostname, tmpdir, userInfo } from 'node:os';
import { dirname, join, relative } from 'node:path';
import { fileURLToPath } from 'node:url';
import { parseArgs } from 'node:util';
import { folder, missing, programs, toolkits } from './native/build.mjs';
import { canRead } from './native/screen.mjs';
import { clean, isSoftware, personal, rounds } from './results.mjs';

const here = dirname(fileURLToPath(import.meta.url)), root = join(here, '..');
const mac = process.platform === 'darwin';

const { values: options } = parseArgs({ options: { short: { type: 'boolean' }, fetch: { type: 'boolean' }, list: { type: 'boolean' }, help: { type: 'boolean' } } });
if (options.help) {
  console.log(`node bench/run.mjs [options]

  --short    a few minutes, to see whether everything works. Without it, everything is measured, which takes several hours
  --fetch    download what is missing. Without it, nothing is downloaded: it says what would be, and stops
  --list     only say what can be measured here, and what is missing`);
  process.exit();
}
function fail(text) {
  console.error(text);
  process.exit(1);
}
if (!mac && process.platform !== 'linux') fail('This runs on Linux and macOS.');
if (parseInt(process.versions.node) < 22) fail(`This needs Node 22 or newer, and here is ${process.versions.node}: https://nodejs.org`);

// Without --fetch, cargo, rustup and npm can't download anything either.
const env = { ...process.env, ...options.fetch ? {} : { CARGO_NET_OFFLINE: 'true', RUSTUP_AUTO_INSTALL: '0', npm_config_offline: 'true' } };
const works = (command, args, cwd = root) => spawnSync(command, args, { cwd, env, stdio: 'ignore' }).status === 0;
const says = (command, ...args) => spawnSync(command, args, { cwd: root, env, encoding: 'utf8' }).stdout?.trim().split('\n')[0] || undefined;
const there = command => works('sh', ['-c', 'command -v "$1"', 'sh', command]);
function run(command, args, more = {}) {
  console.log(`\n> ${[command === process.execPath ? 'node' : command, ...args].map(arg => arg.startsWith(root) ? relative(root, arg) : arg).join(' ')}`);
  return spawnSync(command, args, { cwd: root, stdio: 'inherit', ...more, env: { ...env, ...more.env } }).status === 0;
}

// ---- What is here

const without = [], downloads = [];
/** Whether all of these are there. What isn't is said, with the way to get it. */
function has(part, needs) {
  const gone = needs.filter(([isThere]) => !isThere).map(([, install]) => install);
  if (gone.length) without.push(`${part}: needs ${gone.join(' and ')}`);
  return !gone.length;
}
const host = /^host: (.*)$/m.exec(spawnSync('rustc', ['-vV'], { cwd: root, env, encoding: 'utf8' }).stdout)?.[1];
const hasCrates = manifest => works('cargo', ['fetch', '--locked', '--offline', '--target', host, '--manifest-path', join(here, manifest)]);
/** A download that is missing: what it is, and the command, unless the build of a toolkit does it. */
const download = (isThere, what, ...command) => isThere || downloads.push({ what, command });

if (!has('its compiler', [[there('cargo') && host, 'Rust (https://rustup.rs)'], [there('python3'), mac ? '`xcode-select --install`' : '`apt install python3`']])) {
  fail(`Mosaic can't be built here: ${without[0]}`);
}
const cli = join(root, 'crates/mosaic_cli/Cargo.toml');
download(hasCrates('../crates/mosaic_cli/Cargo.toml'), 'the crates of Mosaic, from crates.io', 'cargo', 'fetch', '--locked', '--target', host, '--manifest-path', cli);

const web = join(here, 'web');
/** Chromium of the version that the tests of the site have too, so that everybody measures in the same one. */
const playwright = JSON.parse(readFileSync(join(root, 'site/package.json'), 'utf8')).devDependencies.playwright;
function chromium() {
  try {
    return createRequire(join(web, 'run.mjs'))('playwright').chromium.executablePath();
  } catch {
    return '';
  }
}
const hasWeb = has('pages', [[there('npm'), mac ? '`brew install node`' : '`apt install npm`']]);
if (hasWeb) {
  const hasPackages = works('npm', ['ls'], web);
  download(hasPackages, 'the tools that pages are compared with, from npm', 'npm', 'ci', '--no-audit', '--no-fund', '--prefix', web);
  // `npm ci` takes away what isn't in its list, so this one comes after it in any case.
  const hasPlaywright = hasPackages && chromium();
  download(hasPlaywright, `Playwright ${playwright}, from npm`, 'npm', 'install', '--no-save', '--no-audit', '--no-fund', '--prefix', web, `playwright@${playwright}`);
  download(hasPlaywright && existsSync(chromium()), 'its Chromium, into the cache of Playwright', process.execPath, join(web, 'node_modules/playwright/cli.js'), 'install', 'chromium');
}

/** The short run only has toolkits that compile in seconds. The full one also has Slint in the ways that `compare.mjs` asks for. */
const wanted = options.short ? ['mosaic', 'gtk', 'qt'] : [...Object.keys(toolkits).filter(name => !toolkits[name].isVariant), 'slint-software', 'slint-software-least-z'];
const chosen = wanted.filter(name => {
  const reason = missing(name);
  if (reason && !reason.startsWith('not for')) without.push(`${toolkits[name].title}: ${reason}`);
  return !reason;
});
const hasNative = has('programs with a window', [
  [canRead(), mac ? '`brew install tesseract`' : '`apt install tesseract-ocr`'],
  ...mac ? [] : [
    [there('cc') && works('pkg-config', ['--exists', 'x11', 'xext', 'xtst', 'xdamage', 'xres', 'libpng']), '`apt install gcc pkg-config libx11-dev libxext-dev libxtst-dev libxdamage-dev libxres-dev libpng-dev`'],
    [process.env.DISPLAY || there('Xvfb'), 'a display, or `apt install xvfb`'],
    [there('glxinfo'), '`apt install mesa-utils`, which says what paints'],
  ],
]);
/** Toolkits that download while they are built. Once that is done for this version, nothing is missing. */
const isBuilt = name => Object.keys(programs).every(program => {
  const note = `${folder(name, program)}.version`;
  return existsSync(note) && readFileSync(note, 'utf8').trim() === toolkits[name].version();
});
if (hasNative) {
  for (const [name, what] of Object.entries({ flutter: 'its packages, from pub.dev', electron: 'its packages from npm, and Electron itself from GitHub', tauri: 'its packages from npm, and its crates from crates.io' })) {
    if (chosen.includes(name)) download(isBuilt(name), `${toolkits[name].title}: ${what}`);
  }
}

const releases = 'https://github.com/slint-ui/slint/releases';
const hasLarge = !options.short && !mac && has('large projects', [
  [there('clang') && there('xauth') && there('dbus-daemon') && there(process.env.XVFB ?? 'Xvfb'), '`apt install clang xauth dbus xvfb`'],
  ...Object.entries({ SLINT_VIEWER: 'slint-viewer', SLINT_LSP: 'slint-lsp', SLINT_COMPILER: 'slint-compiler' })
    .map(([variable, name]) => [there(process.env[variable] ?? name), `${name} (${releases}, in the path or in ${variable})`]),
]);

// Slint's large projects have the same crates as its small programs.
for (const [name, isChosen] of [['slint', hasNative && chosen.includes('slint') || hasLarge], ['egui', hasNative && chosen.includes('egui')], ['iced', hasNative && chosen.includes('iced')]]) {
  if (isChosen) download(hasCrates(`native/apps/${name}/Cargo.toml`), `the crates of ${toolkits[name].title}, from crates.io`);
}

console.log(`Measured are:
${[
    hasWeb && '- pages: hand-written, Mosaic, Solid, Svelte, Vue, Preact, React',
    hasNative && `- programs with a window: ${chosen.map(name => toolkits[name].title).join('; ')}`,
    hasLarge && '- large projects: Mosaic and Slint',
  ].filter(Boolean).join('\n') || '- nothing'}`);
if (without.length) console.log(`\nLeft out, because something is missing:\n${without.map(line => `- ${line}`).join('\n')}`);
if (downloads.length) console.log(`\n${options.fetch && !options.list ? 'Downloaded now' : 'Has to be downloaded'}:\n${downloads.map(({ what }) => `- ${what}`).join('\n')}`);
if (options.list) process.exit();
if (!hasWeb && !hasNative) process.exit(1);
if (downloads.length && !options.fetch) fail('\nNothing was downloaded or measured. The same command with --fetch does both.');
if (!options.short) console.log('\nThis takes several hours. Leave the computer alone until it is done, plugged in, and with its screen on.');

// ---- Measuring

const problems = [];
const step = (what, isDone) => isDone || problems.push(what);
for (const { what, command: [command, ...args] } of downloads) if (command && !run(command, args)) fail(`This couldn't be downloaded: ${what}`);

// Where native/build.mjs builds it too, so that it is only compiled once.
const target = join(here, 'native/build/mosaic/target'), mosaic = join(target, 'release/mosaic');
if (!run('cargo', ['build', '--release', '--locked', '--manifest-path', cli], { env: { CARGO_TARGET_DIR: target } })) fail("Mosaic can't be built");

const now = new Date().toISOString(), work = mkdtempSync(join(tmpdir(), 'mosaic-bench-'));
const measured = { large: [] };
const read = path => existsSync(path) ? JSON.parse(readFileSync(path, 'utf8')) : undefined;
if (hasWeb) {
  step('pages', run(process.execPath, [join(web, 'run.mjs'), '--out', work, ...options.short ? ['--samples', '2', '--repeats', '1'] : ['--samples', String(rounds)]], { env: { MOSAIC: mosaic } }));
  measured.web = read(join(work, 'results.json'));
}
if (hasNative) {
  step('programs with a window', run(process.execPath, [join(here, 'native/run.mjs'), '--out', work, '--toolkits', chosen.join(), '--samples', String(options.short ? 1 : rounds)]));
  measured.native = read(join(work, `${mac ? 'macos' : 'linux'}-${arch()}.json`));
}
// The parts and their rounds are those of bench/large/README.md. More than 1,000 components are too many for builds.
if (hasLarge) for (const count of [100, 1000, 5000]) {
  const project = join(work, `large-${count}`), out = `${project}.json`, script = join(here, 'large/measure.mjs');
  const measure = (...args) => run(process.execPath, [script, project, ...args, '--out', out], { env: { MOSAIC: mosaic } });
  step(`${count} components`, run(process.execPath, [join(here, 'large/generate.mjs'), String(count), project]) && measure('preview', 'editor', 'check', '--rounds', String(rounds))
    && (count > 1000 || measure('build', 'release', '--rounds', '3')));
  const result = read(out);
  if (result) measured.large.push(result);
}
if (!measured.web && !measured.native) fail('\nNothing was measured. The reason is above.');

// ---- One file

const commit = says('git', 'rev-parse', '--short=9', 'HEAD'), renderer = measured.native?.renderer;
const distribution = existsSync('/etc/os-release') && /PRETTY_NAME="(.*)"/.exec(readFileSync('/etc/os-release', 'utf8'))?.[1];
const form = options.short ? 'short' : 'full', system = mac ? 'macos' : 'linux';
const result = clean({
  date: `${now.slice(0, 16).replace('T', ' ')} UTC`, form, shared: !!process.env.CI,
  machine: { system: mac ? `macOS ${says('sw_vers', '-productVersion')}` : distribution || 'Linux', arch: arch(), cores: availableParallelism(), ...!isSoftware(renderer) && { card: renderer } },
  versions: {
    mosaic: says(mosaic, '--version'), commit, changed: !!commit && !!says('git', 'status', '--porcelain', '--untracked-files=no'),
    node: process.version, rust: says('rustc', '--version'), c: says('cc', '--version'), clang: hasLarge ? says('clang', '--version') : undefined, chromium: measured.web?.machine.chromium,
  },
}, measured);
const text = `${JSON.stringify(result, null, 1)}\n`;
const found = personal(text, [hostname(), userInfo().username, homedir(), root]);
if (found.length) {
  const kept = join(work, 'result.json');
  writeFileSync(kept, text);
  fail(`\nThe results have something in them that may be yours, so they aren't in bench/results: ${[...new Set(found)].join(', ')}\nLook at them before you give them to anybody: ${kept}`);
}
const to = join(here, 'results', `${now.slice(0, 10)}-${system}-${arch()}-${form}.json`);
mkdirSync(dirname(to), { recursive: true });
writeFileSync(to, text);
rmSync(work, { recursive: true, force: true });
console.log(`\nWrote ${relative(root, to)}`);
if (problems.length) fail(`Not everything went well, and the reason is above: ${problems.join(', ')}`);
