// The tables for people that are made of what run.mjs has measured.
import { programs as titles } from './build.mjs';

/** The value below which a part of the values lies: 0.5 is the median. */
export function quantile(values, part) {
  if (!values.length) return null;
  const sorted = [...values].sort((a, b) => a - b), at = (sorted.length - 1) * part, below = Math.floor(at);
  return sorted[below] + (sorted[Math.ceil(at)] - sorted[below]) * (at - below);
}
export const median = values => quantile(values, 0.5);
export const mean = values => values.reduce((a, b) => a + b, 0) / values.length;

export const digits = (value, places) => value.toLocaleString('en-US', { minimumFractionDigits: places, maximumFractionDigits: places });
/** The median of all rounds, and behind it the lowest and the highest, so that everybody sees how far they are apart. */
export function spread(values, places = 0) {
  const real = values.filter(value => value !== null && value !== undefined);
  if (!real.length) return '–';
  const [low, middle, high] = [0, 0.5, 1].map(part => digits(quantile(real, part), places));
  return low === high ? middle : `${middle} <sub>${low} – ${high}</sub>`;
}
export const megabytes = bytes => bytes && bytes / 1e6;
const size = bytes => digits(megabytes(bytes), bytes < 1e6 ? 2 : 1);

export function table(head, lines) {
  const row = cells => `| ${cells.join(' | ')} |`;
  return [row(head), row(head.map((_, i) => i ? '---:' : '---')), ...lines.map(row)].join('\n');
}

/** What is necessary to know about all the numbers: where, when and with what they were taken. */
export function about(results) {
  const [least, most] = results.samples;
  const measured = results.programs.some(run => run.sessions.length || run.starts.length), warnings = [];
  if (measured) {
    if (/llvmpipe|softpipe|swiftshader|virgl/i.test(results.renderer ?? '')) warnings.push('the processor painted everything, because there is no graphics card');
    if (/virtual/.test(results.display)) warnings.push('the display was a virtual one without a refresh rate');
    if (results.others?.median > 5) warnings.push('other work ran on the computer at the same time');
    if (least < 5) warnings.push(`${most > least ? 'some programs were' : 'every program was'} only measured ${least === 1 ? 'once' : `${least} times`}`);
  }
  return `${warnings.length ? `**These are not numbers to quote:** ${warnings.join('; ')}.\n\n` : ''}- When: ${results.since ? `${results.since} to ` : ''}${results.date}
- System: ${results.system}
- Computer: ${results.processor}, ${Math.round(results.memory / 2 ** 30)} GB of memory
${measured ? `- Display: ${results.display}${results.scale ? `, ${results.scale} pixels per point` : ''}. Painted by: ${results.renderer ?? 'unknown'}
- Other work on the computer, taken in the pauses between programs: ${digits(results.others.median, 0)} % of one core (highest: ${digits(results.others.highest, 0)} %)
- Rounds: ${most > least ? `${least} to ${most}` : most}, in another order each time. Every number is the median, and the small ones are the lowest and the highest round
` : ''}${results.note ? `- Note: ${results.note}\n` : ''}- Versions: ${results.toolkits.map(name => `${results.programs.find(run => run.toolkit === name).title}: ${results.versions[name]}`).join('; ')}\n- With: ${results.commands.map(command => `\`${command}\``).join(', ')}${Object.keys(results.skipped).length ? `\n- Skipped: ${Object.entries(results.skipped).map(([name, reason]) => `${name} (${reason})`).join(', ')}` : ''}${results.problems.length ? `\n- **Failed:** ${results.problems.join('; ')}` : ''}`;
}

export function report(results) {
  const { programs } = results, mac = results.system.startsWith('macOS');
  const measured = programs.some(run => run.sessions.length || run.starts.length);
  const names = results.toolkits.map(name => [programs.find(run => run.toolkit === name).title, name]);
  const find = (name, program) => programs.find(run => run.toolkit === name && run.program === program);
  const kinds = Object.keys(titles).filter(program => programs.some(run => run.program === program));
  /** A line for each toolkit. A column takes a number out of every round with a program. */
  const lines = columns => names.map(([title, name]) => [title, ...columns.map(([program, read, places]) => spread((find(name, program)?.sessions ?? []).map(read), places))]);

  const parts = [`# Results on ${mac ? 'macOS' : 'Linux'}

Made by \`run.mjs\`, not by hand. [The README](../README.md) says how each number is taken and what it means.

${about(results)}`];

  if (programs.some(run => run.size)) {
    const loads = !mac && programs.some(run => run.libraries);
    parts.push(`## Size on disk, in MB

${mac ? 'The whole program.' : `The whole program${loads ? ', and what else it loads from the system: libraries that are not part of every desktop' : ''}.`}

${table(['', ...kinds.map(kind => titles[kind]), ...loads ? [`Loaded from the system (${titles[kinds.at(-1)]})`] : []],
    names.map(([title, name]) => [title, ...kinds.map(kind => find(name, kind)?.size ? size(find(name, kind).size) : '–'),
      ...loads ? [find(name, kinds.at(-1))?.libraries ? digits(megabytes(Object.values(find(name, kinds.at(-1)).libraries).reduce((a, b) => a + b, 0)), 1) : '–'] : []]))}`);
  }
  if (measured) {
    const inside = mac && programs.some(run => run.hasProbe);
    const rows = kinds.includes('rows'), inRows = (read, places) => ['rows', read, places];
    parts.push(`## Time from the start to a picture, in ms

First to one that isn't empty, then to the complete one, after which nothing appears, moves or fades any more. The third is the processor time of the program until then.${inside ? " For SwiftUI and AppKit, it is the time when the program gave the picture away, which is one or two refreshes of the display before it is shown." : ''}

${table(['', ...kinds.flatMap(kind => ['first', 'complete', 'processor'].map(what => `${titles[kind]}, ${what}`))],
    names.map(([title, name]) => [title, ...kinds.flatMap(kind => ['first', 'ms', 'cpu'].map(which => spread(find(name, kind)?.starts.map(start => start[which]) ?? [], which === 'cpu' ? 1 : 0)))]))}`);

    parts.push(`## Memory, in MB

Of all processes of the program.${mac ? '' : ' The columns "own" leave out files that are mapped into memory, such as code, which the system can throw away.'}

${table(['', ...kinds.map(kind => `${titles[kind]}, idle`), ...rows ? ['Rows, after scrolling'] : [], ...mac || !rows ? [] : ['Rows, idle, own', 'Rows, after scrolling, own'], 'Processes'], lines([
    ...kinds.map(kind => [kind, one => megabytes(one.idle?.memory), 1]), ...rows ? [inRows(one => megabytes(one.scroll?.memory), 1)] : [],
    ...mac || !rows ? [] : [inRows(one => megabytes(one.idle?.own), 1), inRows(one => megabytes(one.scroll?.own), 1)], [kinds.at(-1), one => one.idle?.processes],
  ]))}`);

    parts.push(`## When idle, per second

Processor time in ms, and how often ${mac ? 'the processor was woken up' : 'threads woke up'}.

${table(['', ...kinds.flatMap(kind => [`${titles[kind]}, ms`, `${titles[kind]}, woken up`]), ...rows ? ['Rows, with a caret in the filter, ms'] : []],
    lines([...kinds.flatMap(kind => [[kind, one => one.idle?.cpu, 1], [kind, one => one.idle?.wakeups, 1]]), ...rows ? [inRows(one => one.idle?.caret?.cpu, 1)] : []]))}`);

    if (rows) {
      parts.push(`## Typing into the filter, in ms

"red chair" is typed and deleted three times, ten keys a second. Processor time is that of a key and everything that follows from it, in all threads and processes. ${inside ? 'SwiftUI and AppKit say how long their main thread was awake for a key. For the others, it is known when the list has changed on the display. These two are not the same, so they are in columns of their own.' : 'The time to the list goes from a key to the last picture in which the list changed, only for keys that change it.'}

${table(['', 'Processor time per key, mean', '95th percentile', 'Until the list has changed, median', '95th percentile', 'Changes later than the next key', ...inside ? ['Main thread, median', '95th percentile'] : []], lines([
        inRows(one => one.type?.process?.mean, 2), inRows(one => one.type?.process?.high, 2), inRows(one => one.type?.shown?.median, 1), inRows(one => one.type?.shown?.high, 1), inRows(one => one.type?.missed),
        ...inside ? [inRows(one => one.type?.busy?.median, 1), inRows(one => one.type?.busy?.high, 1)] : [],
      ]))}`);

      const outside = programs.some(run => run.sessions.some(one => one.scroll?.first));
      parts.push(`## Scrolling

600 times, once per refresh of the display, the wheel goes on by 100 points.${mac ? '' : ' A notch of a wheel under X11 is another distance in every toolkit, so there are as many of them as it takes, spread over the same time.'} All values in ms, but for counts and points. The processor time is that of everything between two refreshes, which is the work for one picture.${outside ? ' The first picture is the one in which the list begins to move after a single notch, while nothing else happens.' : ''}

${table(['', 'Processor time per refresh, median', '99th percentile', 'Per picture, mean', ...outside ? ['First picture, median', 'highest'] : [], 'Pictures per second', 'Between pictures, median', 'Off that by, 99th percentile', 'Late, %', 'Points in all', ...mac ? [] : ['A notch, points'], ...inside ? ['Main thread per refresh, median', '95th percentile'] : []], lines([
        inRows(one => one.scroll?.process?.median, 2), inRows(one => one.scroll?.process?.slowest, 2), inRows(one => one.scroll?.perPicture, 2),
        ...outside ? [inRows(one => one.scroll?.first?.median, 1), inRows(one => one.scroll?.first?.highest, 1)] : [],
        inRows(one => one.scroll?.perSecond), inRows(one => one.scroll?.between?.median, 1), inRows(one => one.scroll?.uneven, 1),
        inRows(one => one.scroll && one.scroll.late / one.scroll.of * 100, 1), inRows(one => one.scroll?.points), ...mac ? [] : [inRows(one => one.scroll?.notch)],
        ...inside ? [inRows(one => one.scroll?.busy?.median, 1), inRows(one => one.scroll?.busy?.high, 1)] : [],
      ]))}`);
    }
  }
  return `${parts.join('\n\n')}\n`;
}
