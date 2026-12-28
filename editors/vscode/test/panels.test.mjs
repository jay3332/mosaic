// The panels of the extension, with a stand-in for the editor that has only what they use, and one for the server.
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import { afterEach, beforeEach, test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { build } from 'esbuild';

const require = createRequire(import.meta.url);
/** What the client of the editor has from the protocol. The client itself needs the whole editor. */
const protocol = require('vscode-languageserver-protocol/node');
const { ErrorCodes, ResponseError } = protocol;
const settled = () => new Promise(done => setTimeout(done, 5));
const { outputFiles: [{ text: code }] } = await build({
  entryPoints: [fileURLToPath(new URL('../src/preview.ts', import.meta.url))],
  bundle: true, write: false, format: 'cjs', platform: 'node', external: ['vscode', 'vscode-languageclient'], logLevel: 'warning',
});

/** Something that others can listen to. */
class Emitter {
  #listeners = new Set();
  event = listener => (this.#listeners.add(listener), { dispose: () => this.#listeners.delete(listener) });
  fire = what => this.#listeners.forEach(listener => listener(what));
  dispose() {}
}
class Position {
  constructor(line, character) { Object.assign(this, { line, character }); }
}
const uriOf = text => ({ path: new URL(text).pathname, toString: () => text });

let events, editor, panels, opened, answers, asked, server, previews, serializer, memory;
beforeEach(() => {
  events = Object.fromEntries(['active', 'selection', 'text', 'closed', 'started'].map(name => [name, new Emitter()]));
  [panels, opened, asked, memory, editor] = [[], [], [], {}];
  const vscode = {
    EventEmitter: Emitter, Position, Range: class { constructor(start, end) { Object.assign(this, { start, end }); } },
    Disposable: { from: (...all) => ({ dispose: () => all.forEach(one => one?.dispose()) }) },
    Uri: { parse: uriOf, joinPath: ({ path }, ...names) => uriOf(`file://${[path, ...names].join('/')}`) },
    ViewColumn: { Beside: -2, One: 1 },
    window: {
      get activeTextEditor() { return editor; },
      get visibleTextEditors() { return editor ? [editor] : []; },
      onDidChangeActiveTextEditor: events.active.event,
      onDidChangeTextEditorSelection: events.selection.event,
      registerWebviewPanelSerializer: (_, given) => ((serializer = given), { dispose() {} }),
      showInformationMessage: async () => {},
      showTextDocument: async (document, options) => void opened.push({ uri: document.uri.toString(), ...options }),
      createWebviewPanel: () => panelOf(),
    },
    workspace: {
      onDidChangeTextDocument: events.text.event,
      onDidCloseTextDocument: events.closed.event,
      openTextDocument: async uri => documentOf(uri.toString()),
    },
  };
  const module = { exports: {} };
  new Function('require', 'module', 'exports', code)(name => (name === 'vscode' ? vscode : name === 'vscode-languageclient/node' ? protocol : require(name)), module, module.exports);
  const { Previews } = module.exports;
  answers = () => program();
  server = {
    onStarted: events.started.event,
    running: async () => ({
      code2ProtocolConverter: { asUri: String },
      onNotification: (_, heard) => ((server.changed = heard), { dispose() {} }),
      sendRequest: async (_, question) => (asked.push(question), answers(question)),
    }),
  };
  const context = { extensionUri: uriOf('file:///extension'), workspaceState: { get: (name, other) => memory[name] ?? other, update: (name, value) => void (memory[name] = value) } };
  previews = new Previews(context, server);
});
afterEach(() => previews.dispose());

const TEXT = 'component A {\n  "a"\n}\n';
const documentOf = uri => ({ uri: uriOf(uri), languageId: 'mosaic', getText: () => TEXT, positionAt: at => new Position(TEXT.slice(0, at).split('\n').length - 1, at - TEXT.lastIndexOf('\n', at - 1) - 1) });
const editorAt = (line, uri = 'file:///main.mos') => ({ document: documentOf(uri), viewColumn: 1, selection: { active: new Position(line, 0) } });
const program = more => ({ revision: asked.length, package: null, component: 'main.A', files: [{ path: 'main.mos', uri: 'file:///main.mos', text: TEXT }], ...more });
const move = async line => {
  editor = editorAt(line);
  events.selection.fire({ textEditor: editor });
  await settled();
};

/** A panel that the editor has made. `told` is what its page has heard, and `say` is the page. */
function panelOf() {
  const messages = new Emitter(), ended = new Emitter(), looks = new Emitter();
  const panel = {
    told: [], visible: true, title: 'Preview',
    webview: { cspSource: "'self'", asWebviewUri: String, onDidReceiveMessage: messages.event, postMessage: async message => panel.told.push(message) },
    onDidDispose: ended.event, onDidChangeViewState: looks.event,
    reveal: () => (panel.isRevealed = true),
    dispose: () => ended.fire(),
    look: visible => ((panel.visible = visible), looks.fire()),
    say: async message => (messages.fire(message), settled()),
  };
  panels.push(panel);
  return panel;
}

test('there is one panel that follows the cursor, and one more for each component that stays', async () => {
  editor = editorAt(1);
  previews.open();
  const [follows] = panels;
  assert.deepEqual(asked, [], 'the page has not said that it is there');
  await follows.say({ type: 'ready' });
  assert.deepEqual(follows.told.map(({ type }) => type), ['start', 'files']);
  assert.equal(follows.told[0].stays, false);
  assert.deepEqual(asked, [{ textDocument: { uri: 'file:///main.mos' }, position: { line: 1, character: 0 }, have: undefined }]);
  previews.open();
  assert.equal(panels.length, 1);
  assert.ok(follows.isRevealed);
  await settled();
  previews.openAnother();
  const stays = panels[1];
  await stays.say({ type: 'ready' });
  assert.equal(stays.told[0].stays, true);
  await stays.say({ type: 'shown', component: 'main.A', stays: true });
  assert.equal(stays.title, 'Preview A');
  asked = [];
  await move(2);
  assert.deepEqual(asked.map(({ position }) => position.line), [2], 'only the first one follows');
  asked = [];
  events.text.fire({ document: editor.document, contentChanges: [{}] });
  await settled();
  assert.deepEqual(asked.map(({ position }) => position.line), [2, 1], 'a change is for both');
  // Without a component that it stays with, it follows too.
  await stays.say({ type: 'shown', component: 'main.A', stays: false });
  asked = [];
  await move(0);
  assert.deepEqual(asked.map(({ position }) => position.line), [0, 0]);
});

test('what nobody sees waits', async () => {
  editor = editorAt(1);
  previews.open();
  const [panel] = panels;
  await panel.say({ type: 'ready' });
  panel.look(false);
  asked = [];
  await move(2);
  await move(3);
  assert.deepEqual(asked, []);
  panel.look(true);
  await settled();
  assert.deepEqual(asked.map(({ position }) => position.line), [3]);
  panel.look(true);
  await settled();
  assert.equal(asked.length, 1);
  // What changes on the disk is heard of from the server.
  events.started.fire();
  await settled();
  asked = [];
  server.changed();
  await settled();
  assert.equal(asked.length, 1);
});

test('a click leads to the source, and the picture stays', async () => {
  editor = editorAt(0);
  previews.open();
  const [panel] = panels;
  await panel.say({ type: 'ready' });
  await panel.say({ type: 'goto', place: { file: 'main.mos', line: 2, from: TEXT.indexOf('"a"') } });
  const [{ uri, viewColumn, selection }] = opened;
  assert.deepEqual([uri, viewColumn, { ...selection.start }], ['file:///main.mos', 1, { line: 1, character: 2 }]);
  assert.equal(panel.told.at(-1).isFromHere, true);
  // A text that became shorter meanwhile.
  await panel.say({ type: 'goto', place: { file: 'main.mos', line: 3, from: 5000 } });
  assert.deepEqual({ ...opened[1].selection.start }, { line: 2, character: 0 });
  await panel.say({ type: 'goto', place: { file: 'std/ui/button.mos', line: 3, from: 5 } });
  assert.equal(opened.length, 2, 'a file that nobody has sent');
});

test('without a server, or with an old one, there is a sentence', async () => {
  editor = editorAt(0);
  answers = () => {
    throw new ResponseError(ErrorCodes.MethodNotFound, 'mosaic/preview');
  };
  previews.open();
  const [panel] = panels;
  await panel.say({ type: 'ready' });
  assert.match(panel.told.at(-1).why, /too old for the preview/);
  answers = () => null;
  await move(1);
  assert.equal(panel.told.at(-1).why, 'main.mos has nothing to show.');
  const { running } = server;
  server.running = async () => undefined;
  await move(2);
  assert.match(panel.told.at(-1).why, /needs the mosaic program/);
  // Another one, which knows nothing of what the panel has.
  server.running = running;
  answers = () => program();
  asked = [];
  events.started.fire();
  await settled();
  assert.deepEqual(asked.map(({ have }) => have), [undefined]);
  assert.equal(panel.told.at(-1).type, 'files');
});

test('panels come back, and what was chosen is there again', async () => {
  const spot = { uri: 'file:///row.mos', line: 7, character: 3 };
  const stays = panelOf(), follows = panelOf(), empty = panelOf();
  let isGone = false;
  empty.onDidDispose(() => (isGone = true));
  await serializer.deserializeWebviewPanel(stays, { spot, stays: 'row.Row' });
  await serializer.deserializeWebviewPanel(follows, { spot });
  await serializer.deserializeWebviewPanel(empty, undefined);
  assert.ok(isGone, 'nobody knows what it had');
  await stays.say({ type: 'ready' });
  assert.deepEqual([asked[0].textDocument.uri, asked[0].position], ['file:///row.mos', { line: 7, character: 3 }]);
  await stays.say({ type: 'choose', chosen: { colors: 'dark' } });
  await follows.say({ type: 'ready' });
  assert.deepEqual(follows.told[0], { type: 'start', chosen: { colors: 'dark' }, stays: false });
  asked = [];
  await move(1);
  assert.equal(asked.length, 1);
});
