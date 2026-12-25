class Clock {
  constructor(settings) { this.at = new Date(settings && settings.at != null ? settings.at : 0); this.preset = (settings && settings.locale) || 'en'; }
  isValid() { return !Number.isNaN(+this.at); }
  year(value) { if (value === undefined) return this.at.getUTCFullYear(); const at = new Date(this.at); at.setUTCFullYear(value); return new Clock({ at }); }
  years() { return this.year(); }
  add(amount, unit) { const at = new Date(this.at); at.setUTCDate(at.getUTCDate() + amount * (unit && unit[0] === 'y' ? 365 : 1)); return new Clock({ at }); }
  startOf() { return this; }
  format() { return this.at.toISOString(); }
  toDate() { return this.at; }
  toJSON() { return this.format(); }
  valueOf() { return +this.at; }
  isBefore(date) { return this.at < clock(date).at; }
  locale(preset) { if (preset === undefined) return this.preset; const it = new Clock({ at: this.at }); it.preset = typeof preset === 'string' ? preset : preset.name; return it; }
}
function clock(date) { return new Clock({ at: date instanceof Clock ? date.at : new Date(date == null ? 0 : date) }); }
clock.Clock = Clock;
clock.isClock = it => it instanceof Clock;
clock.unix = seconds => clock(seconds * 1000);
clock.extend = (plugin, option) => { plugin(option, Clock, clock); return clock; };
clock.VERSION = '0.11.3';
clock.duration = { humanize: (milliseconds, withSuffix) => `${withSuffix ? 'in ' : ''}${milliseconds / 1000} seconds` };
clock.sleep = milliseconds => new Promise(done => setTimeout(done, milliseconds));
clock.sleep.least = 4;
clock.Phase = { 0: 'Night', 1: 'Day', Night: 0, Day: 1 };
clock.phaseOf = date => date.at.getUTCHours() > 6 ? 1 : 0;
module.exports = clock;
