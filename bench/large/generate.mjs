#!/usr/bin/env node
// Writes one interface twice, in Mosaic and in Slint, with as many components as asked for, each in
// a file of its own:
//
//   node bench/large/generate.mjs 1000 /tmp/large
//
// makes /tmp/large/mosaic, /tmp/large/slint and /tmp/large/plan.json, which tells measure.mjs what
// is where. The same count gives the same files. README.md says what is in the program.

import { cpSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs'
import { dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { mosaic } from './parts/mosaic.mjs'
import { plan } from './parts/plan.mjs'
import { slint } from './parts/slint.mjs'
import { area, chance, day, facts, feature, happened, hints, most_areas, most_features, sample, statuses } from './parts/words.mjs'

const here = dirname(fileURLToPath(import.meta.url))
const shared = readdirSync(join(here, 'shared/mosaic/shared')).length

const always = ['tag', 'row', 'list', 'filters', 'summary', 'actions', 'details', 'screen']
const sometimes = ['editor', 'history', 'chart', 'note', 'legend']

/** What is in the program: areas with features, each of which has 8 to 13 components. */
export function design(count) {
  const c = chance(count)
  const rest = count - shared - 1
  // With this many a feature has 10 or 11 components, and an area its page and up to 8 features.
  const wide = count < 300 ? 4 : 8
  const features = Math.round(rest / (10.5 + 1 / wide))
  const areas = Math.ceil(features / wide)
  const extra = rest - areas - features * always.length
  if (features < 1 || extra < 0 || extra > features * sometimes.length || features > most_features || areas > most_areas) {
    throw new Error(`can't make a program with ${count} components`)
  }
  const chosen = new Set(c.shuffled(Array.from({ length: features * sometimes.length }, (_, i) => i)).slice(0, extra))
  const all = []
  for (let i = 0; i < features; i++) {
    const words = c.pick(statuses).map(([name, signal]) => [name, signal])
    const more = c.shuffled(facts).slice(0, c.int(1, 4))
    const samples = Array.from({ length: c.int(4, 7) }, () => sample(c, more))
    const good = samples.filter((s) => s.status === 2).length
    const bad = samples.filter((s) => s.status === 3).length
    const months = c.int(4, 7)
    all.push({
      ...feature(i),
      index: i,
      statuses: words,
      facts: more,
      samples,
      good,
      bad,
      about: c.pick(['What came in and what is left to do', 'Kept by everybody in the office', 'Looked through once a week']),
      hint: c.pick(hints),
      counts: Array.from({ length: months }, () => c.int(3, 96)),
      entries: Array.from({ length: c.int(4, 7) }, () => ({
        day: day(c),
        what: c.pick(happened),
        signal: c.pick(['plain', 'plain', 'info', 'good', 'careful', 'bad']),
      })),
      look: {
        below: c.pick(['due', 'more', 'owner']),
        initials: c.is(0.7),
        amount: c.is(0.6),
        height: c.pick([44, 48, 52]),
        many: c.int(2, 9),
        friend: c.int(0, 3),
      },
      kinds: [...always, ...sometimes.filter((_, k) => chosen.has(i * sometimes.length + k))],
    })
  }
  const pages = Array.from({ length: areas }, (_, i) => ({ ...area(i), features: all.slice(i * wide, (i + 1) * wide) }))
  for (const page of pages) {
    page.features.forEach((f, i) => {
      f.area = page
      // Two thirds show the status of the feature before them, so that a change goes further than its folder.
      f.friend = i > 0 && c.is(0.67) ? page.features[i - 1] : null
    })
  }
  return { count, areas: pages, features: all }
}

function write(files, folder, common) {
  // Only a folder that this program made is replaced.
  if (existsSync(folder)) rmSync(folder, { recursive: true })
  for (const [path, text] of files) {
    const file = join(folder, path)
    mkdirSync(dirname(file), { recursive: true })
    writeFileSync(file, `${text}\n`)
  }
  const [from, to] = common
  cpSync(join(here, 'shared', from), join(folder, to), { recursive: true })
}

function lines(folder, ending) {
  let files = 0
  let text = 0
  for (const entry of readdirSync(folder, { recursive: true, withFileTypes: true })) {
    if (!entry.name.endsWith(ending)) continue
    files++
    const path = join(entry.parentPath ?? entry.path, entry.name)
    text += readFileSync(path, 'utf8').split('\n').length - 1
  }
  return { files, lines: text }
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const count = Number(process.argv[2])
  const out = process.argv[3] && resolve(process.argv[3])
  if (!Number.isInteger(count) || !out) {
    console.error('usage: node generate.mjs <number of components> <folder>')
    process.exit(1)
  }
  const program = design(count)
  write(mosaic(program), join(out, 'mosaic'), ['mosaic', 'src'])
  write(slint(program), join(out, 'slint'), ['slint', 'ui'])
  // The versions of all libraries are those of the small programs.
  cpSync(join(here, '../native/apps/slint/Cargo.lock'), join(out, 'slint/Cargo.lock'))
  writeFileSync(join(out, 'plan.json'), `${JSON.stringify(plan(program), null, 2)}\n`)
  console.log(`${count} components: ${program.features.length} features in ${program.areas.length} areas`)
  for (const [name, folder, ending] of [['Mosaic', 'mosaic/src', '.mos'], ['Slint', 'slint/ui', '.slint']]) {
    const { files, lines: all } = lines(join(out, folder), ending)
    console.log(`${name}: ${files} files, ${all} lines`)
  }
}
