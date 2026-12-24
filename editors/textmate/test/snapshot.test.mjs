// Compares the scopes of every token in the fixtures with those recorded next to them.
//
//   UPDATE=1 node --test snapshot.test.mjs     records them anew

import assert from 'node:assert/strict';
import { globSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { describe, tokenize } from './tokenize.mjs';

const fixtures = fileURLToPath(new URL('./fixtures', import.meta.url));

async function snapshot(text) {
  const tokens = await tokenize(text);
  return text.split('\n').map((line, i) => {
    const marked = tokens.filter(t => t.line === i && t.text.trim())
      .map(t => `    ${t.text.trim()}  ${describe(t)}`.trimEnd());
    return [`${line}`, ...marked].join('\n');
  }).join('\n');
}

for (const name of globSync('**/*.mos', { cwd: fixtures }).sort()) {
  test(name, async () => {
    const path = join(fixtures, name);
    const actual = await snapshot(readFileSync(path, 'utf8'));
    if (process.env.UPDATE) writeFileSync(`${path}.scopes`, actual);
    assert.equal(actual, readFileSync(`${path}.scopes`, 'utf8'));
  });
}
