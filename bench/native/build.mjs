// How every program is built for release. Each function `build` fills an empty folder dist/<toolkit>/<program>/ with what
// a person would get, and nothing else, and says how it is started.
import { execFileSync, spawnSync } from 'node:child_process';
import { chmodSync, copyFileSync, cpSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { basename, dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { app, build as buildApple } from './apps/appkit/shared/programs.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const mac = process.platform === 'darwin';
const apps = join(here, 'apps'), work = join(here, 'build');
const web = join(here, '../web');

export const programs = { counter: 'Counter', todo: 'To do', rows: 'Rows' };
export const jobs = { count: 0 };

// ---- Tools

function run(command, args, options = {}) {
  const { status, error, stdout, stderr } = spawnSync(command, args, { encoding: 'utf8', maxBuffer: 1 << 28, ...options, env: { ...process.env, ...options.env } });
  if (error) throw error;
  if (status) throw new Error(`${command} ${args.join(' ')} failed:\n${`${stdout}\n${stderr}`.trim().split('\n').slice(-40).join('\n')}`);
  return stdout;
}
/** What a command prints, or null if it isn't there or fails. */
function ask(command, ...args) {
  try {
    return execFileSync(command, args, { encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'] }).trim();
  } catch {
    return null;
  }
}
const read = path => readFileSync(path, 'utf8');
const readJson = path => JSON.parse(read(path));
const write = (path, text) => {
  mkdirSync(dirname(path), { recursive: true });
  writeFileSync(path, text);
};
const parallel = () => jobs.count ? [`-j${jobs.count}`] : [];
const strip = path => run('strip', mac ? ['-x', path] : [path]);
/** The version of a dependency in a Cargo.toml or package.json of this folder. */
const pinned = (path, name) => new RegExp(`"?${name}"? ?[=:] ?(?:{ version = )?"=?([^"]+)"`).exec(read(join(apps, path)))[1];

/** Makes a program for macOS out of an executable file. */
function bundle(executable, program, to) {
  const contents = join(to, `${programs[program]}.app/Contents`);
  mkdirSync(join(contents, 'MacOS'), { recursive: true });
  copyFileSync(executable, join(contents, 'MacOS', program));
  chmodSync(join(contents, 'MacOS', program), 0o755);
  write(join(contents, 'Info.plist'), `<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleExecutable</key><string>${program}</string>
  <key>CFBundleIdentifier</key><string>dev.mosaic.bench.${program}</string>
  <key>CFBundleName</key><string>${programs[program]}</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>1.0</string>
  <key>CFBundleVersion</key><string>1</string>
  <key>LSMinimumSystemVersion</key><string>14.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSPrincipalClass</key><string>NSApplication</string>
</dict>
</plist>
`);
  run('codesign', ['--force', '--sign', '-', join(to, `${programs[program]}.app`)]);
}
/** Puts a single executable file where it belongs. */
function deliver(executable, program, to) {
  if (mac) bundle(executable, program, to);
  else copyFileSync(executable, join(to, program));
}

// ---- Languages

/** What Rust calls this computer. Only if it is named, flags for the compiler stay away from build scripts and macros. */
const host = () => /^host: (.*)$/m.exec(ask('rustc', '-vV'))[1];

function cargo(toolkit, { features = [], env, flags } = {}) {
  return (program, to) => {
    const folder = join(work, toolkit), chosen = features.length ? ['--no-default-features', '--features', features.join()] : [], target = flags ? host() : '';
    run('cargo', ['build', '--release', '--locked', ...parallel(), '--manifest-path', join(apps, toolkit, 'Cargo.toml'), '--target-dir', folder, '--bin', program, ...chosen, ...flags ? ['--target', target] : []],
      { cwd: join(apps, toolkit), env: { ...env, ...flags ? { RUSTFLAGS: flags } : {} } });
    deliver(join(folder, target, 'release', program), program, to);
  };
}

/** `mosaic build` from this repository makes them. What somebody has put into apps/mosaic/<program>/ goes first. */
function mosaic(title, optimize) {
  const own = program => join(apps, 'mosaic', program);
  return {
    title,
    systems: ['linux', 'darwin'],
    needs: [needs.cargo, needs.python],
    version: () => existsSync(own('version')) ? read(own('version')).trim() : ask('git', '-C', join(here, '../..'), 'log', '-1', '--format=%h', '--', 'crates', 'std', 'Cargo.lock') || 'unknown',
    build(program, to) {
      if (existsSync(own(program))) return cpSync(own(program), to, { recursive: true, verbatimSymlinks: true });
      const at = join(work, 'mosaic'), out = join(at, optimize, program);
      run('cargo', ['run', '--release', '--locked', ...parallel(), '--manifest-path', join(here, '../../crates/mosaic_cli/Cargo.toml'), '--',
        'build', own(`${program}.mos`), '--target', mac ? 'macos' : 'linux', '--optimize', optimize, '--offline', '--out', out], { env: { CARGO_TARGET_DIR: join(at, 'target'), MOSAIC_CACHE: join(at, 'cache') } });
      // Beside it are the licenses, and packages of the same program. The programs of the other toolkits are without theirs too.
      const made = readdirSync(out).find(name => mac ? name.endsWith('.app') : !/^\.|\.(txt|AppImage|deb)$/.test(name));
      cpSync(join(out, made), join(to, mac ? made : program), { recursive: true, verbatimSymlinks: true });
    },
  };
}

/** Both have their own script. It makes the program, and a second copy with a probe in it, which is the one that is measured. */
function apple(toolkit, title) {
  return {
    title,
    systems: ['darwin'],
    needs: [needs.xcode, needs.appleSilicon],
    version: () => ask('xcrun', 'swiftc', '--version')?.split('\n')[0],
    async build(program, to) {
      await buildApple([toolkit], [program]);
      const from = app(toolkit, program, 'plain');
      cpSync(from, join(to, basename(from)), { recursive: true, verbatimSymlinks: true });
    },
    measured: program => app(toolkit, program, 'measured'),
  };
}

/** The pages that Electron and Tauri show: the hand-written ones of bench/web, and the rows in shared/web. */
function page(program, to) {
  const vanilla = join(web, 'apps/vanilla'), own = join(here, 'shared/web');
  const from = program === 'rows' ? own : vanilla;
  mkdirSync(to, { recursive: true });
  write(join(to, 'index.html'), `<!doctype html>
<html lang="en">
<meta charset="utf-8">
<title>${programs[program]}</title>
<link rel="stylesheet" href="app.css">
<script type="module" src="app.js"></script>
<body>
${read(join(from, `${program}.html`)).trim()}
`);
  const styles = [join(web, 'shared/style/base.css'), program === 'rows' ? join(own, 'rows.css') : join(web, `shared/style/${program}.css`)];
  write(join(to, 'app.css'), styles.map(read).join(''));
  copyFileSync(join(from, `${program}.js`), join(to, 'app.js'));
  if (program === 'todo') copyFileSync(join(vanilla, 'reconcile.js'), join(to, 'reconcile.js'));
  if (program === 'rows') copyFileSync(join(web, 'shared/data.js'), join(to, 'data.js'));
}

function installPackages(toolkit) {
  const from = join(apps, toolkit), to = join(work, toolkit);
  mkdirSync(to, { recursive: true });
  const lock = read(join(from, 'package-lock.json'));
  if (existsSync(join(to, 'node_modules')) && existsSync(join(to, 'package-lock.json')) && read(join(to, 'package-lock.json')) === lock) return to;
  for (const name of ['package.json', 'package-lock.json']) copyFileSync(join(from, name), join(to, name));
  run('npm', ['ci', '--no-audit', '--no-fund'], { cwd: to });
  return to;
}

// ---- Toolkits

const has = (command, ...args) => ask(command, ...args) !== null;
const needs = {
  cargo: { there: () => has('cargo', '--version'), install: { linux: 'https://rustup.rs', darwin: 'https://rustup.rs' } },
  python: { there: () => has('python3', '--version'), install: { linux: 'apt install python3', darwin: 'xcode-select --install' } },
  npm: { there: () => has('npm', '--version'), install: { linux: 'apt install npm', darwin: 'brew install node' } },
  xcode: { there: () => has('xcrun', '--find', 'swiftc'), install: { darwin: 'xcode-select --install' } },
  appleSilicon: { there: () => process.arch === 'arm64' && parseInt(ask('sw_vers', '-productVersion')) >= 15, install: { darwin: "a Mac with Apple's processor and macOS 15" } },
  fullXcode: { there: () => has('xcodebuild', '-version'), install: { darwin: 'Xcode from the App Store, then sudo xcode-select -s /Applications/Xcode.app' } },
  library: (name, install) => ({ there: () => has('pkg-config', '--exists', name), install }),
};
const qmake = () => ['qmake6', '/usr/lib/qt6/bin/qmake', 'qmake'].find(name => ask(name, '-query', 'QT_VERSION')?.startsWith('6'));
const flutter = () => [process.env.FLUTTER_ROOT && join(process.env.FLUTTER_ROOT, 'bin/flutter'), 'flutter', join(homedir(), 'flutter/bin/flutter')].find(name => name && has(name, '--version', '--machine', '--suppress-analytics'));

export const toolkits = {
  mosaic: mosaic('Mosaic', 'balanced'),
  swiftui: apple('swiftui', 'SwiftUI'),
  appkit: apple('appkit', 'AppKit'),
  gtk: {
    title: 'GTK 4',
    systems: ['linux'],
    needs: [
      { there: () => has('meson', '--version') && has('ninja', '--version'), install: { linux: 'apt install meson ninja-build' } },
      needs.library('gtk4', { linux: 'apt install libgtk-4-dev' }),
    ],
    version: () => ask('pkg-config', '--modversion', 'gtk4'),
    build(program, to) {
      const build = join(work, 'gtk');
      if (!existsSync(join(build, 'build.ninja'))) run('meson', ['setup', build, join(apps, 'gtk')]);
      run('ninja', ['-C', build, ...parallel(), program]);
      copyFileSync(join(build, program), join(to, program));
      strip(join(to, program));
    },
  },
  qt: {
    title: 'Qt Quick',
    systems: ['linux', 'darwin'],
    needs: [
      { there: () => has('cmake', '--version') && has('ninja', '--version'), install: { linux: 'apt install cmake ninja-build', darwin: 'brew install cmake ninja' } },
      {
        there: () => qmake() !== undefined && existsSync(join(ask(qmake(), '-query', 'QT_INSTALL_QML'), 'QtQuick/Controls')) && ['lib/Qt6Quick', 'lib/cmake/Qt6Quick'].some(path => existsSync(join(ask(qmake(), '-query', 'QT_INSTALL_PREFIX'), path)) || existsSync(join(ask(qmake(), '-query', 'QT_INSTALL_LIBS'), 'cmake/Qt6Quick'))),
        install: {
          linux: 'apt install qt6-base-dev qt6-declarative-dev qml6-module-qtquick qml6-module-qtquick-controls qml6-module-qtquick-layouts qml6-module-qtquick-templates qml6-module-qtquick-window qml6-module-qtqml qml6-module-qtqml-models qml6-module-qtqml-workerscript',
          darwin: 'brew install qt',
        },
      },
    ],
    version: () => ask(qmake(), '-query', 'QT_VERSION'),
    build(program, to) {
      const build = join(work, 'qt');
      run('cmake', ['-G', 'Ninja', '-S', join(apps, 'qt'), '-B', build, '-DCMAKE_BUILD_TYPE=Release', `-DCMAKE_PREFIX_PATH=${ask(qmake(), '-query', 'QT_INSTALL_PREFIX')}`]);
      run('ninja', ['-C', build, ...parallel(), program]);
      if (mac) {
        // On macOS nobody has Qt, so it goes into the program, as Qt's own tool does it.
        cpSync(join(build, `${program}.app`), join(to, `${program}.app`), { recursive: true, verbatimSymlinks: true });
        run(join(ask(qmake(), '-query', 'QT_INSTALL_BINS'), 'macdeployqt'), [join(to, `${program}.app`), `-qmldir=${join(apps, 'qt', program)}`, '-always-overwrite', '-codesign=-']);
      } else {
        copyFileSync(join(build, program), join(to, program));
        strip(join(to, program));
      }
    },
  },
  flutter: {
    title: 'Flutter',
    systems: ['linux', 'darwin'],
    needs: [
      { there: () => flutter() !== undefined, install: { linux: 'https://docs.flutter.dev/install, then set FLUTTER_ROOT', darwin: 'https://docs.flutter.dev/install, then set FLUTTER_ROOT' } },
      mac ? needs.fullXcode : needs.library('gtk+-3.0', { linux: 'apt install clang cmake ninja-build libgtk-3-dev liblzma-dev' }),
    ],
    version: () => JSON.parse(ask(flutter(), '--version', '--machine', '--suppress-analytics')).frameworkVersion,
    build(program, to) {
      const build = join(work, 'flutter'), system = mac ? 'macos' : 'linux';
      // What `flutter create` makes for each system isn't in the repository. Only the size of the window and its title
      // are changed in it. On macOS, the size is right already, and the title is the name of the program.
      if (!existsSync(join(build, system))) run(flutter(), ['create', '--suppress-analytics', `--platforms=${system}`, '--org', 'dev.mosaic', '--project-name', 'mosaic_bench_flutter', '--empty', build]);
      for (const name of ['pubspec.yaml', 'pubspec.lock']) copyFileSync(join(apps, 'flutter', name), join(build, name));
      rmSync(join(build, 'lib'), { recursive: true });
      cpSync(join(apps, 'flutter/lib'), join(build, 'lib'), { recursive: true });
      const change = (path, from, into) => {
        const text = read(join(build, path));
        if (!from.test(text)) throw new Error(`${path} has no ${from}. Flutter's template has changed`);
        writeFileSync(join(build, path), text.replace(from, into));
      };
      if (!mac) {
        change('linux/runner/my_application.cc', /gtk_window_set_default_size\(window, \d+, \d+\)/, 'gtk_window_set_default_size(window, 800, 600)');
        change('linux/runner/my_application.cc', /gtk_window_set_title\(window, "[^"]*"\)/, `gtk_window_set_title(window, "${programs[program]}")`);
      }
      run(flutter(), ['pub', 'get', '--enforce-lockfile', '--suppress-analytics'], { cwd: build });
      run(flutter(), ['build', system, '--release', '--no-pub', '--suppress-analytics', '-t', `lib/${program}.dart`], { cwd: build, env: jobs.count ? { CMAKE_BUILD_PARALLEL_LEVEL: String(jobs.count) } : {} });
      const made = mac ? join(build, 'build/macos/Build/Products/Release') : join(build, 'build/linux', process.arch === 'arm64' ? 'arm64' : 'x64', 'release/bundle');
      if (mac) cpSync(join(made, 'mosaic_bench_flutter.app'), join(to, 'mosaic_bench_flutter.app'), { recursive: true, verbatimSymlinks: true });
      else cpSync(made, to, { recursive: true, verbatimSymlinks: true });
    },
    executable: 'mosaic_bench_flutter',
  },
  electron: {
    title: 'Electron',
    systems: ['linux', 'darwin'],
    needs: [needs.npm],
    version: () => pinned('electron/package.json', 'electron'),
    build(program, to) {
      const packages = installPackages('electron'), app = join(packages, 'app', program), out = join(packages, 'out', program);
      rmSync(app, { recursive: true, force: true });
      page(program, app);
      copyFileSync(join(apps, 'electron/main.js'), join(app, 'main.js'));
      write(join(app, 'package.json'), JSON.stringify({ name: program, productName: programs[program], version: '1.0.0', type: 'module', main: 'main.js' }));
      run(process.execPath, [join(packages, 'node_modules/@electron/packager/bin/electron-packager.mjs'), app, program, `--out=${out}`, '--overwrite', '--asar', `--electron-version=${this.version()}`, '--executable-name=program'], { cwd: packages });
      const [folder] = readdirSync(out);
      cpSync(join(out, folder), to, { recursive: true, verbatimSymlinks: true });
    },
    executable: 'program',
    // Chromium doesn't start its sandbox for the user root, which programs in containers often are.
    arguments: () => process.getuid() === 0 ? ['--no-sandbox'] : [],
  },
  tauri: {
    title: 'Tauri',
    systems: ['linux', 'darwin'],
    needs: [
      needs.cargo, needs.npm,
      mac ? needs.xcode : needs.library('webkit2gtk-4.1', { linux: 'apt install libwebkit2gtk-4.1-dev librsvg2-dev libxdo-dev libssl-dev' }),
    ],
    version: () => pinned('tauri/Cargo.toml', 'tauri'),
    build(program, to) {
      const packages = installPackages('tauri'), dist = join(packages, 'page', program), target = join(packages, 'target');
      rmSync(dist, { recursive: true, force: true });
      page(program, dist);
      const config = {
        productName: programs[program], mainBinaryName: program, identifier: `dev.mosaic.bench.${program}`,
        build: { frontendDist: dist }, app: { windows: [{ title: programs[program], width: 800, height: 600 }] },
      };
      run(process.execPath, [join(packages, 'node_modules/@tauri-apps/cli/tauri.js'), 'build', ...(mac ? ['--bundles', 'app'] : ['--no-bundle']), '--config', JSON.stringify(config), '--', '--locked', ...parallel()], { cwd: join(apps, 'tauri'), env: { CARGO_TARGET_DIR: target } });
      if (mac) cpSync(join(target, `release/bundle/macos/${programs[program]}.app`), join(to, `${programs[program]}.app`), { recursive: true, verbatimSymlinks: true });
      else copyFileSync(join(target, 'release', program), join(to, program));
    },
  },
  slint: { title: 'Slint', systems: ['linux', 'darwin'], needs: [needs.cargo], version: () => pinned('slint/Cargo.toml', 'slint'), build: cargo('slint') },
  egui: { title: 'egui', systems: ['linux', 'darwin'], needs: [needs.cargo], version: () => pinned('egui/Cargo.toml', 'eframe'), build: cargo('egui') },
  iced: { title: 'Iced', systems: ['linux', 'darwin'], needs: [needs.cargo], version: () => pinned('iced/Cargo.toml', 'iced'), build: cargo('iced') },
};

// The same toolkits in other ways that they offer. They are only measured if somebody names them.
for (const level of ['speed', 'size']) toolkits[`mosaic-${level}`] = { ...mosaic(`Mosaic, for ${level}`, level), isVariant: true };
// Slint with one renderer instead of two, in each style, without some of what a desktop needs, and made for size instead of
// speed. apps/slint/Cargo.toml says what is in each of them.
for (const renderer of ['femtovg', 'skia', 'skia-software', 'software']) {
  for (const style of ['fluent', 'material', 'cupertino', 'cosmic']) {
    for (const system of ['desktop', 'x11', 'least']) {
      for (const level of ['', 's', 'z']) {
        const ways = [renderer, style === 'fluent' ? '' : style, system === 'desktop' ? '' : system, level].filter(Boolean);
        const title = `Slint, ${ways.join(', ')}`.replace('x11', 'only X11').replace('least', 'only X11, without accessibility and tables for unwinding').replace(/, ([sz])$/, ', opt-level "$1"');
        const env = { SLINT_STYLE: style, ...level ? { CARGO_PROFILE_RELEASE_OPT_LEVEL: level } : {} };
        // Mosaic's library has no tables for unwinding either (crates/mosaic_rt/tools/build.py). Systems other than Linux need them for other things.
        const flags = system === 'least' && process.platform === 'linux' ? '-Cforce-unwind-tables=no' : undefined;
        toolkits[['slint', ...ways].join('-')] = { ...toolkits.slint, title, build: cargo('slint', { features: [renderer, system], env, flags }), isVariant: true };
      }
    }
  }
}

/** Why a toolkit can't be measured on this machine, or null. */
export function missing(name) {
  const { systems, needs } = toolkits[name];
  if (!systems.includes(process.platform)) return `not for ${mac ? 'macOS' : process.platform === 'linux' ? 'Linux' : process.platform}`;
  const gone = needs.filter(need => !need.there());
  return gone.length ? `needs ${gone.map(need => need.install[process.platform]).join(' and ')}` : null;
}

export const folder = (toolkit, program) => join(here, 'dist', toolkit, program);

/** Builds a program into its folder, and notes beside it which version of the toolkit it is made with. */
export async function build(toolkit, program) {
  const to = folder(toolkit, program);
  rmSync(to, { recursive: true, force: true });
  mkdirSync(to, { recursive: true });
  await toolkits[toolkit].build(program, to);
  writeFileSync(`${to}.version`, `${toolkits[toolkit].version() ?? 'unknown'}\n`);
}

/** The version that a program was built with, which can be older than the one that is here now. */
export function version(toolkit, program) {
  const at = `${folder(toolkit, program)}.version`;
  return existsSync(at) ? read(at).trim() : toolkits[toolkit].version();
}

/** The command that starts a program that was built, or null. */
export function command(toolkit, program) {
  const { executable = program, arguments: more = () => [], measured } = toolkits[toolkit], at = folder(toolkit, program);
  if (!existsSync(at)) return null;
  const name = mac && readdirSync(at).find(name => name.endsWith('.app')), bundle = measured?.(program) ?? join(at, name || '');
  if (!name) return existsSync(join(at, executable)) ? [join(at, executable), ...more()] : null;
  if (!existsSync(bundle)) return null;
  const inside = join(bundle, 'Contents/MacOS'), found = readdirSync(inside);
  return [join(inside, found.includes(executable) ? executable : found[0]), ...more()];
}
