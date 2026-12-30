// `pad_port` of std/core/gamepad.mos over the gamepads of a browser. No machine of the tests has one, so `navigator.getGamepads` is made up.
import * as m from 'mosaic';
import { same, test } from './check.js';
import { listen, program, until } from './page.js';

const { child, start, turn } = m, real = navigator.getGamepads;
/** One as browsers have it. `down` are the numbers of the buttons that are pressed. */
const pad = (index, id, down = [], axes = [0, 0, 0, 0], more) => ({
  index, id, axes, connected: true, buttons: Array.from({ length: 17 }, (_, i) => ({ pressed: down.includes(i), value: +down.includes(i) })), ...more,
});
const here = (...list) => { navigator.getGamepads = () => list };
/** Runs steps until their end. */
const run = steps => {
  let o;
  program(up => { o = child(up), o._n = document.createElement('div'); return o });
  const said = { done: false };
  turn(() => start(o, function* () { said.value = yield* steps(), said.done = true }()));
  said.drop = () => turn(m.kill, o);
  return said;
};
const clean = () => { navigator.getGamepads = real, m.pads._known.clear(), m.pads._news.length = 0, m.pads._isOff = false };
const told = news => [news.$what, news.$pad, news.$code].join(' ');
/** What there is to hear until nothing is new. */
const all = () => (m.lookAtPads(), m.pads._news.splice(0).map(told));

test('gamepads keep their numbers, and tell what is different', () => {
  try {
    here(null, pad(1, 'Xbox 360 Controller (XInput STANDARD GAMEPAD)', [0]), pad(3, 'DualSense Wireless Controller (STANDARD GAMEPAD Vendor: 054c Product: 0ce6)'));
    same(all(), ['0 1 0', '2 1 0', '0 2 1']);
    same(all(), []);
    here(null, null, null, pad(3, 'DualSense Wireless Controller (STANDARD GAMEPAD Vendor: 054c Product: 0ce6)', [16, 1]));
    same(all(), ['1 1 0', '2 2 1', '2 2 16']);
    here(pad(0, '57e-2009-Pro Controller'));
    same(all(), ['1 2 0', '0 1 2']);
    navigator.getGamepads = () => { throw new DOMException('not here', 'SecurityError') };
    same(all(), ['4 0 0']);
    same(all(), []);
  } finally { clean() }
});

test('names without the numbers of browsers', () => {
  same(m.padName('Xbox 360 Controller (XInput STANDARD GAMEPAD)'), 'Xbox 360 Controller');
  same(m.padName('DualSense Wireless Controller (STANDARD GAMEPAD Vendor: 054c Product: 0ce6)'), 'DualSense Wireless Controller');
  same(m.padName('57e-2009-Pro Controller'), 'Pro Controller');
  same(m.padName('DualSense Wireless Controller Extended Gamepad'), 'DualSense Wireless Controller');
  same([m.padName('xinput'), m.padName('')], ['Xbox Controller', 'Gamepad']);
  same(['45e-2ea-Xbox', '54c-ce6-Wireless Controller', 'Joy-Con (L)', 'USB Gamepad (Vendor: 0079 Product: 0006)'].map(m.padKind), [0, 1, 2, 3]);
});

test('a stick points once, and comes back a little later', () => {
  try {
    const at = (x, y) => (here(pad(0, 'a', [], [x, y, 0, 0])), all());
    same(at(0, 0), ['0 1 3']);
    same(at(.45, 0), []);
    same(at(.6, .2), ['2 1 20']);
    same(at(.45, 0), []);
    same(at(.1, -.9), ['3 1 20', '2 1 17']);
    same(at(0, 0), ['3 1 17']);
  } finally { clean() }
});

test('triggers count from the half on, and axes come as they are', () => {
  try {
    const one = pad(0, 'a', [4], [.25, -1, 0, .5]);
    one.buttons[6] = { pressed: true, value: .4 }, one.buttons[7] = { pressed: true, value: .5 };
    here(one), all();
    same(m.padAxes(1), { $left_x: .25, $left_y: -1, $right_x: 0, $right_y: .5, $left_trigger: .4, $right_trigger: .5, $held: 1 << 4 | 1 << 7 });
    same(m.padAxes(2).$held, 0);
  } finally { clean() }
});

test('it looks only while somebody waits and one is connected', async () => {
  let looks = 0, list = [];
  try {
    navigator.getGamepads = () => (looks++, list);
    const frames = () => new Promise(done => requestAnimationFrame(() => requestAnimationFrame(() => requestAnimationFrame(done))));
    const said = run(function* () { return [told(yield* m.nextPad()), told(yield* m.nextPad())] });
    await frames();
    const before = looks;
    await frames();
    same(looks, before);
    list = [pad(0, 'a')];
    dispatchEvent(new Event('gamepadconnected'));
    await frames();
    same([said.done, looks > before + 1], [false, true]);
    list = [pad(0, 'a', [9])];
    await until(() => said.done);
    same(said.value, ['0 1 3', '2 1 9']);
    const after = looks;
    await frames();
    same(looks, after);
    const two = run(function* () { yield* m.nextPad() });
    await frames();
    two.drop();
    const last = looks;
    await frames();
    dispatchEvent(new Event('gamepadconnected'));
    same(looks, last);
  } finally { clean() }
});

test('it shakes for five seconds at most', () => {
  const asked = [];
  try {
    here(pad(0, 'a', [], [0, 0], { vibrationActuator: { playEffect: (...all) => (asked.push(all), Promise.reject(Error('no'))) } }), pad(1, 'b'));
    m.lookAtPads();
    same(m.pads._news.splice(0).map(news => news.$can_rumble), [true, false]);
    m.shakePad(1, 1, .25, 9000), m.shakePad(2, 1, 1, 10), m.shakePad(3, 1, 1, 10);
    same(asked, [['dual-rumble', { duration: 5000, strongMagnitude: 1, weakMagnitude: .25 }]]);
  } finally { clean() }
});

test('arrows go by place, and the others press', () => {
  listen();
  const heard = [], stage = program(up => {
    const o = child(up), box = o._n = document.createElement('div');
    box.style.cssText = 'position:relative;width:300px;height:200px';
    for (const [text, x, y] of [['a', 0, 0], ['b', 100, 0], ['c', 100, 100]]) {
      const el = box.appendChild(document.createElement('button'));
      el.textContent = text, el.style.cssText = `position:absolute;left:${x}px;top:${y}px;width:50px;height:20px`;
      el.addEventListener('click', () => heard.push(text));
    }
    return o;
  });
  const press = (key, repeated = false) => [m.pressForPad(key, repeated, [stage]), document.activeElement.textContent].join(' ');
  document.activeElement.blur();
  same(m.pressForPad(4, false, [stage]), false);
  same([press(1), press(3), press(1), press(0), press(0)], ['true a', 'true b', 'true c', 'true b', 'false b']);
  same([press(4), press(4, true), press(5)], ['true b', 'true b', 'false b']);
  // Tab goes in the order of the page, and Shift+Tab back.
  same([press(6), press(6), press(7), press(7)], ['true c', 'true a', 'true c', 'true b']);
  // It selects the text of a field, as that of a keyboard does.
  const field = stage.querySelector('button').parentNode.appendChild(document.createElement('input'));
  field.value = 'abc', field.setSelectionRange(1, 1), document.activeElement.blur(), press(7);
  same([document.activeElement === field, field.selectionStart, field.selectionEnd], [true, 0, 3]), field.remove();
  same(heard, ['b']);
});
