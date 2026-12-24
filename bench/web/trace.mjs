// Reads times out of the traces of Chromium. Its events have a duration by the wall clock and one by the CPU clock of
// their thread. `ScriptDuration` of `Performance.getMetrics` would be simpler, but leaves out promise callbacks, where
// some tools do all of their work.

const scripts = new Set(['FunctionCall', 'EvaluateScript', 'v8.evaluateModule', 'v8.compile', 'v8.compileModule', 'TimerFire', 'FireAnimationFrame', 'FireIdleCallback', 'RunMicrotasks', 'EventDispatch']);
const layouts = new Set(['Layout', 'UpdateLayoutTree']);
const clocks = { cpu: ['tts', 'tdur'], wall: ['ts', 'dur'] };

/** Records what the browser does while `action` runs, and returns the events. */
export async function record(browser, action) {
  const session = await browser.newBrowserCDPSession(), events = [];
  session.on('Tracing.dataCollected', ({ value }) => events.push(...value));
  await session.send('Tracing.start', {
    transferMode: 'ReportEvents',
    traceConfig: { includedCategories: ['devtools.timeline', 'disabled-by-default-devtools.timeline', 'blink.user_timing', 'loading'], recordMode: 'recordAsMuchAsPossible' },
  });
  try {
    await action();
  } finally {
    const complete = new Promise(done => session.once('Tracing.tracingComplete', done));
    await session.send('Tracing.end');
    await complete;
    await session.detach();
  }
  return events;
}

/** Events of the thread that `one` is on, in the order they begin in, outer ones first. */
const thread = (events, one) => events.filter(({ pid, tid }) => pid === one.pid && tid === one.tid).sort((a, b) => a.ts - b.ts || (b.dur ?? 0) - (a.dur ?? 0));

/** Milliseconds spent on script, and on style and layout, by the events between two moments. */
function split(events, from, to) {
  const result = {};
  for (const [clock, [start, duration]] of Object.entries(clocks)) {
    let script = 0, layout = 0, scriptEnd = 0, layoutEnd = 0;
    for (const event of events) {
      const end = event.ts + event.dur;
      if (event.ph !== 'X' || !(end > from.ts) || event.ts >= to.ts) continue;
      // An event that had begun before `from` counts from there. Durations of 0 are left out of traces.
      const whole = event[duration] ?? 0, time = event.ts < from.ts ? event[start] + whole - from[start] : whole;
      if (layouts.has(event.name) && event.ts >= layoutEnd) {
        layout += time;
        layoutEnd = end;
        if (event.ts < scriptEnd) script -= time;
      } else if (scripts.has(event.name) && event.ts >= scriptEnd) {
        script += time;
        scriptEnd = end;
      }
    }
    result[clock] = { script: script / 1000, layout: layout / 1000 };
  }
  return result;
}

/** The times of each operation, in order, as [variant, name, time]: what happened between two marks in a page, "bench <variant> <name>" and "bench end". */
export function readOperations(events) {
  const pages = new Map(events.filter(({ name }) => name.startsWith('bench ')).map(event => [`${event.pid} ${event.tid}`, event])), results = [];
  for (const one of pages.values()) {
    const main = thread(events, one);
    let from;
    for (const event of main) {
      if (!event.name.startsWith('bench ')) continue;
      if (event.name !== 'bench end') from = event;
      else {
        const time = split(main, from, event);
        for (const [clock, [start]] of Object.entries(clocks)) time[clock].total = (event[start] - from[start]) / 1000;
        results.push([...from.name.split(' ').slice(1), time]);
      }
    }
  }
  return results;
}

/** The times of opening a page, or nothing when it was not painted yet. */
export function readStart(events) {
  const painted = events.find(({ name }) => name === 'firstContentfulPaint');
  if (!painted) return;
  const main = thread(events, painted);
  // The first one is of the empty page that was there before.
  const from = main.findLast(({ name, ph }) => name === 'DocumentLoader::CommitNavigation' && ph === 'X');
  const time = split(main, from, { ts: Infinity });
  for (const [clock, [, duration]] of Object.entries(clocks)) {
    time[clock].total = main.reduce((sum, event) => event.name === 'RunTask' && event.ts + event.dur > from.ts ? sum + (event[duration] ?? 0) : sum, 0) / 1000;
  }
  return time;
}
