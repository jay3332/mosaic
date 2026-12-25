// Counts what the server costs in the context of a model. The numbers are those of one tokenizer, o200k; others differ by some percent.

import path from 'node:path';

import { Client } from '@modelcontextprotocol/client';
import { StdioClientTransport } from '@modelcontextprotocol/client/stdio';
import { encode } from 'gpt-tokenizer/encoding/o200k_base';

import { mosaic, project } from './server.mjs';

const count = (value) => encode(typeof value === 'string' ? value : JSON.stringify(value)).length;
/** What a picture costs, about: a token for 750 pixels. */
const picture = (data) => {
  const file = Buffer.from(data, 'base64');
  return Math.ceil((file.readUInt32BE(16) * file.readUInt32BE(20)) / 750);
};
const show = (tokens, what) => console.log(`${String(tokens).padStart(6)}  ${what}`);

// Another folder, or a small package.
const small = process.argv[2] ? { folder: path.resolve(process.argv[2]), remove() {} } : project();
const client = new Client({ name: 'tokens', version: '1.0.0' }, { versionNegotiation: { mode: 'auto' } });
await client.connect(new StdioClientTransport({ command: mosaic, args: ['mcp'], cwd: small.folder }));

console.log('In every request');
show(count(client.getInstructions()), 'instructions');
const { tools } = await client.listTools();
let sum = 0;
for (const { name, description, inputSchema } of tools) {
  // The hints are for the client, and no model sees them.
  const tokens = count({ name, description, input_schema: inputSchema });
  sum += tokens;
  show(tokens, name);
}
show(sum, 'all tools');

console.log('\nAnswers');
for (const [name, args] of [
  ['check', {}],
  ['outline', {}],
  ['docs', {}],
  ['docs', { words: 'Button' }],
  ['docs', { words: 'View' }],
  ['docs', { words: 'pick a date' }],
  ['docs', { words: 'Button, TextField, List, Row, Column' }],
  ['docs', { words: 'tokens' }],
  ['explain', { code: 'type.mismatch' }],
  ['icons', { words: 'delete' }],
  ['tree', { component: 'Calendar' }],
  ['render', { component: 'Calendar' }],
  ['why', { component: 'Calendar', property: 'width' }],
]) {
  const { content } = await client.callTool({ name, arguments: args });
  const texts = content.filter((block) => block.type === 'text').map((block) => block.text);
  const pictures = content.filter((block) => block.type === 'image').map((block) => picture(block.data));
  const sum = pictures.reduce((sum, tokens) => sum + tokens, count(texts.join('\n')));
  show(sum, `${name} ${JSON.stringify(args)}`);
}

console.log('\nGuides');
const { resources } = await client.listResources();
for (const { uri } of resources) show(count((await client.readResource({ uri })).contents[0].text), uri);

await client.close();
small.remove();
