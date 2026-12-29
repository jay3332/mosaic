// `node run.mjs <folder> <how> <after> <then> <number>...`: runs the functions with these numbers of the module `app.js`, each in a copy of the program of its own, and gives as a line
// of JSON for each what it prints, how it ends, and what the workers did. `how` is `right`, or what goes wrong with
// workers, or `values`: all in one copy, and the end is what `tells` says about the task, or `cancelled`: `after` so many milliseconds, and it is looked at when `then` have passed,
// or `ended`: cancelled when workers have got `after` works, and looked at when no worker is there any more, or after a minute.
import { writeFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { install, seen } from './worker.mjs';

const [, , folder, how, after, then, ...numbers] = process.argv, say = text => writeFileSync(1, text + '\n');
if (how === 'none') delete globalThis.Worker;
else install(how === 'missing' ? resolve(folder, 'nowhere') : folder);
if (how === 'refused') globalThis.Worker = class { constructor() { throw Error('a policy forbids it') } };
// The page is never the first to hear of a problem of its own.
let failed;
process.on('uncaughtException', error => failed(error));
process.on('unhandledRejection', error => failed(error));
for (const n of numbers) {
  const before = { ...seen }, printed = [];
  console.log = text => { printed.push(text) };
  const { runs, isOver, cancel, tells } = await import(`${pathToFileURL(resolve(folder, 'app.js')).href}?${how === 'values' ? 0 : n}`);
  const end = await new Promise(done => {
    failed = error => done(String(error?.message).split('\n')[0]);
    try {
      const task = runs[n]();
      if (how === 'cancelled') setTimeout(() => { cancel(task), setTimeout(done, +then, 'cancelled') }, +after);
      if (how === 'ended') {
        const until = (is, f) => is() ? f() : setTimeout(until, 5, is, f), start = performance.now(), late = () => performance.now() - start > 60000;
        until(() => seen.works - before.works >= after || late(), () => { cancel(task), until(() => !seen.there || late(), () => done('ended')) });
      }
      const look = () => isOver(task) ? done(how === 'values' ? tells[n](task) : 'ends') : setTimeout(look, 1);
      if (how !== 'cancelled' && how !== 'ended') look();
    } catch (error) { failed(error) }
  });
  say(JSON.stringify([printed, end, Object.fromEntries(Object.entries(seen).map(([name, count]) => [name, count - before[name]]))]));
}
process.exit();
