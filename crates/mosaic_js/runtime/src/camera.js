// The camera, as `camera` in std/core/camera.mos asks for it. What happens to it is the library's `Sight`, whose `what` is a case of `Seen`: 0 opened, 1 refused,
// 2 unsupported, 3 not found, 4 busy, 5 closed, 6 failed.
import { hushAtStop, resting, stopped } from './stop.js';
import { wait } from './task.js';
import { movingOf, turnHome } from './video.js';

/**
 * The one that is open or about to be, with the number that the program has given it, and its picture, which is the same one for the whole program. One <video> has the
 * frames of whichever is open.
 */
export const seeing = { _id: 0, _stream: undefined, _picture: undefined, _news: [], _told: undefined };
const cameraSight = (what, text = '', width = 0, height = 0, front = false, sides = [false, false]) =>
  ({ $what: what, $width: width, $height: height, $is_front: front, $has_back: sides[0], $has_front: sides[1], $text: text });
const tellSight = news => {
  const told = seeing._told;
  seeing._told = undefined;
  told ? told(news) : seeing._news.push(news);
};
export const cameraPicture = () => seeing._picture ||= movingOf(Object.assign(document.createElement('video'), { muted: true, playsInline: true }));
/** Gives the device back, so that its light goes out. */
const freeCamera = stream => stream?.getTracks().forEach(track => { track.onended = null, track.stop() });
/** Whether there is one that looks away from the person, and one that looks at them. Those of computers don't say it, and do the second. */
const sidesOf = async (track, isFront) => {
  const sides = [!isFront, isFront];
  for (const device of await navigator.mediaDevices.enumerateDevices()) {
    if (device.kind !== 'videoinput') continue;
    const ways = device.getCapabilities?.().facingMode ?? [];
    sides[ways.includes('environment') || !ways.length && /back|rear|environment/i.test(device.label) ? 0 : 1] = true;
  }
  return sides;
};
export const openCamera = async (id, front) => {
  const p = cameraPicture(), e = p._e;
  seeing._id = id;
  seeing._news = [];
  hushAtStop(hushCamera);
  // Later, because a program could try again and again.
  if (resting._camera) return void setTimeout(() => seeing._id === id && tellSight(cameraSight(6, unseen)), 1000);   //?GUEST
  const { mediaDevices } = navigator;
  // They aren't there without HTTPS.
  if (!mediaDevices?.getUserMedia) return tellSight(cameraSight(2));
  let stream;
  try {
    stream = await mediaDevices.getUserMedia({ video: { facingMode: { ideal: front ? 'user' : 'environment' }, width: { ideal: 1280 }, height: { ideal: 720 }, frameRate: { ideal: 30 } } });
    // The person has answered when nobody waited any more.
    if (seeing._id !== id) return freeCamera(stream);
    // Or when the last element had gone, and it was told that already.   //?GUEST
    if (resting._camera) return freeCamera(stream);              //?GUEST
    seeing._stream = stream;
    const [track] = stream.getVideoTracks(), way = track.getSettings().facingMode, isFront = way !== 'environment' && !(/back|rear|environment/i.test(track.label) && !way);
    const sides = await sidesOf(track, isFront);
    if (seeing._id !== id) return;
    if (resting._camera) return;                                 //?GUEST
    track.onended = () => tellSight(cameraSight(3));
    p._isTurned = isFront;
    turnHome(p);
    // Also when a phone is turned.
    e.onresize = () => e.videoWidth && tellSight(cameraSight(0, '', e.videoWidth, e.videoHeight, isFront, sides));
    e.srcObject = stream;
    e.play().catch(() => {});
  } catch (error) {
    freeCamera(stream);
    if (seeing._id !== id) return;
    const what = { NotAllowedError: 1, SecurityError: 1, NotFoundError: 3, OverconstrainedError: 3, NotReadableError: 4, NotSupportedError: 2 }[error.name] ?? 6;
    tellSight(cameraSight(what, error.message));
  }
};
export const closeCamera = id => {
  if (seeing._id !== id) return;
  const { _stream: stream, _picture: p } = seeing;
  seeing._id = 0;
  seeing._stream = undefined;
  freeCamera(stream);
  if (p) p._e.onresize = null, p._e.srcObject = null;
  tellSight(cameraSight(5));
};
const unseen = 'nothing that uses the camera is in the page';
/** For a part, see `resting`. The program closes it when it hears that. */
export const restCamera = rests => {
  resting._camera = rests;
  if (!rests) return;
  freeCamera(seeing._stream);
  if (seeing._id) tellSight(cameraSight(6, unseen));
  const e = seeing._picture?._e;
  // The first frame would say that it is open.
  if (e) e.onresize = null;
  // `leaveHome` has put it there.
  if (e?.parentNode === document.head) e.remove();
};
const hushCamera = () => { stopped._by && closeCamera(seeing._id) };
/** What happens next. One that was closed says so. */
export function* newsOfCamera(id) {
  return seeing._id !== id ? cameraSight(5) : seeing._news.shift() ?? (yield wait(done => {
    seeing._told = done;
    return () => { seeing._told = undefined };
  }));
}
/** What it sees now, as a file, and never as in a mirror. */
export function* takePhoto(id) {
  const e = seeing._picture?._e, { videoWidth: width, videoHeight: height } = e ?? {};
  if (seeing._id !== id || !width) return { $data: new Uint8Array, $width: 0, $height: 0, $text: '' };
  return yield wait(done => {
    const canvas = Object.assign(document.createElement('canvas'), { width, height });
    canvas.getContext('2d').drawImage(e, 0, 0);
    canvas.toBlob(async file => {
      const data = new Uint8Array(await file?.arrayBuffer() ?? []);
      done({ $data: data, $width: width, $height: height, $text: file ? '' : 'the browser can’t make a file of it' });
    }, 'image/jpeg', .92);
    return () => {};
  });
}
