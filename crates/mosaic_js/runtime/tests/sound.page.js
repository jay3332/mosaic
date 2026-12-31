// `tape` of std/core/media.mos over the media elements and the Web Audio of a browser. Chromium has no device here, and is mute.
import * as m from 'mosaic';
import { same, test } from './check.js';
import { pause, program, until } from './page.js';

const { child, sounding, start, tapes, turn } = m;
/** A recording of a tone that goes on for so many milliseconds, mono, with 8000 samples in a second. */
const wave = (ms, loud = .5) => {
  const n = ms * 8, data = new DataView(new ArrayBuffer(44 + n * 2)), text = (at, s) => [...s].forEach((c, i) => data.setUint8(at + i, c.charCodeAt()));
  text(0, 'RIFF'), data.setUint32(4, 36 + n * 2, true), text(8, 'WAVEfmt '), data.setUint32(16, 16, true), data.setUint16(20, 1, true), data.setUint16(22, 1, true);
  data.setUint32(24, 8000, true), data.setUint32(28, 16000, true), data.setUint16(32, 2, true), data.setUint16(34, 16, true), text(36, 'data'), data.setUint32(40, n * 2, true);
  for (let i = 0; i < n; i++) data.setInt16(44 + i * 2, loud * 32767, true);
  return URL.createObjectURL(new Blob([data], { type: 'audio/wav' }));
};
/** Runs a task until its end. */
const run = steps => {
  let o;
  program(up => { o = child(up), o._n = document.createElement('div'); return o });
  const said = { done: false };
  turn(() => start(o, function* () { said.value = yield* steps(), said.done = true }()));
  return said;
};
/** All news of a player, as they come. */
const listen = id => {
  const all = [];
  run(function* () { for (;;) { const news = yield* m.newsOfTape(id); all.push({ what: news.$what, number: news.$number, place: news.$place }) } });
  return all;
};
const has = (all, what, number) => all.some(news => news.what === what && news.number === number);
const place = id => m.placeOfTape(id).next().value;

// This runs before any test, because what the tests of a page do counts as done by a person.
const first = listen(1);
m.adjustTape(1, 1, 1);
m.loadTape(1, 1, wave(2000), 0, true);
m.beginSound(1, wave(100), 1, 1, 0, Date.now() - 100);

test('a browser wants a press first', async () => {
  await until(() => has(first, 4, 1));
  same(place(1), 0);
  await pause(200);
  await input('click', 5, 5);
  m.beginSound(2, wave(100), 1, 1, 0, 0);
  await until(() => sounding._playing.get(2)?._source);
  // The one from before the press was left out, and doesn't come late.
  same([sounding._audio.state, sounding._playing.has(1)], ['running', false]);
  m.runTape(1, true);
  await until(() => place(1) > 100);
  m.closeTape(1);
  same(tapes.size, 0);
});

test('from the beginning to the end', async () => {
  const all = listen(2);
  m.adjustTape(2, .5, 1);
  m.loadTape(2, 1, wave(600), 0, true);
  await until(() => has(all, 0, 1));
  same(all.find(news => news.what === 0).place, 600);
  same([tapes.get(2)._e.volume, tapes.get(2)._e.muted], [.5, false]);
  await until(() => has(all, 2, 1));
  // Nobody outside has paused it.
  same(has(all, 10, 1), false);
  m.loadTape(2, 2, wave(400), 0, true);
  await until(() => has(all, 2, 2));
  m.closeTape(2);
});

test('holding, places and speed', async () => {
  const all = listen(3), e = tapes;
  m.adjustTape(3, 0, 2);
  m.loadTape(3, 1, wave(5000), 1000, false);
  await until(() => has(all, 0, 1));
  same(place(3), 1000);
  await pause(100);
  same(place(3), 1000);
  same([e.get(3)._e.muted, e.get(3)._e.playbackRate], [true, 2]);
  m.runTape(3, true);
  await until(() => place(3) > 1200);
  m.runTape(3, false);
  const held = place(3);
  await pause(100);
  same(place(3), held);
  m.moveTape(3, 4000);
  same(place(3), 4000);
  // It is what somebody does with the keys of a keyboard, or by pulling out the headphones.
  m.runTape(3, true);
  await until(() => place(3) > 4100);
  same(has(all, 10, 1), false);
  e.get(3)._e.pause();
  await until(() => has(all, 10, 1));
  e.get(3)._e.play();
  await until(() => has(all, 11, 1));
  m.loadTape(3, 2, '', 0, false);
  same([place(3), e.get(3)._e.paused], [0, true]);
  m.closeTape(3);
});

test('lock screens and the keys for media', async () => {
  const { mediaSession } = navigator, set = mediaSession.setActionHandler.bind(mediaSession), acts = {}, states = [];
  mediaSession.setActionHandler = (name, act) => { acts[name] = act, set(name, act) };
  mediaSession.setPositionState = state => { states.push(state) };
  const all = listen(5);
  m.loadTape(5, 1, wave(5000), 0, false);
  m.showTape(5, 'Rain', 'Somebody', 'Weather', 'data:image/png;base64,', 5000, 1000, 2, true, true);
  const { title, artist, album, artwork } = mediaSession.metadata;
  same([title, artist, album, artwork.length, mediaSession.playbackState], ['Rain', 'Somebody', 'Weather', 1, 'playing']);
  same(states, [{ duration: 5, position: 1, playbackRate: 2 }]);
  acts.nexttrack(), acts.previoustrack(), acts.stop(), acts.seekto({ seekTime: 3 });
  await until(() => has(all, 15, 1));
  same(['13', '14', '16'].every(what => has(all, +what, 1)), true);
  same(all.find(news => news.what === 15).place, 3000);
  m.showTape(5, '', '', '', undefined, 0, 0, 1, false, false);
  same([mediaSession.metadata.title, mediaSession.playbackState, acts.nexttrack, acts.seekto], [document.title, 'paused', null, null]);
  // Another player doesn't take it away.
  m.showNoTape(4);
  same(mediaSession.playbackState, 'paused');
  m.closeTape(5);
  same([mediaSession.metadata, mediaSession.playbackState, acts.play], [null, 'none', null]);
  delete mediaSession.setActionHandler, delete mediaSession.setPositionState;
});

test('data in memory', async () => {
  const data = new Uint8Array(await (await fetch(wave(600))).arrayBuffer()), all = listen(6);
  m.holdRecording('mine', data);
  m.loadTape(6, 1, 'mine', 0, true);
  await until(() => has(all, 2, 1));
  m.closeTape(6);
  m.holdRecording('mine', data);
  m.beginSound(50, 'mine', 1, 1, 0, 0);
  await until(() => sounding._playing.get(50)?._source);
  m.endSound(50, 0);
});

test('what can\'t be played', async () => {
  const all = listen(4);
  m.loadTape(4, 1, '/echo/404', 0, true);
  await until(() => has(all, 6, 1));
  m.loadTape(4, 2, '/echo/200', 0, true);
  await until(() => has(all, 7, 2));
  m.loadTape(4, 3, 'http://127.0.0.1:9/a.mp3', 0, true);
  await until(() => has(all, 5, 3));
  // It tries again.
  m.loadTape(4, 4, wave(5000), 0, true);
  await until(() => place(4) > 0);
  m.closeTape(4);
});

test('many at once, and the oldest ends', async () => {
  const bell = wave(3000);
  m.beginSound(100, bell, 1, 1, 0, 0);
  await until(() => sounding._playing.get(100)?._source);
  const ids = Array.from({ length: 34 }, (_, i) => 101 + i);
  ids.forEach(id => m.beginSound(id, bell, .1, 1, 0, 0));
  await until(() => sounding._playing.get(134)?._source);
  same([...sounding._playing.keys()], ids.slice(2));
  m.endSound(110, 0);
  same(sounding._playing.has(110), false);
  // One that waits for its moment can be taken back.
  m.beginSound(200, bell, 1, 1, 0, Date.now() + 1000);
  await until(() => sounding._playing.get(200)?._source);
  same(sounding._playing.get(200)._start > sounding._audio.currentTime + .5, true);
  m.endSound(0, 0);
  same(sounding._playing.size, 0);
  // One that comes late is left out.
  m.beginSound(201, bell, 1, 1, 0, Date.now() - 300);
  await until(() => !sounding._playing.size);
  m.beginSound(202, '/echo/200', 1, 1, 0, 0);
  await until(() => !sounding._playing.size);
});

test('a program that has stopped is silent', async () => {
  const bell = wave(5000);
  m.loadTape(7, 1, bell, 0, true), m.beginSound(400, bell, 1, 1, 0, 0);
  await until(() => place(7) > 0 && sounding._playing.get(400)?._source);
  const e = tapes.get(7)._e;
  // An error of something else is none of its business.
  dispatchEvent(new Event('error')), same([e.paused, sounding._playing.has(400)], [false, true]);
  m.stopped._by = Error('list.index: 3'), dispatchEvent(new Event('error')), m.stopped._by = undefined;
  same([e.paused, tapes.has(7), sounding._playing.has(400)], [true, false, false]);
});

test('both ears, and how loud it is', async () => {
  const real = sounding._audio, heard = async (volume, side, all = 1) => {
    const audio = new OfflineAudioContext(2, 4000, 8000);
    Object.defineProperty(audio, 'state', { value: 'running' });
    sounding._audio = audio, sounding._recordings.clear();
    sounding._all = audio.createGain(), sounding._all.gain.value = all, sounding._all.connect(audio.destination);
    m.beginSound(300, wave(400), volume, 1, side, 0);
    await until(() => sounding._playing.get(300)?._source);
    const made = await audio.startRendering();
    return [0, 1].map(ear => +made.getChannelData(ear)[1000].toFixed(2));
  };
  same(await heard(1, 0), [.5, .5]);
  same(await heard(1, -1), [.5, 0]);
  same(await heard(1, .5), [.25, .5]);
  same(await heard(.8, 1, .5), [0, .2]);
  sounding._audio = real;
  clearTimeout(sounding._rest);
});
