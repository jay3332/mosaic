// Writes RESULTS.md: Mosaic against Slint, number by number, with small programs and with large projects.
//
//   node compare.mjs results/linux-x64.json [<a project>.json …] > RESULTS.md
//
// The first file is from run.mjs, and the others are from ../large/measure.mjs, one for each size of a project. Slint can be made and used in several
// ways. For each number the best one of them counts, so that is another one from line to line.
import { readFileSync } from 'node:fs';
import { programs as titles } from './build.mjs';
import { about, digits, median, megabytes, spread, table } from './report.mjs';

const [small, ...projects] = process.argv.slice(2).map(file => JSON.parse(readFileSync(file, 'utf8')));
if (!small) {
  console.error('node compare.mjs <what run.mjs has measured>.json [<what ../large/measure.mjs has measured>.json …]');
  process.exit(1);
}
projects.sort((a, b) => a.components - b.components);

// ---- What is compared

const all = Object.keys(titles), rows = ['rows'];
const starts = read => run => run.starts.map(read), rounds = read => run => run.sessions.map(read);
/**
 * Small programs, by subject: what is measured, for which programs, the places behind the point, and where it is in the results. `note` says what the
 * number alone would say wrongly, and `why` what makes Mosaic slower where it is. Less is better in all of them, and nothing is there twice: the
 * complete picture only where it isn't the first one, and while a list scrolls the time for a refresh, but not that for a picture.
 */
const programs = {
  Size: [['size, MB', all, 2, run => [megabytes(run.size)], { exact: true }]],
  Start: [
    ['first picture, ms', all, 0, starts(start => start.first)],
    ['complete picture, ms', all, 0, run => run.starts.some(start => start.ms !== start.first) ? run.starts.map(start => start.ms) : []],
    ['processor time until the first picture, ms', all, 1, starts(start => start.cpu)],
  ],
  Memory: [
    ['memory, MB', all, 1, rounds(round => megabytes(round.idle?.memory))],
    ['memory after scrolling, MB', rows, 1, rounds(round => megabytes(round.scroll?.memory))],
  ],
  'Doing nothing': [
    ['processor time, ms per second', all, 2, rounds(round => round.idle?.cpu)],
    ['threads that wake up, per second', all, 1, rounds(round => round.idle?.wakeups)],
    ['processor time with a caret that blinks, ms per second', rows, 2, rounds(round => round.idle?.caret?.cpu)],
  ],
  Typing: [
    ['processor time for a key, ms', rows, 2, rounds(round => round.type?.process?.mean)],
    ['from a key until the list has changed, ms', rows, 1, rounds(round => round.type?.shown?.median)],
    ['the same, 95th percentile, ms', rows, 1, rounds(round => round.type?.shown?.high), { note:
      'Under X11, Slint paints by a timer: what changes within 16 ms after a picture waits until they are over. So this says when a key came, and little about work.' }],
  ],
  Scrolling: [
    ['processor time for a refresh, ms', rows, 2, rounds(round => round.scroll?.process?.median)],
    ['the same, 99th percentile, ms', rows, 2, rounds(round => round.scroll?.process?.slowest)],
    ['from one notch of the wheel until the list moves, ms', rows, 1, rounds(round => round.scroll?.first?.median), { note:
      'One refresh of 16 ms by design: Slint lets a list glide for 180 ms, and its first picture is the beginning of that movement, where nothing has moved yet.' }],
    ['how uneven the time between two pictures is, ms', rows, 1, rounds(round => round.scroll?.uneven), { why:
      'Without a real refresh, the X server makes one up from the moment when it is asked. Mosaic asks when it has drawn, which takes now more and now less time, and Slint paints by a timer of its own. Only a real display can say which one is even there.' }],
    ['pictures that come late, %', rows, 1, rounds(round => round.scroll && round.scroll.late / round.scroll.of * 100)],
  ],
};

const seconds = ms => ms / 1000, key = 'Mosaic\'s server checks the whole package again 25 ms after the last key, and only then says what is wrong.';
/** The same for large projects. `ways` are the names of what is measured there: Mosaic, and then all ways of Slint. */
const parts = {
  Preview: { part: 'preview', ways: ['mosaic', 'slint', 'slint-software'], numbers: [
    ['from the start until the complete picture, ms', 0, 'start to the picture'],
    ['from saving a screen until the new picture, ms', 0, 'saved to the picture, a component at the end'],
    ['from saving what nearly everything uses until the new picture, ms', 0, 'saved to the picture, the one that others use'],
    ['memory after the start, MB', 0, 'memory after the start'],
    ['memory after four changes, MB', 0, 'memory after four changes'],
  ] },
  Editor: { part: 'editor', ways: ['mosaic', 'slint'], numbers: [
    ['from opening the project until the first answer, ms', 0, 'opened to the first definition'],
    ['from opening it until a mistake is known in a file that nobody opened, ms', 0, 'opened to all mistakes of the project'],
    ['to a definition in another file, ms', 1, 'to a definition'],
    ['from a key until its mistake is known, in a screen, ms', 1, 'a key to its problem, in a component at the end', { why: key }],
    ['the same in what nearly everything uses, ms', 1, 'a key to its problem, in the one that others use', { why: key }],
    ['the same in another file that uses it, ms', 1, 'a key to its problem, in a file that uses the changed one', { why: key }],
    ['completion after a dot, ms', 1, 'completion after a dot'],
    ['renaming a property that many files set, ms', 1, 'renaming a property', { why:
      'Mosaic\'s server checks all files that have the name twice, as they are and as they will be, to say so if the new name means something else there.' }],
    ['memory at the end, MB', 0, 'memory'],
  ] },
  'The compiler alone': { part: 'check', ways: ['mosaic', 'slint'], numbers: [
    ['looking for mistakes, ms', 0, 'time'],
    ['its memory at most, MB', 0, 'memory at most'],
    ['writing code, ms', 0, 'time', { ways: ['mosaic-web', 'slint-compiler'],
      note: 'Mosaic writes a web page that is finished, and Slint C++ that still has to be compiled.',
      why: 'Mosaic\'s time for a page grows with the square of the project: for each view that scrolls, it goes through everything below it again.' }],
    ['its memory at most, MB', 0, 'memory at most', { ways: ['mosaic-web', 'slint-compiler'] }],
  ] },
  'Builds for development': { part: 'build', ways: ['mosaic', 'slint', 'slint-live'], other: 'Slint, the whole program', numbers: [
    ['from nothing but the libraries, s', 1, 'from nothing but the libraries', { read: seconds }],
    ['after one changed line in a screen, s', 1, 'after one changed line, a component at the end', { read: seconds }],
    ['after one changed line in what nearly everything uses, s', 1, 'after one changed line, the one that others use', { read: seconds }],
  ] },
  'Builds for release': { part: 'release', ways: ['mosaic', 'slint', 'slint-small'], other: 'Slint, by its template', numbers: [
    ['from nothing but the libraries, s', 1, 'from nothing but the libraries', { read: seconds }],
    ['size, MB', 2, 'size of the program in MB', { exact: true }],
  ] },
};
/** What a way of Slint is called where it is the best one. */
const names = { slint: 'its defaults', 'slint-software': 'software', 'slint-software-least-z': 'the smallest', 'slint-live': 'the live preview', 'slint-small': 'the smallest' };

// ---- Who takes less

/**
 * Who it is, and how it is said. As long as one round says this and another one that, nobody knows. With one or two rounds nobody knows either, unless
 * it is at least half as much again.
 */
function less(mine, theirs, { exact } = {}) {
  const [here, there] = [mine, theirs].map(median), factor = Math.max(here, there) / Math.min(here, there);
  if (here === there) return { who: null, said: 'the same' };
  const isFar = exact || Math.min(mine.length, theirs.length) > 2 || factor >= 1.5;
  const who = isFar && Math.max(...mine) < Math.min(...theirs) ? 'Mosaic' : isFar && Math.min(...mine) > Math.max(...theirs) ? 'Slint' : null;
  if (!who) return { who, said: 'too close to say' };
  const said = Number.isFinite(factor) ? `${who}, ${digits(factor, 1)} times` : who;
  return { who, factor, said: who === 'Slint' ? `**${said}**` : said };
}

const notes = [], found = [];
/**
 * A table, without lines that nobody has measured. Each line has the numbers of Mosaic and those of all ways of Slint. `other` is one of these ways that
 * is there in any case, beside the best one, and what it is called.
 */
function compared(subject, lines, { text, other, column = [], best = false }) {
  const cells = lines.filter(({ mine, ways }) => mine?.length && Object.values(ways).some(values => values?.length)).map(({ name, before = [name], places, mine, ways, note, why, exact, ...of }) => {
    const [way, values] = Object.entries(ways).filter(([, values]) => values?.length).sort(([, a], [, b]) => median(a) - median(b))[0];
    const result = less(mine, values, { exact }), beside = other && ways[other.way];
    found.push({ subject, name, here: spread(mine, places), there: spread(values, places), note, why, ...result, ...of });
    const [first, ...more] = before, mark = note && first ? `<sup>${notes.includes(note) ? notes.indexOf(note) + 1 : notes.push(note)}</sup>` : '';
    return [`${first}${mark}`, ...more, spread(mine, places), ...other ? beside?.length ? [spread(beside, places), less(mine, beside, { exact }).said] : ['–', '–'] : [],
      spread(values, places), result.said, ...best ? [way === other?.way ? 'the same' : names[way] ?? way] : []];
  });
  const head = ['', ...column, 'Mosaic', ...other ? [other.title, 'Takes less'] : [], best ? 'Slint at its best' : 'Slint', 'Takes less', ...best ? ['Its best is'] : []];
  return cells.length ? [`### ${subject}`, ...text ? [text] : [], table(head, cells)] : [];
}

const isThere = value => value !== null && value !== undefined;
/** How many rounds there were, from the least to the most. */
function inRounds(counts) {
  const [least, most] = [Math.min(...counts), Math.max(...counts)];
  return `${least === most ? most : `${least} to ${most}`} round${most === 1 ? '' : 's'}`;
}
const inPrograms = Object.entries(programs).flatMap(([subject, numbers]) => {
  const lines = numbers.flatMap(([name, which, places, read, more]) => which.map(program => {
    const { mosaic: mine, ...others } = Object.fromEntries(small.programs.filter(run => run.program === program).map(run => [run.toolkit, read(run).filter(isThere)]));
    return { name: `${titles[program]}: ${name}`, places, mine, ways: Object.fromEntries(Object.entries(others).filter(([way]) => /^slint(-|$)/.test(way))), ...more };
  }));
  // Each program starts three times in a round. Its size is the same in all of them.
  const starts = subject === 'Start' ? 3 : 1, counts = lines.flatMap(({ mine, ways }) => [mine, ...Object.values(ways)]).filter(values => values?.length).map(values => Math.floor(values.length / starts));
  const text = subject !== 'Size' && counts.length ? `${inRounds(counts)}${starts > 1 ? `, with ${starts} starts of each program in every one` : ''}.` : undefined;
  return compared(subject, lines, { text, other: { way: 'slint-software', title: 'Slint with the same in it' }, best: true });
});

const inProjects = Object.entries(parts).flatMap(([subject, { part, ways: [ours, ...theirs], other, numbers }]) => {
  const there = projects.filter(project => project.parts[part]);
  const lines = numbers.flatMap(([name, places, key, { ways: [mine, ...others] = [ours, ...theirs], read = value => value, ...more } = {}]) => there.map((project, i) => {
    const samples = project.parts[part].samples[key] ?? {}, of = way => samples[way]?.filter(value => typeof value === 'number').map(read);
    return { name, before: [i ? '' : name, digits(project.components, 0)], components: project.components, places, mine: of(mine), ways: Object.fromEntries(others.map(way => [way, of(way)])), ...more };
  }));
  const text = there.map(({ components, parts: { [part]: { rounds } } }) => `${digits(components, 0)} components: ${inRounds(Object.values(rounds))}.`).join(' ');
  return compared(subject, lines, { text, column: ['Components'], other: other && { way: theirs[0], title: other }, best: theirs.length > 1 });
});

// ---- The document

/** Lists of what belongs together, by the text that `name` gives them. */
function grouped(list, name) {
  const groups = {};
  for (const one of list) (groups[name(one)] ??= []).push(one);
  return Object.entries(groups);
}
const range = lines => {
  const factors = lines.filter(({ factor, note }) => Number.isFinite(factor) && !note).map(({ factor }) => digits(factor, 1)).sort((a, b) => a - b);
  return factors.length ? `, ${[...new Set([factors[0], factors.at(-1)])].join(' to ')} times` : '';
};
const inShort = [...new Set(found.map(({ subject }) => subject))].map(subject => {
  const all = found.filter(line => line.subject === subject);
  return [subject, ...['Mosaic', 'Slint', null].map(who => {
    const lines = all.filter(line => line.who === who);
    return lines.length ? `${lines.length} of ${all.length}${range(lines)}` : '';
  })];
});
/** What is true of some lines, with those of all projects together. The reason is there once for all that have it. */
function listed(lines) {
  const said = new Set();
  return grouped(lines, ({ subject, name }) => `${subject}, ${name}`).map(([name, lines]) => {
    const why = said.has(lines[0].why) ? undefined : lines[0].why;
    said.add(why);
    return `- ${name}: ${lines.map(({ components, here, there }) => `${there} against ${here}${components ? ` with ${digits(components, 0)} components` : ''}`).join(', ')}.${why ? ` ${why}` : ''}`;
  }).join('\n');
}
const worse = found.filter(({ who }) => who === 'Slint');
/** What these files don't have, so that nobody thinks it was forgotten. */
const absent = [
  ...Object.keys({ ...programs, ...parts }).filter(subject => !found.some(line => line.subject === subject)),
  ...[100, 1000, 5000].filter(count => !projects.some(({ components }) => components === count)).map(count => `projects with ${digits(count, 0)} components`),
];
const taken = grouped(projects.flatMap(({ components, parts }) => Object.entries(parts).map(([part, { taken_with, date }]) =>
  ({ components: digits(components, 0), part, with: `${date.slice(0, 10)}, ${taken_with}` }))), one => one.with);
const each = (list, name) => [...new Set(list.map(one => one[name]))];
console.log([
  '# Mosaic against Slint',
  `Written by \`compare.mjs\`, not by hand. Less is better in every line. A number is the middle of all rounds, and the small ones behind it are the lowest and the highest. "Takes less" says who does, and how many times as much the other one takes. Where rounds of both overlap, it is too close to say, and with one or two rounds also if it is less than 1.5 times. Slint can be made and used in several ways, and for each number the best one counts.`,
  '**The processor painted everything, on a private display without a real refresh rate.** So nothing here says how both do with a graphics card.',
  table(['Lines where', 'Mosaic takes less', 'Slint takes less', 'both are the same, or too close to say'], inShort),
  ...worse.length ? [`Slint takes less here, and its number comes first:\n\n${listed(worse)}`] : [],
  '## Small programs',
  '[The README](README.md#the-programs) says what the counter, the to-do list and the 10,000 rows do, and how each number is taken. "Slint with the same in it" is `slint-software`: like Mosaic\'s programs, it has X11, Wayland and support for screen readers in it, and paints with the processor. "The smallest" is `slint-software-least-z`, without the last two.',
  ...inPrograms,
  ...projects.length ? ['## Large projects',
    'One interface in both languages, with a file for each component. [Its README](../large/README.md) says what is in it, how each number is taken, and what the ways of Slint are.', ...inProjects] : [],
  ...notes.length ? [notes.map((text, i) => `<sup>${i + 1}</sup> ${text}`).join('<br>\n')] : [],
  '## What has no number',
  `${absent.length ? `- Not measured yet in these rounds: ${absent.join(', ')}.\n` : ''}- A preview in the editor that follows each key, also before somebody saves. Slint has one, and Mosaic doesn't yet.
- Programs that paint with a graphics card, and programs under Wayland. The private display has neither.
- macOS and Windows.
- Slint's viewer and compiler with 5,000 components, because they need more than the 4 GB that one program may have here. Its builds with 1,000 weren't tried: with 100 components rustc needs 1.7 GB already.`,
  '## How it was measured',
  `### Small programs\n\n${about(small)}`,
  ...taken.length ? [`### Large projects\n\n${taken.map(([what, list]) =>
    `- ${what}: \`node measure.mjs <folder> ${each(list, 'part').join(' ')} --add\` with ${each(list, 'components').join(' and ')} components`).join('\n')}`] : [],
].join('\n\n'));
