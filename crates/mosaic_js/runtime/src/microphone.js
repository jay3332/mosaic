// The microphone, as `microphone` in std/core/media.mos asks for it. What happens to a recording is the library's `Heard`, whose `what` is a case of
// `Sense`: 0 begun, 1 level, 2 done, 3 refused, 4 unsupported, 5 not found, 6 cancelled, 7 failed.
import { hushAtStop, resting, stopped } from './stop.js';
import { wait } from './task.js';

/** Recordings that go on, by the numbers that the program has given them. */
export const hearings = new Map;
/** What there is in every recording: all that a voice has. */
const rate = 24000;
const heard = (what, level = 0, place = 0, data = new Uint8Array, text = '') => ({ $what: what, $level: level, $place: place, $data: data, $text: text });
const tellTake = (take, ...news) => {
  const told = take._told;
  take._told = undefined;
  told ? told(heard(...news)) : take._news.push(heard(...news));
};
/** A WAV file with one channel of 16 bits. */
const waveOf = buffer => {
  const { length, numberOfChannels: channels } = buffer, all = Array.from({ length: channels }, (_, i) => buffer.getChannelData(i));
  const file = new DataView(new ArrayBuffer(44 + length * 2)), numbers = [[16, 16], [20, 1 | 1 << 16], [24, rate], [28, rate * 2], [32, 2 | 16 << 16], [40, length * 2], [4, length * 2 + 36]];
  ['RIFF', '', 'WAVE', 'fmt ', '', '', '', '', '', 'data'].forEach((name, i) => [...name].forEach((c, j) => file.setUint8(i * 4 + j, c.charCodeAt())));
  for (const [at, number] of numbers) file.setUint32(at, number, true);
  for (let i = 0; i < length; i++) {
    const sample = all.reduce((sum, channel) => sum + channel[i], 0) / channels;
    file.setInt16(44 + i * 2, Math.max(-1, Math.min(1, sample)) * 32767, true);
  }
  return new Uint8Array(file.buffer);
};
/** Gives the device back, so that the browser doesn't show any more that somebody listens. */
const freeMicrophone = take => {
  clearInterval(take._looks);
  take._stream?.getTracks().forEach(track => { track.onended = null, track.stop() });
  take._audio?.close();
  take._stream = take._audio = undefined;
};
/** `most` is how many ms it may last. */
export const openMicrophone = async (id, most) => {
  const take = { _news: [], _told: undefined, _stream: undefined, _audio: undefined, _recorder: undefined, _looks: 0 };
  hearings.set(id, take);
  hushAtStop(hushMicrophone);
  // Later, because a program could try again and again.
  if (resting._microphone) return void setTimeout(tellTake, 1000, take, 6);   //?GUEST
  // They aren't there without HTTPS.
  if (!navigator.mediaDevices?.getUserMedia || !self.MediaRecorder) return tellTake(take, 4);
  try {
    const stream = await navigator.mediaDevices.getUserMedia({ audio: true });
    take._stream = stream;
    if (hearings.get(id) !== take) return freeMicrophone(take);
    const recorder = take._recorder = new MediaRecorder(stream), parts = [], audio = take._audio = new AudioContext, ear = audio.createAnalyser();
    const samples = new Float32Array(ear.fftSize = 4096);
    let start = 0;
    audio.createMediaStreamSource(stream).connect(ear);
    recorder.ondataavailable = e => { parts.push(e.data) };
    recorder.onstart = () => {
      start = performance.now();
      tellTake(take, 0);
      take._looks = setInterval(() => {
        const place = Math.min(performance.now() - start, most);
        ear.getFloatTimeDomainData(samples);
        const peak = samples.reduce((most, x) => Math.max(most, Math.abs(x)), 0);
        tellTake(take, 1, Math.max(0, Math.min(1, 1 + Math.log10(peak) / 3)), place);
        if (place >= most) closeMicrophone(id, true);
      }, 100);
    };
    recorder.onerror = e => tellTake(take, 7, 0, 0, undefined, e.error?.message ?? '');
    recorder.onstop = async () => {
      freeMicrophone(take);
      try {
        const data = await new Blob(parts).arrayBuffer(), whole = await new OfflineAudioContext(1, 1, rate).decodeAudioData(data);
        const length = Math.min(whole.length, Math.round(most * rate / 1000)), buffer = new AudioBuffer({ length: Math.max(1, length), numberOfChannels: whole.numberOfChannels, sampleRate: rate });
        for (let i = 0; i < whole.numberOfChannels; i++) buffer.copyToChannel(whole.getChannelData(i).subarray(0, length), i);
        tellTake(take, 2, 0, length * 1000 / rate, waveOf(buffer));
      } catch (e) {
        tellTake(take, 7, 0, 0, undefined, e.message);
      }
    };
    // The device was pulled out, or the person has taken the permission back. What there is counts.
    stream.getTracks()[0].onended = () => closeMicrophone(id, true);
    audio.resume();
    recorder.start();
  } catch (e) {
    freeMicrophone(take);
    const what = { NotAllowedError: 3, SecurityError: 3, NotFoundError: 5, NotSupportedError: 4 }[e.name] ?? 7;
    tellTake(take, what, 0, 0, undefined, e.message);
  }
};
export const closeMicrophone = (id, keep) => {
  const take = hearings.get(id), recorder = take?._recorder;
  if (!take) return;
  if (keep) return recorder?.state === 'recording' && recorder.stop();
  hearings.delete(id);
  if (recorder) recorder.onstop = recorder.onstart = recorder.onerror = null;
  freeMicrophone(take);
  tellTake(take, 6);
};
/** For a part, see `resting`. */
export const restMicrophone = rests => {
  resting._microphone = rests;
  if (rests) [...hearings.keys()].forEach(id => closeMicrophone(id, false));
};
const hushMicrophone = () => { stopped._by && [...hearings.keys()].forEach(id => closeMicrophone(id, false)) };
/** What happens next. One that was closed is cancelled. */
export function* newsOfMicrophone(id) {
  const take = hearings.get(id);
  return !take ? heard(6) : take._news.shift() ?? (yield wait(done => {
    take._told = done;
    return () => { take._told = undefined };
  }));
}
