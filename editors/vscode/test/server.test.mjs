// The extension and `mosaic lsp` fit together: what one gives, the other one knows. Needs the program: the newest one in
// target/, or MOSAIC_PROGRAM.

import assert from 'node:assert/strict';
import { spawn, spawnSync } from 'node:child_process';
import { readFileSync, statSync } from 'node:fs';
import { after, before, describe, test } from 'node:test';
import { fileURLToPath } from 'node:url';
import protocol from 'vscode-languageserver-protocol/node';

const { createProtocolConnection, ErrorCodes, SemanticTokenModifiers, SemanticTokenTypes } = protocol;
const here = path => fileURLToPath(new URL(path, import.meta.url));

function findServer() {
  if (process.env.MOSAIC_PROGRAM) return process.env.MOSAIC_PROGRAM;
  const suffix = process.platform === 'win32' ? '.exe' : '';
  const built = ['debug', 'release']
    .map(kind => here(`../../../target/${kind}/mosaic${suffix}`))
    .map(path => ({ path, stats: statSync(path, { throwIfNoEntry: false }) }))
    .filter(({ stats }) => stats?.isFile())
    .sort((a, b) => b.stats.mtimeMs - a.stats.mtimeMs);
  return built[0]?.path;
}

const program = findServer();
// A program without the language server ends at once. With one, it ends because there is no input.
const missing = !program ? 'mosaic is not built'
  : /no command/.test(spawnSync(program, ['lsp'], { input: '', encoding: 'utf8', timeout: 10_000 }).stderr) && 'mosaic has no language server yet';
const manifest = JSON.parse(readFileSync(here('../package.json'), 'utf8'));
const source = readFileSync(here('../src/server.ts'), 'utf8');

describe('mosaic lsp', { skip: missing }, () => {
  let child, connection, started;
  const uri = 'untitled:Untitled-1';

  before(async () => {
    child = spawn(program, ['lsp'], { stdio: ['pipe', 'pipe', 'inherit'] });
    connection = createProtocolConnection(child.stdout, child.stdin);
    connection.listen();
    started = await connection.sendRequest('initialize', {
      processId: process.pid,
      rootUri: null,
      capabilities: {
        textDocument: { definition: { linkSupport: true } },
        workspace: { textDocumentContent: { dynamicRegistration: true } },
      },
    });
    await connection.sendNotification('initialized', {});
    const text = 'component Hello {\n  state name = "you"\n  Text("Hello $name", color: color.accent)\n}\n';
    const textDocument = { uri, languageId: 'mosaic', version: 1, text };
    await connection.sendNotification('textDocument/didOpen', { textDocument });
  });

  after(async () => {
    if (!connection) return;
    const ended = new Promise(resolve => child.on('exit', resolve));
    await connection.sendRequest('shutdown');
    await connection.sendNotification('exit');
    assert.equal(await ended, 0);
    connection.dispose();
  });

  test('says which version it is, for the status', () => {
    assert.equal(started.serverInfo.name, 'mosaic');
    assert.match(started.serverInfo.version, /^\d+\.\d+\.\d+/);
  });

  test('gives colors only to what the extension has colors for', () => {
    const { tokenTypes, tokenModifiers } = started.capabilities.semanticTokensProvider.legend;
    const own = manifest.contributes.semanticTokenTypes.map(type => type.id);
    const known = [...Object.values(SemanticTokenTypes), ...own];
    assert.deepEqual(tokenTypes.filter(type => !known.includes(type)), []);
    assert.deepEqual(own.filter(type => !tokenTypes.includes(type)), []);
    assert.deepEqual(tokenModifiers.filter(modifier => !Object.values(SemanticTokenModifiers).includes(modifier)), []);
  });

  test('colors components, state and tokens', async () => {
    const { data } = await connection.sendRequest('textDocument/semanticTokens/full', { textDocument: { uri } });
    const { tokenTypes } = started.capabilities.semanticTokensProvider.legend;
    const types = new Set();
    for (let i = 3; i < data.length; i += 5) types.add(tokenTypes[data[i]]);
    for (const type of ['component', 'state', 'token']) assert.ok(types.has(type), `no ${type}`);
  });

  test('gives the standard library to read', async () => {
    const position = { line: 2, character: 4 };
    const [link] = await connection.sendRequest('textDocument/definition', { textDocument: { uri }, position });
    const [scheme] = link.targetUri.split(':');
    const { schemes } = started.capabilities.workspace.textDocumentContent;
    assert.deepEqual(schemes, [scheme]);
    // Hovers and definitions work in there as well.
    assert.ok(source.includes(`scheme: '${scheme}'`));
    assert.match(link.targetUri, /\.mos$/);
    const { text } = await connection.sendRequest('workspace/textDocumentContent', { uri: link.targetUri });
    const { start, end } = link.targetSelectionRange;
    assert.equal(text.split('\n')[start.line].slice(start.character, end.character), 'Text');
  });

  test('says what a preview shows, or that it has none, for which the extension has a sentence', async t => {
    const ask = have => connection.sendRequest('mosaic/preview', { textDocument: { uri }, position: { line: 2, character: 4 }, have });
    const answer = await ask().catch(error => error);
    if (answer?.code === ErrorCodes.MethodNotFound) return t.skip('this one is older than the preview');
    assert.equal(typeof answer.revision, 'number', String(answer));
    assert.equal('gone' in answer, false, 'without `have`, these are all files');
    const { text, path } = answer.files.find(file => file.uri === uri);
    assert.match(path, /\.mos$/);
    assert.match(text, /Text/);
    assert.match(answer.component, /\w+\.\w+$/);
    const { files, gone } = await ask(answer.revision);
    assert.deepEqual([files, gone], [[], []]);
  });
});
