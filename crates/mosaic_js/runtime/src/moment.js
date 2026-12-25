// Moments, days and times of day as texts, in the library and in JSON. `const_intrinsics/moment.rs` in `mosaic_ir` says what each function gives.
import { bad, readString } from './json.js';

export const padded = (n, width) => ('' + n).padStart(width, 0);
/** `2026-12-25T09:30:00.250Z` */
export const isoInstant = ms => new Date(Math.min(Math.max(Math.floor(ms) || 0, -864e13), 864e13)).toISOString();
/** `2026-12-25`. Fields can have any number. */
export const isoDate = (year, month, day) =>
  (year < 0 ? '-' + padded(-year, 6) : year > 9999 ? '+' + padded(year, 6) : padded(year, 4)) + '-' + padded(month, 2) + '-' + padded(day, 2);
/** `09:30:00` */
export const isoTime = (hour, minute, second) => padded(hour, 2) + ':' + padded(minute, 2) + ':' + padded(second, 2);

/** Milliseconds since 1970 at the start of a day. Some browsers read the 30th of February as a day in March. */
export const startOfDate = date => {
  const start = new Date(date + 'T00:00Z');
  return start.getUTCDate() === +date.slice(-2) ? +start : NaN;
};
/** Milliseconds since 1970. */
export const parseInstant = text => {
  const [, date, hour, minute, second = 0, decimals = '', sign, hours = 0, minutes = 0] =
    /^((?:\d{4}|[+-]\d{6})-\d\d-\d\d)[Tt ](\d\d):(\d\d)(?::(\d\d)(?:\.(\d+))?)?(?:[Zz]|([+-])(\d\d)(?::?(\d\d))?)$/.exec(text) || [];
  if (hour < 24 && minute < 60 && second < 61 && hours < 24 && minutes < 60) {
    const ms = startOfDate(date) + (hour * 60 + +minute) * 6e4 + second * 1e3 + +decimals.slice(0, 3).padEnd(3, 0) - (sign ? sign + 1 : 0) * (hours * 60 + +minutes) * 6e4;
    if (Math.abs(ms) <= 864e13) return ms;
  }
};
/** Days since 1970, for the years from -9999 to 9999. */
export const parseDay = text => {
  const day = /^(\d{4}|[+-]00\d{4})-\d\d-\d\d$/.test(text) ? startOfDate(text) / 864e5 : NaN;
  if (day === day) return day;
};
/** Seconds since midnight. */
export const parseSeconds = text => {
  const [, hour, minute, second = 0] = /^(\d\d):(\d\d)(?::(\d\d)(?:\.\d+)?)?$/.exec(text) || [];
  if (hour < 24 && minute < 60 && second < 60) return hour * 3600 + minute * 60 + +second;
};

export const readInstant = (v, path) => ({ $ms: parseInstant(readString(v, path)) ?? bad(path, 'expected a moment such as 2026-12-25T09:30:00.250Z') });
export const readDate = (v, path) => {
  const date = new Date((parseDay(readString(v, path)) ?? bad(path, 'expected a day such as 2026-12-25')) * 864e5);
  return { $year: date.getUTCFullYear(), $month: date.getUTCMonth() + 1, $day: date.getUTCDate() };
};
export const readTime = (v, path) => {
  const s = parseSeconds(readString(v, path)) ?? bad(path, 'expected a time such as 09:30:00');
  return { $hour: s / 3600 | 0, $minute: (s / 60 | 0) % 60, $second: s % 60 };
};
