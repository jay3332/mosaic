// The threads of Node in the form that browsers have, so that the same files run in both.
import { Worker as Thread } from 'node:worker_threads';

const start = `
  const { parentPort } = require('node:worker_threads');
  globalThis.self = { postMessage: data => parentPort.postMessage(data) };
  const early = [], hear = data => self.onmessage ? self.onmessage({ data }) : early.push(data);
  parentPort.on('message', hear);
  import(ADDRESS).then(() => early.splice(0).forEach(hear));
`;

export class Worker {
  constructor(address) {
    this.thread = new Thread(start.replace('ADDRESS', JSON.stringify(String(address))), { eval: true });
    this.thread.on('message', data => this.onmessage({ data }));
    this.thread.on('error', ({ message }) => this.onerror({ message }));
  }
  postMessage(data) {
    this.thread.postMessage(data);
  }
  terminate() {
    this.thread.terminate();
  }
}
