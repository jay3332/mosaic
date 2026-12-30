// Pictures that move: what a player shows, and what the camera sees. The browser has the frames, and the program has an object that stays the same while they come.
// The first view that shows it gets the <video> element itself, which the browser can send to the screen without the page. An element can be in one place only, so all
// others have a <canvas> that is painted for each frame.
import { paintPixels } from './canvas.js';
import { tapeOf } from './sound.js';

/**
 * `_e` has the frames, and `_isTurned` says that they are seen as in a mirror. `_home` is the view with the element, `_copies` has what is to be done for each frame, by the
 * element that shows it, and `_frame` is a <canvas> for what is drawn.
 */
export const movingOf = e => ({ _e: e, _isTurned: false, _home: undefined, _copies: new Map, _waits: false, _frame: undefined, toString: clearPicture });
/** One clear pixel. `still_picture` is only that here, because a page has a video wherever there could be one. */
export const clearPicture = () => 'data:image/gif;base64,R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7';
/** `tape.picture` */
export const pictureOfTape = id => {
  const tape = tapeOf(id);
  if (!tape._picture) {
    const p = tape._picture = movingOf(tape._e);
    tape._end = () => (leaveHome(p), p._e.remove());
  }
  return tape._picture;
};

/** Paints the frame of now, if there is one. */
export const paintFrame = (canvas, { _e: e, _isTurned: isTurned }) => {
  const { videoWidth: w, videoHeight: h } = e;
  if (!w || e.readyState < 2) return;
  if (canvas.width !== w) canvas.width = w;
  if (canvas.height !== h) canvas.height = h;
  const c = canvas.getContext('2d');
  c.setTransform(isTurned ? -1 : 1, 0, 0, 1, isTurned ? w : 0, 0);
  c.clearRect(0, 0, w, h);
  c.drawImage(e, 0, 0);
};
/** Does `act` now and for each frame, as long as `el` is in the page and shows this. */
export const eachFrame = (p, el, act) => {
  p._copies.set(el, act);
  act();
  waitForFrame(p);
};
const waitForFrame = p => {
  if (p._waits || !p._copies.size) return;
  p._waits = true;
  const e = p._e, next = () => {
    p._waits = false;
    // What is new has been in the page since the frame before.
    for (const [el, act] of [...p._copies]) el.isConnected ? act() : p._copies.delete(el);
    waitForFrame(p);
  };
  e.requestVideoFrameCallback ? e.requestVideoFrameCallback(next) : requestAnimationFrame(next);
};
/** Puts another element in the place of one in an `Image`. */
const swap = (el, next) => {
  el._shows?._copies.delete(el);
  next.className = el.className;
  next.style.cssText = el.style.cssText;
  next.style.scale = '';
  el.replaceWith(next);
};
const copyIn = (el, p) => {
  const next = document.createElement('canvas');
  swap(el, next);
  next._shows = p;
  eachFrame(p, next, () => paintFrame(next, p));
};
/** Takes the element out of its view, where a copy stays. In the head nobody sees it, and it goes on: browsers pause one that is in no page. */
const leaveHome = p => {
  const e = p._e;
  if (!p._home) return;
  p._home = e._shows = undefined;
  copyIn(e, p);
  e.className = e.style.cssText = '';
  document.head.append(e);
};
/** The view goes, and with it what it shows. The sound may go on. */
export const leaveView = view => { view.lastChild._shows?._home === view && leaveHome(view.lastChild._shows) };
/** Shows a picture in an `Image` that has its size from the program. The last element in it is what shows the picture. */
export const showLive = (view, p) => {
  if (view.lastChild._shows === p) return;
  leaveView(view);
  const el = view.lastChild;
  if (!p._e) {
    const next = el.localName === 'img' ? el : document.createElement('img');
    if (next !== el) next.alt = '', swap(el, next);
    next.src = p;
  } else if (p._home) copyIn(el, p);
  else {
    p._home = view;
    swap(el, p._e);
    p._e._shows = p;
    turnHome(p);
  }
};
/** For a <video> itself, CSS makes the mirror. */
export const turnHome = p => { if (p._home) p._e.style.scale = p._isTurned ? '-1 1' : '' };
/** Shows a picture in an `Image` whose size comes from it. That is a <canvas>, which has the size of what is painted on it. */
export const paintLive = (el, p) => {
  if (el._shows === p) return;
  el._shows?._copies?.delete(el);
  el._shows = p;
  if (p._e) return eachFrame(p, el, () => paintFrame(el, p));
  if (p._data) return paintPixels(el, p);
  const image = new Image;
  image.onload = () => {
    if (el._shows !== p) return;
    // An SVG file doesn't have to say how large it is.
    el.width = image.naturalWidth || 300;
    el.height = image.naturalHeight || 150;
    el.getContext('2d').drawImage(image, 0, 0, el.width, el.height);
  };
  image.src = p;
};
/** The frame of now for what is drawn on `el`, which is drawn again for the next one. With `isRead`, only one that a page may look into. */
export const frameIn = (el, p, isRead) => {
  const address = p._e.srcObject ? '' : p._e.currentSrc;
  p._copies.has(el) || queueMicrotask(() => eachFrame(p, el, () => {}));
  p._copies.set(el, () => el._again?.());
  if (isRead && address && new URL(address).origin !== location.origin) return;
  paintFrame(p._frame ||= Object.assign(document.createElement('canvas'), { width: 0, height: 0 }), p);
  return p._frame.width ? p._frame : undefined;
};
/** The same for `pixel`, whose texture is filled again each time. */
export const liveIn = (el, p) => {
  const image = frameIn(el, p, true);
  return image && Object.assign(p._seen ||= { _isLive: true }, { _width: image.width, _height: image.height, _data: undefined, _image: image });
};
/** A copy of views has the frame of now where the views have a <video>. */
export const standStill = (views, copy) => {
  const videos = views.querySelectorAll('video');
  copy.querySelectorAll('video').forEach((el, i) => {
    const next = document.createElement('canvas');
    swap(el, next);
    videos[i]._shows && paintFrame(next, videos[i]._shows);
  });
};
