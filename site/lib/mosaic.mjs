// Asks the `mosaic` command. Its answers belong to one build of the command, so they are kept beside the site until it changes.

import { execFile } from 'node:child_process';
import { createHash } from 'node:crypto';
import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { availableParallelism, tmpdir } from 'node:os';
import { join } from 'node:path';
import { promisify } from 'node:util';

const run = promisify(execFile);

/** Goes through a list with as many at a time as the machine has processors. */
export async function parallel(list, work) {
  const out = new Array(list.length);
  let next = 0;
  const worker = async () => {
    for (let i; (i = next++) < list.length; ) out[i] = await work(list[i], i);
  };
  await Promise.all(Array.from({ length: availableParallelism() }, worker));
  return out;
}

/** `ask('docs', 'Button')` is the answer of `mosaic docs Button --json`, outside of any package: it would show the package's names too. */
export async function mosaic(command, cache) {
  const key = createHash('sha256').update(await readFile(command)).digest('hex').slice(0, 16);
  const folder = join(cache, key);
  await mkdir(folder, { recursive: true });
  const kept = async (args, answer) => {
    const file = join(folder, createHash('sha256').update(JSON.stringify(args)).digest('hex').slice(0, 24));
    try {
      return await readFile(file, 'utf8');
    } catch {
      const text = await answer();
      await writeFile(file, text);
      return text;
    }
  };
  const text = (...args) => kept(args, async () => (await run(command, args, { cwd: tmpdir(), maxBuffer: 1 << 28 })).stdout);
  return { text, ask: async (...args) => JSON.parse(await text(...args, '--json')) };
}
