// Writes what run.mjs measured as Markdown.
import { operations } from './programs.mjs';

export const titles = {
  vanilla: 'Hand-written', control: 'Hand-written again', mosaic: 'Mosaic', solid: 'Solid 1', solid2: 'Solid 2', svelte: 'Svelte 5', 'vue-vapor': 'Vue Vapor', preact: 'Preact', react: 'React 19',
};

const table = (head, rows) => [head, head.map((_, i) => i ? '---:' : '---'), ...rows].map(cells => `| ${cells.join(' | ')} |`).join('\n') + '\n';
const kB = bytes => (bytes / 1000).toFixed(bytes < 9950 ? 2 : 1);
const ms = value => value.toFixed(value < 9.95 ? 2 : value < 99.5 ? 1 : 0);
const times = value => Number.isFinite(value) ? ` (${value.toFixed(value < 9.95 ? 2 : value < 99.5 ? 1 : 0)}×)` : '';
const spread = (q1, median, q3) => `±${median ? Math.round(50 * (q3 - q1) / median) : 0}%`;
/** The median with its spread for the hand-written variant, and with the ratio and the spread of that for the others. */
const cell = (stats, isBase) => {
  if (!stats) return '–';
  if (isBase || stats.ratio === undefined) return `${ms(stats.median)} ${spread(stats.q1, stats.median, stats.q3)}`;
  return `${ms(stats.median)}${times(stats.ratio)} ${spread(stats.ratioQ1, stats.ratio, stats.ratioQ3)}`;
};
const mean = ratios => Math.exp(ratios.reduce((sum, ratio) => sum + Math.log(ratio), 0) / ratios.length);

export function report({ date, clock, samples, repeats, note, machine, programs, versions }) {
  const text = [];
  const add = (...lines) => text.push(...lines, '');
  const variants = Object.keys(titles).filter(variant => Object.values(programs).some(of => of[variant]));
  const names = Object.keys(programs), show = variant => titles[variant];
  const measured = part => names.filter(name => Object.values(programs[name]).some(of => of[part]));
  const { load } = machine;
  const time = clock === 'cpu' ? 'CPU time of the page\'s main thread' : 'wall time';

  add('# Results');
  add(`Written by \`run.mjs\` on ${date}, with Chromium ${machine.chromium} (headless), Node ${machine.node}, on ${machine.cores} cores${machine.cpu ? ` of ${machine.cpu}` : ''}.`);
  if (load.start > machine.cores / 4) {
    add(`**Taken on a busy machine**: other programs were running, with a load average of ${load.start.toFixed(1)} at the start and between ${load.min.toFixed(1)} and ${load.max.toFixed(1)} (median ${load.median.toFixed(1)}, with the benchmark itself) later, on ${machine.cores} cores. ` +
      `Compare the ratios, not the milliseconds, and take differences smaller than the spread for noise.`);
  } else add(`The load average was ${load.start.toFixed(1)} at the start, and at most ${load.max.toFixed(1)} later, with the benchmark itself.`);
  if (note) add(note);
  add(`Times are milliseconds of ${time}, medians. In parentheses: how many times as much as the hand-written variant, which is the median of the ratios of samples taken right after each other. ± is half the distance between the quartiles of that ratio, or of the time where there is none. ` +
    `Variants took turns in random order, at every operation: ${samples} fresh pages each, and ${repeats} times each operation per page, except for creating 10,000 rows, which is done once.`);
  if (variants.includes('control')) add('“Hand-written again” is the same page measured as if it were another tool. How far it is from 1× shows how much of the other ratios can be noise.');
  add(`Versions: ${Object.entries(versions).filter(([name]) => !name.startsWith('@babel')).map(([name, version]) => `${name} ${version.replace(/^npm:.*@/, '')}`).join(', ')}.`);

  const sizes = measured('size');
  if (sizes.length) {
    const row = pick => variant => [show(variant), ...sizes.flatMap(name => {
      const size = programs[name][variant]?.size, base = pick(programs[name].vanilla.size);
      return size ? [kB(pick(size).gzip), kB(pick(size).brotli) + times(pick(size).brotli / base.brotli)] : ['–', '–'];
    })];
    const head = ['', ...sizes.flatMap(name => [`${name}, gzip`, `${name}, brotli`])];
    add('## Size');
    add('HTML, CSS and JavaScript together, each compressed on its own, in kB (1,000 bytes). The CSS is the same for all but Mosaic.');
    const sized = variants.filter(variant => variant !== 'control');
    add(table(head, sized.map(row(size => size))));
    add('JavaScript alone:');
    add(table(head, sized.map(row(size => size.js))));
  }

  const starts = measured('start');
  if (starts.length) {
    add('## Start');
    add(`From opening the page until nothing more happens. “All” is everything the main thread did, with parsing HTML and preparing to paint. First paint is always wall time since the start.`);
    for (const name of starts) {
      const of = programs[name];
      add(table([name, 'script', 'style and layout', 'all', 'first paint'], variants.filter(variant => of[variant]?.start).map(variant => {
        const { [clock]: spent, paint } = of[variant].start;
        const isBase = variant === 'vanilla';
        return [show(variant), cell(spent.script, isBase || name === 'hello'), cell(spent.layout, isBase), cell(spent.total, isBase), cell(paint, isBase)];
      })));
    }
  }

  for (const name of measured('speed')) {
    const of = programs[name], shown = variants.filter(variant => of[variant]?.speed);
    const list = operations[name].filter(operation => of.vanilla.speed[operation.name]);
    const section = (title, part) => {
      const ratios = shown.map(() => []);
      const overall = each => [mean(each.map(stats => stats.ratio)), ...['ratioQ1', 'ratioQ3'].map(q => mean(each.map(stats => stats[q])))].map(value => `${value.toFixed(2)}×`);
      const rows = list.map(operation => [operation.title, ...shown.map((variant, i) => {
        const stats = of[variant].speed[operation.name][clock][part];
        if (stats.ratio) ratios[i].push(stats);
        return cell(stats, variant === 'vanilla');
      })]);
      if (list.length > 1) rows.push(['**geometric mean of the ratios**', ...ratios.map(each => {
        if (!each.length) return '–';
        const [middle, low, high] = overall(each);
        return `**${middle}** (${low} – ${high})`;
      })]);
      add(title, '', table(['', ...shown.map(show)], rows));
    };
    add(`## Operations of \`${name}\``);
    section('Everything on the main thread: script, style, layout, and preparing to paint.', 'total');
    section('Script alone:', 'script');
    if (name === 'rows') section('Style and layout alone. The elements are the same, so this has to be 1× unless a tool moves more of them than needed, or changes them in several steps:', 'layout');
  }

  const memory = programs.rows && variants.filter(variant => programs.rows[variant]?.memory);
  if (memory?.length) {
    const MB = ({ bytes }) => `${(bytes.median / 1e6).toFixed(2)}${bytes.ratio === undefined ? '' : times(bytes.ratio)} ${bytes.ratio === undefined ? spread(bytes.q1, bytes.median, bytes.q3) : spread(bytes.ratioQ1, bytes.ratio, bytes.ratioQ3)}`;
    // Around zero, a percentage says nothing. So this has the quartiles.
    const kept = ({ median, q1, q3 }, unit = 1) => `${(median / unit).toFixed(1)} (${(q1 / unit).toFixed(1)} – ${(q3 / unit).toFixed(1)})`;
    add('## Memory');
    add('JavaScript heap of `rows` in MB after collecting garbage, and what stays per cycle of creating 1,000 rows and clearing them, from the 5th to the 15th, with its quartiles.');
    add(table(['', 'at the start', 'with 1,000 rows', 'after 5 cycles', 'kB kept per cycle', 'DOM nodes kept per cycle'], memory.map(variant => {
      const { ready, rows1k, cycles5, kept: stays } = programs.rows[variant].memory;
      return [show(variant), ...[ready, rows1k, cycles5].map(MB), ...stays ? [kept(stays.bytes, 1000), kept(stays.nodes)] : ['–', '–']];
    })));
  }

  const checks = measured('check');
  if (checks.length) {
    add('## Correctness');
    add('Whether the page is the same as the hand-written one at the start and after every step, with real mouse and keyboard input. “Content” means that it says the same with other elements.');
    add(table(['', ...checks.map(name => `${name} (${programs[name].vanilla.check.steps} state${programs[name].vanilla.check.steps === 1 ? '' : 's'})`)], variants.filter(variant => variant !== 'control').map(variant => [show(variant), ...checks.map(name => {
      const check = programs[name][variant]?.check;
      if (!check) return '–';
      return (check.exact ? 'same' : check.content ? 'content' : `**wrong** after “${check.difference.step}”`) + (check.keyed === false ? ', **not keyed**' : '') + (check.errors.length ? ', **errors**' : '');
    })])));
  }
  return text.join('\n').replace(/\n{3,}/g, '\n\n').trimEnd() + '\n';
}
