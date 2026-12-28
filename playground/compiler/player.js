// A program that runs, on a thread of its own: a loop that never ends doesn't stop the page. `stage.js` is the other side, and nobody else should talk to it.
//
// In:  { canvas }, then the same as for `worker.js`: { address } or { module }, and { id, question }. Between them { events } and { ask }.
// Out: the same as from `worker.js`, and { said }, what the program wants from the page, and { here }, the answer to { ask }.
import { Stopped, compile, open } from './module.js';

/** A program that needs more is ended: phones would close the page. An instance needs about 40 MB. */
const MOST_MEMORY = 512 << 20;
/** The page would wait for a longer text, so it doesn't get one. */
const MOST_TEXT = 2000;
/** More than this in a field isn't shown to the browser, which only has it for the keyboard. */
const MOST_FIELD = 50_000;
/** And more than this can't be copied. */
const MOST_COPIED = 1_000_000;
/** Of what it prints between two pictures, the last lines are enough. */
const MOST_LINES = 200;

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
/** The files that the module has, by their paths. Whoever asks says all of them, and the module only gets those that are different. @type {Map<string, string> | undefined} */
let had;
/** Older modules want all of them. */
let canKeep = false;

/** Safari 16 has no pictures of the display here. @type {(tell: () => void) => number} */
const nextPicture = self.requestAnimationFrame?.bind(self) ?? (tell => setTimeout(tell, 16));

const plan = () => {
  if (isShown) picture ||= nextPicture(paint);
};

/** @param {string} text */
const short = text => text.length > MOST_TEXT ? `${text.slice(0, MOST_TEXT)}…` : text;
/** What a program says can be as long as it likes. The page gets only as much of it as it can use. @param {any} said */
const shorten = said => {
  const { printed, stopped, open, title, copy, field } = said;
  if (!printed?.length) delete said.printed;
  else said.printed = [...printed.length > MOST_LINES ? [`… ${printed.length - MOST_LINES} lines before these`] : [], ...printed.slice(-MOST_LINES).map(short)];
  if (stopped) stopped.message = short(stopped.message);
  if (title) said.title = short(title);
  // Half of an address is another address.
  if (open?.length > MOST_TEXT) delete said.open;
  if (copy?.length > MOST_COPIED) delete said.copy;
  if (said.unanswered) said.unanswered = said.unanswered.slice(-MOST_LINES).map(short);
  if (field?.text.length > MOST_FIELD) said.field = { ...field, text: '', selection: [0, 0] };
  return said;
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
    if (player.memory > MOST_MEMORY) said.stopped = { message: 'it needs too much memory' }, player = undefined;
    if (Object.keys(shorten(said)).length) self.postMessage({ said });
    if (said.stopped) isShown = false;
    else if (next !== null) next <= now + 16 ? plan() : clock = setTimeout(plan, Math.min(next - now, 2 ** 31 - 1));
  } catch (error) {
    if (!(error instanceof Stopped)) throw error;
    self.postMessage({ said: { stopped: { message: short(error.message) } } });
    [player, isShown] = [undefined, false];
  }
};

/** The question with only those files that are different from before. @param {any} question */
const shortened = question => {
  const before = had;
  had = new Map(question.files.map((/** @type {any} */ { path, text }) => [path, text]));
  if (!before || !canKeep) return question;
  return { ...question, files: question.files.filter((/** @type {any} */ { path, text }) => before.get(path) !== text), gone: [...before.keys()].filter(path => !had?.has(path)) };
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
    let { id, question } = data;
    try {
      if (!player) had = undefined;
      player ??= open(module);
      if (question.files) question = shortened(question);
      if (question.do === 'show') Object.assign(question, { now: performance.now(), epoch: Date.now(), offset: -new Date().getTimezoneOffset() * 60_000, seed: Math.random() });
      const answer = player.ask(question);
      if (question.do === 'version') canKeep = answer.requests.includes('at');
      // Nobody knows what it has kept of a question that made no sense.
      if (answer.error !== undefined) had = undefined;
      if (question.do === 'show' && answer.ok) isShown = true, plan();
      self.postMessage({ id, answer });
    } catch (error) {
      if (!(error instanceof Stopped)) throw error;
      self.postMessage({ id, stopped: error.message });
      [player, isShown] = [undefined, false];
    }
  }
};
