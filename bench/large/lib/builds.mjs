// What people wait for between a change and a program: Cargo with Slint's compiler in the build script, and
// Mosaic's generator for C with a C compiler.

import { spawn } from 'node:child_process'
import { existsSync, mkdirSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { now } from './client.mjs'
import { Screen } from './screen.mjs'

/** Runs a command to its end, and gives its time in ms and the most memory that it had itself, in MB. */
export async function run(command, options = {}) {
  const env = { ...process.env, ...options.env }
  // Settings of whoever runs this. People build with those that Cargo has by itself.
  for (const name of Object.keys(env)) if (/^CARGO_(PROFILE_|INCREMENTAL|ENCODED_)|^RUSTFLAGS$/.test(name)) delete env[name]
  const began = now()
  const child = spawn(command[0], command.slice(1), { ...options, env, stdio: ['ignore', 'pipe', 'pipe'] })
  let said = ''
  for (const stream of [child.stdout, child.stderr]) stream.on('data', (part) => (said = (said + part).slice(-20_000)))
  let most = 0
  const look = setInterval(() => {
    try {
      most = Number(/^VmHWM:\s+(\d+)/m.exec(readFileSync(`/proc/${child.pid}/status`, 'utf8'))[1])
    } catch {}
  }, 5)
  try {
    const { code, at } = await new Promise((resolve, reject) => {
      child.on('error', reject)
      child.on('exit', (code, signal) => resolve({ code: signal ?? code, at: now() }))
    })
    if (code !== 0) {
      const why = said.split('\n').filter((line) => /error|memory|signal/i.test(line)).slice(0, 3)
      throw new Error(`\`${command.join(' ')}\` ended with ${code}: ${why.join(' ') || said.slice(-300)}`)
    }
    return { time: at - began, most: most / 1024 }
  } finally {
    clearInterval(look)
  }
}

/** What a program shows in its window. */
async function look(program, picture) {
  const screen = await Screen.open(1200, 800)
  const child = spawn(program, [], { env: screen.env, stdio: 'ignore' })
  try {
    await screen.watch(now(), child, { limit: 60_000 })
    if (picture) screen.save(picture)
    return screen.last
  } finally {
    child.kill('SIGKILL')
    screen.close()
  }
}

/** Slint's way with Rust. Its `live` is what its guide recommends while one writes: the program has the interpreter in it. */
function cargo(base, name, { live = false } = {}) {
  const target = join(base, 'build', name)
  const options = { cwd: join(base, 'slint'), env: { CARGO_TARGET_DIR: target, ...(live && { SLINT_LIVE_PREVIEW: '1' }) } }
  const features = live ? ['--features', 'slint/live-preview'] : []
  const profile = (isRelease) => (isRelease ? ['--release'] : [])
  return {
    prepare: () => run(['cargo', 'fetch'], options),
    make: (isRelease) => run(['cargo', 'build', ...profile(isRelease), ...features], options),
    clean: (isRelease) => run(['cargo', 'clean', '-p', 'ledger', ...profile(isRelease)], options),
    empty: () => rmSync(target, { recursive: true, force: true }),
    program: (isRelease) => join(target, isRelease ? 'release' : 'debug', 'ledger'),
  }
}

/** Mosaic's way with C. ../make does what `mosaic build` will do. */
function maker(base) {
  const cache = join(base, 'build', 'mosaic-cache')
  const libraries = join(base, 'build', 'mosaic-libraries')
  const program = (isRelease) => join(base, 'build', isRelease ? 'mosaic-release' : 'mosaic')
  const command = [process.env.MOSAIC_MAKE ?? 'mosaic-large-make', join(base, 'mosaic')]
  const options = { env: { CARGO_TARGET_DIR: libraries } }
  return {
    prepare: () => mkdirSync(join(base, 'build'), { recursive: true }),
    make: (isRelease) => run([...command, program(isRelease), cache, ...(isRelease ? ['--release'] : [])], options),
    clean: () => readdirSync(cache).filter((name) => !name.endsWith('.library.a')).forEach((name) => rmSync(join(cache, name), { recursive: true })),
    empty: () => [cache, libraries].forEach((folder) => rmSync(folder, { recursive: true, force: true })),
    program,
  }
}

export function builds(base, plan, programs, pictures) {
  const picture = (name) => pictures && join(pictures, `${name}-${plan.count}.ppm`)
  const slint = { cwd: join(base, 'slint') }
  const ways = [
    { name: 'mosaic', title: 'Mosaic', at: 'mosaic', way: maker(base) },
    { name: 'slint', title: 'Slint', at: 'slint', way: cargo(base, 'slint') },
    { name: 'slint-live', title: 'Slint with its live preview', at: 'slint', way: cargo(base, 'slint-live', { live: true }) },
  ]

  /**
   * For development: from nothing but the libraries, and after a change of one line in two files. The turn that isn't counted looks
   * whether the program shows these changes, unless it was there before: then somebody only wants more rounds.
   */
  async function develop({ name, at, way }, put, isTrial) {
    const { end, common } = plan[at]
    const changes = [['a component at the end', end], ['the one that others use', common]]
    const texts = new Map([end, common].map(({ file }) => [file, readFileSync(join(base, at, file), 'utf8')]))
    const program = way.program(false)
    let first
    if (isTrial) {
      const is_there = existsSync(program)
      await way.prepare()
      await way.make(false)
      if (is_there) return
      first = await look(program, picture(`${name}-built`))
    } else {
      await way.clean(false)
      put('from nothing but the libraries', (await way.make(false)).time)
    }
    try {
      for (const [what, { file, from, to }] of changes) {
        writeFileSync(join(base, at, file), texts.get(file).replace(from, to))
        put(`after one changed line, ${what}`, (await way.make(false)).time)
        if (isTrial && first.equals(await look(program))) throw new Error(`the program doesn't show the change of ${file}`)
        writeFileSync(join(base, at, file), texts.get(file))
        // The next change is one to what was there at first.
        await way.make(false)
      }
    } finally {
      for (const [file, text] of texts) writeFileSync(join(base, at, file), text)
    }
  }

  async function release({ name, way }, put, isTrial) {
    const program = way.program(true)
    if (isTrial) {
      const is_there = existsSync(program)
      await way.prepare()
      await way.make(true)
      if (!is_there) await look(program, picture(`${name}-release`))
      return
    }
    await way.clean(true)
    put('from nothing but the libraries', (await way.make(true)).time)
    put('size of the program in MB', statSync(program).size / 1e6)
  }

  /** What somebody waits for once. Everything is downloaded before. */
  async function libraries({ way }, put, isTrial) {
    if (isTrial) return way.prepare()
    way.empty()
    put('from nothing at all, for development', (await way.make(false)).time)
  }

  /** The compilers alone, without anything that makes a program of what they write. */
  async function alone({ command, options }, put) {
    const { time, most } = await run(command, options)
    put('time', time)
    put('memory at most', most)
  }

  return {
    check: {
      tools: [
        { name: 'mosaic', title: '`mosaic check`', command: [programs.mosaic, 'check', join(base, 'mosaic')] },
        { name: 'slint', title: '`slint-viewer --check`', command: [programs.viewer, '--check', '.'], options: slint },
        { name: 'slint-compiler', title: '`slint-compiler -f cpp`', command: [programs.compiler, '-f', 'cpp', '-o', '/dev/null', '.'], options: slint },
      ],
      run: alone,
    },
    build: { tools: ways, run: develop },
    release: { tools: ways.filter(({ name }) => name !== 'slint-live'), run: release },
    libraries: { tools: ways, run: libraries },
  }
}
