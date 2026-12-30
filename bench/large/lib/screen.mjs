// A private display whose pixels are a file, so that one can see when a picture is there. Both
// toolkits are looked at in the same way, and neither of them has to say that it is ready.

import { execFileSync, spawn } from 'node:child_process'
import { closeSync, existsSync, mkdtempSync, openSync, readFileSync, readSync, rmSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { tmpdir } from 'node:os'
import { randomBytes } from 'node:crypto'
import { now } from './client.mjs'

const nap = new Int32Array(new SharedArrayBuffer(4))
/** Waits for half a millisecond, which timers can't. Then everything else in this program has a turn. */
async function rest() {
  Atomics.wait(nap, 0, 0, 0.5)
  await new Promise(setImmediate)
}

/** The displays that are open. They end with this program, also when somebody stops it. */
const open = new Set()
process.on('exit', () => open.forEach((screen) => screen.close()))

/** Mesa's software for OpenGL, EGL and Vulkan, and nothing of the desktop of whoever runs this. */
function surroundings(folder) {
  const env = { ...process.env }
  for (const name of ['WAYLAND_DISPLAY', 'WAYLAND_SOCKET', 'AT_SPI_BUS_ADDRESS', 'SESSION_MANAGER', 'DBUS_SESSION_BUS_ADDRESS']) delete env[name]
  const set = (name, file) => existsSync(file) && (env[name] = file)
  set('__EGL_VENDOR_LIBRARY_FILENAMES', '/usr/share/glvnd/egl_vendor.d/50_mesa.json')
  set('VK_ICD_FILENAMES', '/usr/share/vulkan/icd.d/lvp_icd.x86_64.json')
  return {
    ...env,
    XDG_RUNTIME_DIR: folder,
    XDG_SESSION_TYPE: 'x11',
    LIBGL_ALWAYS_SOFTWARE: '1',
    GALLIUM_DRIVER: 'llvmpipe',
    __GLX_VENDOR_LIBRARY_NAME: 'mesa',
  }
}

export class Screen {
  /** A display as large as the window. It has no pointer that would be in the picture. */
  static async open(width, height, base = tmpdir()) {
    const screen = new Screen()
    open.add(screen)
    screen.folder = mkdtempSync(join(base, 'screen-'))
    const key = randomBytes(16).toString('hex')
    const keys = (name, display) => {
      const file = join(screen.folder, name)
      writeFileSync(file, '', { mode: 0o600 })
      execFileSync('xauth', ['-q', '-f', file, 'add', display, '.', key], { stdio: 'ignore' })
      return file
    }
    const program = process.env.XVFB ?? 'Xvfb'
    // Low numbers belong to people's own displays.
    let number = 0
    for (let turn = 0; turn < 20 && !number; turn++) {
      const wanted = 200 + Math.floor(Math.random() * 700)
      if (existsSync(`/tmp/.X${wanted}-lock`) || existsSync(`/tmp/.X11-unix/X${wanted}`)) continue
      const child = spawn(
        program,
        [`:${wanted}`, '-displayfd', '3', '-screen', '0', `${width}x${height}x24`, '-dpi', '96', '-fbdir', screen.folder, '-nocursor', '-nolisten', 'tcp', '-noreset', '-auth', keys('server.key', ':0')],
        { stdio: ['ignore', 'ignore', 'ignore', 'pipe'] },
      )
      number = await new Promise((resolve, reject) => {
        child.on('error', reject)
        child.on('exit', () => resolve(0))
        child.stdio[3].once('data', (text) => resolve(Number(String(text).trim())))
      })
      screen.server = child
    }
    if (!number) throw new Error(`${program} doesn't start`)
    screen.env = { ...surroundings(screen.folder), DISPLAY: `:${number}`, XAUTHORITY: keys('client.key', `:${number}`) }
    await screen.message_bus()

    screen.file = openSync(join(screen.folder, 'Xvfb_screen0'), 'r')
    const head = Buffer.alloc(100)
    readSync(screen.file, head, 0, 100, 0)
    const field = (index) => head.readUInt32BE(index * 4)
    screen.start = field(0) + field(19) * 12
    screen.stride = field(12)
    screen.width = field(4)
    screen.height = field(5)
    if (field(11) !== 32) throw new Error('the display has another form of pixels')
    screen.size = screen.stride * screen.height
    screen.last = screen.read()
    screen.empty = Buffer.from(screen.last)
    return screen
  }

  /** A bus without services, so that a program that asks for a portal gets its "no" at once. */
  async message_bus() {
    const socket = join(this.folder, 'bus')
    writeFileSync(join(this.folder, 'bus.conf'), `<!DOCTYPE busconfig PUBLIC "-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN" "http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd">
<busconfig><type>session</type><listen>unix:path=${socket}</listen><policy context="default"><allow send_destination="*" eavesdrop="true"/><allow eavesdrop="true"/><allow own="*"/></policy></busconfig>
`)
    this.bus = spawn('dbus-daemon', [`--config-file=${join(this.folder, 'bus.conf')}`, '--nofork', '--nopidfile'], { stdio: 'ignore' })
    this.bus.on('error', () => {})
    for (let i = 0; i < 100 && !existsSync(socket); i++) await new Promise((resolve) => setTimeout(resolve, 20))
    this.env.DBUS_SESSION_BUS_ADDRESS = `unix:path=${socket}`
  }

  read(into = Buffer.allocUnsafe(this.size)) {
    readSync(this.file, into, 0, this.size, this.start)
    return into
  }

  /** How many pixels of two pictures differ. */
  difference(one, other) {
    if (one.equals(other)) return 0
    const a = new Uint32Array(one.buffer, one.byteOffset, one.length / 4)
    const b = new Uint32Array(other.buffer, other.byteOffset, other.length / 4)
    let count = 0
    for (let i = 0; i < a.length; i++) if ((a[i] ^ b[i]) & 0xffffff) count++
    return count
  }

  /**
   * Looks at the display until nothing has changed for `quiet` ms. Gives the times of the first picture that differs from the one
   * before `began`, and of the first complete one: at most a hundredth of the pixels that have changed in the end are still missing.
   */
  async watch(began, child, { quiet = 1000, limit = 120_000 } = {}) {
    const before = this.last
    const seen = []
    let spare = Buffer.allocUnsafe(this.size)
    let latest = before
    for (;;) {
      this.read(spare)
      const at = now()
      if (!spare.equals(latest)) {
        seen.push({ at, picture: spare })
        latest = spare
        // More than this many pictures would be a movie. The first ones say when it began, the last ones when it was done.
        if (seen.length > 24) seen.splice(12, 1)
        spare = Buffer.allocUnsafe(this.size)
      }
      const last = seen.at(-1)
      if (last && at - last.at > quiet && !latest.equals(before)) break
      if (at - began > limit) throw new Error(`no new picture after ${limit / 1000} s`)
      if (child.problem) throw child.problem
      if (child.exitCode !== null || child.signalCode) throw new Error(`the program has ended with ${child.signalCode ?? child.exitCode}`)
      await rest()
    }
    this.last = latest
    const changed = this.difference(before, latest)
    const complete = seen.find(({ picture }) => this.difference(picture, latest) * 100 <= changed)
    return { first: seen[0].at - began, complete: complete.at - began, changed }
  }

  /** The picture as a file that everything can open. */
  save(path) {
    const head = Buffer.from(`P6\n${this.width} ${this.height}\n255\n`)
    const body = Buffer.allocUnsafe(this.width * this.height * 3)
    for (let y = 0, to = 0; y < this.height; y++) {
      for (let x = 0; x < this.width; x++) {
        const at = y * this.stride + x * 4
        body[to++] = this.last[at + 2]
        body[to++] = this.last[at + 1]
        body[to++] = this.last[at]
      }
    }
    writeFileSync(path, Buffer.concat([head, body]))
  }

  close() {
    if (!open.delete(this)) return
    if (this.file) closeSync(this.file)
    this.bus?.kill()
    this.server?.kill()
    rmSync(this.folder, { recursive: true, force: true })
  }
}

/** Runs a program in a display as large as its window while `use` looks at it, and ends both. */
export async function shown(command, options, use) {
  const screen = await Screen.open(1200, 800)
  const said = join(screen.folder, 'said')
  const file = openSync(said, 'w')
  const began = now()
  const child = spawn(command[0], command.slice(1), { ...options, env: { ...screen.env, ...options.env }, stdio: ['ignore', file, file] })
  const gone = new Promise((resolve) => child.once('exit', resolve).once('error', resolve))
  child.on('error', (e) => (child.problem = e))
  try {
    return await use(screen, child, began)
  } catch (e) {
    throw new Error(`${e.message}\n${readFileSync(said, 'utf8').slice(-2000)}`.trim())
  } finally {
    child.kill('SIGKILL')
    await gone
    closeSync(file)
    screen.close()
  }
}

/** All processes that this one started, with itself. */
export function family(pid) {
  const all = [pid]
  for (let i = 0; i < all.length; i++) {
    try {
      all.push(...readFileSync(`/proc/${all[i]}/task/${all[i]}/children`, 'utf8').split(' ').filter(Boolean).map(Number))
    } catch {}
  }
  return all
}

/** The memory of a program with all its processes in MB: what they share with others counts in parts (PSS). */
export function memory(pid) {
  let sum = 0
  for (const one of family(pid)) {
    try {
      sum += Number(/^Pss: +(\d+)/m.exec(readFileSync(`/proc/${one}/smaps_rollup`, 'utf8'))[1])
    } catch {}
  }
  return sum / 1024
}

/** The processor time that a program with all its processes has used until now, in ms. */
function work(pid) {
  let sum = 0
  for (const one of family(pid)) {
    try {
      const stat = readFileSync(`/proc/${one}/stat`, 'utf8')
      const fields = stat.slice(stat.lastIndexOf(')') + 2).split(' ')
      sum += (Number(fields[11]) + Number(fields[12])) * 10
    } catch {}
  }
  return sum
}

/** Waits until a program has had nothing to do for a while, so that what comes next doesn't wait for what was before. */
export async function idle(pid, ms = 1000) {
  const step = 100
  const end = now() + 60_000
  let still = 0
  for (let last = work(pid); still < ms && now() < end; ) {
    await new Promise((resolve) => setTimeout(resolve, step))
    const next = work(pid)
    // Less than a tenth of a processor is what looking for changes takes, or a caret that blinks.
    still = next - last <= step / 10 ? still + step : 0
    last = next
  }
}
