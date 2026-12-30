// Answers that come in parts, as `http` in std/core/services.mos asks for them.
import { noBytes } from './bytes.js';
import { askServer, headersOf, methods, received, whyNoAnswer } from './service.js';
import { wait } from './task.js';

/** By the numbers that `newAnswer` gives. */
export const openAnswers = new Map;
export const newAnswer = () => openAnswers._last = (openAnswers._last ?? 0) + 1;
/** From `openAnswer` to `closeAnswer`. */
export const hasAnswer = id => openAnswers.has(id);
/** Ends an answer, also while something of it is waited for. */
export const closeAnswer = id => {
  const answer = openAnswers.get(id);
  openAnswers.delete(id), counted.delete(id);
  answer?._abort.abort();
};
/** By the same numbers, for bodies of which somebody wants to know how much has left. `_ask` sends one, so that only such programs have the code for it. */
export const counted = new Map;
/** How many bytes of the body have left. Asked once before `openAnswer`. */
export const leftOf = id => {
  if (!counted.has(id)) counted.set(id, { _left: 0, _ask: askCounting });
  return counted.get(id)._left;
};
/** As `askServer`. Only this class of the browser knows how much has left. It has no way not to follow an answer that leads elsewhere. */
export const askCounting = (request, signal, answer, count) => request.$redirects ? new Promise((done, fail) => {
  const ask = new XMLHttpRequest;
  ask.open(methods[request.$method], request.$url), ask.responseType = 'arraybuffer';
  for (const header of headersOf(request)) ask.setRequestHeader(...header);
  ask.upload.onprogress = e => { count._left = Math.max(count._left, e.loaded), answer._isAlive() };
  ask.onprogress = e => {
    answer._isAlive();
    if (e.loaded >= request.$most) fail(Error('the answer is larger than the `max_size` of the request')), ask.abort();
  };
  ask.onload = () => done({
    status: ask.status, url: ask.responseURL, body: new Blob([ask.response]).stream(),
    headers: ask.getAllResponseHeaders().split('\r\n').filter(Boolean).map(line => [line.slice(0, line.indexOf(':')).toLowerCase(), line.slice(line.indexOf(':') + 1).trim()]),
  });
  ask.onerror = () => fail(TypeError('Failed to fetch'));
  signal.onabort = () => { fail(signal.reason), ask.abort() };
  ask.send(request.$body);
}) : askServer(request, signal);
/** Waits for something of an answer, but not longer than `timeout`. */
function* inTime(answer, timeout, promise) {
  return yield wait(done => {
    let isLate = false, timer;
    answer._isAlive = () => {
      clearTimeout(timer);
      // Browsers have no longer timers than 24 days.
      timer = timeout < 2 ** 31 && setTimeout(() => { isLate = true, answer._abort.abort() }, timeout);
    };
    answer._isAlive();
    promise.then(value => done({ _tag: 0, _0: value }), error => done({ _tag: 1, _0: isLate ? { name: 'TimeoutError' } : error })).then(() => clearTimeout(timer));
    return () => clearTimeout(timer);
  });
}
/** Gives what comes in front of the body. */
export function* openAnswer(id, request) {
  const count = counted.get(id);
  closeAnswer(id);
  if (count) counted.set(id, count);
  const answer = { _abort: new AbortController, _reader: undefined, _isAlive: undefined };
  openAnswers.set(id, answer);
  const result = yield* inTime(answer, request.$timeout, (count?._ask ?? askServer)(request, answer._abort.signal, answer, count)), value = result._0;
  if (!result._tag) answer._reader = value.body?.getReader();
  result._0 = result._tag ? whyNoAnswer(value) : received(value, noBytes);
  return result;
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
