// Holds one toolkit against another one that can be made in several ways, number by number.
//
//   node compare.mjs results/linux-x64.json [mosaic [slint [slint-software]]]
//
// The first is always the same program. The last one is the way to make the second that has the same in it as the first. Beside it is the way that
// is best at a number, so that is another one from line to line.
import { readFileSync } from 'node:fs';
import { programs as titles, toolkits } from './build.mjs';
import { about, digits, median, megabytes, spread, table } from './report.mjs';

const [file, one = 'mosaic', other = 'slint', alike = other === 'slint' ? 'slint-software' : other] = process.argv.slice(2);
if (!file || !toolkits[one] || !toolkits[other] || !toolkits[alike]) {
  console.error('node compare.mjs <results.json> [<toolkit> [<another one, with all ways to make it> [<the way that is most like the first>]]]');
  process.exit(1);
}
const results = JSON.parse(readFileSync(file, 'utf8'));

const all = Object.keys(titles), rows = ['rows'];
const starts = read => run => run.starts.map(read), rounds = read => run => run.sessions.map(read);
const notes = [];
/** A sentence below the table, for what a number alone would say wrongly. */
const note = text => `<sup>${notes.push(text)}</sup>`;
/**
 * What is compared, by subject. Less is better in all of them. Numbers that say the same twice aren't here: the complete picture is there only where
 * it isn't the first one, and the time for a picture while scrolling is that for a refresh.
 */
const subjects = {
  Size: [['size on disk, MB', all, 2, run => [megabytes(run.size)]]],
  Start: [
    ['first picture, ms', all, 0, starts(start => start.first)],
    ['complete picture, ms', all, 0, run => run.starts.some(start => start.ms !== start.first) ? run.starts.map(start => start.ms) : []],
    ['processor time until the first picture, ms', all, 1, starts(start => start.cpu)],
  ],
  Memory: [
    ['memory when idle, MB', all, 1, rounds(round => megabytes(round.idle?.memory))],
    ['memory after scrolling, MB', rows, 1, rounds(round => megabytes(round.scroll?.memory))],
  ],
  'Doing nothing': [
    ['processor time when idle, ms per second', all, 2, rounds(round => round.idle?.cpu)],
    ['threads that wake up when idle, per second', all, 1, rounds(round => round.idle?.wakeups)],
    ['processor time with a caret that blinks, ms per second', rows, 2, rounds(round => round.idle?.caret?.cpu)],
  ],
  Typing: [
    ['typing, processor time per key, ms', rows, 2, rounds(round => round.type?.process?.mean)],
    ['typing, until the list has changed, ms', rows, 1, rounds(round => round.type?.shown?.median)],
    ['the same, 95th percentile', rows, 1, rounds(round => round.type?.shown?.high), other === 'slint' &&
      'Under X11, Slint paints by a timer: what changes within 16 ms after a picture waits until they are over. So this says when a key came, and little about work.'],
  ],
  Scrolling: [
    ['scrolling, processor time per refresh, ms', rows, 2, rounds(round => round.scroll?.process?.median)],
    ['the same, 99th percentile', rows, 2, rounds(round => round.scroll?.process?.slowest)],
    ['scrolling, from one notch until the list moves, ms', rows, 1, rounds(round => round.scroll?.first?.median), other === 'slint' &&
      'One refresh of 16 ms by design: Slint lets a list glide for 180 ms, and its first picture is the beginning of that movement, where nothing has moved yet.'],
    ['scrolling, how uneven pictures are, ms', rows, 1, rounds(round => round.scroll?.uneven)],
    ['scrolling, late pictures, %', rows, 1, rounds(round => round.scroll && round.scroll.late / round.scroll.of * 100)],
  ],
};

/** Who needs less. As long as one round says this and another one that, nobody can say. */
const verdict = (mine, theirs) => Math.max(...mine) < Math.min(...theirs) ? 'less' : Math.min(...mine) > Math.max(...theirs) ? 'more' : 'close';
function times(mine, theirs) {
  const [here, there] = [mine, theirs].map(median), said = here ? `${digits(there / here, 1)} times` : '–';
  return { less: said, more: `**${said}**`, close: here === there ? 'the same' : 'too close to say' }[verdict(mine, theirs)];
}
const lines = [], found = {};
for (const [subject, numbers] of Object.entries(subjects)) {
  for (const [title, programs, places, read, why] of numbers) {
    for (const program of programs) {
      const measured = results.programs.filter(run => run.program === program)
        .map(run => ({ ...run, values: read(run).filter(value => value !== null && value !== undefined) })).filter(run => run.values.length);
      const mine = measured.find(run => run.toolkit === one), like = measured.find(run => run.toolkit === alike);
      const best = measured.filter(run => run.toolkit === other || run.toolkit.startsWith(`${other}-`)).sort((a, b) => median(a.values) - median(b.values))[0];
      if (!mine || !best) continue;
      const name = `${titles[program]}, ${title}`;
      (found[subject] ??= []).push([verdict(mine.values, best.values), name]);
      lines.push([`${name}${why ? note(why) : ''}`, spread(mine.values, places), ...like ? [spread(like.values, places), times(mine.values, like.values)] : ['–', '–'],
        `${spread(best.values, places)}`, times(mine.values, best.values), best.toolkit === alike ? 'the same' : best.toolkit === other ? 'its defaults' : best.title.replace(`${toolkits[other].title}, `, '')]);
    }
  }
}
const [mine, best, like] = [one, other, alike].map(name => toolkits[name].title);
const said = Object.entries(found).map(([subject, verdicts]) => {
  const less = verdicts.filter(([verdict]) => verdict === 'less').length, rest = verdicts.filter(([verdict]) => verdict !== 'less');
  const others = rest.map(([verdict, name]) => `${verdict === 'more' ? `${best} takes less` : 'neither takes less, or nobody can say'}: ${name}`);
  return `- **${subject}:** ${less === verdicts.length ? `${mine} takes less in each line` : `${mine} takes less in ${less} of ${verdicts.length} lines. ${others.join('. ')}`}.`;
});
console.log(`# ${mine} against ${best}

Made by \`compare.mjs\`, not by hand. ${mine} is the same program in every line. ${best} is there twice: as "${like}", which has the same in it as ${mine}'s program, and in the way that is best at this number, which is another one from line to line. Less is better in all of them. 2 times means that ${best} takes twice as much as ${mine}. Where the rounds of both overlap, it is too close to say.

${said.join('\n')}

${about(results)}

${table(['', mine, like, 'takes', `${best}, at its best`, 'takes', 'made with'], lines)}${notes.length ? `\n\n${notes.map((text, i) => `<sup>${i + 1}</sup> ${text}`).join('\n<br>')}` : ''}`);
