// Ending the program: `panic`, overflow, a bad index and the like.

/** Stops the program. Whatever is running is left by an exception that generated code never catches; `turn` makes sure that nothing runs afterwards. */
export const stop = (code, message) => { throw Error(code + ': ' + message) };
