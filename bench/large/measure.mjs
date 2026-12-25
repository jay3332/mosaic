#!/usr/bin/env node
// Measures how Mosaic's and Slint's tools do with the programs of generate.mjs:
//
//   node bench/large/measure.mjs <folder> [preview] [editor] [build] [--rounds 10] [--out results.json]
//
// README.md says what is measured, and which programs this needs.

import { spawn } from 'node:child_process'
import { closeSync, openSync, readFileSync, writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { Client, now } from './lib/client.mjs'
import { is_alive, memory, Screen } from './lib/screen.mjs'
import { builds } from './lib/builds.mjs'
import { compare, shuffled } from './lib/numbers.mjs'

const words = process.argv.slice(2)
const option = (name, otherwise) => {
  const at = words.indexOf(`--${name}`)
  return at < 0 ? otherwise : words.splice(at, 2)[1]
}
const rounds = Number(option('rounds', 10))
const out = option('out')
const only = option('only')?.split(',')
const pictures = option('pictures')
const [folder, ...wanted] = words
if (!folder) {
  console.error('usage: node measure.mjs <folder> [preview] [editor] [build] [--rounds 10] [--only mosaic,slint] [--out results.json] [--pictures folder]')
  process.exit(1)
}
const does = (part) => !wanted.length || wanted.includes(part)
const base = resolve(folder)
const plan = JSON.parse(readFileSync(join(base, 'plan.json'), 'utf8'))
const chosen = (list) => list.filter(({ name }) => !only || only.includes(name))
const wait = (ms) => new Promise((resolve) => setTimeout(resolve, ms))

const programs = {
  mosaic: process.env.MOSAIC ?? 'mosaic',
  viewer: process.env.SLINT_VIEWER ?? 'slint-viewer',
  server: process.env.SLINT_LSP ?? 'slint-lsp',
}

const previews = chosen([
  { name: 'mosaic', title: 'Mosaic', at: 'mosaic', command: [programs.mosaic, 'run', '.'] },
  // Without a setting the viewer takes femtovg, which paints with OpenGL. That is software here, so its software renderer is tried too.
  { name: 'slint', title: 'Slint', at: 'slint', command: [programs.viewer, '--auto-reload', '.'] },
  { name: 'slint-software', title: 'Slint, software renderer', at: 'slint', command: [programs.viewer, '--auto-reload', '.'], env: { SLINT_BACKEND: 'winit-software' } },
])

const servers = chosen([
  { name: 'mosaic', title: 'Mosaic', at: 'mosaic', command: [programs.mosaic, 'lsp'] },
  { name: 'slint', title: 'Slint', at: 'slint', command: [programs.server] },
])

const samples = {}
const note = (part, name, what, value) => (((samples[part] ??= {})[what] ??= {})[name] ??= []).push(value)

/** Changes a file as an editor does it when it saves, and gives the time just before. */
function save(file, text) {
  const began = now()
  writeFileSync(file, text)
  return began
}

/** From the start of the program to its picture, then from saving a file to the new picture, for two files. */
async function preview(tool, isTrial) {
  const steps = plan[tool.at]
  const at = join(base, steps.folder)
  const texts = new Map([steps.end, steps.common].map(({ file }) => [file, readFileSync(join(at, file), 'utf8')]))
  const screen = await Screen.open(1200, 800)
  const said = openSync(join(screen.folder, 'said'), 'w')
  let child
  try {
    const began = now()
    child = spawn(tool.command[0], tool.command.slice(1), { cwd: at, env: { ...screen.env, ...tool.env }, stdio: ['ignore', said, said] })
    const alive = () => is_alive(child.pid)
    const put = (what, value) => isTrial || note('preview', tool.name, what, value)
    // A window that is only one color isn't the program yet.
    const start = screen.watch(began, { alive, quiet: 1500 })
    put('start to something in the window', start.first)
    put('start to the picture', start.complete)
    if (pictures && isTrial) screen.save(join(pictures, `${tool.name}-${plan.count}.ppm`))
    const first = Buffer.from(screen.last)
    await wait(2000)
    put('memory after the start', memory(child.pid))
    for (const [what, { file, from, to }] of [['a component at the end', steps.end], ['the one that others use', steps.common]]) {
      const text = texts.get(file)
      const there = screen.watch(save(join(at, file), text.replace(from, to)), { alive })
      if (pictures && isTrial) screen.save(join(pictures, `${tool.name}-${plan.count}-${what.split(' ').at(-1)}.ppm`))
      const back = screen.watch(save(join(at, file), text), { alive })
      put(`saved to the picture, ${what}`, there.complete)
      put(`saved to the picture, ${what}`, back.complete)
      put(`pixels that change, ${what}`, there.changed)
      const wrong = screen.difference(first, screen.last)
      if (wrong) throw new Error(`${wrong} pixels are different after the change was taken back`)
    }
    put('memory after four changes', memory(child.pid))
  } catch (e) {
    const log = readFileSync(join(screen.folder, 'said'), 'utf8').trim()
    throw new Error(`${tool.title}: ${e.message}${log && `\n${log.slice(-2000)}`}`)
  } finally {
    for (const [file, text] of texts) writeFileSync(join(at, file), text)
    if (child?.exitCode === null && child.signalCode === null) {
      const gone = new Promise((resolve) => child.once('exit', resolve))
      child.kill('SIGKILL')
      await gone
    }
    closeSync(said)
    screen.close()
  }
}

const has = (problems, says) => problems.some(({ message, severity }) => (severity ?? 1) === 1 && message.includes(says))
/** How long a server has nothing to do before the next question, so that no question waits for the one before. */
const pause = 700

async function editor(tool, isTrial) {
  const steps = plan[tool.at]
  const at = join(base, steps.folder)
  const put = (what, value) => isTrial || note('editor', tool.name, what, value)
  const { end, typo, common_typo, elsewhere, complete, rename, definition, hidden } = steps
  const hiding = readFileSync(join(at, hidden.file), 'utf8')
  // Someone made a mistake in a file that nobody opens here.
  writeFileSync(join(at, hidden.file), hiding.replace(hidden.from, hidden.to))
  const client = new Client(tool.command, at)
  try {
    const wrong = client.heard((uri, problems) => uri === client.uri(hidden.file) && has(problems, hidden.says)).then((at) => at - client.began, () => null)
    await client.begin()
    client.open(end.file, steps.language)
    for (;;) {
      const { result, at } = await client.ask('textDocument/definition', client.at(definition.file, definition.text, definition.skip))
      const [found] = [result ?? []].flat()
      if (found) {
        if (!(found.targetUri ?? found.uri).endsWith(definition.target)) throw new Error(`the definition isn't in ${found.targetUri ?? found.uri}`)
        put('opened to the first definition', at - client.began)
        break
      }
      await wait(5)
    }
    const known = await wrong
    if (known === null) put('mistakes in files that nobody opened', 'not said')
    else put('opened to all mistakes of the project', known)
    writeFileSync(join(at, hidden.file), hiding)
    client.tell('workspace/didChangeWatchedFiles', { changes: [{ uri: client.uri(hidden.file), type: 2 }] })
    await wait(2 * pause)

    const began = now()
    const again = await client.ask('textDocument/definition', client.at(definition.file, definition.text, definition.skip))
    put('to a definition', again.at - began)

    for (const [what, { file, from, to, says, other = file }] of [
      ['in a component at the end', typo],
      ['in the one that others use', common_typo],
      ['in a file that uses the changed one', elsewhere],
    ]) {
      if (!client.texts.has(file)) client.open(file, steps.language)
      await wait(pause)
      const is_there = client.heard((uri, problems) => uri === client.uri(other) && has(problems, says), 30_000).catch(() => null)
      const pressed = now()
      client.change(file, from, to)
      const said = await is_there
      put(`a key to its problem, ${what}`, said === null ? 'not said' : said - pressed)
      await wait(pause)
      const is_gone = client.heard((uri, problems) => uri === client.uri(other) && !has(problems, says), 30_000).catch(() => null)
      const corrected = now()
      client.change(file, to, from)
      if (said !== null) {
        const gone = await is_gone
        put(`a key until the problem is gone, ${what}`, gone === null ? 'not said' : gone - corrected)
      }
      await wait(pause)
    }

    client.open(complete.file, steps.language)
    await wait(pause)
    const typed = now()
    client.change(complete.file, complete.from, complete.to)
    const { result: list, at: listed } = await client.ask('textDocument/completion', { ...client.at(complete.file, complete.to, complete.skip), context: { triggerKind: 2, triggerCharacter: '.' } })
    const labels = (Array.isArray(list) ? list : (list?.items ?? [])).map(({ label }) => label)
    const missing = complete.finds.filter((name) => !labels.includes(name))
    if (missing.length) throw new Error(`the completion has no ${missing.join(', ')}, but ${labels.slice(0, 12).join(', ')}`)
    put('completion after a dot', listed - typed)
    client.change(complete.file, complete.to, complete.from)
    await wait(pause)

    client.open(rename.file, steps.language)
    await wait(pause)
    const asked = now()
    const renamed = await client.ask('textDocument/rename', { ...client.at(rename.file, rename.text, rename.skip), newName: rename.to })
    const changes = renamed.result?.documentChanges ?? Object.entries(renamed.result?.changes ?? {}).map(([uri, edits]) => ({ textDocument: { uri }, edits }))
    put('renaming a property', renamed.at - asked)
    put('files that it changes', changes.length)
    put('places that it changes', changes.reduce((sum, { edits }) => sum + edits.length, 0))
    await wait(2 * pause)
    put('memory', memory(client.process.pid))
  } catch (e) {
    throw new Error(`${tool.title}: ${e.message}${client.said && `\n${client.said.trim()}`}`)
  } finally {
    writeFileSync(join(at, hidden.file), hiding)
    await client.end()
  }
}

/** Every tool once in each round, in another order each time. The first turn of each only fills the caches. */
async function turns(part, tools, run) {
  for (let round = 0; round <= rounds; round++) {
    for (const tool of shuffled(tools)) {
      if (tool.failed) continue
      try {
        await run(tool, round === 0)
      } catch (e) {
        // What can't be measured is said in the table, and the others go on.
        tool.failed = true
        ;((samples.failed ??= {})[part] ??= {})[tool.name] = e.message
        console.error(`${part}: ${e.message}`)
      }
    }
    if (round) console.error(`${part}: round ${round} of ${rounds}`)
  }
  compare(part, samples[part] ?? {}, tools, samples.failed?.[part])
}

console.log(`${plan.count} components, ${rounds} rounds, ${new Date().toISOString().slice(0, 10)}`)
if (does('preview')) await turns('preview', previews, preview)
if (does('editor')) await turns('editor', servers, editor)
if (does('build')) await turns('build', chosen(builds(base, plan, programs, pictures)), (tool, isTrial) => tool.run((what, value) => isTrial || note('build', tool.name, what, value), isTrial))
if (out) writeFileSync(out, `${JSON.stringify({ count: plan.count, rounds, date: new Date().toISOString(), samples }, null, 2)}\n`)
