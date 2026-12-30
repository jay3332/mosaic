// Changes of the generated files. Those that are left are taken back at the end, also when somebody stops this program.

import { readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { now } from './client.mjs'

/** The texts of changed files, as they were. */
const before = new Map()

/** Writes a file anew, as VS Code does it when somebody saves, and gives the time just before. */
function save(path, text) {
  const began = now()
  writeFileSync(path, text)
  return began
}

/** Makes a change of plan.json, and gives the time. */
export function change(folder, { file, from, to }) {
  const path = join(folder, file)
  const text = readFileSync(path, 'utf8')
  if (!text.includes(from)) throw new Error(`there is no "${from}" in ${path}. Write the program again with generate.mjs`)
  if (!before.has(path)) before.set(path, text)
  return save(path, text.replace(from, to))
}

/** Takes it back, and gives the time. */
export function take_back(folder, { file }) {
  const path = join(folder, file)
  const text = before.get(path)
  before.delete(path)
  return save(path, text)
}

export function take_all_back() {
  before.forEach((text, path) => writeFileSync(path, text))
  before.clear()
}

process.on('exit', take_all_back)
