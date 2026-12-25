// Native programs from the generated sources: what people wait for between a change and a program.

import { spawn } from 'node:child_process'
import { existsSync, mkdirSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { now } from './client.mjs'
import { is_alive, Screen } from './screen.mjs'

/** Without the settings of whoever runs this, since people build with those that Cargo has by itself. */
function plain() {
  const env = { ...process.env }
  for (const name of Object.keys(env)) {
    if (/^CARGO_(PROFILE_|INCREMENTAL|BUILD_|TARGET_)|^RUSTFLAGS$|^SLINT_/.test(name)) delete env[name]
  }
  return env
}

/** Runs a command to its end and gives the time in ms. */
async function run(command, options = {}) {
  const began = now()
  const child = spawn(command[0], command.slice(1), { ...options, env: { ...plain(), ...options.env }, stdio: ['ignore', 'pipe', 'pipe'] })
  let said = ''
  for (const stream of [child.stdout, child.stderr]) stream.on('data', (part) => (said = (said + part).slice(-20_000)))
  const code = await new Promise((resolve, reject) => {
    child.on('error', reject)
    child.on('exit', (code, signal) => resolve(signal ?? code))
  })
  const took = now() - began
  if (code !== 0) {
    const why = said.split('\n').filter((line) => /error|memory|signal|Killed/i.test(line)).slice(0, 3).join(' ')
    throw new Error(`\`${command.join(' ')}\` ended with ${code}: ${why || said.slice(-300)}`)
  }
  return took
}

/** Starts a program to see whether it shows something, and keeps the picture. */
async function look(program, picture) {
  const screen = await Screen.open(1200, 800)
  const child = spawn(program, [], { env: screen.env, stdio: 'ignore' })
  try {
    screen.watch(now(), { alive: () => is_alive(child.pid), quiet: 1500, limit: 60_000 })
    if (picture) screen.save(picture)
  } finally {
    child.kill('SIGKILL')
    screen.close()
  }
}

export function builds(base, plan, programs, pictures) {
  const made = join(base, 'build')
  const full = Number(process.env.FULL_ROUNDS ?? 3)

  /** The same steps for both: `make` builds, `clean` takes away what was made of the program, and `empty` everything. */
  const steps = ({ name, at, make, clean, empty, program }) => {
    let round = 0
    return async (put, isTrial) => {
      const { end, common } = plan[at]
      const texts = new Map([end, common].map(({ file }) => [file, readFileSync(join(base, at, file), 'utf8')]))
      const edit = ({ file, from, to }) => writeFileSync(join(base, at, file), texts.get(file).replace(from, to))
      mkdirSync(made, { recursive: true })
      try {
        if (round < full) {
          empty()
          put('from nothing, with all libraries, for development', await make(false))
          if (isTrial) await look(program(false), pictures && join(pictures, `${name}-${plan.count}-built.ppm`))
        }
        round++
        if (existsSync(program(false))) clean(false)
        put('from nothing, the libraries are there', await make(false))
        edit(end)
        put('after one changed line, a component at the end', await make(false))
        edit(common)
        put('after one changed line, the one that others use', await make(false))
        for (const [file, text] of texts) writeFileSync(join(base, at, file), text)
        // The libraries for release are made in the first turn, which isn't counted.
        if (isTrial) await make(true)
        clean(true)
        put('for release, the libraries are there', await make(true))
        put('size of the program for release in MB', statSync(program(true)).size / 1e6)
        if (isTrial) await look(program(true), pictures && join(pictures, `${name}-${plan.count}-release.ppm`))
      } finally {
        for (const [file, text] of texts) writeFileSync(join(base, at, file), text)
      }
    }
  }

  const cargo = (name, more = [], env = {}) => {
    const target = join(made, name)
    const options = { cwd: join(base, 'slint'), env: { ...env, CARGO_TARGET_DIR: target } }
    const profile = (isRelease) => (isRelease ? ['--release'] : [])
    return {
      name,
      at: 'slint',
      make: (isRelease) => run(['cargo', 'build', ...profile(isRelease), ...more], options),
      clean: (isRelease) => {
        // `cargo clean -p` takes away the libraries of the build script, too, so this does it by hand.
        const folder = join(target, isRelease ? 'release' : 'debug')
        const own = (at) => existsSync(at) && readdirSync(at).filter((entry) => /^(lib)?ledger/.test(entry)).forEach((entry) => rmSync(join(at, entry), { recursive: true }))
        for (const part of ['.', 'deps', 'build', 'incremental', '.fingerprint']) own(join(folder, part))
      },
      empty: () => rmSync(target, { recursive: true, force: true }),
      program: (isRelease) => join(target, isRelease ? 'release' : 'debug', 'ledger'),
    }
  }

  const cache = join(made, 'mosaic')
  const ledger = (isRelease) => join(made, isRelease ? 'ledger-release' : 'ledger')
  const mosaic = {
    name: 'mosaic',
    at: 'mosaic',
    make: (isRelease) => run([process.env.MOSAIC_MAKE ?? 'mosaic-large-make', join(base, 'mosaic'), ledger(isRelease), cache, ...(isRelease ? ['--release'] : [])], { env: { CARGO_TARGET_DIR: join(made, 'mosaic-library') } }),
    clean: () => {
      for (const file of readdirSync(cache)) if (!file.includes('library')) rmSync(join(cache, file), { recursive: true })
    },
    empty: () => [cache, join(made, 'mosaic-library')].forEach((folder) => rmSync(folder, { recursive: true, force: true })),
    program: ledger,
  }

  const alone = (command, options) => async (put) => put('the compiler alone', await run(command, options))
  const slint = join(base, 'slint')
  return [
    { name: 'mosaic', title: 'Mosaic, through C', run: steps(mosaic) },
    { name: 'slint', title: 'Slint, through Rust', run: steps(cargo('slint')) },
    // What its guide says for the time of development: the program has the interpreter in it.
    { name: 'slint-live', title: 'Slint with its live preview', run: steps(cargo('slint-live', ['--features', 'slint/live-preview'], { SLINT_LIVE_PREVIEW: '1' })) },
    { name: 'mosaic-check', title: '`mosaic check`', run: alone([programs.mosaic, 'check', join(base, 'mosaic')]) },
    { name: 'slint-check', title: '`slint-viewer --check`', run: alone([programs.viewer, '--check', '.'], { cwd: slint }) },
    { name: 'slint-compiler', title: '`slint-compiler -f cpp`', run: alone([process.env.SLINT_COMPILER ?? 'slint-compiler', '-f', 'cpp', '-o', '/dev/null', '.'], { cwd: slint }) },
  ]
}
