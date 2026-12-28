// `Worker` as browsers have it, in Node: a thread with the script of an address, and the few names that `runtime/src/apart.js` uses there. Values are copied by
// the same code as in Chromium.
import { Worker as Thread } from 'node:worker_threads';
import { resolve } from 'node:path';

const INSIDE = `
const { parentPort, workerData } = require('node:worker_threads'), { readFileSync } = require('node:fs');
globalThis.location = { search: workerData.search };
globalThis.postMessage = (...all) => {
  if (!all.length) throw TypeError('1 argument required, but only 0 present');
  parentPort.postMessage(all[0]);
};
for (const [name, event] of [['onmessage', 'message'], ['onmessageerror', 'messageerror']])
  Object.defineProperty(globalThis, name, { set: f => parentPort.on(event, data => f({ data })) });
require('node:vm').runInThisContext(readFileSync(workerData.file, 'utf8'), { filename: workerData.file });
`;

/** What was seen: how many workers were made, are there, and were there at most, how many works they got, how many of them
 * they couldn't do, and pieces of lists. */
export const seen = { made: 0, there: 0, most: 0, works: 0, pieces: 0, forgotten: 0, back: 0, failed: 0 };

// The same number everywhere.
Object.defineProperty(globalThis, 'navigator', { value: { hardwareConcurrency: 5 }, configurable: true });

/** Ends all that are there. */
export const endAll = () => all.forEach(worker => worker.terminate());
const all = new Set;

/** Puts it where the page looks for it. `folder` has the script. */
export const install = folder => {
  globalThis.Worker = class {
    constructor(address) {
      const [name, search] = address.split('?');
      this._thread = new Thread(INSIDE, { eval: true, workerData: { file: resolve(folder, name), search: '?' + search } });
      this._thread.on('message', data => { if (data?.length === 1) seen.back++; if (data === 0) seen.failed++; if (!this._gone) this.onmessage({ data }) });
      this._thread.on('messageerror', () => { if (!this._gone) this.onmessageerror({}) });
      this._thread.on('error', error => { if (!this._gone) this.onerror({ error, preventDefault() {} }) });
      this._thread.unref();
      all.add(this);
      seen.made++, seen.most = Math.max(seen.most, ++seen.there);
    }
    postMessage(data) {
      this._thread.postMessage(data);
      seen[data.length === 1 ? 'forgotten' : data.length === 2 ? 'pieces' : 'works']++;
    }
    terminate() {
      if (!all.delete(this)) return;
      this._gone = true, seen.there--;
      this._thread.terminate();
    }
  };
};
