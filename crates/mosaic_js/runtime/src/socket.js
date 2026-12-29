// The connections of sockets, as `wire` in std/core/sockets.mos asks for them. What happens to one is the library's `News`, whose `what` is a case of `What`:
// 0 open, 1 offline, 2 refused, 3 failed, 4 impossible, 5 text, 6 bytes, 7 closed.
import { wait } from './task.js';

export const lineNews = (what, code = 0, text = '', data = new Uint8Array) => ({ $what: what, $code: code, $text: text, $data: data });
/** By the numbers that the program has given them. */
export const openLines = new Map;
/** Connects. A browser doesn't say why it can't. */
export function* openLine(id, url, protocols) {
  let socket;
  try {
    socket = new WebSocket(url, [...protocols]);
  } catch (e) {
    return lineNews(4, 0, e.message);
  }
  socket.binaryType = 'arraybuffer';
  const line = { _socket: socket, _news: [], _sent: 0, _told: undefined };
  openLines.set(id, line);
  return yield wait(done => {
    let isOpen = false;
    const came = next => {
      const told = line._told;
      line._told = undefined;
      told ? told(next) : line._news.push(next);
    };
    socket.onopen = () => { isOpen = true, done(lineNews(0)) };
    socket.onmessage = ({ data }) => came(data.big ? lineNews(5, 0, data) : lineNews(6, 0, '', new Uint8Array(data)));
    socket.onclose = e => isOpen ? came(lineNews(7, e.code, e.reason)) : done(lineNews(1));
  });
}
/** The next message, or the end. */
export function* receiveLine(id) {
  const line = openLines.get(id);
  return line._news.shift() ?? (yield wait(done => {
    line._told = done;
    return () => { line._told = undefined };
  }));
}
/** `data` is text or bytes. Ends when it has left. If the connection is over before, it never does. */
export function* sendLine(id, data) {
  const line = openLines.get(id), socket = line._socket, before = socket.bufferedAmount;
  // What it takes on the way isn't counted, so this is the size of the data.
  socket.send(data);
  const end = line._sent += socket.bufferedAmount - before;
  // No event tells it.
  yield wait(done => {
    const look = () => line._sent - socket.bufferedAmount >= end ? done() : timer = setTimeout(look, 8);
    let timer = setTimeout(look);
    return () => clearTimeout(timer);
  });
}
export const closeLine = id => {
  const line = openLines.get(id);
  if (!line) return;
  openLines.delete(id);
  // It would keep on collecting messages until the server has closed too.
  line._socket.onmessage = line._socket.onclose = null;
  line._socket.close(1000);
};
/** Waits until the browser says that the network is back. */
export function* online() {
  yield wait(done => {
    const heard = () => done();
    addEventListener('online', heard);
    return () => removeEventListener('online', heard);
  });
}
