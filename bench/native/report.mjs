// The tables for people that are made of what run.mjs has measured.
import { programs as titles } from './build.mjs';

/** The value below which a part of the values lies: 0.5 is the median. */
export function quantile(values, part) {
  if (!values.length) return null;
  const sorted = [...values].sort((a, b) => a - b), at = (sorted.length - 1) * part, below = Math.floor(at);
  return sorted[below] + (sorted[Math.ceil(at)] - sorted[below]) * (at - below);
}
export const median = values => quantile(values, 0.5);
const mean = values => values.reduce((a, b) => a + b, 0) / values.length;

const digits = (value, places) => value.toLocaleString('en-US', { minimumFractionDigits: places, maximumFractionDigits: places });
/** The median of all rounds, and behind it the lowest and the highest, so that everybody sees how far they are apart. */
function spread(values, places = 0) {
  const real = values.filter(value => value !== null && value !== undefined);
  if (!real.length) return '–';
  const [low, middle, high] = [0, 0.5, 1].map(part => digits(quantile(real, part), places));
  return low === high ? middle : `${middle} <sub>${low} – ${high}</sub>`;
}
const megabytes = bytes => bytes / 1e6;
/** Processor time in a second of something that took longer. */
const perSecond = part => part && part.processor / part.duration * 1000;

function table(head, lines) {
  const row = cells => `| ${cells.join(' | ')} |`;
  return [row(head), row(head.map((_, i) => i ? '---:' : '---')), ...lines.map(row)].join('\n');
}

export function report(results) {
  const { programs } = results, mac = results.system.startsWith('macOS');
  const measured = programs.some(run => run.sessions.length);
  const names = results.toolkits.map(name => [programs.find(run => run.toolkit === name).title, name]);
  const find = (name, program) => programs.find(run => run.toolkit === name && run.program === program);
  const kinds = Object.keys(titles).filter(program => programs.some(run => run.program === program));
  /** A line for each toolkit. A column takes a number out of every round with a program. */
  const lines = columns => names.map(([title, name]) => [title, ...columns.map(([program, read, places]) => spread((find(name, program)?.sessions ?? []).map(read), places))]);

  const warnings = [];
  if (measured) {
    if (/llvmpipe|softpipe|swiftshader|virgl/i.test(results.renderer ?? '')) warnings.push('the processor painted everything, because there is no graphics card');
    if (/virtual/.test(results.display)) warnings.push('the display was a virtual one without a refresh rate');
    if (results.others?.median > 5) warnings.push('other work ran on the computer at the same time');
    if (results.samples < 5) warnings.push(`every program was only measured ${results.samples === 1 ? 'once' : `${results.samples} times`}`);
  }
  const parts = [`# Results on ${mac ? 'macOS' : 'Linux'}

Made by \`run.mjs\`, not by hand. [The README](../README.md) says how each number is taken and what it means.
${warnings.length ? `\n**These are not numbers to quote:** ${warnings.join('; ')}.\n` : ''}
- When: ${results.date}
- System: ${results.system}
- Computer: ${results.processor}, ${Math.round(results.memory / 2 ** 30)} GB of memory
${measured ? `- Display: ${results.display}${results.scale ? `, ${results.scale} pixels per point` : ''}. Painted by: ${results.renderer ?? 'unknown'}
- Other work on the computer, taken in the pauses between programs: ${digits(results.others.median, 0)} % of one core (highest: ${digits(results.others.highest, 0)} %)
- Rounds: ${results.samples}, in another order each time. Every number is the median, and the small ones are the lowest and the highest round
` : ''}${results.note ? `- Note: ${results.note}\n` : ''}- Versions: ${names.map(([title, name]) => `${title} ${results.versions[name]}`).join(', ')}${Object.keys(results.skipped).length ? `\n- Skipped: ${Object.entries(results.skipped).map(([name, reason]) => `${name} (${reason})`).join(', ')}` : ''}${results.problems.length ? `\n- **Failed:** ${results.problems.join('; ')}` : ''}`];

  if (programs.some(run => run.size)) {
    const loads = !mac && programs.some(run => run.libraries);
    parts.push(`## Size on disk, in MB

${mac ? 'The whole program.' : `The whole program${loads ? ', and what else it loads from the system: libraries that are not part of every desktop' : ''}.`}

${table(['', ...kinds.map(kind => titles[kind]), ...loads ? [`Loaded from the system (${titles[kinds.at(-1)]})`] : []],
    names.map(([title, name]) => [title, ...kinds.map(kind => find(name, kind)?.size ? digits(megabytes(find(name, kind).size), 1) : '–'),
      ...loads ? [find(name, kinds.at(-1))?.libraries ? digits(megabytes(Object.values(find(name, kinds.at(-1)).libraries).reduce((a, b) => a + b, 0)), 1) : '–'] : []]))}`);
  }
  if (measured) {
    parts.push(`## Time from the start to a picture, in ms

First to one that isn't empty, then to the complete one, after which nothing appears, moves or fades any more.

${table(['', ...kinds.flatMap(kind => [`${titles[kind]}, first`, `${titles[kind]}, complete`])],
    names.map(([title, name]) => [title, ...kinds.flatMap(kind => ['first', 'complete'].map(which => spread(find(name, kind)?.starts.map(start => start[which]) ?? [])))]))}`);

    parts.push(`## Memory, in MB

Of all processes of the program. ${mac ? '' : 'The columns "own" leave out files that are mapped into memory, such as code, which the system can throw away.'}

${table(['', ...kinds.map(kind => `${titles[kind]}, idle`), ...kinds.includes('rows') ? ['Rows, after scrolling'] : [], ...mac ? [] : kinds.includes('rows') ? ['Rows, idle, own', 'Rows, after scrolling, own'] : [], 'Processes'],
    names.map(([title, name]) => {
      const take = (kind, read) => spread(find(name, kind)?.sessions.map(read) ?? [], 0), all = kinds.includes('rows');
      return [title, ...kinds.map(kind => take(kind, one => megabytes(one.memory.memory))), ...all ? [take('rows', one => megabytes(one.memoryAfter.memory))] : [],
        ...mac || !all ? [] : [take('rows', one => megabytes(one.memory.withoutFiles)), take('rows', one => megabytes(one.memoryAfter.withoutFiles))], take(kinds.at(-1), one => one.processes)];
    }))}`);

    parts.push(`## Processor time when idle, in ms per second

${table(['', ...kinds.map(kind => titles[kind]), ...kinds.includes('rows') ? ['Rows, with a caret in the filter'] : []],
    lines([...kinds.map(kind => [kind, one => perSecond(one.idle), 1]), ...kinds.includes('rows') ? [['rows', one => perSecond(one.caret), 1]] : []]))}`);
  }
  if (measured && kinds.includes('rows')) {
    const changing = one => one.keys.filter(key => key.time !== null);
    parts.push(`## Typing into the filter, in ms

From a key to the last change of the list, only for keys that change what it shows. Processor time is the mean of them.

${table(['', 'Median', '95th percentile', 'Processor time per key'], lines([
    ['rows', one => median(changing(one).map(key => key.time)), 1],
    ['rows', one => quantile(changing(one).map(key => key.time), 0.95), 1],
    ['rows', one => mean(changing(one).map(key => key.processor)), 1],
  ]))}`);
    parts.push(`## Scrolling

With as many notches of the wheel as are needed for ${digits(results.pace, 0)} points per second, because a notch is not the same way in every toolkit.

${table(['', 'Points per second', 'Pictures per second', 'Time between pictures, median, ms', '95th percentile, ms', 'Processor time per picture, ms', 'Processor time per second, ms', 'First picture after a single notch, ms', 'A notch, points'], lines([
    ['rows', one => one.scroll.reached && one.scroll.reached / one.scroll.duration * 1000], ['rows', one => one.scroll.perSecond], ['rows', one => one.scroll.median, 1], ['rows', one => one.scroll.high, 1],
    ['rows', one => one.scroll.processor / one.scroll.frames, 1], ['rows', one => perSecond(one.scroll)],
    ['rows', one => median(one.notches.map(notch => notch.first)), 1], ['rows', one => median(one.notches.map(notch => notch.distance))],
  ]))}`);
  }
  return `${parts.join('\n\n')}\n`;
}
