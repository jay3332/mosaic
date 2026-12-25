// The official clients for both kinds of revisions, over both transports.

import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { after, before, describe, test } from 'node:test';

import { Client, StreamableHTTPClientTransport } from '@modelcontextprotocol/client';
import { SkillsClient } from '@modelcontextprotocol/client/ext/skills';
import { StdioClientTransport } from '@modelcontextprotocol/client/stdio';
import { Client as OldClient } from '@modelcontextprotocol/sdk/client/index.js';
import { StdioClientTransport as OldStdio } from '@modelcontextprotocol/sdk/client/stdio.js';
import { StreamableHTTPClientTransport as OldHttp } from '@modelcontextprotocol/sdk/client/streamableHttp.js';

import { http, mosaic, project } from './server.mjs';

const info = { name: 'test', version: '1.0.0' };
const start = (folder) => ({ command: mosaic, args: ['mcp'], cwd: folder });

const clients = {
  'the newer client over standard input and output': {
    make: () => new Client(info, { versionNegotiation: { mode: 'auto' } }),
    transport: ({ folder }) => new StdioClientTransport(start(folder)),
    version: '2026-07-28',
  },
  'the newer client over HTTP': {
    make: () => new Client(info, { versionNegotiation: { mode: 'auto' } }),
    transport: ({ url }) => new StreamableHTTPClientTransport(url),
    version: '2026-07-28',
  },
  'the newer client as an older one': {
    make: () => new Client(info, { versionNegotiation: { mode: 'legacy' } }),
    transport: ({ folder }) => new StdioClientTransport(start(folder)),
    version: '2025-11-25',
  },
  'the older client over standard input and output': {
    make: () => new OldClient(info),
    transport: ({ folder }) => new OldStdio(start(folder)),
  },
  'the older client over HTTP': {
    make: () => new OldClient(info),
    transport: ({ url }) => new OldHttp(url),
  },
};

for (const [name, { make, transport, version }] of Object.entries(clients)) {
  describe(name, () => {
    let small, server, client;
    const call = async (name, args) => {
      const result = await client.callTool({ name, arguments: args });
      return { text: result.content.map((block) => block.text).join('\n'), failed: result.isError === true };
    };

    before(async () => {
      small = project();
      server = await http(small.folder);
      client = make();
      client.onerror = (error) => assert.fail(error);
      await client.connect(transport({ folder: small.folder, url: server.url }));
    });
    after(async () => {
      await client?.close();
      server?.stop();
      small?.remove();
    });

    test('begins', () => {
      assert.equal(client.getServerVersion().name, 'mosaic');
      assert.match(client.getInstructions(), /skill:\/\/mosaic\/SKILL\.md/);
      if (version) assert.equal(client.getNegotiatedProtocolVersion(), version);
    });

    test('lists the tools', async () => {
      const { tools } = await client.listTools();
      assert.deepEqual(tools.map((tool) => tool.name), ['docs', 'outline', 'check', 'fix', 'tree', 'render', 'why', 'diff', 'explain', 'icons']);
      assert.deepEqual(tools.filter((tool) => !tool.annotations.readOnlyHint).map((tool) => tool.name), ['fix']);
    });

    test('reads the guides as resources', async () => {
      const { resources } = await client.listResources();
      assert.deepEqual((await client.listResourceTemplates()).resourceTemplates, []);
      for (const { uri, size } of resources) {
        const { contents } = await client.readResource({ uri });
        assert.equal(Buffer.byteLength(contents[0].text), size, uri);
      }
      await assert.rejects(client.readResource({ uri: 'file:///etc/passwd' }), /no such resource/);
    });

    test('uses every tool', async () => {
      assert.match((await call('docs', { words: 'Button' })).text, /^component Button/);
      assert.match((await call('docs', { words: 'skill://mosaic/SKILL.md' })).text, /^---\nname: mosaic/);
      assert.match((await call('outline', {})).text, /App/);
      assert.match((await call('explain', { code: 'type.mismatch' })).text, /type\.mismatch/);
      assert.match((await call('icons', { words: 'delete' })).text, /trash/);
      const found = await call('check', {});
      assert.match(found.text, /src\/main\.mos:6:12 error type\.mismatch/);
      assert.match(found.text, /2 errors/);
      const refused = await call('tree', {});
      assert.ok(refused.failed);
      assert.match(refused.text, /as long as the program has errors[^]*src\/main\.mos:6:12/);
      assert.match((await call('fix', { all: true })).text, /no problems/);
      const main = fs.readFileSync(path.join(small.folder, 'src/main.mos'), 'utf8');
      assert.match(main, /name = "0"[^]*Button\(/);
      assert.match((await call('tree', { size: '200' })).text, /^App 200x\d+\n[^]*button "Reset"[^]*\nproblems: none$/);
      for (const args of [{ path: 'src/main.mos', component: 'App' }, { component: 'src/main.mos:App' }]) {
        assert.match((await call('tree', { ...args, size: '200' })).text, /^App 200x/);
      }
      const { content } = await client.callTool({ name: 'render', arguments: { size: '200x100', dark: 'both' } });
      assert.deepEqual(content.map(({ type }) => type), ['text', 'image', 'text', 'image']);
      assert.match(content[2].text, /^App 200x100, dark\n/);
      for (const { mimeType, data } of [content[1], content[3]]) {
        assert.equal(mimeType, 'image/png');
        assert.deepEqual(pixels(data), [200, 100]);
      }
    });

    test('says what is wrong with a call', async () => {
      assert.deepEqual(await call('check', { file: 'src/main.mos' }), {
        text: '`check` has no parameter `file`\nIt takes `path` and `limit`.',
        failed: true,
      });
      assert.ok((await call('check', { path: '../..' })).failed);
      await assert.rejects(client.callTool({ name: 'chekc', arguments: {} }), /Is it `check`/);
    });

    test('answers many calls at once', async () => {
      const calls = Array.from({ length: 50 }, (_, i) =>
        i % 2 ? call('check', {}) : call('icons', { words: 'arrow' }),
      );
      for (const { failed } of await Promise.all(calls)) assert.ok(!failed);
    });

    test('goes on after a call that was canceled', async () => {
      // Its answer can be on the way already, and the older client calls that an error.
      client.onerror = (error) => assert.match(error.message, /unknown message ID/);
      const abort = new AbortController();
      const canceled = client.callTool({ name: 'check', arguments: {} }, ...late(client, abort.signal));
      abort.abort();
      await assert.rejects(canceled);
      assert.ok(!(await call('check', {})).failed);
    });
  });
}

/** The width and height of a picture, which are at the start of the file. */
const pixels = (data) => {
  const file = Buffer.from(data, 'base64');
  assert.equal(file.toString('latin1', 1, 4), 'PNG');
  return [file.readUInt32BE(16), file.readUInt32BE(20)];
};

/** The arguments that a signal comes in: the older client also wants to know the form of the result. */
const late = (client, signal) => (client instanceof OldClient ? [undefined, { signal }] : [{ signal }]);

test('gives the guides as skills that are what they claim to be', async (t) => {
  const small = project();
  t.after(small.remove);
  const client = new Client(info, { versionNegotiation: { mode: 'auto' } });
  t.after(() => client.close());
  await client.connect(new StdioClientTransport(start(small.folder)));
  const skills = new SkillsClient(client);
  const { skills: entries } = await skills.list();
  assert.deepEqual(entries.map((entry) => entry.frontmatter.name), ['mosaic', 'mosaic-design', 'mosaic-port']);
  for (const entry of entries) {
    for (const { uri } of entry.resources) {
      const file = await skills.read(entry, uri.slice(`skill://${entry.frontmatter.name}/`.length));
      assert.equal(file.verified, true, uri);
    }
  }
});
