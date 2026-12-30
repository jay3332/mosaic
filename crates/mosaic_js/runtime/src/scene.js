// Scenes and the things in them. Each is an element. What it looks like is up to a WebAssembly module, crates/mosaic_stage, which is loaded when the first scene
// comes into sight. This file tells it what is in what and all values, as lists of numbers, asks it for pictures, and puts pins and boxes where it says.
// With WebGL there is one canvas for all scenes, which isn't in the page, and each scene has a picture of its own from it.
import { colorsOf } from './canvas.js';
import { askMouse, canScroll, chain, isDisabled, isMirrored, noteMouse, placeOf, pointer, press } from './event.js';
import { FOCUSABLE, quietly } from './focus.js';
import { inside } from './outside.js';
import { sizeOf } from './scroll.js';
import { wait } from './task.js';
import { turn } from './tree.js';

/** The files that belong together: the build puts a number for what is in them here. */
export const EDITION = 'stage-xxxxxx';
/** Kinds of views, and properties, by their numbers in `mosaic_abi`. */
export const SCENE = 15;
export const PIN = 20;
export const BACKDROP = 21;
export const FIGURE = 22;
export const ORIGIN = 136;
export const PICTURE = 145;
export const IN_FRONT = 147;
/** The largest pictures, as everywhere: of a scene in pixels, and along one side of what lies on a thing. */
export const MOST_PIXELS = 16e6;
export const LONGEST = 4096;

/**
 * `_all`: the scenes in the page, `_named`: elements by the numbers that the module knows them by, `_last`: the last of these. `_said`: what it hears next, and
 * `_stale`: elements with new values. `_moved`: something is somewhere else in the page. `_module`: what it exports, once it is there, `_loads` the promise for it,
 * and `_canvas` what it paints on. `_files`: pictures and models by their addresses. `_over`: what the pointer is on, `_down` what each has pressed, and `_pressed` what was pressed last. `_sight`,
 * `_sizes` and `_changes` watch the page. `_test`: what a
 * test says of the time. It sees no pictures, and nothing is painted for it.
 */
export const scenes = {
  _all: new Set, _named: new Map, _last: 0, _said: [], _stale: new Set, _moved: true, _module: undefined, _loads: undefined, _canvas: undefined, _files: new Map,
  _frame: 0, _timer: 0, _over: undefined, _down: new Map, _pressed: undefined, _sight: undefined, _sizes: undefined, _changes: undefined, _less: undefined, _setting: '',
  _test: undefined,
};

// What the page says.

/** An element is a scene or a thing of this kind. */
export const thing = (n, kind) => {
  n._kind = kind, n._told = {};
  if (kind !== SCENE) return;
  scenes._all.add(n);
  askScenes();
};
/** Looks from now on at where a scene is, how large it is, and what is in it. */
export const watchScene = n => {
  n._isWatched = true;
  scenes._sight.observe(n);
  scenes._sizes.forEach(observe => observe(n));
  scenes._changes.observe(n, { subtree: true, childList: true, attributeFilter: STATES });
  // A finger that takes a thing doesn't scroll the page, and any other does.
  n.addEventListener('touchmove', e => { if (e.cancelable && [...press._of.values()].some(p => p._drag && n.contains(p._drag._el))) e.preventDefault() }, { passive: false });   //?DRAG
};
/** Things that have a box in the page, around their picture. Until there is one, it is as large as the scene. */
export const BOX = '.thing:is([role],[tabindex],[aria-label])';
/** What tells that a thing is disabled, selected and the like, or that a press was claimed. */
export const STATES = ['aria-disabled', 'aria-selected', 'aria-checked', 'aria-pressed', 'aria-current', 'inert', 'data-held', 'role', 'tabindex', 'aria-label'];
/** A property has this value: a list of numbers, `null` for none, or `undefined` if nothing is said there. The highest `level` that says something counts. */
export const say = (n, prop, value, level = 0) => {
  (n._told[prop] ||= [])[level] = value;
  (n._new ||= new Set).add(prop);
  scenes._stale.add(n);
  askScenes();
};
/** `f` says values that depend on whether something is hovered, pressed and the like. */
export const asksAgain = (n, f) => { (n._watches ||= []).push(f) };
/** Red, green, blue and opacity of a color, from 0 to 1. */
export const shadesOf = color => [24, 16, 8, 0].map(by => (color >>> by & 255) / 255);
/** The value that counts. */
export const toldOf = (n, prop) => n._told[prop]?.findLast(value => value !== undefined);

export const beginScenes = () => {
  scenes._sight = new IntersectionObserver(all => {
    all.forEach(({ target: n, isIntersecting: is }) => {
      n._sees = is;
      // One that was taken out of the page can come back.
      if (is) scenes._all.add(n), scenes._moved = true, loadStage();
      if (n._name) scenes._said.push(6, n._name, +is);
    });
    askScenes();
  });
  // Border and padding can change without one of the two boxes.
  scenes._sizes = ['border-box', 'content-box'].map(box => {
    const sizes = new ResizeObserver(all => {
      all.forEach(entry => measureBox(entry.target));
      // What it paints here is seen together with the new size.
      tendScenes();
    });
    return n => sizes.observe(n, { box });
  });
  scenes._changes = new MutationObserver(all => {
    all.forEach(({ type, target: n }) => {
      if (type !== 'attributes') return void (scenes._moved = true);
      askThings([n, ...n.querySelectorAll('.thing')]);          //?HITS
      const scene = n.closest('.scene');
      if (scene) scene._places = true;
    });
    markThings();                                               //?HITS
    askScenes();
  });
  scenes._less = matchMedia('(prefers-reduced-motion:reduce)');
  scenes._less.addEventListener('change', askScenes);
  addEventListener('resize', askScenes);
  document.fonts?.ready.then(askScenes);
  // Before everybody else, so that all hear of the thing and not of the scene.
  ['pointerdown', 'pointermove', 'pointerup', 'pointercancel', 'pointerover', 'pointerout', 'mousedown', 'click', 'dblclick', 'contextmenu'].forEach(type => addEventListener(type, findThing, true));   //?HITS
  ['focusin', 'focusout'].forEach(type => addEventListener(type, e => {
    askThings(chain(e.target));                                 //?HITS
    // A pin with the focus is there, also behind something.
    const scene = e.target.closest?.('.scene');
    if (scene) scene._places = true, askScenes();
  }));
};
/** Notes how large a scene is, for itself and for the pins in it. */
export const measureBox = n => {
  const s = getComputedStyle(n), edges = name => ['Top', 'Right', 'Bottom', 'Left'].map(side => parseFloat(s[name + side + (name === 'border' ? 'Width' : '')]) || 0);
  n._box = sizeOf(n), n._borders = edges('border'), n._pads = edges('padding');
  const [top, , , left] = n._pads, [width, height] = roomFor(n);
  // The camera may depend on it.
  n._untold = true;
  Object.entries({ '--room-w': width, '--room-h': height, '--room-x': left, '--room-y': top }).forEach(([name, px]) => n.style.setProperty(name, px + 'px'));
};
/** The room for things in px: the box inside of border and padding. */
export const roomFor = n => {
  const [width, height] = n._box, [top, right, bottom, left] = n._borders.map((border, i) => border + n._pads[i]);
  return [Math.max(width - left - right, 0), Math.max(height - top - bottom, 0)];
};
/** Lets things look different that ask for their state. */
export const askThings = all => all.forEach(n => n._watches?.forEach(f => f()));

// The module.

/** Loads it, once. Where there is no WebGL, there is one that paints with the processor. */
export const loadStage = () => scenes._loads ||= (async () => {
  const read = async (name, imports) => {
    const file = await fetch(`${name}.wasm?${EDITION}`);
    if (!file.ok) throw Error(`${name}.wasm: ${file.status}`);
    return (await WebAssembly.instantiate(await file.arrayBuffer(), imports)).instance.exports;
  };
  let m;
  if (!scenes._test) {
    const { connect } = await import(`./scene.js?${EDITION}`), canvas = document.createElement('canvas'), painter = connect(canvas);
    if (canvas.getContext('webgl2')) {
      m = await read('scene', { mosaic_gl: painter.imports });
      painter.memory = m.memory;
      if (!m.open()) m = undefined;
      // Everything is painted again when the browser gives it back.
      canvas.addEventListener('webglcontextrestored', () => { if (m.open()) scenes._all.forEach(n => n._shown = undefined), askScenes() });
      scenes._canvas = canvas;
    }
  }
  if (!m) m = await read('soft', {}), m.open(), scenes._canvas = undefined;
  scenes._module = m;
  askScenes();
})().catch(error => console.error(`scene.missing: scenes can't be shown: ${error.message}`));
/** Numbers of an answer. The memory may be another one after each call. */
export const answers = count => {
  const m = scenes._module;
  return [...new Float32Array(m.memory.buffer, m.answer(), count)];
};
/** Puts words into the module. */
export const giveWords = words => {
  const m = scenes._module, at = m.room(words.length);
  new Uint32Array(m.memory.buffer, at, words.length).set(words);
};
/** Bytes as words, with nothing after the last ones. */
export const wordsOf = bytes => {
  const all = new Uint8Array(Math.ceil(bytes.length / 4) * 4);
  all.set(bytes);
  return new Uint32Array(all.buffer);
};
/** `about_model`: what is in a file, as JSON. */
export function* aboutModel(bytes) {
  if (!scenes._module) yield wait(done => { loadStage().then(done) });
  const m = scenes._module, own = Uint8Array.from(bytes);
  if (!m) return '{"problem":"the page can\'t load what reads models"}';
  giveWords(wordsOf(own));
  const length = m.about(own.length);
  return new TextDecoder().decode(new Uint8Array(m.memory.buffer, m.text(), length));
}

// Pictures and models.

/** Has what lies on a thing, or the file of a model. The one from before stays until the new one is there. */
export const cover = (n, address) => {
  n._wants = address;
  if (!address) return void scenes._said.push(4, n._name, 0);
  const isModel = n._kind === FIGURE, key = isModel ? 'model ' + address : address;
  let file = scenes._files.get(key);
  if (!file) {
    scenes._files.set(key, file = { _name: ++scenes._last, _words: undefined, _size: [0, 0], _length: 0, _waits: new Set });
    if (scenes._test && isModel) return Object.assign(file, modelNow(address)), cover(n, address);   //?TESTED
    (isModel ? readModel : readCover)(address).then(found => {
      Object.assign(file, found);
      file._waits.forEach(n => { if (n._wants === address) (n._new ||= new Set).add(PICTURE), scenes._stale.add(n) });
      askScenes();
    }, error => console.warn(`${isModel ? 'model' : 'image'}.missing: ${String(address).slice(0, 200)}: ${error.message}`))
    .then(() => { inside._open-- })                             //?TESTED
    ;
    inside._open++;                                             //?TESTED
  }
  if (!file._words) return void file._waits.add(n);
  giveWords(file._words);
  scenes._module.load(file._name, ...file._size, file._length);
  scenes._said.push(4, n._name, file._name);
};
/** The same at once, because a test looks at a scene when it is complete. */
export const modelNow = address => {
  const r = new XMLHttpRequest;
  r.open('GET', address, false), r.overrideMimeType('text/plain;charset=x-user-defined'), r.send();
  const bytes = Uint8Array.from(r.responseText, c => c.charCodeAt(0));
  return { _words: r.status === 200 ? wordsOf(bytes) : undefined, _length: bytes.length };
};
export const readModel = async address => {
  const file = await fetch(address);
  if (!file.ok) throw Error(file.status);
  const bytes = new Uint8Array(await file.arrayBuffer());
  return { _words: wordsOf(bytes), _length: bytes.length };
};
export const readCover = async address => {
  let bytes, width, height;
  if (address._data) ({ _width: width, _height: height } = address), bytes = new Uint8Array(colorsOf(address));
  else {
    const image = new Image;
    image.crossOrigin = 'anonymous';
    image.src = address;
    await image.decode();
    ({ naturalWidth: width, naturalHeight: height } = image);
    while (Math.max(width, height) > LONGEST) width = Math.ceil(width / 2), height = Math.ceil(height / 2);
    const canvas = document.createElement('canvas'), c = Object.assign(canvas, { width, height }).getContext('2d', { willReadFrequently: true });
    c.drawImage(image, 0, 0, width, height);
    bytes = c.getImageData(0, 0, width, height).data;
  }
  // The colors are multiplied with the opacity, as everywhere in the module.
  for (let i = 3; i < bytes.length; i += 4) if (bytes[i] < 255) for (let j = i - 3; j < i; j++) bytes[j] = Math.round(bytes[j] * bytes[i] / 255);
  return { _words: wordsOf(bytes), _size: [width, height], _length: bytes.length };
};

// Frames.

/** Something has changed, so the next frame looks at everything. */
export const askScenes = () => { scenes._frame ||= scenes._test ? 1 : requestAnimationFrame(tendScenes) };
/** Tells the module what is new, and shows what it paints. True if the program heard of something. */
export const tendScenes = () => {
  const m = scenes._module, said = scenes._said;
  cancelAnimationFrame(scenes._frame), clearTimeout(scenes._timer);
  scenes._frame = 0;
  if (!scenes._sight) beginScenes();
  scenes._all.forEach(n => n._isWatched || watchScene(n));
  if (!m) return;
  const { _test: test } = scenes, now = test ? test._now() : performance.now();
  let next, isTold = false;
  // Nobody has said it yet.
  if (test) scenes._moved = true, scenes._all.forEach(n => { if (n.isConnected) measureBox(n) });
  // What a camera sees of everything can change where it is.
  for (let round = 0; round < 4; round++) {
    const setting = `${+!!test?._isStill()}${+!!scenes._less?.matches}`;
    if (setting !== scenes._setting) scenes._setting = setting, said.push(7, 0, +setting[0], +setting[1]);
    // What leaves does so as it looks now.
    sayValues();
    sayTree();
    sayValues();
    const at = m.room(said.length);
    new Float32Array(m.memory.buffer, at, said.length).set(said);
    said.length = 0;
    next = m.frame(now, +(round > 0));
    if (![...scenes._all].filter(measureScene).length) break;
    isTold = true;
  }
  let isNew;
  scenes._all.forEach(n => {
    if (paintScene(n)) n._places = isNew = true;
    if (n._places) n._places = false, placeInScene(n);
  });
  // Something else can be under a mouse that stays.
  if (isNew) askMouse();                                        //?HITS
  const wait = next - now;
  if (test || wait === Infinity) return isTold;
  if (wait < 20) askScenes();
  else scenes._timer = setTimeout(askScenes, Math.min(wait - 10, 1e9));
};
/** Says what is in what, if that has changed. */
export const sayTree = () => {
  if (!scenes._moved) return;
  scenes._moved = false;
  const { _named: named, _said: said } = scenes, here = new Set, lists = [];
  const visit = n => {
    here.add(n);
    if (!n._name) {
      n._name = ++scenes._last, n._inside = '';
      named.set(n._name, n);
      said.push(0, n._name, n._kind);
      n._new = new Set(Object.keys(n._told).map(Number));
      scenes._stale.add(n);
      if (n._sees || scenes._test) said.push(6, n._name, 1);
    }
    const inside = n._kind === PIN || n._kind === BACKDROP ? [] : [...n.children].filter(n => n._kind);
    inside.forEach(inner => { inner._around = n, visit(inner) });
    lists.push([n, inside]);
  };
  scenes._all.forEach(n => {
    if (n.isConnected) visit(n), n._things = undefined;
    else scenes._all.delete(n);
  });
  named.forEach((n, name) => {
    if (here.has(n)) return;
    // What is around it takes it along.
    if (n._kind === SCENE || here.has(n._around)) said.push(1, name);
    named.delete(name);
    n._name = n._sent = n._shown = undefined;
  });
  lists.forEach(([n, inside]) => {
    const names = inside.map(n => n._name), text = names.join();
    if (text !== n._inside) n._inside = text, said.push(2, n._name, names.length, ...names);
  });
};
export const sayValues = () => {
  const { _stale: stale, _said: said } = scenes;
  stale.forEach(n => {
    if (!n._name) return;
    n._new.forEach(prop => {
      const value = toldOf(n, prop), sent = (n._sent ||= [])[prop];
      if (prop === PICTURE) return cover(n, value);
      if (value === undefined && sent === undefined) return;
      if (value && sent && value.length === sent.length && value.every((v, i) => Object.is(v, sent[i]))) return;
      n._sent[prop] = value;
      said.push(3, n._name, prop, +!!value);
      if (value) said.push(value.length), value.forEach(v => said.push(v));
    });
    n._new.clear();
    const scene = n.closest('.scene');
    // Pins may belong somewhere else.
    if (scene) scene._places = true;
  });
  stale.clear();
};
/** Whether somebody drags in it. */
export const isTaken = n => [...press._of.values()].some(p => p._nodes.includes(n));
/** Tells the program of the room and of everything in it, if that is news. */
export const measureScene = n => {
  const m = scenes._module;
  if (!n._name || !n._box) return;
  const held = isTaken(n);
  if (held !== !!n._held) n._held = held, scenes._said.push(5, n._name, +held);
  if (m.changed(n._name)) n._stirred = n._untold = true;
  if (!n._measure || !n._untold) return;
  const size = roomFor(n), old = n._seen;
  // A camera that sees everything would go away from what is dragged out of the picture.
  if (held && old && `${old.$size.$width} ${old.$size.$height}` === `${size[0]} ${size[1]}`) return;
  n._untold = false;
  if (!m.around(n._name)) return;
  const [x, y, z, radius, height] = answers(5);
  let scrolls = false;
  for (let at = n.parentNode; at?.nodeType === 1; at = at.parentNode) scrolls ||= canScroll(at, 0, 1) || canScroll(at, 0, -1);
  // `pulls` of the camera's `Pinch`, said to the browser before a finger moves: it takes one for itself sooner than the gesture does.
  if (n.querySelector(':scope>.back')) n.style.touchAction = scrolls ? 'pan-y' : 'none';   //?HITS
  const seen = { $size: { $width: size[0], $height: size[1] }, $middle: { $x: x, $y: y, $z: z }, $radius: radius, $height: height, $in_scroll: scrolls };
  if (JSON.stringify(seen) === JSON.stringify(old)) return;
  n._seen = seen;
  turn(n._measure, seen);
  return true;
};
/** The size of the picture in pixels, which covers the box inside of the border, the part of it that the camera looks at, and how many pixels a px has. */
export const shotOf = n => {
  const scale = devicePixelRatio, [w, h] = n._box, borders = n._borders.map(v => Math.round(v * scale));
  const width = Math.max(Math.round(w * scale) - borders[1] - borders[3], 0), height = Math.max(Math.round(h * scale) - borders[0] - borders[2], 0);
  const share = Math.min(Math.sqrt(MOST_PIXELS / Math.max(width * height, 1)), 1), pixels = v => Math.max(Math.round(v * share), 0);
  const [top, right, bottom, left] = n._pads.map((pad, i) => pixels(Math.round((n._borders[i] + pad) * scale) - borders[i])), all = [pixels(width), pixels(height)];
  const x = Math.min(left, all[0]), y = Math.min(top, all[1]);
  return [...all, x, y, Math.max(all[0] - x - right, 0), Math.max(all[1] - y - bottom, 0), scale * share];
};
/** Whether there is a new picture. */
export const paintScene = n => {
  const m = scenes._module;
  if (!n._name || !n._box || !n._sees && !scenes._test) return;
  const shot = shotOf(n), text = shot.join(), [width, height] = shot;
  if (n._shown === text && !n._stirred) return;
  if (!width || !height) return;
  n._shown = text, n._shot = shot, n._stirred = false;
  if (scenes._test) return m.look(n._name, ...shot), true;
  // The context is gone, and then all are painted again.
  if (!m.paint(n._name, ...shot)) return;
  const canvas = n.querySelector(':scope>canvas'), c = canvas.getContext('2d'), [left, top] = answers(2);
  if (canvas.width !== width || canvas.height !== height) canvas.width = width, canvas.height = height;
  else c.clearRect(0, 0, width, height);
  if (left < 0) return true;
  if (scenes._canvas) c.drawImage(scenes._canvas, left, top, width, height, 0, 0, width, height);
  else c.putImageData(new ImageData(new Uint8ClampedArray(m.memory.buffer, m.pixels(), width * height * 4), width, height), 0, 0);
  return true;
};
/** The point of a pin that lies at its place, by the number of the std's `Align`: how much of its width and height is before it. */
export const originOf = align => [
  [0, 5, 8].includes(align) ? 0 : [2, 7, 10].includes(align) ? 1 : .5,
  [5, 6, 7].includes(align) ? 0 : [8, 9, 10].includes(align) ? 1 : .5,
];
/** From px in the box of a scene, inside of its border, to pixels of its picture. */
export const scaleOf = n => {
  const [w, h] = n._box, [top, right, bottom, left] = n._borders;
  return [n._shot[0] / Math.max(w - left - right, 1e-3), n._shot[1] / Math.max(h - top - bottom, 1e-3)];
};
/** Puts pins where their places are seen, and the boxes of things around their pictures. */
export const placeInScene = n => {
  const m = scenes._module;
  if (!n._shot) return;
  const all = n._things ||= [...n.querySelectorAll('.thing,.pinned')].filter(el => el.closest('.scene') === n), [sx, sy] = scaleOf(n), pins = [], set = (el, name, value) => {
    const looks = el._looks ||= {};
    if (looks[name] !== value) el.style[name] = looks[name] = value;
  };
  for (const el of all) {
    // Where the box begins that it is in.
    const outer = el.parentNode.closest(BOX + ',.scene')._corner || [0, 0];
    if (el._kind === PIN) {
      const isThere = m.spot(el._name), [, , , , , , x, y, far, isFree, fade] = answers(11), inFront = !!toldOf(el, IN_FRONT)?.[0];
      const isShown = isThere && far >= 0 && (isFree || inFront || el.contains(document.activeElement));
      set(el, 'clipPath', isShown ? 'none' : '');
      if (isShown) {
        const [right, down] = originOf(toldOf(el, ORIGIN)?.[0]);
        pins.push([el, inFront, far]);
        // Like all flat views, it begins at a whole pixel. What is a little below a half is rounded up, as everywhere in Mosaic.
        const at = (px, part) => `round(${px + 1 / 64 / devicePixelRatio}px - ${part * 100}%,${1 / devicePixelRatio}px)`;
        set(el, 'transform', `translate(${at(x / sx - outer[0], right)},${at(y / sy - outer[1], down)})`);
        set(el, 'filter', fade < 1 ? `opacity(${fade})` : '');
      }
      continue;
    }
    if (el.matches(BOX)) {
      // One that isn't seen is where the scene is.
      let box = [0, 0, n._shot[0], n._shot[1]];
      if (m.area(el._name)) box = answers(4);
      // The ring is between whole pixels, and so are the pins in it.
      const snap = px => Math.floor(px * devicePixelRatio + 0.5 + 1 / 64) / devicePixelRatio;
      const [left, top, right, bottom] = box.map((px, i) => snap(px / (i % 2 ? sy : sx)));
      el._corner = [left, top];
      Object.entries({ left: left - outer[0], top: top - outer[1], width: right - left, height: bottom - top }).forEach(([name, px]) => set(el, name, px + 'px'));
    }
  }
  // The farthest first, and those that are in front of everything last.
  pins.sort((a, b) => a[1] - b[1] || b[2] - a[2]).forEach(([el], i) => set(el, 'zIndex', i + 1));
};

// Pointers.

/** The thing at a point of the window in a scene, and where its surface is and looks to, or nothing. */
export const thingAt = (n, x, y, but = 0) => {
  const m = scenes._module;
  if (!m || !n._name || !n._shot) return;
  const name = m.meet(n._name, ...pointOf(n, x, y), but), el = scenes._named.get(name);
  return el && { _el: el, _met: answers(6) };
};
/** A point of the window in the picture of a scene. */
export const pointOf = (n, x, y) => {
  const at = placeOf({ clientX: x, clientY: y }, n), [sx, sy] = scaleOf(n), left = isMirrored(n) ? n._box[0] - at.$x : at.$x;
  return [(left - n._borders[3]) * sx, (at.$y - n._borders[0]) * sy];
};
/** Whether it is a thing that has no box in the page. */
export const isBoxless = n => n?._kind > SCENE && n._kind !== PIN && n._kind !== BACKDROP;
/** What is at a point of an element of the page: a thing, if the element is a scene, or what lies behind all things in one. */
export const thingUnder = (target, x, y) => {
  const n = target?.closest?.('.scene'), isPicture = target === n || isBoxless(target) || target?.closest?.('.back');
  return n && isPicture && chain(target).includes(n) ? thingAt(n, x, y) : undefined;
};
/** Things have no box that a pointer could be on. Here, before all others hear of it, an event of a scene becomes one of the thing that is there. */
export const findThing = e => {
  const { type, target, pointerId: id } = e, isPointer = !type.indexOf('pointer'), isClick = type === 'click', isOwned = isPointer && press._of.get(id)?._owner;
  // A click by a key is for what has the focus.
  const found = isOwned || isClick && !e.detail ? undefined : thingUnder(target, e.clientX, e.clientY);
  let to = target;
  if (found) e._met = found._met;
  // While a pointer belongs to a thing, that is what the browser says.
  if (found && !isBoxless(target)) {
    to = found._el;
    // It is for what has both the press and its end in it.
    if (isClick) while (target.contains(scenes._pressed) && !to.contains(scenes._pressed)) to = to.parentNode;
  }
  if (type === 'pointerdown' && !e.button) scenes._down.set(id, to), scenes._pressed = to;
  if (type === 'pointerup' || type === 'pointercancel') scenes._down.delete(id);
  if (isPointer && e.pointerType !== 'touch' && !isOwned) {
    if (type !== 'pointerout') scenes._over = to;
    else if (!e.relatedTarget) scenes._over = undefined;
  }
  if (to !== target) Object.defineProperty(e, 'target', { value: to });
  if (type === 'pointerover') noteMouse(e);
  if (isPointer) markThings();
  if (to === target) return;
  if (type !== 'mousedown') return;
  // The browser would give the keyboard to what it sees there.
  e.preventDefault();
  const el = to.closest(FOCUSABLE);
  if (el && !isDisabled(el)) return el.focus({ preventScroll: true, focusVisible: false });
  document.activeElement?.blur();
  if (to.hasAttribute('tabindex')) return;
  // Tab goes on from the last that had the focus, and has to do so from here. Safari forgets the place when something loses the focus, but not when it goes with it.
  quietly(() => {
    const at = document.createElement('i');
    at.tabIndex = -1, to.prepend(at), at.focus({ preventScroll: true }), at.remove();
  });
};
/** Says on the elements of things which are hovered and pressed. */
export const markThings = () => {
  const over = chain(scenes._over), down = [...scenes._down.values()].flatMap(chain), changed = new Set;
  const mark = (name, list) => {
    const now = new Set(list.filter(n => n._kind && n._kind !== SCENE)), old = scenes[name] || [];
    [...old, ...now].forEach(n => { if (now.has(n) !== n.hasAttribute(name)) n.toggleAttribute(name), changed.add(n) });
    scenes[name] = now;
  };
  mark('data-over', over);
  // Once somebody has claimed a press, only that is pressed.
  mark('data-press', down.filter(n => n._kind && !n.querySelector('[data-held]') && !n.parentNode.closest('[data-held]')));
  if (changed.size) askThings([...changed]);
  // The browser sees only the scene there. `auto` is a thing without a cursor.
  const el = isBoxless(scenes._over) && scenes._over;
  scenes._all.forEach(n => n.style.cursor = el && n.contains(el) ? getComputedStyle(el).cursor.replace('auto', '') : '');
  scenes._all.forEach(n => { if (!!n._held !== isTaken(n)) askScenes() });
};
export const vector = ([x, y, z]) => ({ $x: x, $y: y, $z: z });
/** A place on a surface as it counts in one, for the std's `Hit`. */
export const hitIn = (n, met, at) => {
  scenes._module?.within(n._name, ...met);
  const all = scenes._module ? answers(6) : met;
  return { $at: vector(all), $scene_at: vector(met), $normal: vector(all.slice(3)), $pointer: at };
};
/** Where the surface of a thing was met by the pointer of an event. A view in a pin is where the pin is. */
export const metOf = e => {
  const pin = !e._met && e.target.closest?.('.pinned');
  return pin && scenes._module?.spot(pin._name) ? answers(6) : e._met;
};
/** The std's `Hit`, for a thing that hears of a press. Without a pointer, it is in the middle of what is seen of the thing. */
export const hitOf = (e, n) => {
  const scene = n.closest('.scene'), at = pointer(e, scene);
  // While it is pressed, it is where the press began.
  let met = metOf(press._of.get(e.pointerId)?._from || e);
  if (e.pointerType === '' || e.type === 'click' && !e.detail) {
    met = undefined;
    if (scenes._module?.press(n._name)) {
      const all = answers(8), [sx, sy] = scaleOf(scene), r = scene.getBoundingClientRect();
      met = all.slice(0, 6);
      const x = r.x + scene._borders[3] + all[6] / sx, y = r.y + scene._borders[0] + all[7] / sy;
      at.$window_position = { $x: x, $y: y }, at.$position = placeOf({ clientX: x, clientY: y }, scene);
    }
  }
  return met ? hitIn(n, met, at) : { $at: vector([0, 0, 0]), $scene_at: vector([0, 0, 0]), $normal: vector([0, 0, 1]), $pointer: at };
};
/** The std's `Drag3D`, from a `Drag`. */
export const dragIn = (drag, n) => {
  const m = scenes._module, scene = n.closest('.scene'), around = n.parentNode._name, [sx, sy] = scaleOf(scene), [width, height] = scene._box;
  if (!drag.$phase) {
    const from = [...press._of.values()].find(p => p._drag?._el === n)._from;
    n._taken = { _from: from, _began: [0, 0, 0], _taken: [0, 0, 0], _seen: undefined };
    if (m.spot(n._name)) {
      const spot = answers(9), met = metOf(from) || spot;
      if (spot[8] >= 0) n._taken._seen = [spot[6], spot[7]];
      m.within(around, ...spot.slice(0, 6)), n._taken._began = answers(3);
      m.within(around, ...met.slice(0, 6)), n._taken._taken = answers(3);
    }
  }
  const { _from: from, _began: began, _taken: taken, _seen: seen } = n._taken, mirror = isMirrored(n) ? -1 : 1, dx = drag.$offset.$x * mirror, dy = drag.$offset.$y;
  const now = { clientX: from.clientX + dx, clientY: from.clientY + dy }, at = pointer(from, scene);
  at.$window_position = { $x: now.clientX, $y: now.clientY }, at.$position = placeOf(now, scene);
  // The thing has no box, so these are about that of the scene.
  Object.assign(drag, { $start: placeOf(from, scene), $position: at.$position, $size: { $width: width, $height: height } });
  const eye = m.ray(scene._name, ...pointOf(scene, now.clientX, now.clientY), around) ? answers(6) : [0, 0, 0, 0, 0, -1];
  // What is in the thing goes with it.
  const isOver = seen && m.meet(scene._name, seen[0] + dx * sx, seen[1] + dy * sy, n._name);
  return { $pointer: drag, $over: isOver ? hitIn(n.parentNode, answers(6), at) : undefined, $began: vector(began), $taken: vector(taken), $eye: vector(eye), $way: vector(eye.slice(3)) };
};
