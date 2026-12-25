// Plays the editor with everything else real: a folder on the disk, `mosaic lsp` as a process, the feed of the extension, and the page of the panel in Chromium.
import { spawn } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import protocol from 'vscode-languageserver-protocol/node';
import { Feed } from '../src/feed.ts';

const { createProtocolConnection } = protocol;
/** What a watcher says about a file. */
const [CREATED, CHANGED, DELETED] = [1, 2, 3];

export class Desk {
  /** Texts in the editor, by their paths. */
  #texts = new Map();
  /** Everything that the page was told. */
  told = [];

  /** @param files What is in the folder, by the paths in it. */
  static async begin(program, editor, files, options) {
    const desk = new Desk();
    desk.folder = mkdtempSync(join(tmpdir(), 'desk-'));
    for (const [path, text] of Object.entries(files)) desk.#write(path, text);
    desk.child = spawn(program, ['lsp'], { stdio: ['pipe', 'pipe', 'inherit'] });
    desk.server = createProtocolConnection(desk.child.stdout, desk.child.stdin);
    desk.server.onRequest(() => null);
    desk.server.onNotification('mosaic/previewChanged', () => desk.feed.want(desk.spot));
    desk.server.listen();
    await desk.server.sendRequest('initialize', {
      processId: process.pid,
      rootUri: pathToFileURL(desk.folder).href,
      capabilities: { workspace: { didChangeWatchedFiles: { dynamicRegistration: true } } },
    });
    await desk.server.sendNotification('initialized', {});
    desk.page = await editor.open(options);
    desk.feed = new Feed(
      ({ uri, line, character }, have) => desk.server.sendRequest('mosaic/preview', { textDocument: { uri }, position: { line, character }, have }),
      message => {
        desk.told.push(message);
        void desk.page.evaluate(message => postMessage(message), message).catch(() => {});
      },
      ({ uri }) => `${uri.split('/').at(-1)} has nothing to show.`,
    );
    return desk;
  }

  async end() {
    await this.page.context().close();
    this.server.dispose();
    this.child.kill();
    rmSync(this.folder, { recursive: true, force: true });
  }

  uri = path => pathToFileURL(join(this.folder, path)).href;
  text = path => this.#texts.get(path).text;

  #write(path, text) {
    mkdirSync(dirname(join(this.folder, path)), { recursive: true });
    writeFileSync(join(this.folder, path), text);
  }

  #watched = (...changes) => this.server.sendNotification('workspace/didChangeWatchedFiles', { changes });

  /** Another program writes a file, or with `null` deletes it. */
  outside(path, text, isNew = false) {
    if (text === null) rmSync(join(this.folder, path), { recursive: true });
    else this.#write(path, text);
    return this.#watched({ uri: this.uri(path), type: text === null ? DELETED : isNew ? CREATED : CHANGED });
  }

  /** Opens a file with the cursor before the first `at` in it. */
  open(path, text, at = '') {
    this.#texts.set(path, { text, version: 1 });
    void this.server.sendNotification('textDocument/didOpen', { textDocument: { uri: this.uri(path), languageId: 'mosaic', version: 1, text } });
    this.move(path, at);
  }

  close(path) {
    this.#texts.delete(path);
    void this.server.sendNotification('textDocument/didClose', { textDocument: { uri: this.uri(path) } });
    this.feed.want(this.spot);
  }

  #place(text, offset) {
    const lines = text.slice(0, offset).split('\n');
    return { line: lines.length - 1, character: lines.at(-1).length };
  }

  /** The cursor goes to a place, or before some words. */
  move(path, at) {
    const { text } = this.#texts.get(path);
    this.path = path;
    this.offset = typeof at === 'number' ? at : text.indexOf(at);
    if (this.offset < 0) throw Error(`no ${at} in ${path}`);
    this.spot = { uri: this.uri(path), ...this.#place(text, this.offset) };
    this.feed.want(this.spot);
  }

  /** Writes at the cursor, in place of so many characters after it. */
  write(words, instead = 0) {
    const file = this.#texts.get(this.path);
    const { text } = file, range = { start: this.#place(text, this.offset), end: this.#place(text, this.offset + instead) };
    file.text = text.slice(0, this.offset) + words + text.slice(this.offset + instead);
    file.version++;
    void this.server.sendNotification('textDocument/didChange', { textDocument: { uri: this.uri(this.path), version: file.version }, contentChanges: [{ range, text: words }] });
    this.move(this.path, this.offset + words.length);
  }

  /** Everything is answered, and the page has shown what there is to show. */
  async settled() {
    await this.server.sendRequest('mosaic/preview', { textDocument: { uri: this.spot.uri }, position: this.spot }).catch(() => {});
    await new Promise(done => setTimeout(done, 30));
    await this.page.evaluate(() => new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done))));
  }
}
