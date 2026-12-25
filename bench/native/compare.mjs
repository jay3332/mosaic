// Holds one toolkit against another one that can be made in several ways, number by number.
//
//   node compare.mjs results/linux-x64.json [mosaic [slint]]
//
// The first is always the same program. Of the second, the way that is best at a number counts for it, so it is another one from line to line.
import { readFileSync } from 'node:fs';
import { programs as titles, toolkits } from './build.mjs';
import { about, digits, median, megabytes, spread, table } from './report.mjs';

const [file, one = 'mosaic', other = 'slint'] = process.argv.slice(2);
if (!file || !toolkits[one] || !toolkits[other]) {
  console.error('node compare.mjs <results.json> [<toolkit> [<another one, with all ways to make it>]]');
  process.exit(1);
}
const results = JSON.parse(readFileSync(file, 'utf8'));

const all = Object.keys(titles), rows = ['rows'];
const starts = read => run => run.starts.map(read), rounds = read => run => run.sessions.map(read);
/** What is compared. Less is better in all of them. */
const numbers = [
  ['size on disk, MB', all, 2, run => [megabytes(run.size)]],
  ['first picture, ms', all, 0, starts(start => start.first)],
  ['complete picture, ms', all, 0, starts(start => start.ms)],
  ['processor time until then, ms', all, 1, starts(start => start.cpu)],
  ['memory when idle, MB', all, 1, rounds(round => megabytes(round.idle?.memory))],
  ['memory when idle without files that are mapped, MB', all, 1, rounds(round => megabytes(round.idle?.own))],
  ['memory after scrolling, MB', rows, 1, rounds(round => megabytes(round.scroll?.memory))],
  ['processor time when idle, ms per second', all, 2, rounds(round => round.idle?.cpu)],
  ['threads that wake up when idle, per second', all, 1, rounds(round => round.idle?.wakeups)],
  ['processor time with a caret that blinks, ms per second', rows, 2, rounds(round => round.idle?.caret?.cpu)],
  ['typing, processor time per key, ms', rows, 2, rounds(round => round.type?.process?.mean)],
  ['typing, until the list has changed, ms', rows, 1, rounds(round => round.type?.shown?.median)],
  ['the same, 95th percentile', rows, 1, rounds(round => round.type?.shown?.high)],
  ['scrolling, processor time per refresh, ms', rows, 2, rounds(round => round.scroll?.process?.median)],
  ['the same, 99th percentile', rows, 2, rounds(round => round.scroll?.process?.slowest)],
  ['scrolling, processor time per picture, ms', rows, 2, rounds(round => round.scroll?.perPicture)],
  ['scrolling, from one notch until the list moves, ms', rows, 1, rounds(round => round.scroll?.first?.median)],
  ['scrolling, how uneven pictures are, ms', rows, 1, rounds(round => round.scroll?.uneven)],
  ['scrolling, late pictures, %', rows, 1, rounds(round => round.scroll && round.scroll.late / round.scroll.of * 100)],
];

const lines = [], count = { less: 0, more: 0, close: 0 };
for (const [title, programs, places, read] of numbers) {
  for (const program of programs) {
    const measured = results.programs.filter(run => run.program === program)
      .map(run => ({ ...run, values: read(run).filter(value => value !== null && value !== undefined) })).filter(run => run.values.length);
    const mine = measured.find(run => run.toolkit === one);
    const best = measured.filter(run => run.toolkit === other || run.toolkit.startsWith(`${other}-`)).sort((a, b) => median(a.values) - median(b.values))[0];
    if (!mine || !best) continue;
    // As long as one round says this and another one that, nobody can say which of both is better.
    const verdict = Math.max(...mine.values) < Math.min(...best.values) ? 'less' : Math.min(...mine.values) > Math.max(...best.values) ? 'more' : 'close';
    count[verdict]++;
    const [here, there] = [mine, best].map(run => median(run.values)), times = here ? `${digits(there / here, 1)} times` : 'some';
    lines.push([`${titles[program]}, ${title}`, spread(mine.values, places), spread(best.values, places), best.toolkit === other ? 'its defaults' : best.title.replace(`${toolkits[other].title}, `, ''),
      { less: times, more: `**${times}**`, close: here === there ? 'the same' : 'too close to say' }[verdict]]);
  }
}
const [mine, best] = [one, other].map(name => toolkits[name].title);
console.log(`# ${mine} against ${best}

Made by \`compare.mjs\`, not by hand. ${mine} is made in the same way in every line. ${best} can be made in several ways, and in every line the one counts that is best at this number. Less is better in all of them. In the last column, 2 times means that ${best} takes twice as much as ${mine}. Where the rounds of both overlap, it is too close to say.

**Of ${lines.length} numbers, ${mine} takes less in ${count.less}, and ${best} in ${count.more}.** Where neither does: ${count.close}.

${about(results)}

${table(['', mine, `${best}, at its best`, 'made with', `${best} takes`], lines)}`);
