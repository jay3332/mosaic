// The page around a program that paints into a canvas. The other side is crates/mosaic_rt/src/front/web.rs.
//
//   import { start } from "./mosaic.js";
//   await start(document.querySelector("canvas"), fetch("app.wasm"));

const decoder = new TextDecoder(), encoder = new TextEncoder();
const KINDS = { mouse: 0, touch: 1, pen: 2 };
// What an American keyboard has where the name of the key doesn't say it.
const SIGNS = {
  Minus: "-", Equal: "=", BracketLeft: "[", BracketRight: "]", Backslash: "\\", Semicolon: ";", Quote: "'", Backquote: "`",
  Comma: ",", Period: ".", Slash: "/", IntlBackslash: "<",
};
const ACTIONS = { pointerdown: 0, pointermove: 1, pointerup: 2, pointercancel: 3, pointerleave: 4 };
/** Why there is no answer: 0 no connection, 1 too slow, 2 something else. */
const whyNot = (isLate, error) => isLate ? 1 : error instanceof TypeError ? 0 : 2;
/** The first bytes of an answer, as many as are wanted. The rest isn't loaded. */
const firstBytes = async (answer, most) => {
  const reader = answer.body?.getReader(), parts = [];
  let count = 0;
  for (let part; count < most && (part = (await reader?.read())?.value); count += part.length) parts.push(part);
  if (count >= most) reader?.cancel();
  const all = new Uint8Array(Math.min(count, most));
  let at = 0;
  for (const part of parts) all.set(part.subarray(0, most - at), at), (at += part.length);
  return all;
};
/** A browser sends each character of a header as one byte, and refuses others: with one for each byte of UTF-8, it sends UTF-8. */
const inBytes = (text) => String.fromCharCode(...encoder.encode(text));
/** Sends something as `fetch` does it, and says how much has left. Only this class knows it. It has no way not to follow an answer that leads elsewhere. */
const sendCounting = (url, { method, headers, body, signal }, most, tell) => new Promise((resolve, reject) => {
  const request = new XMLHttpRequest();
  request.open(method, url);
  request.responseType = "arraybuffer";
  for (const [name, value] of headers) request.setRequestHeader(name, value);
  request.upload.onprogress = ({ loaded }) => tell(loaded);
  request.onprogress = ({ loaded }) => {
    tell(0);
    if (loaded < most) return;
    reject(new Error("the answer is larger than the `max_size` of the request"));
    request.abort();
  };
  request.onload = () => {
    const lines = request.getAllResponseHeaders().split("\r\n").filter(Boolean);
    resolve({
      status: request.status, url: request.responseURL, body: new Blob([request.response]).stream(),
      headers: lines.map((line) => [line.slice(0, line.indexOf(":")).toLowerCase(), line.slice(line.indexOf(":") + 1).trim()]),
    });
  };
  request.onerror = () => reject(new TypeError("Failed to fetch"));
  signal.onabort = () => { reject(signal.reason), request.abort(); };
  request.send(body);
});
const isApple = /Mac|iPhone|iPad/.test(navigator.platform);
const PNG = "image/png";
const MODES = { email: "email", url: "url", phone: "tel", number: "numeric", decimal: "decimal", search: "search", one_time_code: "numeric",
  card_number: "numeric", card_code: "numeric" };
const FILLS = {
  email: "email", url: "url", phone: "tel", password: "current-password", new_password: "new-password", one_time_code: "one-time-code", name: "name",
  username: "username", given_name: "given-name", family_name: "family-name", organization: "organization", street: "address-line1", city: "address-level2",
  region: "address-level1", postal_code: "postal-code", country: "country-name",
  card_name: "cc-name", card_number: "cc-number", card_expiry: "cc-exp", card_code: "cc-csc",
};
const CURSORS = {
  auto: "default", arrow: "default", grab: "grab", grabbing: "grabbing", resize_horizontal: "ew-resize", resize_vertical: "ns-resize",
  resize_diagonal_up: "nesw-resize", resize_diagonal_down: "nwse-resize", not_allowed: "not-allowed", hidden: "none",
};
// The fonts with emoji that systems have.
const EMOJI = '"Apple Color Emoji", "Segoe UI Emoji", "Noto Color Emoji", "Twemoji Mozilla", sans-serif';

/** Runs the program in `source`, the answer of a `fetch` or its bytes, inside of `canvas`. Gives what stops it. */
export async function start(canvas, source) {
  const context = canvas.getContext("2d", { alpha: false, desynchronized: true });
  const field = document.createElement("textarea");
  let wasm, kept = new Uint8Array();
  let asked = 0, timer = 0, hasField = false, composing = false, isOver = false;
  const cleanups = [];
  // Answers that come in parts, by their numbers.
  const answers = new Map();
  // How many bytes have left of the bodies for which somebody wants to know it, by the same numbers.
  const counts = new Map();

  // Texts and bytes from one side to the other.
  const bytes = (at, length) => new Uint8Array(wasm.memory.buffer, at, length);
  const text = (at, length) => decoder.decode(bytes(at, length));
  const words = (at, length) => text(at, length).split("\0").slice(0, -1);
  const give = (data) => {
    if (data == null) return [0, 0];
    const all = typeof data === "string" ? encoder.encode(data) : new Uint8Array(data);
    const at = wasm.mos_page_alloc(all.length);
    bytes(at, all.length).set(all);
    return [at, all.length];
  };
  const keep = (data) => (kept = encoder.encode(data)).length;
  const characters = (string, units) => [...string.slice(0, units)].length;
  const units = (string, characters) => [...string].slice(0, characters).join("").length;

  const surroundings = () => {
    const box = canvas.getBoundingClientRect();
    const has = (query) => +matchMedia(query).matches;
    return [box.width, box.height, devicePixelRatio, has("(prefers-color-scheme: dark)"), has("(prefers-reduced-motion: reduce)"), has("(hover: hover)"), has("(prefers-contrast: more)")];
  };
  // What the browser doesn't want to keep is there as long as the page.
  const waiting = new Map();
  // What the program knows of the storage.
  const known = new Map();
  const look = (key) => {
    let found = null;
    try {
      found = waiting.has(key) ? waiting.get(key) : localStorage.getItem(key);
    } catch {}
    known.set(key, found);
    return found;
  };
  // 0 when it worked, 1 when there is no room, 2 when the browser doesn't allow it.
  const store = (key, value) => {
    waiting.set(key, value);
    known.set(key, value);
    try {
      for (const [key, value] of waiting) {
        if (value === null) localStorage.removeItem(key);
        else localStorage.setItem(key, value);
        waiting.delete(key);
      }
      return 0;
    } catch (why) {
      if (why.name !== "QuotaExceededError") return 2;
      waiting.delete(key);
      look(key);
      return 1;
    }
  };
  // Messages at a time, by their names.
  const plans = new Map();
  const withdraw = (id) => {
    const plan = plans.get(id);
    clearTimeout(plan?.timer);
    plan?.shown?.close();
    plans.delete(id);
  };
  // Messages that somebody can click, by their numbers.
  const messages = new Map();
  // The number of the last wish to keep the screen on or not, and what the browser gives for it.
  let awake = 0;
  let lock = null;
  // The watch of the browser for where the device is.
  let watch = 0;
  // What stops a text that is read aloud, by its request.
  const spoken = new Map();
  const mayNotify = async () => {
    const pressed = navigator.userActivation?.isActive !== false;
    const answer = "Notification" in window && (await Notification.requestPermission());
    if (answer === "default" && !pressed) console.warn("notifications.refused: the browser didn't ask. It does right after a press");
    return answer === "granted";
  };

  // Paints emoji, which no font of the program has.
  const signs = document.createElement("canvas").getContext("2d", { willReadFrequently: true });

  const imports = {
    say: (at, length) => console.log(text(at, length)),
    language: () => keep(navigator.language || "en"),
    stored: (at, length) => {
      const found = look(text(at, length));
      return found === null ? -1 : keep(found);
    },
    read: (to) => bytes(to, kept.length).set(kept),
    store: (key, keyLength, at, length) => store(text(key, keyLength), text(at, length)),
    forget: (at, length) => store(text(at, length), null),
    wait_stored: (request, at, length) => {
      const key = text(at, length);
      const before = known.get(key);
      const tell = () => (look(key), wasm.mos_page_done(request, true));
      // What another page has written since the program looked. Not at once: the program is in the middle of something.
      if (known.has(key) && look(key) !== before) return queueMicrotask(tell);
      const heard = (event) => {
        if (event.storageArea !== localStorage || (event.key !== key && event.key !== null)) return;
        removeEventListener("storage", heard);
        tell();
      };
      addEventListener("storage", heard);
    },
    random_bits: () => crypto.getRandomValues(new Uint32Array(1))[0],
    now: () => performance.now(),
    epoch: () => Date.now(),
    offset: (at) => -new Date(at).getTimezoneOffset() * 60_000,
    offset_in: (zone, length, at) => {
      // As `zoneOffset` in service.js of mosaic_js.
      const name = text(zone, length);
      try {
        const options = { timeZone: /^[a-z]/i.test(name) ? name : "-", timeZoneName: "longOffset" };
        const [, sign, h, m, s] = /GMT(?:(.)(\d+):(\d+):?(\d*))?$/.exec(new Intl.DateTimeFormat("en", options).format(at));
        return sign ? (sign === "+" ? 1000 : -1000) * (h * 3600 + m * 60 + +s) : 0;
      } catch {
        return NaN;
      }
    },
    surroundings: (to) => new Float64Array(wasm.memory.buffer, to, 7).set(surroundings()),
    ask_frame: () => {
      asked ||= requestAnimationFrame((time) => {
        asked = 0;
        wasm.mos_page_frame(time);
      });
    },
    wake_at: (time) => {
      clearTimeout(timer);
      // Browsers count with 31 bits.
      if (time < Infinity) timer = setTimeout(() => wasm.mos_page_wake(), Math.min(Math.max(time - performance.now(), 0), 2 ** 31 - 1));
    },
    show: (at, width, height, left, top, right, bottom) => {
      if (canvas.width !== width || canvas.height !== height) Object.assign(canvas, { width, height });
      if (right > left && bottom > top) {
        const picture = new ImageData(new Uint8ClampedArray(wasm.memory.buffer, at, width * height * 4), width, height);
        context.putImageData(picture, 0, 0, left, top, right - left, bottom - top);
      }
    },
    sign_width: (at, length) => {
      signs.font = `100px ${EMOJI}`;
      return signs.measureText(text(at, length)).width / 100;
    },
    paint_sign: (at, length, size, color, to) => {
      const sign = text(at, length), font = `${size}px ${EMOJI}`;
      signs.font = font;
      const ink = signs.measureText(sign), edge = Math.ceil(size / 8) + 1;
      const left = Math.floor(-ink.actualBoundingBoxLeft) - edge, top = Math.floor(-ink.actualBoundingBoxAscent) - edge;
      const width = Math.ceil(ink.actualBoundingBoxRight) + edge - left, height = Math.ceil(ink.actualBoundingBoxDescent) + edge - top;
      if (!(Math.max(width, height) <= 1024)) return 0;
      // This forgets the font, too.
      Object.assign(signs.canvas, { width, height });
      signs.font = font;
      signs.fillStyle = `#${(color >>> 0).toString(16).padStart(8, "0")}`;
      signs.fillText(sign, -left, -top);
      const { data } = signs.getImageData(0, 0, width, height);
      // Nothing is painted at the edge. A browser that doesn't let pages read a canvas gives noise or white.
      for (let i = 3; i < width * 4; i += 4) if (data[i] > 8) return 0;
      new Int32Array(wasm.memory.buffer, to, 4).set([left, top, width, height]);
      return (kept = data).length;
    },
    set_title: (at, length) => (document.title = text(at, length)),
    set_cursor: (at, length) => {
      const name = text(at, length);
      canvas.style.cursor = CURSORS[name] ?? name;
    },
    open_url: (at, length) => open(text(at, length), "_blank", "noopener"),
    copy: async (request, at, length) => {
      let done = true;
      try {
        await navigator.clipboard.writeText(text(at, length));
      } catch (why) {
        done = false;
        console.warn(`clipboard.refused: the browser didn't take the text. It does right after a press: ${why.message}`);
      }
      if (request) wasm.mos_page_done(request, done);
    },
    paste: async (request) => {
      const found = await navigator.clipboard?.readText().catch(() => null);
      wasm.mos_page_clipboard(request, ...give(found));
    },
    // Browsers give the files of other programs only to an event, which comes after a key that the program hasn't used.
    paste_items: async (request) => {
      if (!navigator.clipboard?.read) return imports.paste(request);
      const all = await navigator.clipboard.read().catch(() => []);
      const words = all.find((item) => item.types.includes("text/plain")), shot = all.find((item) => item.types.includes(PNG));
      if (shot && !words) return wasm.mos_page_clipboard_picture(request, ...give(await (await shot.getType(PNG)).arrayBuffer()));
      wasm.mos_page_clipboard(request, ...give(words ? await (await words.getType("text/plain")).text() : null));
    },
    copy_picture: async (request, at, length) => {
      const picture = new Blob([new Uint8Array(wasm.memory.buffer, at, length)], { type: PNG });
      let done = true;
      try {
        await navigator.clipboard.write([new ClipboardItem({ [PNG]: picture })]);
      } catch (why) {
        done = false;
        console.warn(`clipboard.refused: the browser didn't take the picture. It does right after a press: ${why.message}`);
      }
      wasm.mos_page_done(request, done);
    },
    paste_picture: async (request) => {
      let found = null;
      try {
        const shot = (await navigator.clipboard.read()).find((item) => item.types.includes(PNG));
        if (shot) found = await (await shot.getType(PNG)).arrayBuffer();
      } catch {}
      wasm.mos_page_clipboard_picture(request, ...give(found));
    },
    fill_screen: async (request, on) => {
      const pressed = navigator.userActivation?.isActive !== false;
      await null; // The program is in the middle of something.
      try {
        if (!on !== !document.fullscreenElement) await (on ? document.documentElement.requestFullscreen() : document.exitFullscreen());
      } catch {
        if (!pressed) console.warn("window.refused: the browser didn't fill the screen. It does right after a press");
      }
      const isFull = !!document.fullscreenElement;
      wasm.mos_page_full(isFull);
      wasm.mos_page_done(request, isFull === !!on);
    },
    // The cases of `Tap`: ms, with pauses in between. A browser only does it once somebody has touched the page, and complains before.
    tap: (number) => {
      const taps = [10, 20, [15, 60, 25], [30, 60, 30], [30, 50, 30, 50, 30]];
      if (navigator.userActivation?.hasBeenActive !== false) navigator.vibrate?.(taps[number]);
    },
    // As `readAloud` in service.js of mosaic_js.
    speak: async (request, at, length, tag, tagLength) => {
      const [words, language] = [text(at, length), text(tag, tagLength)];
      const voices = window.speechSynthesis;
      const main = (tag) => tag.split(/[-_]/)[0].toLowerCase();
      const fits = (voice) => 2 * (voice.lang.replace("_", "-").toLowerCase() === language.toLowerCase()) + voice.default;
      const said = [];
      let isOver = false;
      let hasBegun = false;
      let seconds = 0;
      let clock;
      const stop = () => {
        isOver = true;
        clearInterval(clock);
        voices?.removeEventListener("voiceschanged", begin);
        for (const type of ends) removeEventListener(type, leave);
        if (said.length) voices.cancel();
      };
      const end = (how) => {
        if (isOver) return;
        stop();
        spoken.delete(request);
        if (how === 2) console.warn("speech.refused: the browser doesn't read aloud yet. It does once somebody has pressed something on the page");
        wasm.mos_page_spoken(request, how);
      };
      // Some browsers read on when the page is left, or when the program has stopped, which nothing may call then.
      const ends = ["pagehide", "error", "unhandledrejection"];
      const leave = (e) => {
        if (e.type === "pagehide") end(0);
        else if ((e.error ?? e.reason) instanceof WebAssembly.RuntimeError) stop();
      };
      const begin = () => {
        const all = voices.getVoices();
        // Some browsers only load them when somebody asks.
        if (said.length || (!all.length && !seconds)) return;
        const voice = all.filter((voice) => main(voice.lang) === main(language)).sort((a, b) => fits(b) - fits(a))[0];
        if (all.length && !voice) return end(3);
        const sentences = window.Intl?.Segmenter ? [...new Intl.Segmenter(undefined, { granularity: "sentence" }).segment(words)].map((part) => part.segment) : [words];
        for (const sentence of sentences) {
          const one = Object.assign(new SpeechSynthesisUtterance(sentence), { lang: voice?.lang ?? language, voice: voice ?? null });
          one.onstart = () => (hasBegun = true);
          one.onend = () => one === said.at(-1) && end(0);
          one.onerror = ({ error }) => end({ "not-allowed": 2, "language-unavailable": 3, "voice-unavailable": 3, canceled: 0, interrupted: 0 }[error] ?? 4);
          said.push(one);
        }
        for (const one of said) voices.speak(one);
      };
      spoken.set(request, stop);
      await null; // The program is in the middle of something.
      if (isOver) return;
      if (!voices) return end(1);
      if (navigator.userActivation?.hasBeenActive === false) return end(2);
      for (const type of ends) addEventListener(type, leave);
      voices.addEventListener("voiceschanged", begin);
      clock = setInterval(() => {
        seconds++;
        if (!said.length) begin();
        // Not every browser tells the end.
        else if (hasBegun ? !voices.speaking && !voices.pending : seconds > 10) end(hasBegun ? 0 : 4);
      }, 1000);
      begin();
    },
    hush: (request) => {
      spoken.get(request)?.();
      spoken.delete(request);
    },
    keep_awake: async (on) => {
      const wish = ++awake;
      lock?.release();
      lock = null;
      // It is asked again when the page is back.
      const end = (refused) => wish === awake && !document.hidden && wasm.mos_page_not_awake(refused);
      await null;
      if (!on) return;
      if (!navigator.wakeLock) return end(false);
      try {
        const got = await navigator.wakeLock.request();
        if (wish !== awake) return got.release();
        lock = got;
        got.addEventListener("release", () => end(true));
      } catch {
        end(true);
      }
    },
    ask_location: async () => {
      await null;
      if (!isSecureContext || !navigator.geolocation) return wasm.mos_page_may_locate(2);
      // The browser only asks for a place, so this wants any that it has already, or none in no time.
      navigator.geolocation.getCurrentPosition(
        () => wasm.mos_page_may_locate(0),
        (e) => wasm.mos_page_may_locate(e.code === 1 ? 1 : 0),
        { maximumAge: Infinity, timeout: 0 },
      );
    },
    locate: (how) => {
      navigator.geolocation?.clearWatch(watch);
      if (!how) return;
      const own = (watch = navigator.geolocation.watchPosition(
        ({ coords, timestamp }) => wasm.mos_page_located(0, coords.latitude, coords.longitude, coords.accuracy, timestamp),
        (e) => {
          navigator.geolocation.clearWatch(own);
          wasm.mos_page_located(e.code === 1 ? 1 : 3, 0, 0, 0, 0);
        },
        { enableHighAccuracy: how === 2, maximumAge: 10000 },
      ));
    },
    ask_to_notify: async (request) => wasm.mos_page_done(request, await mayNotify()),
    notify_user: async (request, title, titleLength, at, length) => {
      const [head, body] = [text(title, titleLength), text(at, length)];
      const may = await mayNotify();
      try {
        if (may) new Notification(head, { body });
        wasm.mos_page_done(request, may);
      } catch {
        wasm.mos_page_done(request, false); // Phones only allow it in a service worker.
      }
    },
    plan_message: async (request, at, parts, length) => {
      const [id, title, body] = words(parts, length);
      withdraw(id);
      const plan = {};
      plans.set(id, plan);
      // Chrome on phones only shows messages of a service worker, and says so when it is too late.
      const may = (await mayNotify()) && !/Android.*Chrome/.test(navigator.userAgent);
      const isThis = plans.get(id) === plan;
      const look = () => {
        const left = at - Date.now();
        // Browsers have no longer timers than 24 days, and a computer may sleep.
        if (left > 0) return (plan.timer = setTimeout(look, Math.min(left, 60000)));
        try {
          plan.shown = new Notification(title, { body, tag: id });
          plan.shown.onclick = () => (focus(), wasm.mos_page_told(request, 2));
        } catch {
          return false;
        }
        return true;
      };
      const isPlanned = isThis && may && !!look();
      if (isThis && !isPlanned) plans.delete(id);
      wasm.mos_page_done(request, isPlanned);
    },
    withdraw_message: (at, length) => withdraw(words(at, length)[0]),
    show_message: async (request, at, length) => {
      const [title, body] = words(at, length);
      messages.set(request, undefined);
      const may = await mayNotify();
      // It may have been taken back meanwhile.
      if (!messages.has(request)) return;
      const tell = (what) => messages.has(request) && (what && messages.delete(request), wasm.mos_page_told(request, what));
      try {
        if (!may) return tell(1);
        const shown = new Notification(title, { body });
        messages.set(request, shown);
        shown.onclick = () => (focus(), tell(2), shown.close());
        shown.onclose = () => tell(3);
      } catch {
        return tell(1); // Phones only allow it in a service worker.
      }
      tell(0);
    },
    take_message: (request) => {
      const shown = messages.get(request);
      messages.delete(request);
      shown?.close();
    },
    share: async (request, at, length) => {
      const [title, message, url] = words(at, length);
      let how = navigator.share ? 0 : 1;
      try {
        if (navigator.share) await navigator.share({ ...(title && { title }), ...(message && { text: message }), ...(url && { url }) });
        else await navigator.clipboard.writeText([message, url].filter(Boolean).join("\n"));
      } catch {
        how = 2;
      }
      wasm.mos_page_shared(request, how);
    },
    choose: (request, at, length, many) => {
      const input = document.createElement("input");
      Object.assign(input, { type: "file", multiple: many, accept: words(at, length).map((name) => (/^[.]|[/]/.test(name) ? name : `.${name}`)).join() });
      input.onchange = async () => {
        await giveFiles(input.files);
        wasm.mos_page_chosen(request);
      };
      input.oncancel = () => wasm.mos_page_chosen(request);
      input.click();
    },
    save: (name, nameLength, at, length) => {
      const link = document.createElement("a");
      link.href = URL.createObjectURL(new Blob([bytes(at, length).slice()]));
      link.download = text(name, nameLength);
      link.click();
      setTimeout(() => URL.revokeObjectURL(link.href), 60_000);
    },
    send: async (request, line, at, length, body, bodyLength, timeout, redirects, most) => {
      const [method, url, ...rest] = words(at, length);
      const headers = [];
      // A page can't choose its own name.
      for (let i = 0; i < rest.length; i += 2) if (rest[i].toLowerCase() !== "user-agent") headers.push([rest[i], inBytes(rest[i + 1])]);
      const data = bodyLength ? bytes(body, bodyLength).slice() : undefined;
      const stop = new AbortController();
      let isLate = false, clock = 0;
      const begin = () => {
        clearTimeout(clock);
        if (timeout < 2 ** 31) clock = setTimeout(() => { isLate = true, stop.abort(); }, timeout);
      };
      begin();
      if (line) answers.set(line, { stop });
      const tell = (count) => {
        begin();
        if (counts.has(line)) counts.set(line, Math.max(counts.get(line), count));
      };
      try {
        // A page isn't told where an answer leads that it doesn't follow.
        const how = { method, headers, body: data, signal: stop.signal, redirect: redirects ? "follow" : "manual" };
        const answer = await (redirects && counts.has(line) ? sendCounting(url, how, most, tell) : fetch(url, how));
        if (line && answers.has(line)) answers.get(line).reader = answer.body?.getReader();
        const all = line ? "" : await firstBytes(answer, most);
        const said = [answer.url, ...[...answer.headers].flat()].map((word) => `${word}\0`).join("");
        wasm.mos_page_reply(request, answer.status, ...give(said), ...give(all));
      } catch (error) {
        wasm.mos_page_no_reply(request, whyNot(isLate, error), ...give(String(error?.message ?? error)));
      } finally {
        clearTimeout(clock);
      }
    },
    next_part: async (request, line, timeout) => {
      const { stop, reader } = answers.get(line);
      let isLate = false;
      const clock = timeout < 2 ** 31 ? setTimeout(() => { isLate = true, stop.abort(); }, timeout) : 0;
      try {
        let part;
        do part = (await reader?.read())?.value; while (part?.length === 0);
        wasm.mos_page_part(request, ...give(part ?? ""));
      } catch {
        // It broke in the middle.
        wasm.mos_page_no_reply(request, +isLate, ...give(""));
      } finally {
        clearTimeout(clock);
      }
    },
    left_of: (line) => {
      if (!counts.has(line)) counts.set(line, 0);
      return counts.get(line);
    },
    close_answer: (line) => {
      counts.delete(line);
      answers.get(line)?.stop.abort();
      answers.delete(line);
    },
    fetch_picture: async (number, at, length) => {
      const answer = await fetch(text(at, length)).catch(() => null);
      wasm.mos_page_picture(number, ...give(answer?.ok ? await answer.arrayBuffer() : null));
    },
    set_field: (isThere, area, kind, kindLength, multiline, enterSubmits, at, length, from, to) => {
      hasField = isThere;
      if (!isThere) {
        if (document.activeElement === field) canvas.focus({ preventScroll: true });
        return;
      }
      const [x, y, width, height] = new Float32Array(wasm.memory.buffer, area, 4);
      const box = canvas.getBoundingClientRect();
      // The keyboard, and the list of an input method, come to where the caret is.
      Object.assign(field.style, { left: `${box.left + x}px`, top: `${box.top + y}px`, width: `${Math.max(width, 1)}px`, height: `${height}px` });
      const name = text(kind, kindLength);
      field.inputMode = MODES[name] ?? "text";
      field.autocomplete = FILLS[name] ?? "off";
      field.enterKeyHint = !multiline ? "done" : enterSubmits ? "send" : "enter";
      if (!composing) {
        const content = text(at, length);
        if (field.value !== content) field.value = content;
        const [a, b] = [units(content, from), units(content, to)];
        field.setSelectionRange(Math.min(a, b), Math.max(a, b), a > b ? "backward" : "forward");
      }
      if (document.activeElement !== field) field.focus({ preventScroll: true });
    },
    closed: () => cleanups.splice(0).forEach((clean) => clean()),
  };

  const giveFiles = async (files) => {
    for (const file of files) wasm.mos_page_file(...give(file.name), ...give(await file.arrayBuffer()));
  };

  const module = source instanceof Response || source instanceof Promise ? WebAssembly.instantiateStreaming(source, { mosaic: imports }) : WebAssembly.instantiate(source, { mosaic: imports });
  wasm = (await module).instance.exports;

  const listen = (target, names, how, options) => {
    for (const name of names.split(" ")) {
      target.addEventListener(name, how, options);
      cleanups.push(() => target.removeEventListener(name, how, options));
    }
  };
  const held = (e) => e.shiftKey | (e.ctrlKey << 1) | (e.altKey << 2) | (e.metaKey << 3);
  const place = (e) => {
    const box = canvas.getBoundingClientRect();
    return [e.clientX - box.left, e.clientY - box.top];
  };
  const isCommand = (e) => (isApple ? e.metaKey : e.ctrlKey && !e.getModifierState("AltGraph"));
  // What a key types without Shift and Alt, in Latin letters. Only some browsers know the keyboard. In others, it is a guess for signs.
  let keys;
  navigator.keyboard?.getLayoutMap?.().then((map) => (keys = map), () => {});
  const isLatin = (key) => key && /^[\0-\u024f\u1e00-\u1eff]*$/.test(key);
  const base = (e) => {
    const own = e.key.toLowerCase();
    const isKnown = !e.altKey && !e.getModifierState("AltGraph") && (!e.shiftKey || own !== e.key);
    const american = SIGNS[e.code] ?? /^(?:Key|Digit)(.)$/.exec(e.code)?.[1].toLowerCase();
    return [isKnown ? own : keys?.get(e.code), american].find(isLatin) ?? own;
  };

  Object.assign(field.style, { position: "fixed", opacity: 0, border: 0, padding: 0, resize: "none", pointerEvents: "none", overflow: "hidden" });
  field.setAttribute("aria-hidden", "true");
  document.body.append(field);
  cleanups.push(() => field.remove(), () => clearTimeout(timer), () => cancelAnimationFrame(asked));
  canvas.tabIndex = 0;
  Object.assign(canvas.style, { outline: "none", touchAction: "none" });

  listen(canvas, Object.keys(ACTIONS).join(" "), (e) => {
    if (e.button > 2) return;
    if (e.type === "pointerdown") {
      canvas.setPointerCapture(e.pointerId);
      (hasField ? field : canvas).focus({ preventScroll: true });
      e.preventDefault(); // The browser would take the focus away again.
    }
    // The mouse is number 0, whatever the browser calls it.
    const id = e.pointerType === "mouse" ? 0 : e.pointerId;
    wasm.mos_page_pointer(ACTIONS[e.type], ...place(e), KINDS[e.pointerType] ?? 0, id, Math.max(e.button, 0), e.pressure, held(e));
  });
  listen(canvas, "contextmenu", (e) => e.preventDefault());
  listen(canvas, "wheel", (e) => {
    const by = e.deltaMode === 1 ? 100 / 3 : e.deltaMode === 2 ? canvas.clientHeight : 1;
    const isPrecise = e.deltaMode === 0 && (Math.abs(e.deltaY) < 50 || e.deltaX !== 0);
    if (wasm.mos_page_wheel(...place(e), e.deltaX * by, e.deltaY * by, isPrecise, held(e))) e.preventDefault();
  }, { passive: false });
  // Keys that are down, with the names that they had then: Shift may be let go before them.
  const down = new Map();
  for (const target of [canvas, field]) {
    listen(target, "keyup", (e) => {
      // While Command is held, the browser doesn't tell which other keys are let go.
      for (const at of isApple && e.key === "Meta" ? [...down.keys()] : [e.code || e.key]) {
        const names = down.get(at);
        if (names && down.delete(at)) wasm.mos_page_key_up(...give(names[0]), ...give(names[1]));
      }
    });
    listen(target, "keydown", (e) => {
      if (e.isComposing || e.keyCode === 229 || /^(Shift|Control|Alt|AltGraph|Meta|CapsLock|NumLock|ScrollLock|Dead|Process|Fn)$/.test(e.key)) return;
      const command = isCommand(e);
      down.set(e.code || e.key, [e.key, base(e)]);
      const used = wasm.mos_page_key(...give(e.key), ...give(base(e)), held(e), e.repeat, command);
      if (used) e.preventDefault();
      else if (target === canvas && [...e.key].length === 1 && !command && !e.altKey) wasm.mos_page_text(...give(e.key));
    });
  }
  listen(field, "beforeinput", (e) => {
    if (e.isComposing) return;
    // The scene has the text; the field is only what the keyboard sees of it.
    e.preventDefault();
    const [range] = e.getTargetRanges();
    const key = { deleteContentBackward: "Backspace", deleteContentForward: "Delete", deleteWordBackward: "Backspace", insertLineBreak: "Enter", insertParagraph: "Enter" }[e.inputType];
    if (key) {
      wasm.mos_page_key(...give(key), ...give(""), key === "Backspace" && e.inputType === "deleteWordBackward" ? (isApple ? 4 : 2) : 0, false, false);
      wasm.mos_page_key_up(...give(key), ...give(""));
    }
    else if (e.data ?? e.dataTransfer) {
      if (e.inputType === "insertReplacementText" && range) wasm.mos_page_select(characters(field.value, range.startOffset), characters(field.value, range.endOffset));
      wasm.mos_page_text(...give(e.data ?? e.dataTransfer.getData("text/plain")));
    }
  });
  listen(field, "compositionstart", () => (composing = true));
  listen(field, "compositionupdate", (e) => {
    const end = [...e.data].length;
    wasm.mos_page_compose(...give(e.data), end, end);
  });
  listen(field, "compositionend", (e) => {
    composing = false;
    wasm.mos_page_compose(...give(""), 0, 0);
    if (e.data) wasm.mos_page_text(...give(e.data));
  });
  listen(window, "focus blur", (e) => wasm.mos_page_focus(e.type === "focus"));
  // While the program waits with `window.closing()`, the browser asks the person.
  listen(window, "beforeunload", (event) => {
    if (wasm.mos_page_stays()) event.preventDefault();
  });
  listen(document, "visibilitychange", () => wasm.mos_page_shown(!document.hidden));
  listen(document, "fullscreenchange", () => wasm.mos_page_full(!!document.fullscreenElement));
  listen(canvas, "dragenter dragover", (e) => {
    e.preventDefault();
    isOver = true;
    wasm.mos_page_drag(true, ...place(e));
  });
  listen(canvas, "dragleave", () => {
    if (isOver) wasm.mos_page_drag(false, 0, 0);
    isOver = false;
  });
  listen(canvas, "drop", async (e) => {
    e.preventDefault();
    isOver = false;
    const [x, y] = place(e), dropped = e.dataTransfer.getData("text/plain") || null;
    await giveFiles(e.dataTransfer.files);
    wasm.mos_page_drop(x, y, ...give(dropped));
  });

  if (!wasm.mos_page_start()) throw new Error("the program can't run here");
  const sizes = new ResizeObserver(() => wasm.mos_page_changed());
  sizes.observe(canvas);
  cleanups.push(() => sizes.disconnect());
  for (const query of ["(prefers-color-scheme: dark)", "(prefers-reduced-motion: reduce)", "(hover: hover)", "(prefers-contrast: more)", `(resolution: ${devicePixelRatio}dppx)`]) {
    listen(matchMedia(query), "change", () => wasm.mos_page_changed());
  }
  wasm.mos_page_focus(document.hasFocus());
  if (document.hidden) wasm.mos_page_shown(false);
  return () => imports.closed();
}
