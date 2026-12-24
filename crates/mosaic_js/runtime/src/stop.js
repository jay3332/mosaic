// Ending the program: `panic`, overflow, a bad index and the like.

/** Stops the program. Whatever is running is left by an exception that generated code never catches; `turn` makes sure that nothing runs afterwards. */
export const stop = (code, message) => { throw stopped._by = Error(code + ': ' + message) };
/** The exception, once there is one. A `finally` of generated code does nothing then. */
export const stopped = { _by: undefined };
