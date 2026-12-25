// A language server over standard input, spoken to as an editor does it.

import { spawn } from 'node:child_process'
import { readFileSync } from 'node:fs'
import { pathToFileURL } from 'node:url'

export const now = () => Number(process.hrtime.bigint()) / 1e6

export class Client {
  constructor(command, folder) {
    this.folder = folder
    this.waiting = new Map()
    this.hearing = new Set()
    this.problems = new Map()
    this.texts = new Map()
    this.next = 1
    this.said = ''
    this.began = now()
    this.process = spawn(command[0], command.slice(1), { cwd: folder, stdio: ['pipe', 'pipe', 'pipe'] })
    this.process.stderr.on('data', (part) => (this.said = (this.said + part).slice(-4000)))
    const end = (why) => {
      this.ended = `the language server ended with ${why}: ${this.said.trim()}`
      for (const { reject } of [...this.waiting.values(), ...this.hearing]) reject(new Error(this.ended))
    }
    this.process.on('error', (e) => end(e.message))
    this.process.on('exit', (code, signal) => end(signal ?? code))
    let parts = []
    let held = 0
    let wanted = null
    // Messages can be megabytes, so the parts are only put together when one is complete.
    this.process.stdout.on('data', (part) => {
      parts.push(part)
      held += part.length
      for (;;) {
        if (wanted === null) {
          const all = parts.length === 1 ? parts[0] : Buffer.concat(parts)
          parts = [all]
          const end = all.indexOf('\r\n\r\n')
          if (end < 0) return
          wanted = Number(/content-length: *(\d+)/i.exec(all.toString('latin1', 0, end))[1])
          parts = [all.subarray(end + 4)]
          held = parts[0].length
        }
        if (held < wanted) return
        const all = parts.length === 1 ? parts[0] : Buffer.concat(parts)
        const text = all.toString('utf8', 0, wanted)
        parts = [all.subarray(wanted)]
        held = parts[0].length
        wanted = null
        this.hear(JSON.parse(text), now())
      }
    })
  }

  uri(path) {
    return pathToFileURL(`${this.folder}/${path}`).href
  }

  hear(message, at) {
    if (message.method && message.id !== undefined) return this.answer(message)
    if (message.id !== undefined) {
      const waiting = this.waiting.get(message.id)
      this.waiting.delete(message.id)
      if (message.error) waiting?.reject(new Error(message.error.message))
      else waiting?.resolve({ result: message.result, at })
      return
    }
    if (message.method === 'textDocument/publishDiagnostics') {
      this.problems.set(message.params.uri, message.params.diagnostics)
      for (const one of [...this.hearing]) {
        if (one.fits(message.params.uri, message.params.diagnostics)) {
          this.hearing.delete(one)
          one.resolve(at)
        }
      }
    }
  }

  /** What the server asks the editor: settings, and things that an editor agrees to. */
  answer({ id, method, params }) {
    const result = method === 'workspace/configuration' ? params.items.map(() => ({})) : null
    this.write({ jsonrpc: '2.0', id, result })
  }

  write(message) {
    const text = Buffer.from(JSON.stringify(message))
    this.process.stdin.write(`Content-Length: ${text.length}\r\n\r\n`)
    this.process.stdin.write(text)
  }

  tell(method, params) {
    this.write({ jsonrpc: '2.0', method, params })
  }

  ask(method, params) {
    if (this.ended) return Promise.reject(new Error(this.ended))
    const id = this.next++
    return new Promise((resolve, reject) => {
      this.waiting.set(id, { resolve, reject })
      this.write({ jsonrpc: '2.0', id, method, params })
    })
  }

  /** The time at which problems like these are said, from now on. */
  heard(fits, limit = 60_000) {
    if (this.ended) return Promise.reject(new Error(this.ended))
    return new Promise((resolve, reject) => {
      const one = { fits, resolve: (at) => (clearTimeout(timer), resolve(at)), reject: (e) => (clearTimeout(timer), reject(e)) }
      const timer = setTimeout(() => {
        this.hearing.delete(one)
        reject(new Error(`no such problems after ${limit / 1000} s`))
      }, limit)
      this.hearing.add(one)
    })
  }

  async begin() {
    const uri = pathToFileURL(this.folder).href
    const { result } = await this.ask('initialize', {
      processId: process.pid,
      rootUri: uri,
      rootPath: this.folder,
      workspaceFolders: [{ uri, name: 'large' }],
      capabilities: {
        workspace: { configuration: true, workspaceFolders: true, applyEdit: true, workspaceEdit: { documentChanges: true }, didChangeWatchedFiles: { dynamicRegistration: true } },
        textDocument: {
          synchronization: { didSave: true },
          publishDiagnostics: { relatedInformation: true, versionSupport: true },
          completion: { completionItem: { snippetSupport: true, documentationFormat: ['markdown'], labelDetailsSupport: true, resolveSupport: { properties: ['documentation', 'detail', 'additionalTextEdits'] } } },
          definition: { linkSupport: true },
          rename: { prepareSupport: true },
        },
        window: { showMessage: {}, workDoneProgress: true },
        general: { positionEncodings: ['utf-16'] },
      },
    })
    this.can = result.capabilities
    this.tell('initialized', {})
  }

  open(path, language) {
    const text = readFileSync(`${this.folder}/${path}`, 'utf8')
    this.texts.set(path, { text, version: 1 })
    this.tell('textDocument/didOpen', { textDocument: { uri: this.uri(path), languageId: language, version: 1, text } })
  }

  /** Puts `to` in the place of the only `from`. The server gets the change alone if it can use that, or else the whole text. */
  change(path, from, to) {
    const file = this.texts.get(path)
    const at = file.text.indexOf(from)
    if (at < 0 || file.text.indexOf(from, at + 1) >= 0) throw new Error(`"${from}" isn't in ${path} once`)
    const range = { start: place(file.text, at), end: place(file.text, at + from.length) }
    file.text = file.text.slice(0, at) + to + file.text.slice(at + from.length)
    file.version++
    const sync = this.can.textDocumentSync
    const isWhole = (typeof sync === 'object' ? sync.change : sync) === 1
    this.tell('textDocument/didChange', {
      textDocument: { uri: this.uri(path), version: file.version },
      contentChanges: [isWhole ? { text: file.text } : { range, text: to }],
    })
  }

  /** The place `skip` characters after the beginning of the only `text`. */
  at(path, text, skip = 0) {
    const file = this.texts.get(path).text
    const at = file.indexOf(text)
    if (at < 0 || file.indexOf(text, at + 1) >= 0) throw new Error(`"${text}" isn't in ${path} once`)
    return { textDocument: { uri: this.uri(path) }, position: place(file, at + skip) }
  }

  async end() {
    if (!this.ended) {
      const gone = new Promise((resolve) => this.process.once('exit', resolve))
      const timer = setTimeout(() => this.process.kill('SIGKILL'), 5000)
      await this.ask('shutdown', null).catch(() => {})
      this.tell('exit')
      this.process.stdin.end()
      await gone
      clearTimeout(timer)
    }
  }
}

function place(text, at) {
  const before = text.lastIndexOf('\n', at - 1) + 1
  let line = 0
  for (let i = text.indexOf('\n'); i >= 0 && i < at; i = text.indexOf('\n', i + 1)) line++
  return { line, character: at - before }
}
