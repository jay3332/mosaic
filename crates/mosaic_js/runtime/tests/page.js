// Programs in a page, for tests.
import * as m from 'mosaic';

/** Runs `make(root)` as a program in an empty page and gives its element. */
export const program = make => {
  const { top } = m;
  // Not one that has stopped: it may be in the middle of something.
  if (!m.now._busy) top._in.slice().reverse().forEach(m.kill), m.endRemoved();
  top._in = [], top._path = 0, top._dirty = 0, top._scope = {}, top._made = {}, top._services = 0;
  m.now._busy = 0, m.now._inner = m.now._at = undefined, m.now._late = [], m.now._later.length = 0, m.now._mounts = m.now._mounts && [], m.ready.length = 0;
  Object.assign(m.now, { _starts: 0, _focus: undefined, _off: [], _ended: [], _force: undefined });
  m.stopped._by = undefined;
  if (m.now._first) m.now._first.length = 0;
  m.playNow();
  document.querySelector('#stage')?.remove();
  const stage = document.body.appendChild(document.createElement('div'));
  stage.id = 'stage';
  let o;
  m.turn(() => {
    m.freshNodes().add(stage);
    o = m.top._root = make(m.top);
    m.placeNodes(o, stage, null);
  });
  // What follows happens to a page that has been seen.
  m.playNow();
  return Object.assign(stage, { root: o });
};
const { clock, timers } = m, real = { ...clock };
/** A clock that only moves when it is told to: what `TestClock` does. */
export const testClock = () => {
  let time = 0, due;
  timers._list.length = 0, timers._id = undefined;
  Object.assign(clock, { _now: () => time, _date: () => time, _set: (f, ms) => { due = [time + ms, f]; return 1 }, _clear: () => { due = undefined } });
  return {
    advance(ms) {
      const end = time + ms;
      let turns = 0;
      while (due && due[0] <= end) {
        const [at, f] = due;
        turns = at > time ? 0 : turns + 1;
        if (turns > 100) m.stop('turn.endless', 'timers without time in between');
        due = undefined, time = at, f();
      }
      time = end;
    },
    waits: () => !!due,
  };
};
export const realClock = () => { Object.assign(clock, real), timers._list.length = 0, timers._id = undefined };
/** Listens to everything, once. */
export const listen = () => {
  if (listen.done) return;
  listen.done = true;
  const { on } = m;
  Object.entries({
    click: m.onClick, dblclick: m.onDoubleClick, contextmenu: m.onContextMenu, pointerdown: m.onPointerDown, pointermove: m.onPointerMove, pointerup: m.onPointerUp,
    pointercancel: m.onPointerCancel, mousedown: m.onMouseDown, pointerover: m.onPointerOver, pointerout: m.onPointerOut, keydown: m.onKeyDown,
    focusin: m.onFocusIn, focusout: m.onFocusOut, input: m.onInput, compositionend: m.onComposed, paste: m.onPaste,
  }).forEach(([type, f]) => on(type, f));
  document.addEventListener('click', m.onClickOutside, true);
  document.addEventListener('pointerdown', m.onPointed, true);
  on('keydown', m.onScrollKey), on('mousedown', m.onPressed), on('keydown', m.onCommandKey), on('mousedown', m.onCommandPress);
  on('keyup', m.onKeyUp), on('focusin', m.onKeysMoved), on('focusout', m.onKeysMoved), on('focusin', m.onGroupFocus), on('keydown', m.onGroupKey);
  addEventListener('resize', m.placeLayers), addEventListener('blur', m.onWindowLeft);
};
/** A program that is one component with this HTML. `use(o, find)` sets the rest up. */
export const page = (html, use) => program(up => {
  const o = m.child(up);
  o._n = m.template(html)();
  use?.(o, s => o._n.matches(s) ? o._n : o._n.querySelector(s));
  return o;
});
export const pause = ms => new Promise(done => setTimeout(done, ms));
export const frames = async (n = 2) => { while (n--) await new Promise(requestAnimationFrame) };
/** Waits until something is so, for at most three seconds. */
export const until = async f => {
  for (let i = 0; i < 150 && !f(); i++) await pause(20);
  if (!f()) throw Error('still not so: ' + f);
};
/** A recording of a tone that goes on for so many milliseconds, mono, with 8000 samples in a second. */
export const wave = (ms, loud = .5) => {
  const n = ms * 8, data = new DataView(new ArrayBuffer(44 + n * 2)), text = (at, s) => [...s].forEach((c, i) => data.setUint8(at + i, c.charCodeAt()));
  text(0, 'RIFF'), data.setUint32(4, 36 + n * 2, true), text(8, 'WAVEfmt '), data.setUint32(16, 16, true), data.setUint16(20, 1, true), data.setUint16(22, 1, true);
  data.setUint32(24, 8000, true), data.setUint32(28, 16000, true), data.setUint16(32, 2, true), data.setUint16(34, 16, true), text(36, 'data'), data.setUint32(40, n * 2, true);
  for (let i = 0; i < n; i++) data.setInt16(44 + i * 2, loud * 32767, true);
  return URL.createObjectURL(new Blob([data], { type: 'audio/wav' }));
};
