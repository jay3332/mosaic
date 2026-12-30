// `microphone` of std/core/media.mos over a microphone that the browser only pretends to have: it beeps once in a second.
import * as m from 'mosaic';
import { same, test } from './check.js';
import { pause, program, until } from './page.js';

const { child, start, hearings, turn } = m;
/** All news of a recording, as they come. */
const listen = id => {
  const all = [];
  let o;
  program(up => { o = child(up), o._n = document.createElement('div'); return o });
  turn(() => start(o, function* () {
    for (;;) {
      const news = yield* m.newsOfMicrophone(id);
      all.push(news);
      if (news.$what === 6) return;
    }
  }()));
  return all;
};
const find = (all, what) => all.find(news => news.$what === what);
const { mediaDevices } = navigator, real = mediaDevices.getUserMedia.bind(mediaDevices);
/** Every device that was opened. */
const streams = [];
mediaDevices.getUserMedia = async wanted => { const stream = await real(wanted); streams.push(stream); return stream };
const isQuiet = () => streams.every(stream => stream.getTracks().every(track => track.readyState === 'ended'));
const text = (data, from, to) => String.fromCharCode(...data.slice(from, to));

test('what is heard is a file', async () => {
  await input('click', 5, 5);
  m.openMicrophone(1, 60000);
  const all = listen(1);
  await until(() => find(all, 0));
  await until(() => all.some(news => news.$what === 1 && news.$level > .3));
  await until(() => all.some(news => news.$place > 1200));
  same(all.every(news => news.$level >= 0 && news.$level <= 1), true);
  m.closeMicrophone(1, true);
  await until(() => find(all, 2));
  same(isQuiet(), true);
  const { $data: data, $place: place } = find(all, 2), view = new DataView(data.buffer);
  same([text(data, 0, 4), text(data, 8, 16), text(data, 36, 40)], ['RIFF', 'WAVEfmt ', 'data']);
  same([20, 22, 32, 34].map(at => view.getUint16(at, true)), [1, 1, 2, 16]);
  same([4, 24, 28, 40].map(at => view.getUint32(at, true)), [data.length - 8, 24000, 48000, data.length - 44]);
  same(Math.round((data.length - 44) / 48) === Math.round(place), true);
  same(place > 1000 && place < 4000, true);
  same(new Int16Array(data.buffer, 44).some(sample => Math.abs(sample) > 1000), true);
  // It can be played.
  m.holdRecording('memory:1', data);
  m.loadTape(1, 1, 'memory:1', 0, false);
  await until(() => m.tapes.get(1)._e.duration > 1);
  same(Math.abs(m.tapes.get(1)._e.duration * 1000 - place) < 2, true);
  m.closeTape(1);
  m.closeMicrophone(1, false);
  same(hearings.size, 0);
});

test('it ends by itself', async () => {
  m.openMicrophone(2, 300);
  const all = listen(2);
  await until(() => find(all, 2));
  same(find(all, 2).$place <= 300, true);
  same(isQuiet(), true);
  m.closeMicrophone(2, false);
});

test('one that is cancelled closes the device', async () => {
  m.openMicrophone(3, 60000);
  const all = listen(3);
  await until(() => find(all, 0));
  m.closeMicrophone(3, false);
  await until(() => find(all, 6));
  same([isQuiet(), hearings.size, find(all, 2)], [true, 0, undefined]);
  // Also while the person is still being asked.
  const count = streams.length;
  m.openMicrophone(4, 60000);
  m.closeMicrophone(4, false);
  await until(() => streams.length > count);
  await pause(50);
  same([isQuiet(), hearings.size], [true, 0]);
});

test('a program that has stopped hears nobody', async () => {
  m.openMicrophone(8, 60000);
  const all = listen(8);
  await until(() => find(all, 0));
  m.stopped._by = Error('list.index: 3'), dispatchEvent(new Event('error')), m.stopped._by = undefined;
  same([isQuiet(), hearings.has(8)], [true, false]);
});

test('a device that is pulled out leaves what there is', async () => {
  m.openMicrophone(5, 60000);
  const all = listen(5);
  await until(() => all.some(news => news.$place > 200));
  streams.at(-1).getTracks()[0].onended();
  await until(() => find(all, 2));
  same(find(all, 2).$place > 100, true);
  m.closeMicrophone(5, false);
});

test('why there is none', async () => {
  const mine = mediaDevices.getUserMedia;
  for (const [name, what] of [['NotAllowedError', 3], ['NotFoundError', 5], ['AbortError', 7]]) {
    mediaDevices.getUserMedia = async () => { throw new DOMException('because', name) };
    m.openMicrophone(6, 1000);
    const all = listen(6);
    await until(() => all.length);
    same([all[0].$what, all[0].$text], [what, 'because']);
    m.closeMicrophone(6, false);
  }
  mediaDevices.getUserMedia = undefined;
  m.openMicrophone(7, 1000);
  const all = listen(7);
  await until(() => all.length);
  same(all[0].$what, 4);
  m.closeMicrophone(7, false);
  mediaDevices.getUserMedia = mine;
});
