// Starts programs and tells them, or the probe that watches them, what to do. Also gives them what they need to run: a
// display, a session bus, and a home folder of their own.
import { spawn, spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, statSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { createInterface } from 'node:readline';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const mac = process.platform === 'darwin';
const work = join(here, 'build');
const probe = join(work, 'probe'), counter = join(work, 'usage');
const helpers = [];
/** What programs get to know. Settings for proxies, Node or languages on this machine must not change what they do. */
let environment = {};

function fail(text) {
  throw new Error(text);
}
const there = command => spawnSync('sh', ['-c', `command -v ${command}`]).status === 0;

/** Compiles something if its sources are newer than what is there. */
function compile(sources, to, command) {
  sources = sources.map(name => join(here, 'probe', name));
  if (existsSync(to) && sources.every(source => statSync(to).mtimeMs > statSync(source).mtimeMs)) return;
  const { status, stderr } = spawnSync('sh', ['-c', command(sources[0], to)], { encoding: 'utf8' });
  if (status) fail(`probe/ can't be compiled${mac ? '' : ' (apt install gcc pkg-config libx11-dev libxext-dev libxtst-dev libxdamage-dev libxres-dev libpng-dev)'}:\n${stderr}`);
}

function compileAll() {
  mkdirSync(work, { recursive: true });
  compile(mac ? ['usage.c'] : ['usage.c', 'processes.h'], counter, (from, to) => `cc -O2 -std=gnu17 '${from}' -o '${to}'`);
  if (mac) compile(['mac.swift'], probe, (from, to) => `xcrun swiftc -O -parse-as-library -swift-version 5 -target ${process.arch === 'arm64' ? 'arm64' : 'x86_64'}-apple-macos14.0 '${from}' -o '${to}'`);
  else compile(['x11.c', 'processes.h'], probe, (from, to) => `cc -O2 -std=gnu17 '${from}' -o '${to}' $(pkg-config --cflags --libs x11 xext xtst xdamage xres libpng)`);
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
  compileAll();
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

/** Memory in bytes and processor time in milliseconds of a program with all its processes, until now. See probe/usage.c. */
export function usage(id) {
  const { status, stdout, stderr } = spawnSync(counter, [String(id)], { encoding: 'utf8' });
  if (status) fail(stderr.trim());
  return JSON.parse(stdout);
}

/**
 * A program that runs, in one of the modes that the header of probe/x11.c lists. The probe starts it and watches it from
 * outside, or it is a copy that has a probe inside. Both say what they find in lines with an event.
 */
export class Program {
  static async start(name, command, mode, hasProbe = false) {
    const program = new Program();
    program.name = name;
    program.hasProbe = hasProbe;
    program.errors = '';
    const [file, ...args] = hasProbe ? command : [probe, ...command];
    program.child = spawn(file, args, { env: { ...environment, BENCH: mode }, stdio: ['pipe', 'pipe', 'pipe'] });
    program.ended = new Promise(done => {
      program.child.once('close', done);
      program.child.once('error', done);
    });
    program.child.stderr.on('data', data => program.errors = (program.errors + data).slice(-4000));
    program.child.stdin.on('error', () => {});
    program.lines = createInterface({ input: program.child.stdout })[Symbol.asyncIterator]();
    program.started = await program.next('start');
    program.id = program.started.pid ?? program.child.pid;
    return program;
  }

  /** What it says next, which has to be this event. */
  async next(event) {
    for (;;) {
      const { value, done } = await this.lines.next();
      if (!done && !value.startsWith('bench ')) continue;
      const line = done ? { event: 'error', text: `it ended before "${event}"` } : JSON.parse(value.slice('bench '.length));
      if (line.event === event) return line;
      await this.stop();
      throw new Error(`${this.name}: ${line.text ?? `"${line.event}" came instead of "${event}"`}${this.errors ? `\n${this.errors.trim()}` : ''}`);
    }
  }

  /** Does a step, and returns what came of it. */
  send(step) {
    this.child.stdin.write(`${JSON.stringify(step)}\n`);
    return this.next('step');
  }

  /** Ends it. The probe closes the window as a person does, once there are no more steps. */
  stop() {
    this.child.stdin.end();
    if (this.hasProbe) this.child.kill('SIGKILL');
    return this.ended;
  }
}
