// What is kept of a run, and whether it can stand on the page. Nothing in it says whose computer it was: only what is named here is taken over.
import { basename } from 'node:path';

const pick = (from, ...names) => Object.fromEntries(names.filter(name => from[name] !== undefined).map(name => [name, from[name]]));
const each = (object, change) => Object.fromEntries(Object.entries(object).map(([name, value]) => [name, change(value)]));

function cleanWeb({ machine, programs, ...results }) {
  return {
    ...pick(results, 'date', 'clock', 'samples', 'repeats', 'versions'),
    machine: pick(machine, 'cores', 'chromium', 'node', 'load'),
    // What a page said when it was wrong was on the screen during the run. Here only where, and how often.
    programs: each(programs, of => each(of, ({ check, ...parts }) => ({
      ...pick(parts, 'size', 'start', 'speed', 'memory'),
      ...check && { check: { ...pick(check, 'steps', 'exact', 'content', 'keyed'), errors: check.errors.map(() => 'an error'), ...check.difference && { difference: pick(check.difference, 'step') } } },
    }))),
  };
}

function cleanNative({ system, processor, problems, programs, ...results }) {
  return {
    ...pick(results, 'since', 'date', 'fonts', 'versions', 'skipped', 'commands', 'display', 'renderer', 'others', 'scale', 'toolkits', 'samples'),
    // Without the release of the kernel, and without the name of the processor.
    system: system.split(', ')[0], processor: `${processor.split(' × ')[0]} cores`,
    problems: problems.map(text => text.split(':')[0]),
    programs: programs.map(({ libraries, ...run }) => ({
      ...pick(run, 'toolkit', 'title', 'program', 'hasProbe', 'starts', 'sessions', 'size', 'right'),
      ...libraries && { libraries: Object.fromEntries(Object.entries(libraries).map(([path, size]) => [basename(path), size])) },
    })),
  };
}

const cleanLarge = ({ components, parts }) => ({
  components,
  parts: each(parts, ({ taken_with, failed, ...part }) => ({
    ...pick(part, 'date', 'rounds', 'samples'),
    taken_with: taken_with.replace(/^.*?, (?=\d+ of \d+ threads)/, ''),
    failed: each(failed ?? {}, text => /^after "[^"]*"/.exec(text)?.[0] ?? 'at once'),
  })),
});

/** One file out of what the scripts have written. Parts that weren't measured aren't in it. */
export const clean = (about, { web, native, large = [] }) => ({
  ...pick(about, 'date', 'form', 'shared', 'machine', 'versions'),
  ...web && { web: cleanWeb(web) }, ...native && { native: cleanNative(native) }, ...large.length && { large: large.map(cleanLarge) },
});

/** What in a text looks as if it belonged to a person: `names` of the computer and its user, paths, and addresses. */
export function personal(text, names) {
  const word = name => new RegExp(`(?<![\\w-])${name.replace(/[^\w]/g, '\\$&')}(?![\\w-])`);
  return [
    ...names.filter(name => name && word(name).test(text)),
    ...text.match(/(?<=["'`\s=(])(\/[\w.@-]+){2,}|\b[A-Z]:\\\\?[\w\\. -]+|\/\/\d+\.\d+\.\d+\.\d+|[\w.+-]+@\w[\w-]*(\.[a-z]{2,})+/g) ?? [],
  ];
}

export const isSoftware = renderer => !renderer || /llvmpipe|softpipe|swiftshader|virgl/i.test(renderer);
/** How many rounds a number needs before somebody quotes it. */
export const rounds = 10;

/** Why a part of a run isn't on the page: a list of reasons for each part, which is empty if it is. */
export function reasons({ form, shared, versions, web, native }) {
  const all = [
    ...form === 'full' ? [] : ['it was a short run'],
    ...shared ? ['it ran on a computer that is shared with others'] : [],
    ...versions.commit ? [] : ['nobody knows which commit of Mosaic it was'],
    ...versions.changed ? ['the source of Mosaic had changes that nobody else has'] : [],
  ];
  const busy = 'other work ran on the computer at the same time', few = `fewer than ${rounds} rounds`;
  return {
    web: web && [...all, ...web.samples < rounds ? [few] : [], ...web.machine.load.start > web.machine.cores / 4 ? [busy] : []],
    native: native && [
      ...all, ...native.samples[0] < rounds ? [few] : [], ...native.others?.median > 5 ? [busy] : [],
      ...!/virtual/.test(native.display) && !isSoftware(native.renderer) ? [] : ['it had no display with a graphics card'],
    ],
  };
}
