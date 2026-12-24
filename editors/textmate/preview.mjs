// Renders Mosaic files with Shiki, to look at the colors in themes people use.
//
//   node preview.mjs out.html [--themes github-light,dark-plus] file.mos…

import { readFileSync, writeFileSync } from 'node:fs';
import { basename } from 'node:path';
import { parseArgs } from 'node:util';
import { createHighlighter } from 'shiki';

const { values, positionals } = parseArgs({
  allowPositionals: true,
  options: { themes: { type: 'string', default: 'github-light,github-dark' } },
});
const [out, ...files] = positionals;
if (!out || files.length === 0) {
  console.error('usage: node preview.mjs out.html [--themes a,b] file.mos…');
  process.exit(2);
}

const grammar = JSON.parse(readFileSync(new URL('./mosaic.tmLanguage.json', import.meta.url), 'utf8'));
const themes = values.themes.split(',');
const highlighter = await createHighlighter({
  themes,
  langs: ['markdown', { ...grammar, name: 'mosaic', aliases: ['mos'], embeddedLangs: ['markdown'] }],
});

const columns = files.flatMap(file => themes.map(theme => {
  const code = highlighter.codeToHtml(readFileSync(file, 'utf8'), { lang: 'mosaic', theme });
  return `<section><h2>${basename(file)}, ${theme}</h2>${code}</section>`;
}));
writeFileSync(out, `<!doctype html>
<meta charset="utf-8">
<title>Mosaic highlighting</title>
<style>
  body { margin: 0; display: grid; grid-template-columns: repeat(${themes.length}, 1fr); font: 13px system-ui }
  h2 { margin: 0; padding: 8px 16px; font-size: 13px }
  pre { margin: 0; padding: 16px; font: 13px/1.5 "JetBrains Mono", monospace; overflow-x: auto }
</style>
${columns.join('\n')}
`);
