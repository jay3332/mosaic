// Sound, as `tape` in std/core/media.mos asks for it. A player is a media element that nobody sees, and short sounds are Web Audio. What happens to a player
// is the library's `News`, whose `what` is a case of `What`: 0 ready, 1 waits, 2 ended, 4 blocked, 5 offline, 6 not found, 7 unsupported, 8 failed, 10 pause,
// 11 resume, 13 next, 14 previous, 15 seek, 16 stop.
import { hushAtStop, resting, stopped } from './stop.js';
import { wait } from './task.js';

/** Recordings in memory, by the address that the next call has for them. */
const inMemory = new Map;
export const holdRecording = (address, data) => { inMemory.set(address, new Blob([data])) };
const takeRecording = address => {
  const data = inMemory.get(address);
  inMemory.delete(address);
  return data;
};
/** Players by the numbers that the program has given them. */
export const tapes = new Map;
/** Whether a program can change how loud it is. On iPhone and iPad only the person can, and asking the element gives a wrong answer there. */
export const hasVolume = () => !(/iP/.test(navigator.platform) || navigator.platform === 'MacIntel' && navigator.maxTouchPoints > 1);
export const tapeOf = id => {
  let tape = tapes.get(id);
  if (tape) return tape;
  hushAtStop(hushTapes);
  const e = document.createElement('video');
  tape = { _e: e, _number: 0, _runs: false, _news: [], _told: undefined, _data: '', _picture: undefined, _end: undefined };
  tapes.set(id, tape);
  // Otherwise an iPhone shows it over the whole screen.
  e.playsInline = true;
  const ready = () => tellTape(tape, 0, isFinite(e.duration) ? e.duration * 1000 : 0, e.videoWidth, e.videoHeight);
  e.oncanplay = e.onplaying = ready;
  e.onwaiting = () => tellTape(tape, 1);
  e.onended = () => tellTape(tape, 2);
  e.onerror = () => tapeFailed(tape, tape._number, e.error);
  // The headphones were pulled out, or a call comes in.
  e.onpause = () => tape._runs && !e.ended && e.paused && (tape._runs = false, tellTape(tape, 10));
  e.onplay = () => tape._runs || (tape._runs = true, tellTape(tape, 11));
  return tape;
};
const hushTapes = () => { stopped._by && [...tapes.keys()].forEach(closeTape) };
const tellTape = (tape, what, place = 0, width = 0, height = 0, text = '') => {
  const news = { $what: what, $number: tape._number, $place: place, $width: width, $height: height, $text: text }, told = tape._told;
  tape._told = undefined;
  told ? told(news) : tape._news.push(news);
};
/** The element doesn't say why it can't load something, so the server is asked once more. */
const tapeFailed = async (tape, number, error) => {
  if (!error) return;
  let what = 8;
  if (error.code === 2) what = 5;
  else if (error.code === 4) try {
    const { status } = await fetch(tape._e.src, { method: 'HEAD', mode: 'no-cors' });
    what = status === 404 || status === 410 ? 6 : 7;
  } catch {
    what = 5;
  }
  if (number === tape._number) tape._runs = false, tellTape(tape, what, 0, 0, 0, error.message);
};
/** For a part, see `resting`. A player is only paused, as when somebody pulls out the headphones, because it belongs to the program. */
export const restTapes = rests => {
  resting._tapes = rests;
  if (rests) tapes.forEach((tape, id) => {
    tape._e.pause();
    showNoTape(id);
    // `leaveHome` has put it there.
    if (tape._e.parentNode === document.head) tape._e.remove();
  });
};
const playTape = tape => {
  if (resting._tapes) return tape._runs = false, void setTimeout(tellTape, 0, tape, 10);   //?GUEST
  const number = tape._number;
  tape._e.play().catch(e => {
    // Everything else is an event, or something new has begun.
    if (e.name === 'NotAllowedError' && number === tape._number && tape._runs) tape._runs = false, tellTape(tape, 4);
  });
};
export const loadTape = (id, number, address, place, runs) => {
  const tape = tapeOf(id), e = tape._e;
  tape._number = number;
  tape._runs = runs;
  tape._news = [];
  URL.revokeObjectURL(tape._data);
  if (!address) return e.pause(), e.removeAttribute('src'), e.load();
  const data = takeRecording(address);
  e.src = data ? tape._data = URL.createObjectURL(data) : address;
  if (place) e.currentTime = place / 1000;
  if (runs) playTape(tape);
};
export const runTape = (id, runs) => {
  const tape = tapeOf(id);
  if (tape._runs === runs) return;
  tape._runs = runs;
  runs ? playTape(tape) : tape._e.pause();
};
export const moveTape = (id, place) => { tapeOf(id)._e.currentTime = place / 1000 };
export const adjustTape = (id, volume, speed) => {
  const e = tapeOf(id)._e;
  e.volume = volume;
  // A browser lets what is muted begin by itself, and not what is only soft.
  e.muted = !volume;
  // Another address sets the speed back to the default.
  e.defaultPlaybackRate = e.playbackRate = speed;
};
export const closeTape = id => {
  const tape = tapes.get(id), e = tape?._e;
  if (!e) return;
  tapes.delete(id);
  showNoTape(id);
  URL.revokeObjectURL(tape._data);
  e.oncanplay = e.onplaying = e.onwaiting = e.onended = e.onerror = e.onpause = e.onplay = null;
  e.pause();
  tape._end?.();
  e.removeAttribute('src');
  e.load();
};
/** What happens next. */
export function* newsOfTape(id) {
  const tape = tapeOf(id);
  return tape._news.shift() ?? (yield wait(done => {
    tape._told = done;
    return () => { tape._told = undefined };
  }));
}
export function* placeOfTape(id) {
  return (tapes.get(id)?._e.currentTime || 0) * 1000;
}

/** The player that lock screens show, and that the keys for media are for. */
const shownTape = { _id: 0 };
/** `cover` is an address, if it is a picture that a browser can load. A session that knows less than an action leaves it out. */
export const showTape = (id, title, artist, album, cover, length, place, speed, runs, hasNext) => {
  const session = navigator.mediaSession;
  if (!session) return;
  if (resting._tapes) return;   //?GUEST
  const acts = (name, act) => { try { session.setActionHandler(name, act) } catch {} };
  const tell = (what, place) => { const tape = tapes.get(shownTape._id); tape && tellTape(tape, what, place) };
  shownTape._id = id;
  session.metadata = new MediaMetadata({ title: title || document.title, artist, album, artwork: typeof cover === 'string' ? [{ src: cover }] : [] });
  session.playbackState = runs ? 'playing' : 'paused';
  acts('play', () => tell(11));
  acts('pause', () => tell(10));
  acts('stop', () => tell(16));
  acts('previoustrack', () => tell(14));
  acts('nexttrack', hasNext ? () => tell(13) : null);
  acts('seekto', length ? e => tell(15, e.seekTime * 1000) : null);
  session.setPositionState?.(length ? { duration: length / 1000, position: Math.min(place, length) / 1000, playbackRate: speed } : undefined);
};
export const showNoTape = id => {
  const session = navigator.mediaSession;
  if (shownTape._id !== id || !session) return;
  shownTape._id = 0;
  session.metadata = null;
  session.playbackState = 'none';
  for (const name of ['play', 'pause', 'stop', 'previoustrack', 'nexttrack', 'seekto']) try { session.setActionHandler(name, null) } catch {}
};

/**
 * The short sounds. `_audio` is there from the first one on, `_all` is how loud they are together, and `_recordings` has what was read, by its address.
 * `_playing` has those that sound or wait, by their numbers. `_apart` is how far the clocks of the page and of the device are from each other.
 */
export const sounding = { _audio: undefined, _all: undefined, _volume: 1, _recordings: new Map, _playing: new Map, _apart: 0, _rest: 0 };
/** Reads something once. If that fails, the next sound tries again. */
const recordingAt = address => {
  const all = sounding._recordings;
  let found = all.get(address);
  const data = takeRecording(address);
  if (!found) {
    all.set(address, found = (data ? Promise.resolve(new Response(data)) : fetch(address)).then(answer => answer.arrayBuffer()).then(data => sounding._audio.decodeAudioData(data)));
    found.catch(e => (all.delete(address), console.warn(`${address} can't be played: ${e.message}`)));
    // A program with more than this plays them once each.
    if (all.size > 100) all.delete(all.keys().next().value);
  }
  return found;
};
/** `moment` is by the clock of the page, or 0 for now. A late sound is left out: nobody wants to hear a click after a second. */
export const beginSound = async (id, address, volume, speed, side, moment) => {
  if (resting._sounds) return;   //?GUEST
  const s = sounding, asked = moment || Date.now(), sound = { _source: undefined, _gain: undefined, _start: 0 };
  s._playing.set(id, sound);
  if (!s._audio) {
    hushAtStop(hushSounds);
    s._audio = new AudioContext;
    s._all = s._audio.createGain();
    s._all.gain.value = s._volume;
    s._all.connect(s._audio.destination);
  }
  const audio = s._audio;
  clearTimeout(s._rest);
  try {
    // Without a press before, the second one waits for it.
    const [buffer] = await Promise.all([recordingAt(address), audio.state === 'running' || audio.resume()]);
    if (s._playing.get(id) !== sound) return;
    const now = Date.now(), apart = now - audio.currentTime * 1000;
    // The time of the device goes in steps. So that a row of beats is even, the difference stays until it is really another one.
    if (Math.abs(apart - s._apart) > 30) s._apart = apart;
    if (now - asked > 200) return soundOver(id);
    sound._start = moment ? Math.max((moment - s._apart) / 1000, audio.currentTime) : audio.currentTime;
    const started = [...s._playing].filter(([, other]) => other._source && other._start <= audio.currentTime);
    if (started.length >= 32) endSound(started[0][0], 0);
    const source = sound._source = audio.createBufferSource(), gain = sound._gain = audio.createGain();
    source.buffer = buffer;
    source.playbackRate.value = speed;
    gain.gain.value = volume;
    source.connect(gain);
    if (side) {
      // A `StereoPannerNode` is softer in the middle, and puts one ear into the other.
      gain.channelCount = 2, gain.channelCountMode = 'explicit';
      const apart = audio.createChannelSplitter(2), together = audio.createChannelMerger(2);
      gain.connect(apart);
      [1 - side, 1 + side].forEach((much, i) => {
        const ear = audio.createGain();
        ear.gain.value = Math.min(1, much);
        apart.connect(ear, i).connect(together, 0, i);
      });
      together.connect(s._all);
    } else gain.connect(s._all);
    source.onended = () => soundOver(id);
    source.start(sound._start);
  } catch {
    soundOver(id);
  }
};
/** A device that is open costs power, so it rests some seconds after the last sound. */
const soundOver = id => {
  const s = sounding;
  s._playing.delete(id);
  clearTimeout(s._rest);
  if (!s._playing.size) s._rest = setTimeout(() => s._audio.suspend(), 5000);
};
/** `id` is 0 for all of them. */
export const endSound = (id, fade) => {
  const s = sounding;
  if (!id) return [...s._playing.keys()].forEach(id => endSound(id, fade));
  const sound = s._playing.get(id);
  if (!sound) return;
  if (!sound._source) return soundOver(id);
  // A sound that is cut within a wave clicks.
  s._playing.delete(id);
  const { gain } = sound._gain, now = s._audio.currentTime, end = now + Math.max(fade, 5) / 1000;
  gain.setValueAtTime(gain.value, now);
  gain.linearRampToValueAtTime(0, end);
  sound._source.stop(end);
};
/** For a part, see `resting`. */
export const restSounds = rests => {
  resting._sounds = rests;
  if (rests) endSound(0, 0);
};
const hushSounds = () => { stopped._by && endSound(0, 0) };
export const soundVolume = volume => {
  sounding._volume = volume;
  // It is soft instead of a click.
  sounding._all?.gain.setTargetAtTime(volume, sounding._audio.currentTime, .01);
};
