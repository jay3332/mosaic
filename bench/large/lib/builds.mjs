// What people wait for between a change and a program: Cargo with Slint's compiler in the build script, and `mosaic build`,
// which writes C and calls a C compiler.

import { execFileSync, spawn } from 'node:child_process'
import { existsSync, readdirSync, readFileSync, rmSync, statSync } from 'node:fs'
import { join } from 'node:path'
import { change, take_back } from './changes.mjs'
import { now } from './client.mjs'
import { idle, shown } from './screen.mjs'

/** Runs a command to its end, and gives its time in ms and the most memory that it had itself, in MB. */
export async function run(command, options = {}) {
  const env = { ...process.env }
  // Settings of whoever runs this. People build with those that Cargo has by itself.
  for (const name of Object.keys(env)) if (/^CARGO_(PROFILE_|INCREMENTAL|ENCODED_)|^RUSTFLAGS$/.test(name)) delete env[name]
  Object.assign(env, options.env)
  const began = now()
  const child = spawn(command[0], command.slice(1), { stdio: ['ignore', 'pipe', 'pipe'], ...options, env })
  let said = ''
  for (const stream of [child.stdout, child.stderr]) stream?.on('data', (part) => (said = (said + part).slice(-20_000)))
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
const look = (program, picture) => shown([program], {}, async (screen, child, began) => {
  await screen.watch(began, child)
  if (picture) screen.save(picture)
  return screen.last
})

/** What Rust calls this computer. */
const host = () => /^host: (.*)$/m.exec(execFileSync('rustc', ['-vV'], { encoding: 'utf8' }))[1]

/**
 * Slint's way with Rust. Its `live` is what its guide recommends while one writes: the program has the interpreter in it. `small` is as
 * small as it gets, also without tables for unwinding, which Mosaic's library doesn't have either.
 */
function cargo(base, { live = false, small = false } = {}) {
  const target = join(base, 'build', live ? 'slint-live' : small ? 'slint-small' : 'slint')
  const options = { cwd: join(base, 'slint'), env: { CARGO_TARGET_DIR: target, ...(live && { SLINT_LIVE_PREVIEW: '1' }), ...(small && { RUSTFLAGS: '-Cforce-unwind-tables=no' }) } }
  const features = live ? ['--features', 'slint/live-preview'] : small ? ['--no-default-features', '--features', 'least'] : []
  const release = small ? 'small' : 'release'
  // Flags for the compiler only stay away from build scripts if the system is named.
  const profile = (isRelease) => ['--profile', isRelease ? release : 'dev', ...(small ? ['--target', host()] : [])]
  return {
    live,
    prepare: () => run(['cargo', 'fetch'], options),
    make: (isRelease) => run(['cargo', 'build', ...profile(isRelease), ...features], options),
    clean: (isRelease) => run(['cargo', 'clean', '-p', 'ledger', ...profile(isRelease)], options),
    empty: () => rmSync(target, { recursive: true, force: true }),
    program: (isRelease) => join(target, small ? host() : '', isRelease ? release : 'debug', 'ledger'),
  }
}

/** Mosaic's way: `mosaic build`, which keeps what it compiled in a folder for all programs of a person, here one of its own. */
function native(base, mosaic) {
  const cache = join(base, 'build', 'mosaic-cache')
  const libraries = join(base, 'build', 'mosaic-libraries')
  const folder = (isRelease) => join(base, 'build', isRelease ? 'mosaic-release' : 'mosaic')
  const options = { env: { MOSAIC_CACHE: cache, CARGO_TARGET_DIR: libraries } }
  return {
    prepare() {},
    // Nobody makes a package of Slint's program either, for which something would be downloaded.
    make: (isRelease) => run([mosaic, 'build', join(base, 'mosaic'), '--target', 'linux', '--offline', '--out', folder(isRelease), ...(isRelease ? [] : ['--develop'])], options),
    clean() {
      const kept = join(cache, 'build')
      for (const name of readdirSync(kept)) if (!name.endsWith('.library.a')) rmSync(join(kept, name), { recursive: true })
    },
    empty: () => [cache, libraries].forEach((folder) => rmSync(folder, { recursive: true, force: true })),
    program: (isRelease) => join(folder(isRelease), 'ledger'),
  }
}

export function builds(base, plan, programs, pictures) {
  const picture = (name) => pictures && join(pictures, `${name}-${plan.count}.ppm`)
  const mosaic = { name: 'mosaic', title: 'Mosaic', at: 'mosaic', way: native(base, programs.mosaic) }
  const slint = { name: 'slint', title: 'Slint', at: 'slint', way: cargo(base) }
  const live = { name: 'slint-live', title: 'Slint with its live preview', at: 'slint', way: cargo(base, { live: true }) }
  const small = { name: 'slint-small', title: 'Slint, as small as it gets', at: 'slint', way: cargo(base, { small: true }) }

  /**
   * For development: from nothing but the libraries, and after a change of one line in two files. The turn that isn't counted looks
   * whether the program shows these changes, unless it was there before: then somebody only wants more rounds.
   */
  async function develop({ name, at, way }, put, isTrial) {
    const { end, common } = plan[at]
    const cwd = join(base, at)
    const changes = [['a component at the end', end], ['the one that others use', common]]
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
    if (way.live) {
      // Nobody has to build it again: the program that runs takes the change in, as a preview does.
      return shown([program], {}, async (screen, child, began) => {
        await screen.watch(began, child)
        for (const [what, step] of changes) {
          for (const turn of [change, take_back]) {
            await idle(child.pid)
            put(`after one changed line, ${what}`, (await screen.watch(turn(cwd, step), child)).complete)
          }
        }
      })
    }
    for (const [what, step] of changes) {
      change(cwd, step)
      put(`after one changed line, ${what}`, (await way.make(false)).time)
      if (isTrial && first.equals(await look(program))) throw new Error(`the program doesn't show the change of ${step.file}`)
      take_back(cwd, step)
      // This isn't counted: Mosaic still has what it compiled before the change.
      await way.make(false)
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
        { name: 'mosaic-web', title: '`mosaic build --target web`', command: [programs.mosaic, 'build', join(base, 'mosaic'), '--target', 'web', '--develop', '--out', join(base, 'build', 'mosaic-web')] },
        { name: 'slint', title: '`slint-viewer --check`', command: [programs.viewer, '--check', '.'], options: { cwd: join(base, 'slint') } },
        { name: 'slint-compiler', title: '`slint-compiler -f cpp`', command: [programs.compiler, '-f', 'cpp', '-o', '/dev/null', '.'], options: { cwd: join(base, 'slint') } },
      ],
      run: alone,
    },
    build: { tools: [mosaic, slint, live], run: develop },
    release: { tools: [mosaic, slint, small], run: release },
    libraries: { tools: [mosaic, slint, live], run: libraries },
  }
}
