// Starts `mosaic mcp` in a small package, for the tests here.

import { spawn } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { createInterface } from 'node:readline';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('../../../../', import.meta.url));

/** The program: `MOSAIC`, or what `cargo build -p mosaic_cli` makes. */
export const mosaic = process.env.MOSAIC ?? path.join(root, 'target/debug/mosaic');

/** A package with one mistake that has a certain fix, and one that has a likely one. */
const MAIN = `component App {
  state count = 0
  state name = ""

  func reset() {
    name = 0
  }

  Column(gap: space.md) {
    Text("$count")
    Buton(on click => reset()) { "Reset" }
  }
}

import std.ui.{Base}
`;

/** Makes the package in a new folder. */
export function project(main = MAIN) {
  const folder = fs.mkdtempSync(path.join(os.tmpdir(), 'mosaic-mcp-'));
  fs.mkdirSync(path.join(folder, 'src'));
  fs.writeFileSync(path.join(folder, 'mosaic.toml'), 'name = "small"\nversion = "1.0.0"\n');
  fs.writeFileSync(path.join(folder, 'src/main.mos'), main);
  return { folder, remove: () => fs.rmSync(folder, { recursive: true, force: true }) };
}

/** Starts the server with HTTP and gives its address. */
export async function http(folder) {
  const child = spawn(mosaic, ['mcp', folder, '--http', '0'], { stdio: ['ignore', 'pipe', 'inherit'] });
  for await (const line of createInterface({ input: child.stdout })) {
    return { url: new URL(line), stop: () => child.kill() };
  }
  throw new Error('the server has ended');
}
