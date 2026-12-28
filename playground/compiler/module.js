// The WebAssembly module with its three calls: a request goes in as JSON, an answer comes out as JSON. `crates/mosaic_play` has the other side.

/** With so much in memory, a module that ends without a word had no room for more. */
const MUCH = 256 << 20;

/** The module has stopped in the middle of its work. What is in it is worth nothing any more: open it again. */
export class Stopped extends Error {
  name = 'Stopped';
}

const encoder = new TextEncoder, decoder = new TextDecoder;

/**
 * Gets and compiles the module.
 * @param {string | URL} address
 * @param {(bytes: number) => void} [progress] Hears again and again how much is there. Bytes are counted as they are without compression.
 * @returns {Promise<WebAssembly.Module>}
 */
export const compile = async (address, progress) => {
  const answer = await fetch(address);
  if (!answer.ok) throw Error(`the compiler can't be loaded: ${answer.status} ${answer.statusText}`);
  // A copy is counted, because Chromium keeps the optimized code for the next visit only if it gets the answer itself: then the first check takes 50 ms and not 250.
  if (progress && answer.body) count(answer.clone().body, progress);
  // It is compiled while it is loading. Some servers don't know what it is.
  const { headers } = answer, known = headers.get('content-type') === 'application/wasm';
  if (WebAssembly.compileStreaming) return WebAssembly.compileStreaming(known ? answer : new Response(answer.body, { headers: { 'content-type': 'application/wasm' } }));
  return WebAssembly.compile(await answer.arrayBuffer());
};

/** @param {any} body @param {(bytes: number) => void} progress */
const count = async (body, progress) => {
  const reader = body.getReader();
  let bytes = 0;
  try {
    for (let piece; !(piece = await reader.read()).done;) progress(bytes += piece.value.length);
  } catch {} // Whoever compiles it hears of this too.
};

/**
 * Starts the module, with nothing in it but the library.
 * @param {WebAssembly.Module} module
 */
export const open = module => {
  /** @type {any} */
  const exports = new WebAssembly.Instance(module).exports;
  const { memory, request, call, answer_length, stopped, stopped_length, picture } = exports;
  /** @param {number} at @param {number} length */
  const text = (at, length) => decoder.decode(new Uint8Array(memory.buffer, at >>> 0, length));
  /** @type {string | undefined} */
  let broken;
  /** @param {any} error */
  const reason = error => {
    let said = '';
    try {
      said = text(stopped(), stopped_length());
    } catch {} // The stack is full.
    if (said) return said;
    if (memory.buffer.byteLength > MUCH) return 'it needs too much memory';
    // Browsers say this in different ways when a program is nested too deeply for them.
    return error instanceof RangeError || error.name === 'InternalError' || /stack|out of bounds/.test(error.message) ? 'the program is nested too deeply' : error.message;
  };
  return {
    /**
     * Answers a request.
     * @param {object} question
     * @returns {any}
     */
    ask(question) {
      if (broken) throw new Stopped(broken);
      const bytes = encoder.encode(JSON.stringify(question));
      try {
        // First the room, because the memory is another one after it has grown.
        const room = request(bytes.length) >>> 0;
        new Uint8Array(memory.buffer, room).set(bytes);
        const at = call();
        return JSON.parse(text(at, answer_length()));
      } catch (error) {
        const why = broken = reason(error);
        throw new Stopped(why, { cause: error });
      }
    },
    /**
     * The pixels of a program that is shown, as they are in memory until the next question.
     * @param {number} length
     */
    picture: length => new Uint8ClampedArray(memory.buffer, picture() >>> 0, length),
    /** Bytes of memory that it has. They never become fewer. */
    get memory() {
      return memory.buffer.byteLength;
    },
  };
};
