// Pictures of a player and of the camera, with a small film and the camera that Chromium pretends to have.
import * as m from 'mosaic';
import { same, test } from './check.js';
import { pause, program, until } from './page.js';

const { child, seeing, start, tapes, turn } = m;
const newView = () => {
  const view = document.body.appendChild(document.createElement('div'));
  view.append(Object.assign(document.createElement('img'), { alt: '', className: 'over' }));
  return view;
};
const newCanvas = () => document.body.appendChild(document.createElement('canvas'));
/** The color in the middle of a picture, as red, green and blue. */
const middle = el => {
  const canvas = Object.assign(document.createElement('canvas'), { width: 1, height: 1 }), c = canvas.getContext('2d');
  c.drawImage(el, (el.videoWidth ?? el.width) / 2, (el.videoHeight ?? el.height) / 2, 1, 1, 0, 0, 1, 1);
  return [...c.getImageData(0, 0, 1, 1).data].slice(0, 3);
};
const run = steps => {
  let o;
  program(up => { o = child(up), o._n = document.createElement('div'); return o });
  const said = { done: false };
  turn(() => start(o, function* () { said.value = yield* steps(), said.done = true }()));
  return said;
};
const film = async id => {
  m.adjustTape(id, 0, 1);
  m.loadTape(id, 1, '/films/steps.webm', 0, false);
  await until(() => tapes.get(id)._e.readyState >= 2);
  return m.pictureOfTape(id);
};

test('the element is in one view, and others have a copy', async () => {
  await input('click', 5, 5);
  const p = await film(1), { _e: e } = p, [one, two] = [newView(), newView()];
  same(m.pictureOfTape(1) === p, true);
  m.showLive(one, p), m.showLive(two, p);
  same([one.lastChild === e, e.className, e.alt, two.lastChild.localName, two.lastChild.className], [true, 'over', undefined, 'canvas', 'over']);
  await until(() => two.lastChild.width === e.videoWidth);
  same(middle(two.lastChild), middle(e));
  // It stays the same picture while it moves.
  const before = middle(e);
  m.runTape(1, true);
  await until(() => `${middle(two.lastChild)}` !== `${before}`);
  // The view goes, and what plays goes on.
  turn(() => m.leaveView(one)), one.remove();
  const { currentTime } = e;
  await until(() => e.currentTime > currentTime + .2);
  same([e.paused, e.parentNode === document.head, one.lastChild.localName], [false, true, 'canvas']);
  // The next one gets it.
  const three = newView();
  m.showLive(three, p);
  await pause(100);
  same([three.lastChild === e, e.paused], [true, false]);
  // Something else is shown there now.
  m.showLive(three, m.clearPicture());
  same([three.lastChild.localName, e.parentNode === document.head, three.children.length], ['img', true, 1]);
  m.showLive(three, p);
  m.closeTape(1);
  same([three.lastChild.localName, e.isConnected], ['canvas', false]);
  [two, three].forEach(view => view.remove());
});

test('views that have no size of their own', async () => {
  const p = await film(2), el = newCanvas();
  m.paintLive(el, p);
  same([el.width, el.height], [p._e.videoWidth, p._e.videoHeight]);
  m.paintLive(el, m.pixelsOf([0, 255, 0, 255, 0, 255, 0, 255], 2));
  same([el.width, el.height, middle(el)], [2, 1, [0, 255, 0]]);
  same(p._copies.size, 0);
  m.paintLive(el, "data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='12' height='8'/%3E");
  await until(() => el.width === 12 && el.height === 8);
  // Nothing is painted any more for what is gone.
  m.paintLive(el, p), el.remove();
  m.runTape(2, true);
  await until(() => !p._copies.size);
  m.closeTape(2);
});

test('it can be drawn', async () => {
  const p = await film(3), el = newCanvas();
  let count = 0;
  el.style.cssText = 'width: 40px; height: 20px';
  m.drawing(el, c => { count++, m.coverWith(c, p, { $x: 0, $y: 0, $width: 40, $height: 20 }) });
  await until(() => count && middle(el).some(part => part));
  const before = count;
  m.runTape(3, true);
  await until(() => count > before + 3);
  el.remove(), m.closeTape(3);
});

/** All news of the camera, as they come. */
const listen = id => {
  const all = [];
  run(function* () { for (;;) { const news = yield* m.newsOfCamera(id); all.push(news); if (news.$what === 5) return } });
  return all;
};
const { mediaDevices } = navigator, real = mediaDevices.getUserMedia.bind(mediaDevices), streams = [];
mediaDevices.getUserMedia = async wanted => { const stream = await real(wanted); streams.push(stream); return stream };
const isDark = () => streams.every(stream => stream.getTracks().every(track => track.readyState === 'ended'));

test('the camera is open as long as it is asked for', async () => {
  const view = newView(), p = m.cameraPicture();
  m.openCamera(1, true);
  const all = listen(1);
  await until(() => all.length);
  const { $what: what, $width: width, $height: height, $is_front: isFront, $has_front: hasFront } = all[0];
  same([what, width, height, isFront, hasFront], [0, p._e.videoWidth, p._e.videoHeight, true, true]);
  m.showLive(view, p);
  await until(() => middle(p._e).some(part => part));
  same([view.lastChild === p._e, p._e.style.scale, isDark()], [true, '-1 1', false]);
  const said = run(() => m.takePhoto(1));
  await until(() => said.done);
  const { $data: data } = said.value;
  same([[...data.slice(0, 3)], said.value.$width, said.value.$height, said.value.$text], [[255, 216, 255], width, height, '']);
  const image = new Image;
  image.src = m.imageFrom(data);
  await image.decode();
  same([image.naturalWidth, image.naturalHeight], [width, height]);
  // The one that listened before has ended with its program.
  const end = listen(1);
  m.closeCamera(1);
  await until(() => end.at(-1)?.$what === 5);
  same([isDark(), p._e.srcObject, seeing._id], [true, null, 0]);
  const late = run(() => m.takePhoto(1));
  await until(() => late.done);
  same(late.value.$data.length, 0);
  m.showLive(view, m.clearPicture()), view.remove();
});

test('nobody waits any more when the person has said yes', async () => {
  m.openCamera(2, false), m.closeCamera(2);
  await until(() => streams.length > 1);
  await until(isDark);
  same(seeing._stream, undefined);
});

test('why there is no camera', async () => {
  const says = async (error, what) => {
    mediaDevices.getUserMedia = async () => { throw new DOMException('no', error) };
    const id = 10 + what;
    m.openCamera(id, false);
    const all = listen(id);
    await until(() => all.length);
    same([all[0].$what, all[0].$text], [what, 'no']);
    m.closeCamera(id);
  };
  await says('NotAllowedError', 1);
  await says('NotFoundError', 3);
  await says('NotReadableError', 4);
  await says('AbortError', 6);
});

test('the camera is let go when the program stops', async () => {
  mediaDevices.getUserMedia = async wanted => { const stream = await real(wanted); streams.push(stream); return stream };
  m.openCamera(30, true);
  const all = listen(30);
  await until(() => all.length);
  same(isDark(), false);
  m.stopped._by = Error('list.index: 3'), dispatchEvent(new Event('error')), m.stopped._by = undefined;
  same([isDark(), seeing._id], [true, 0]);
});
