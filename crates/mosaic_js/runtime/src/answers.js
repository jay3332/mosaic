// Answers that come in parts, as `http` in std/core/services.mos asks for them.
import { noBytes } from './bytes.js';
import { askServer, received, whyNoAnswer } from './service.js';
import { wait } from './task.js';

/** By the numbers that `newAnswer` gives. */
export const openAnswers = new Map;
export const newAnswer = () => openAnswers._last = (openAnswers._last ?? 0) + 1;
/** From `openAnswer` to `closeAnswer`. */
export const hasAnswer = id => openAnswers.has(id);
/** Ends an answer, also while something of it is waited for. */
export const closeAnswer = id => {
  const answer = openAnswers.get(id);
  openAnswers.delete(id);
  answer?._abort.abort();
};
/** Waits for something of an answer, but not longer than `timeout`. */
function* inTime(answer, timeout, promise) {
  return yield wait(done => {
    let isLate = false;
    // Browsers have no longer timers than 24 days.
    const timer = timeout < 2 ** 31 && setTimeout(() => { isLate = true, answer._abort.abort() }, timeout);
    promise.then(value => done({ _tag: 0, _0: value }), error => done({ _tag: 1, _0: isLate ? { name: 'TimeoutError' } : error })).then(() => clearTimeout(timer));
    return () => clearTimeout(timer);
  });
}
/** Gives what comes in front of the body. */
export function* openAnswer(id, request) {
  closeAnswer(id);
  const answer = { _abort: new AbortController, _reader: undefined };
  openAnswers.set(id, answer);
  const { _tag, _0: value } = yield* inTime(answer, request.$timeout, askServer(request, answer._abort.signal));
  if (_tag) return { _tag, _0: whyNoAnswer(value) };
  answer._reader = value.body?.getReader();
  return { _tag, _0: received(value, noBytes) };
}
/** The next bytes, or none at the end. */
export function* hearAnswer(id, timeout) {
  const answer = openAnswers.get(id), next = async () => {
    for (let part; (part = (await answer._reader?.read())?.value);) if (part.length) return part;
    return noBytes;
  };
  const result = yield* inTime(answer, timeout, next());
  // It broke in the middle, or was too slow: 0 offline, 1 timeout
  if (result._tag) result._0 = { _tag: +(result._0.name === 'TimeoutError') };
  return result;
}
