#!/usr/bin/env node
// Measures how Mosaic's and Slint's tools do with the programs of generate.mjs:
//
//   node bench/large/measure.mjs <folder> [preview] [editor] [check] [build] [release] [libraries] [--rounds 10]
//
// README.md says what is measured, and which programs this needs.

import { spawnSync } from 'node:child_process'
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { availableParallelism, cpus, getPriority } from 'node:os'
import { join, resolve } from 'node:path'
import { builds } from './lib/builds.mjs'
import { change, take_all_back, take_back } from './lib/changes.mjs'
import { Client, now } from './lib/client.mjs'
import { compare, shuffled } from './lib/numbers.mjs'
import { idle, memory, shown } from './lib/screen.mjs'

const words = process.argv.slice(2)
const option = (name, otherwise) => {
  const at = words.indexOf(`--${name}`)
  return at < 0 ? otherwise : words.splice(at, 2)[1]
}
const rounds = Number(option('rounds', 10))
const out = option('out')
const adds = words.includes('--add') && words.splice(words.indexOf('--add'), 1).length > 0
const only = option('only')?.split(',')
const pictures = option('pictures')
const note = option('note')
const [folder, ...wanted] = words
if (!folder) {
  console.error('usage: node measure.mjs <folder> [preview] [editor] [check] [build] [release] [libraries] [--rounds 10] [--only mosaic,slint] [--out results.json [--add]] [--note \"Mosaic of today\"] [--pictures folder]')
  process.exit(1)
}
const base = resolve(folder)
const plan = JSON.parse(readFileSync(join(base, 'plan.json'), 'utf8'))
if (pictures) mkdirSync(pictures, { recursive: true })

const programs = {
  mosaic: process.env.MOSAIC ?? 'mosaic',
  viewer: process.env.SLINT_VIEWER ?? 'slint-viewer',
  server: process.env.SLINT_LSP ?? 'slint-lsp',
  compiler: process.env.SLINT_COMPILER ?? 'slint-compiler',
}

const previews = [
  { name: 'mosaic', title: 'Mosaic', at: 'mosaic', command: [programs.mosaic, 'run', '.'] },
  // Without a setting the viewer takes Skia, which paints with OpenGL. That is software here, so its software renderer is tried too.
  { name: 'slint', title: 'Slint', at: 'slint', command: [programs.viewer, '--auto-reload', '.'] },
  { name: 'slint-software', title: 'Slint, software renderer', at: 'slint', command: [programs.viewer, '--auto-reload', '.'], env: { SLINT_BACKEND: 'winit-software' } },
]

const servers = [
  { name: 'mosaic', title: 'Mosaic', at: 'mosaic', command: [programs.mosaic, 'lsp'] },
  { name: 'slint', title: 'Slint', at: 'slint', command: [programs.server] },
]

/** What has to be said beside the numbers. Rounds can only be added to those that were taken with the same. */
const version = (program) => /\S+ (version )?\d+(\.\d+)+/.exec(spawnSync(program, ['--version'], { encoding: 'utf8' }).stdout)?.[0]
const versions = [programs.mosaic, programs.viewer, 'rustc', 'clang'].map(version).filter(Boolean)
const taken_with = `${cpus()[0].model}, ${availableParallelism()} of ${cpus().length} threads${getPriority() > 0 ? ' at low priority' : ''}, ${versions.join(', ')}${note ? `, ${note}` : ''}`

/** What was measured, for each part: the rounds, the samples, and what went wrong. Other parts in the file stay there. */
const before = out && existsSync(out) ? JSON.parse(readFileSync(out, 'utf8')) : {}
const results = before.components === plan.count ? before : { components: plan.count, parts: {} }

/** From the start of the program to its picture, then from saving a file to the new picture, for two files. */
async function preview({ name, at, command, env }, put, isTrial) {
  const { folder, end, common } = plan[at]
  const cwd = join(base, folder)
  const keep = (screen, what) => pictures && isTrial && screen.save(join(pictures, `${[name, plan.count, ...what].join('-')}.ppm`))
  await shown(command, { cwd, env }, async (screen, child, began) => {
    const start = await screen.watch(began, child)
    put('start to the window', start.first)
    put('start to the picture', start.complete)
    keep(screen, [])
    const first = screen.last
    await idle(child.pid)
    put('memory after the start', memory(child.pid))
    for (const [what, short, step] of [['a component at the end', 'end', end], ['the one that others use', 'common', common]]) {
      const there = await screen.watch(change(cwd, step), child)
      keep(screen, [short])
      await idle(child.pid)
      const back = await screen.watch(take_back(cwd, step), child)
      put(`saved to the picture, ${what}`, there.complete)
      put(`saved to the picture, ${what}`, back.complete)
      put(`pixels that change, ${what}`, there.changed)
      const wrong = screen.difference(first, screen.last)
      if (wrong) throw new Error(`${wrong} pixels are different after the change was taken back`)
      await idle(child.pid)
    }
    put('memory after four changes', memory(child.pid))
  })
}

/** Whether one of these problems is a mistake that is about `says`. */
const has = (problems, says) => problems.some(({ message, severity }) => (severity ?? 1) === 1 && message.includes(says))

/** What an editor asks while somebody works, one thing after the other. */
async function editor({ at, command }, put) {
  const { folder, language, end, typo, common_typo, elsewhere, complete, rename, definition, hidden } = plan[at]
  const cwd = join(base, folder)
  // Someone made a mistake in a file that nobody opens here.
  change(cwd, hidden)
  const client = new Client(command, cwd)
  const rest = () => idle(client.process.pid, 500)
  try {
    const wrong = client.heard((uri, problems) => uri === client.uri(hidden.file) && has(problems, hidden.says)).then((at) => at - client.began, () => null)
    await client.begin()
    client.open(end.file, language)
    for (;;) {
      const { result, at } = await client.ask('textDocument/definition', client.at(definition.file, definition.text, definition.skip))
      const [found] = [result ?? []].flat()
      if (found) {
        if (!(found.targetUri ?? found.uri).endsWith(definition.target)) throw new Error(`the definition isn't in ${found.targetUri ?? found.uri}`)
        put('opened to the first definition', at - client.began)
        break
      }
      await new Promise((resolve) => setTimeout(resolve, 5))
    }
    const known = await wrong
    if (known === null) put('mistakes in files that nobody opened', 'not said')
    else put('opened to all mistakes of the project', known)
    take_back(cwd, hidden)
    client.tell('workspace/didChangeWatchedFiles', { changes: [{ uri: client.uri(hidden.file), type: 2 }] })
    await rest()

    const began = now()
    const again = await client.ask('textDocument/definition', client.at(definition.file, definition.text, definition.skip))
    put('to a definition', again.at - began)

    for (const [what, { file, from, to, says, other = file }] of [
      ['in a component at the end', typo],
      ['in the one that others use', common_typo],
      ['in a file that uses the changed one', elsewhere],
    ]) {
      if (!client.texts.has(file)) client.open(file, language)
      await rest()
      const is_there = client.heard((uri, problems) => uri === client.uri(other) && has(problems, says), 30_000).catch(() => null)
      const pressed = now()
      client.change(file, from, to)
      const said = await is_there
      put(`a key to its problem, ${what}`, said === null ? 'not said' : said - pressed)
      await rest()
      const is_gone = client.heard((uri, problems) => uri === client.uri(other) && !has(problems, says), 30_000).catch(() => null)
      const corrected = now()
      client.change(file, to, from)
      if (said !== null) {
        const gone = await is_gone
        put(`a key until the problem is gone, ${what}`, gone === null ? 'not said' : gone - corrected)
      }
      await rest()
    }

    client.open(complete.file, language)
    await rest()
    const typed = now()
    client.change(complete.file, complete.from, complete.to)
    const { result: list, at: listed } = await client.ask('textDocument/completion', { ...client.at(complete.file, complete.to, complete.skip), context: { triggerKind: 2, triggerCharacter: '.' } })
    const labels = (Array.isArray(list) ? list : (list?.items ?? [])).map(({ label }) => label)
    const missing = complete.finds.filter((name) => !labels.includes(name))
    if (missing.length) throw new Error(`the completion has no ${missing.join(', ')}, but ${labels.slice(0, 12).join(', ')}`)
    put('completion after a dot', listed - typed)
    client.change(complete.file, complete.to, complete.from)
    await rest()

    client.open(rename.file, language)
    await rest()
    const asked = now()
    const renamed = await client.ask('textDocument/rename', { ...client.at(rename.file, rename.text, rename.skip), newName: rename.to })
    const changes = renamed.result?.documentChanges ?? Object.entries(renamed.result?.changes ?? {}).map(([uri, edits]) => ({ textDocument: { uri }, edits }))
    put('renaming a property', renamed.at - asked)
    if (changes.length !== rename.files) throw new Error(`renaming changes ${changes.length} files, but the name is in ${rename.files}`)
    put('files that it changes', changes.length)
    put('places that it changes', changes.reduce((sum, { edits }) => sum + edits.length, 0))
    await rest()
    put('memory', memory(client.process.pid))
  } catch (e) {
    throw new Error(`${e.message}${client.said && `\n${client.said.trim()}`}`)
  } finally {
    await client.end()
  }
}

/** After each turn, so that nothing is lost when somebody stops this. */
function save(result) {
  result.date = new Date().toISOString()
  if (out) writeFileSync(out, `${JSON.stringify(results, null, 2)}\n`)
}

/** Every tool once in each round, in another order each time. The first turn of each only fills the caches, and looks whether all is well. */
async function turns(part, { tools, run }) {
  const result = (adds && results.parts[part]) || { taken_with, rounds: {}, samples: {} }
  if (result.taken_with !== taken_with) {
    console.error(`${part}: the rounds that are there were taken with ${result.taken_with}, but now it is ${taken_with}. Without --add it begins anew`)
    process.exit(1)
  }
  results.parts[part] = result
  result.failed = {}
  for (let round = 0; round <= rounds; round++) {
    for (const { name, title, ...tool } of shuffled(tools)) {
      if (result.failed[name]) continue
      const found = []
      try {
        await run({ name, ...tool }, (what, value) => found.push([what, value]), !round)
      } catch (e) {
        // What can't be measured is said below the table, and the others go on. The numbers before it are true all the same.
        result.failed[name] = `${found.length ? `after "${found.at(-1)[0]}", ` : ''}${e.message}`
        console.error(`${part}: ${title}: ${result.failed[name]}`)
        take_all_back()
      }
      if (!round) continue
      for (const [what, value] of found) ((result.samples[what] ??= {})[name] ??= []).push(value)
      result.rounds[name] = (result.rounds[name] ?? 0) + (result.failed[name] ? 0 : 1)
      save(result)
    }
    if (round) console.error(`${part}: round ${round} of ${rounds}`)
  }
  save(result)
  compare(part, result, tools)
  console.log(`\n${result.taken_with}, ${result.date.slice(0, 10)}, \`node measure.mjs <folder> ${part}${rounds === 10 ? '' : ` --rounds ${rounds}`}\``)
}

const parts = {
  preview: { tools: previews, run: preview },
  editor: { tools: servers, run: editor },
  ...builds(base, plan, programs, pictures),
}
// Then what this has changed and started is put in order, as at every end.
for (const signal of ['SIGINT', 'SIGTERM', 'SIGHUP']) process.on(signal, () => process.exit(1))
console.log(`${plan.count} components`)
for (const [part, { tools, run }] of Object.entries(parts)) {
  if (!wanted.length || wanted.includes(part)) await turns(part, { tools: tools.filter(({ name }) => !only || only.includes(name)), run })
}
