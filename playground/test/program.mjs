// Programs for the preview, until the generator makes them: written by hand in its form, for the examples of the runtime, and small ones that try to do harm.
import { readFileSync } from 'node:fs';
import { modules } from '../../crates/mosaic_js/runtime/names.js';
import { source } from '../../crates/mosaic_js/runtime/build.mjs';

/** @param {string} name @param {string} file */
const read = (name, file) => readFileSync(new URL(`../../crates/mosaic_js/runtime/examples/${name}/${file}`, import.meta.url), 'utf8');

/** All names of the runtime are different, so its parts can stand one after the other in one script. @param {string} code */
const inOneScope = code => code.replace(/^import\s[^;]*;$/gm, '').replace(/^export (?=const|let|function|class|async)/gm, '');

/** What `compile` answers. @param {string} html @param {string} css @param {string} js */
export const answer = (html, css, js) => {
  const page = `<!doctype html>\n<html>\n<head>\n<meta charset="utf-8">\n<meta name="viewport" content="width=device-width, initial-scale=1">\n<style>${css}</style>\n</head>\n<body>${html}<script type="module">${js.replaceAll('</script', '<\\/script')}</script></body>\n</html>\n`;
  const [htmlSize, cssSize, jsSize] = [html, css, js].map(text => Buffer.byteLength(text));
  return { ok: true, html, css, js, page, packages: [], sizes: { html: htmlSize, css: cssSize, js: jsSize } };
};

/** An example of the runtime. @param {string} name */
export const example = name => {
  const used = JSON.parse(read(name, 'parts.json'));
  // Spaces between elements would be nodes, and nodes are found by their place.
  const [, attributes, body] = /<body([^>]*)>([^]*)$/.exec(read(name, 'index.html').replace(/>\s+</g, '><').trim()) ?? [];
  const start = attributes ? `document.body.className = ${JSON.stringify(/class="?([^">]*)/.exec(attributes)?.[1] ?? '')};\n` : '';
  return answer(body, read(name, 'app.css'), start + modules.map((/** @type {string} */ name) => inOneScope(source(name, used))).join('\n') + `\n{\n${inOneScope(read(name, 'app.js'))}}\n`);
};

/** @param {string} js */
export const script = js => answer('<h1>Hello</h1>', 'body { font: 16px sans-serif }', js);

/**
 * Lets the page believe that its compiler can make programs. A program with `page: todo` in a comment has the page `todo`, and others have the first one.
 * @param {Record<string, object>} pages
 * @returns {(path: string, answer: import('node:http').ServerResponse) => boolean}
 */
export const withPages = pages => (path, answer) => {
  /** @param {string} text */
  const send = text => (answer.writeHead(200, { 'content-type': 'text/javascript' }).end(text), true);
  if (path.endsWith('/made/about.js')) return send(readFileSync(new URL('../made/about.js', import.meta.url), 'utf8').replace('web = false', 'web = true'));
  if (path.endsWith('/compiler/index.js')) return send(`
import { start as begin } from './original.js';
export * from './original.js';
const pages = ${JSON.stringify(pages)}, names = Object.keys(pages);
export const start = options => {
  const mosaic = begin(options);
  const compile = mosaic.compile.bind(mosaic);
  mosaic.compile = async files => {
    const answer = await compile(files);
    return answer && 'reason' in answer ? pages[names.find(name => files['main.mos'].includes('page: ' + name)) ?? names[0]] : answer;
  };
  return mosaic;
};`);
  if (path.endsWith('/compiler/original.js')) return send(readFileSync(new URL('../compiler/index.js', import.meta.url), 'utf8'));
  return false;
};
