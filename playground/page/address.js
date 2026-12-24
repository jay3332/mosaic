// A program in the address of the page, after the `#`. That part of an address is never sent to a server.
//
//   #1.<the text, compressed with zlib, as base64url>
//   #0.<the text as base64url>   from browsers that can't compress
//
// zlib has a sum at its end, so an address that was cut off or changed is noticed. The number is the version of this form, so that old addresses stay good when a new one comes.

/** As much as fits, in characters: more than anybody writes, and little enough for the browser. */
export const MOST_PACKED = 64_000;
export const MOST_TEXT = 300_000;

/** Why there is no program or no address. `message` is a sentence for people. */
export class AddressError extends Error {
  name = 'AddressError';
}

/** @param {Uint8Array} bytes */
const toLetters = bytes => {
  let text = '';
  // Not all at once, because there is a limit for arguments.
  for (let i = 0; i < bytes.length; i += 4096) text += String.fromCharCode(...bytes.subarray(i, i + 4096));
  return btoa(text).replaceAll('+', '-').replaceAll('/', '_').replace(/=+$/, '');
};
/** @param {string} letters */
const toBytes = letters => Uint8Array.from(atob(letters.replaceAll('-', '+').replaceAll('_', '/')), letter => letter.charCodeAt(0));

/**
 * Reads a stream up to a limit. A few letters in an address can become gigabytes.
 * @param {ReadableStream<any>} stream @param {number} most
 */
const readAll = async (stream, most) => {
  const reader = stream.getReader(), pieces = [];
  let length = 0;
  for (let piece; !(piece = await reader.read()).done;) {
    pieces.push(piece.value);
    length += piece.value.length;
    if (length > most) {
      reader.cancel().catch(() => {});
      throw new AddressError('The program in this address is too long.');
    }
  }
  const all = new Uint8Array(length);
  length = 0;
  for (const piece of pieces) {
    all.set(piece, length);
    length += piece.length;
  }
  return all;
};
/** @param {Uint8Array} bytes @param {any} change @param {number} most */
const through = (bytes, change, most) => readAll(new Blob([/** @type {any} */ (bytes)]).stream().pipeThrough(change), most);

/** Gives what comes after the `#`. @param {string} text */
export const pack = async text => {
  if (text.length > MOST_TEXT) throw new AddressError(`The program is too long for an address: it has ${text.length} characters, and ${MOST_TEXT} are possible.`);
  const bytes = new TextEncoder().encode(text);
  const packed = globalThis.CompressionStream ? `1.${toLetters(await through(bytes, new CompressionStream('deflate'), Infinity))}` : `0.${toLetters(bytes)}`;
  if (packed.length > MOST_PACKED) throw new AddressError(`The program is too long for an address: it would have ${packed.length} characters, and ${MOST_PACKED} are possible.`);
  return packed;
};

/** Gives the text again. @param {string} packed @returns {Promise<string>} */
export const unpack = async packed => {
  const [, version, letters] = /^(\d+)\.(.*)$/s.exec(packed) ?? [];
  if (!version) throw new AddressError('This address has no program that can be read.');
  if (packed.length > MOST_PACKED) throw new AddressError('The program in this address is too long.');
  if (version !== '0' && version !== '1') throw new AddressError('This address is from a newer playground. Load the page again.');
  if (version === '1' && !globalThis.DecompressionStream) throw new AddressError("This browser is too old for this address: it can't unpack it.");
  try {
    let bytes = toBytes(letters);
    // Characters can have up to three bytes for each unit of a string.
    if (version === '1') bytes = await through(bytes, new DecompressionStream('deflate'), 3 * MOST_TEXT);
    const text = new TextDecoder('utf-8', { fatal: true }).decode(bytes);
    if (text.length > MOST_TEXT) throw new AddressError('The program in this address is too long.');
    return text.replace(/\r\n?/g, '\n');
  } catch (error) {
    if (error instanceof AddressError) throw error;
    throw new AddressError("The program in this address can't be read. Perhaps the end of the address is missing.");
  }
};
