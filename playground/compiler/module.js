// The WebAssembly module with its three calls: a request goes in as JSON, an answer comes out as JSON. `crates/mosaic_play` has the other side.

/** The module has stopped in the middle of its work. What is in it is worth nothing any more: open it again. */
export class Stopped extends Error {
  name = 'Stopped';
}

const encoder = new TextEncoder, decoder = new TextDecoder;

/**
 * Gets and compiles the module.
 * @param {string | URL} address
 * @returns {Promise<WebAssembly.Module>}
 */
export const compile = async address => {
  const answer = await fetch(address);
  if (!answer.ok) throw Error(`the compiler can't be loaded: ${answer.status} ${answer.statusText}`);
  // While it is loading, where the server says what it is.
  if (WebAssembly.compileStreaming && answer.headers.get('content-type') === 'application/wasm') return WebAssembly.compileStreaming(answer);
  return WebAssembly.compile(await answer.arrayBuffer());
};

/**
 * Starts the module, with nothing in it but the library.
 * @param {WebAssembly.Module} module
 */
export const open = module => {
  /** @type {any} */
  const exports = new WebAssembly.Instance(module).exports;
  const { memory, request, call, answer_length, stopped, stopped_length } = exports;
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
    /** Bytes of memory that it has. They never become fewer. */
    get memory() {
      return memory.buffer.byteLength;
    },
  };
};
