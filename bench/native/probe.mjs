// Starts programs through probe/x11.c or probe/mac.swift, and gives them what they need to run: a display, a session bus,
// and a home folder of their own.
import { spawn, spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, statSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { createInterface } from 'node:readline';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const mac = process.platform === 'darwin';
const work = join(here, 'build');
const file = join(work, 'probe');
const helpers = [];
/** What programs get to know. Settings for proxies, Node or languages on this machine must not change what they do. */
let environment = {};

function fail(text) {
  throw new Error(text);
}
const there = command => spawnSync('sh', ['-c', `command -v ${command}`]).status === 0;

function compile() {
  const source = join(here, 'probe', mac ? 'mac.swift' : 'x11.c');
  if (existsSync(file) && statSync(file).mtimeMs > statSync(source).mtimeMs) return;
  mkdirSync(work, { recursive: true });
  const command = mac
    ? `xcrun swiftc -O -parse-as-library -swift-version 5 -target ${process.arch === 'arm64' ? 'arm64' : 'x86_64'}-apple-macos14.0 '${source}' -o '${file}'`
    : `cc -O2 -std=gnu17 '${source}' -o '${file}' $(pkg-config --cflags --libs x11 xext xtst xdamage xres libpng)`;
  const { status, stderr } = spawnSync('sh', ['-c', command], { encoding: 'utf8' });
  if (status) fail(`probe/ can't be compiled${mac ? '' : ' (apt install gcc pkg-config libx11-dev libxext-dev libxtst-dev libxdamage-dev libxres-dev libpng-dev)'}:\n${stderr}`);
}

/** Starts a helper that says one line when it is ready. */
function helper(command, args, descriptor) {
  const child = spawn(command, args, { stdio: ['ignore', ...[1, 2, 3].map(fd => fd === descriptor ? 'pipe' : 'ignore')] });
  helpers.push(child);
  return new Promise((done, failed) => {
    child.stdio[descriptor].once('data', data => done(String(data).trim()));
    child.once('error', failed);
    child.once('exit', status => failed(new Error(`${command} ended with ${status}`)));
  });
}

/** Prepares everything, and says what programs are shown on. */
export async function prepare(virtual) {
  compile();
  for (const signal of ['SIGHUP', 'SIGINT', 'SIGTERM']) process.once(signal, () => {
    tidy();
    process.exit(1);
  });
  const { PATH, HOME, USER, LANG, TMPDIR, DISPLAY, XAUTHORITY, XDG_RUNTIME_DIR, XDG_DATA_DIRS, XDG_CURRENT_DESKTOP, DBUS_SESSION_BUS_ADDRESS } = process.env;
  if (mac) {
    environment = { PATH, HOME, USER, LANG, TMPDIR };
    return 'the display of this Mac';
  }
  const home = join(work, 'home'), runtime = join(work, 'runtime');
  mkdirSync(home, { recursive: true });
  mkdirSync(runtime, { recursive: true, mode: 0o700 });
  environment = { PATH, HOME: home, USER, LANG: LANG ?? 'C.UTF-8', DISPLAY, XAUTHORITY, XDG_RUNTIME_DIR: XDG_RUNTIME_DIR ?? runtime, XDG_DATA_DIRS, XDG_CURRENT_DESKTOP, DBUS_SESSION_BUS_ADDRESS, XDG_SESSION_TYPE: 'x11' };
  if (virtual ?? !DISPLAY) {
    if (!there('Xvfb')) fail('There is no display, and no Xvfb to make one (apt install xvfb)');
    environment.DISPLAY = `:${await helper('Xvfb', ['-displayfd', '3', '-screen', '0', '1280x1024x24', '-nolisten', 'tcp', '-noreset'], 3)}`;
    delete environment.XAUTHORITY;
  }
  // Without a session bus, some toolkits start one for every program, and others wait for it.
  if (!DBUS_SESSION_BUS_ADDRESS && there('dbus-daemon')) environment.DBUS_SESSION_BUS_ADDRESS = await helper('dbus-daemon', ['--session', '--nofork', '--print-address'], 1);
  return virtual ?? !DISPLAY ? 'a virtual display without a refresh rate (Xvfb)' : 'the display of this computer';
}

export function tidy() {
  for (const child of helpers) child.removeAllListeners('exit').kill();
}

/** Which driver paints for programs that use OpenGL. */
export function renderer() {
  if (mac) return 'Metal';
  const { stdout } = spawnSync('glxinfo', ['-B'], { encoding: 'utf8', env: environment });
  return /OpenGL renderer string: (.*)/.exec(stdout ?? '')?.[1] ?? null;
}

/** A program that runs. `send` gives the probe a command and returns what it answers. */
export class Program {
  static async start(name, command) {
    const program = new Program();
    program.name = name;
    program.errors = '';
    program.child = spawn(file, command, { env: environment, stdio: ['pipe', 'pipe', 'pipe'] });
    program.child.stderr.on('data', data => program.errors = (program.errors + data).slice(-4000));
    program.child.stdin.on('error', () => {});
    program.lines = createInterface({ input: program.child.stdout })[Symbol.asyncIterator]();
    program.started = await program.answer('start');
    return program;
  }

  async answer(to) {
    const { value, done } = await this.lines.next();
    const reply = done ? { error: 'the probe ended' } : JSON.parse(value);
    if (reply.error) {
      this.stop(new Error(`${this.name}: ${reply.error} (at "${to}")${this.errors ? `\n${this.errors.trim()}` : ''}`));
    }
    return reply;
  }

  send(command) {
    this.child.stdin.write(`${command}\n`);
    return this.answer(command);
  }

  /** Ends it because of an error. */
  stop(error) {
    this.child.stdin.end();
    throw error;
  }

  async close() {
    const reply = await this.send('close');
    this.child.stdin.end();
    return reply;
  }
}
