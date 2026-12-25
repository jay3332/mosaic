// The compiler on a thread of its own, so that typing never waits for it. `index.js` talks to it, and nobody else should.
//
// In:  { address } or { module } once, to begin with. Then { id, question }, one at a time.
// Out: { bytes } while it is loading, { module } when it is ready, or { failure } when it can't be. Then { id, answer }, or { id, stopped } if the question was too much.
import { Stopped, compile, open } from './module.js';

/** More than this is what it takes to be called a waste. An instance needs about 16 MB, and one with a program that is shown 36. */
const MOST_MEMORY = 512 << 20;

/** @type {WebAssembly.Module | undefined} */
let module;
/** @type {ReturnType<typeof open> | undefined} */
let compiler;

self.onmessage = async ({ data }) => {
  if (!module) {
    try {
      const compiled = module = data.module ?? await compile(data.address, bytes => self.postMessage({ bytes }));
      compiler = open(compiled);
      self.postMessage({ module });
    } catch (/** @type {any} */ error) {
      self.postMessage({ failure: error.message });
    }
    return;
  }
  const { id, question } = data;
  try {
    // A new one is as good as the old one: everything that it has to know comes with each question.
    compiler ??= open(module);
    self.postMessage({ id, answer: compiler.ask(question) });
    if (compiler.memory > MOST_MEMORY) compiler = undefined;
  } catch (error) {
    if (!(error instanceof Stopped)) throw error;
    self.postMessage({ id, stopped: error.message });
    compiler = undefined;
  }
};
