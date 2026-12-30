// Ending the program: `panic`, overflow, a bad index and the like.

/** Stops the program. Whatever is running is left by an exception that generated code never catches; `turn` makes sure that nothing runs afterwards. */
export const stop = (code, message) => { throw stopped._by = Error(code + ': ' + message) };
/** The exception, once there is one. A `finally` of generated code does nothing then. */
export const stopped = { _by: undefined };

/** In parts of other pages: what has to be silent, because none is shown that has to do with it. */
export const resting = { _tapes: false, _sounds: false, _microphone: false, _camera: false, _speech: false };

/** Has `f` called when something has stopped the program: for what would be heard on. The same `f` is only called once each time. */
export const hushAtStop = f => ['error', 'unhandledrejection'].forEach(type => addEventListener(type, f));

/**
 * `on stop` of the app: `f` runs once when something has stopped the program, with everything as that has left it. A stop is an exception that nobody catches, so
 * the page hears of it as soon as the code has ended that was running. If `f` stops too, nobody hears of that.
 */
export const atStop = f => ['error', 'unhandledrejection'].forEach(type => addEventListener(type, e => {
  const error = e.error ?? e.reason, run = f;
  // For too many calls inside each other, and for lists that are too large, browsers have errors of their own.
  const isOwn = error && error === stopped._by, isDeep = /call stack|recursion/.test(error?.message);
  if (!run || !isOwn && !isDeep && !(error instanceof RangeError)) return;
  f = undefined;
  const [, code, message] = isOwn ? /^([^:]*): ([^]*)$/.exec(error.message)
    : isDeep ? [, 'program.too_deep', 'too many calls inside each other'] : [, 'program.out_of_memory', error.message];
  try { run({ $code: code, $message: message, $place: '' }) } catch {}
}));
