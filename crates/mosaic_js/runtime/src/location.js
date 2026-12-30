// Where the device is, as `location` in std/core/location.mos asks for it. The numbers are those of `problem_of` there: 0 is a place, 1 refused, 2 unsupported,
// 3 unavailable.
import { wait } from './task.js';

/** `location.allowed`. The browser only asks the person for a place, so this wants any that it has already, or none in no time. */
export function* mayLocate() {
  if (!isSecureContext || !navigator.geolocation) return 2;
  return yield wait(done => navigator.geolocation.getCurrentPosition(() => done(0), e => done(+(e.code === 1)), { maximumAge: Infinity, timeout: 0 }));
}
/** One watch of the browser for all who wait, as exact as one of them needs it. `_last` is the newest place that it has found. */
export const locating = { _all: new Set, _id: undefined, _exact: false, _last: undefined };
/** Begins, changes or ends it. Nothing is measured while nobody can see the page. */
export const lookForDevice = () => {
  const { geolocation } = navigator, all = [...locating._all], isOn = all.length > 0 && !document.hidden, isExact = all.some(one => one._exact);
  if (locating._id !== undefined && (!isOn || isExact !== locating._exact)) geolocation.clearWatch(locating._id), locating._id = locating._last = undefined;
  if (!isOn || locating._id !== undefined) return;
  locating._exact = isExact;
  locating._id = geolocation.watchPosition(({ coords, timestamp }) => {
    const { latitude, longitude, accuracy } = coords;
    locating._last = { $what: 0, $latitude: latitude, $longitude: longitude, $accuracy: accuracy, $at: timestamp };
    for (const one of locating._all) timestamp > one._since && one._found(locating._last);
  }, e => {
    for (const one of locating._all) one._found({ $what: e.code === 1 ? 1 : 3, $latitude: 0, $longitude: 0, $accuracy: 0, $at: 0 });
  }, { enableHighAccuracy: isExact, maximumAge: Math.max(0, Date.now() - Math.max(...all.map(one => one._since))) });
};
/**
 * `location.measured`: the first place that was measured after `since`. An older one counts while the watch is there, because browsers are silent about a
 * device that lies still. Who has it already gives its time.
 */
export function* locateDevice(isExact, since) {
  const last = locating._last;
  if (last && last.$at !== since && (locating._exact || !isExact)) return last;
  return yield wait(done => {
    const end = () => {
      locating._all.delete(one);
      // Who follows the device waits again right away.
      setTimeout(lookForDevice);
      if (!locating._all.size) document.removeEventListener('visibilitychange', lookForDevice);
    }, one = { _exact: isExact, _since: since, _found: found => { end(), done(found) } };
    locating._all.add(one), document.addEventListener('visibilitychange', lookForDevice), lookForDevice();
    return end;
  });
}
