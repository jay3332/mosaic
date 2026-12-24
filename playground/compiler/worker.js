// The compiler on a thread of its own, so that typing never waits for it. `index.js` talks to it, and nobody else should.
//
// In:  { address } or { module } once, to begin with. Then { id, question }, one at a time.
// Out: { module } when it is ready, or { failure } when it can't be. Then { id, answer }, or { id, stopped } if the question was too much.
import { Stopped, compile, open } from './module.js';

/** More than this is what it takes to be called a waste. A new instance begins with 40 MB. */
const MOST_MEMORY = 512 << 20;

let module, compiler;

self.onmessage = async ({ data }) => {
  if (!module) {
    try {
      module = data.module ?? await compile(data.address);
      compiler = open(module);
      self.postMessage({ module });
    } catch (error) {
      self.postMessage({ failure: error.message });
    }
    return;
  }
  const { id, question } = data;
  try {
    self.postMessage({ id, answer: compiler.ask(question) });
  } catch (error) {
    if (!(error instanceof Stopped)) throw error;
    self.postMessage({ id, stopped: error.message });
    compiler = undefined;
  }
  // Everything that it has to know comes with each question.
  if (!compiler || compiler.memory > MOST_MEMORY) compiler = open(module);
};
