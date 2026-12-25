// A program that runs, on a thread of its own: a loop that never ends doesn't stop the page. `stage.js` is the other side, and nobody else should talk to it.
//
// In:  { canvas }, then the same as for `worker.js`: { address } or { module }, and { id, question }. Between them { events } and { ask }.
// Out: the same as from `worker.js`, and { said }, what the program wants from the page, and { here }, the answer to { ask }.
import { Stopped, compile, open } from './module.js';

/** @type {WebAssembly.Module | undefined} */
let module;
/** @type {ReturnType<typeof open> | undefined} */
let player;
/** @type {OffscreenCanvas} */
let canvas;
/** @type {OffscreenCanvasRenderingContext2D} */
let context;
/** What a person did since the last picture. @type {any[]} */
let events = [];
let picture = 0, clock = 0, isShown = false;

/** Safari 16 has no pictures of the display here. @type {(tell: () => void) => number} */
const nextPicture = self.requestAnimationFrame?.bind(self) ?? (tell => setTimeout(tell, 16));

const plan = () => {
  if (isShown) picture ||= nextPicture(paint);
};

const paint = () => {
  picture = 0;
  if (!player || !isShown) return;
  clearTimeout(clock);
  try {
    if (events.length) player.ask({ do: 'input', events: events.splice(0) });
    const now = performance.now();
    const { ok, width, height, areas = [], next, ...said } = player.ask({ do: 'frame', now });
    if (areas.length) {
      if (canvas.width !== width || canvas.height !== height) Object.assign(canvas, { width, height });
      const image = new ImageData(player.picture(width * height * 4), width, height);
      for (const [left, top, right, bottom] of areas) context.putImageData(image, 0, 0, left, top, right - left, bottom - top);
    }
    if (!said.printed?.length) delete said.printed;
    if (Object.keys(said).length) self.postMessage({ said });
    if (said.stopped) isShown = false;
    else if (next !== null) next <= now + 16 ? plan() : clock = setTimeout(plan, Math.min(next - now, 2 ** 31 - 1));
  } catch (error) {
    if (!(error instanceof Stopped)) throw error;
    self.postMessage({ said: { stopped: { message: error.message } } });
    [player, isShown] = [undefined, false];
  }
};

/** @param {any} event */
const add = event => {
  const last = events.at(-1);
  // Only where the pointer is now counts, if more came than there are pictures.
  if (event.event === 'move' && last?.event === 'move' && last.id === event.id) events.pop();
  events.push(event);
};

self.onmessage = async ({ data }) => {
  if (data.canvas) {
    canvas = data.canvas;
    context = /** @type {any} */ (canvas.getContext('2d', { alpha: false }));
  } else if (data.events) {
    data.events.forEach(add);
    plan();
  } else if (data.ask) self.postMessage({ here: data.ask });
  else if (!module) {
    try {
      const compiled = module = data.module ?? await compile(data.address, bytes => self.postMessage({ bytes }));
      player = open(compiled);
      self.postMessage({ module });
    } catch (/** @type {any} */ error) {
      self.postMessage({ failure: error.message });
    }
  } else {
    const { id, question } = data;
    try {
      player ??= open(module);
      if (question.do === 'show') Object.assign(question, { now: performance.now(), epoch: Date.now(), offset: -new Date().getTimezoneOffset() * 60_000, seed: Math.random() });
      const answer = player.ask(question);
      if (question.do === 'show' && answer.ok) isShown = true, plan();
      self.postMessage({ id, answer });
    } catch (error) {
      if (!(error instanceof Stopped)) throw error;
      self.postMessage({ id, stopped: error.message });
      [player, isShown] = [undefined, false];
    }
  }
};
