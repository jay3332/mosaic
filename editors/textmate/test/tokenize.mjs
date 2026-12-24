// Runs the grammar the way VS Code does.

import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import oniguruma from 'vscode-oniguruma';
import textmate from 'vscode-textmate';

const require = createRequire(import.meta.url);

/** Stands in for Markdown, which the editor supplies. */
const MARKDOWN = {
  scopeName: 'text.html.markdown',
  patterns: [
    { name: 'markup.fenced_code.block.markdown', begin: '(^|\\G)```\\w*\\s*$', end: '(^|\\G)```\\s*$' },
    { name: 'markup.inline.raw.string.markdown', match: '`[^`]*`' },
    { name: 'markup.bold.markdown', match: '\\*\\*[^*]+\\*\\*' },
  ],
  repository: {},
};

let loaded;

export function loadGrammar() {
  loaded ??= (async () => {
    const wasm = readFileSync(require.resolve('vscode-oniguruma/release/onig.wasm'));
    await oniguruma.loadWASM(wasm.buffer.slice(wasm.byteOffset, wasm.byteOffset + wasm.byteLength));
    const registry = new textmate.Registry({
      onigLib: Promise.resolve({
        createOnigScanner: patterns => new oniguruma.OnigScanner(patterns),
        createOnigString: text => new oniguruma.OnigString(text),
      }),
      loadGrammar: async scope => {
        if (scope === 'text.html.markdown') return MARKDOWN;
        if (scope !== 'source.mosaic') return null;
        return textmate.parseRawGrammar(readFileSync(new URL('../mosaic.tmLanguage.json', import.meta.url), 'utf8'), 'mosaic.json');
      },
    });
    return registry.loadGrammar('source.mosaic');
  })();
  return loaded;
}

/**
 * @param {string} text
 * @returns {Promise<{ line: number, start: number, end: number, text: string, scopes: string[] }[]>}
 */
export async function tokenize(text) {
  const grammar = await loadGrammar();
  let stack = textmate.INITIAL;
  return text.split('\n').flatMap((content, line) => {
    const { tokens, ruleStack } = grammar.tokenizeLine(content, stack);
    stack = ruleStack;
    return tokens.map(t => ({
      line,
      start: t.startIndex,
      end: Math.min(t.endIndex, content.length),
      text: content.slice(t.startIndex, t.endIndex),
      scopes: t.scopes.slice(1).map(s => s.replace(/\.mosaic$/, '')),
    })).filter(t => t.end > t.start);
  });
}

/** Names what matters: the innermost scope, or the string or comment around it. */
export function describe(token) {
  return token.scopes.filter(s => !s.startsWith('meta.')).join(' ');
}
