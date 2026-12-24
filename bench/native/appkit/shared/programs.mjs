// The programs, how to build them, and how to run one that measures itself.
import { execFile, spawn } from 'node:child_process';
import { mkdir, rm, writeFile } from 'node:fs/promises';
import { createInterface } from 'node:readline';
import { fileURLToPath } from 'node:url';
import { promisify } from 'node:util';

export const run = promisify(execFile);
export const native = fileURLToPath(new URL('../..', import.meta.url));
export const kits = ['appkit', 'swiftui'];
export const programs = { counter: 'Counter', todo: 'Todo', rows: 'Rows' };

const target = 'arm64-apple-macosx15.0';
const shared = `${native}appkit/shared/`;
const tools = `${native}appkit/build/`;
const bundle = (kit, program, copy) => `${native}${kit}/build/${copy}/${programs[program]}.app`;

/** `plain` is what somebody would give away. `measured` is the same with the probe linked into it. */
export const app = bundle;

const info = (kit, program) => `<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleExecutable</key><string>${programs[program]}</string>
<key>CFBundleIdentifier</key><string>bench.${kit}.${program}</string>
<key>CFBundleName</key><string>${programs[program]}</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>1.0</string>
<key>CFBundleVersion</key><string>1</string>
<key>LSMinimumSystemVersion</key><string>15.0</string>
<key>NSHighResolutionCapable</key><true/>
<key>NSPrincipalClass</key><string>NSApplication</string>
</dict></plist>
`;

async function buildOne(kit, program, copy) {
  const path = bundle(kit, program, copy), binary = `${path}/Contents/MacOS/${programs[program]}`;
  await mkdir(`${path}/Contents/MacOS`, { recursive: true });
  await writeFile(`${path}/Contents/Info.plist`, info(kit, program));
  const sources = [`${native}${kit}/${program}.swift`];
  if (kit === 'appkit') sources.push(`${native}appkit/common.swift`);
  if (program === 'rows') sources.push(`${shared}data.swift`);
  await run('nice', ['swiftc', '-O', '-wmo', '-swift-version', '6', '-default-isolation', 'MainActor', '-parse-as-library', '-warnings-as-errors', '-target', target,
    '-Xlinker', '-dead_strip', ...sources, ...(copy === 'measured' ? [`${tools}probe.o`] : []), '-o', binary]);
  await run('strip', ['-STx', binary]);
  await run('codesign', ['--force', '--sign', '-', path]);
}

export async function build(chosenKits = kits, chosen = Object.keys(programs)) {
  for (const kit of chosenKits) await rm(`${native}${kit}/build`, { recursive: true, force: true });
  await mkdir(tools, { recursive: true });
  await Promise.all([
    run('clang', ['-O2', '-fobjc-arc', '-Wall', '-Werror', '-Wno-deprecated-declarations', '-Wno-arc-retain-cycles', '-target', target, '-c', `${shared}probe.m`, '-o', `${tools}probe.o`]),
    run('clang', ['-O2', '-Wall', '-Werror', `${shared}usage.c`, '-o', `${tools}usage`]),
  ]);
  const jobs = chosenKits.flatMap(kit => chosen.flatMap(program => ['plain', 'measured'].map(copy => [kit, program, copy])));
  await Promise.all([1, 2, 3].map(async () => {
    for (let job; (job = jobs.shift());) await buildOne(...job);
  }));
}

/** Memory and processor time of a process and everything that it started. */
export async function usage(pid) {
  const { stdout } = await run('ps', ['-axo', 'pid=,ppid=']);
  const all = stdout.trim().split('\n').map(line => line.trim().split(/\s+/).map(Number)), pids = [pid];
  for (const parent of pids) pids.push(...all.filter(([, of]) => of === parent).map(([child]) => child));
  return JSON.parse((await run(`${tools}usage`, pids.map(String))).stdout);
}

/** Starts the measured copy. `next()` waits for its next line. */
export function start(kit, program, mode, { seconds = 30, env = {} } = {}) {
  const child = spawn(`${bundle(kit, program, 'measured')}/Contents/MacOS/${programs[program]}`, [], {
    env: { ...process.env, ...env, BENCH: mode }, stdio: ['pipe', 'pipe', 'pipe'],
  });
  let errors = '', ended = false;
  child.stderr.on('data', data => (errors += data));
  const lines = [], waiting = [];
  const settle = () => {
    while (waiting.length && (lines.length || ended)) {
      const [resolve, reject] = waiting.shift();
      if (lines.length) resolve(lines.shift());
      else reject(new Error(`${kit}/${program} (${mode}) ended too early: ${errors.slice(-2000) || child.signalCode || child.exitCode}`));
    }
  };
  createInterface({ input: child.stdout }).on('line', line => {
    if (line.startsWith('bench ')) lines.push(JSON.parse(line.slice(6)));
    settle();
  });
  const timer = setTimeout(() => child.kill('SIGKILL'), seconds * 1000);
  const end = new Promise(resolve => child.on('close', () => {
    clearTimeout(timer);
    ended = true;
    settle();
    resolve();
  }));
  child.on('error', error => { errors += error; });
  return {
    pid: child.pid,
    next: () => new Promise((resolve, reject) => { waiting.push([resolve, reject]); settle(); }),
    send: step => child.stdin.write(JSON.stringify(step) + '\n'),
    stop: () => { child.kill('SIGKILL'); return end; },
    end,
  };
}
