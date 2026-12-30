// Builds every variant of every program into dist/<variant>/<program>/{index.html, app.js, app.css}.
//
//   node build.mjs [--variants solid,react] [--programs rows]
//
// With the variable MOSAIC, which names the command `mosaic`, also those of Mosaic, into apps/mosaic/<program>/.
import { execFileSync } from 'node:child_process';
import { copyFileSync, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { parseArgs } from 'node:util';
import babel from '@babel/core';
import { rolldown } from 'rolldown';
import * as svelte from 'svelte/compiler';
import * as vue from 'vue/compiler-sfc';

const here = dirname(fileURLToPath(import.meta.url));
const { values: options } = parseArgs({ options: { variants: { type: 'string' }, programs: { type: 'string' } } });
const titles = { hello: 'Hello', counter: 'Counter', rows: 'Rows', todo: 'To do' };

/** A plugin that turns the files whose path matches `filter` into JavaScript. */
const compiler = (filter, compile, moduleType = 'js') => ({
  name: 'compile',
  async load(path) {
    if (filter.test(path)) return { code: await compile(readFileSync(path, 'utf8'), path), moduleType };
  },
});
/** The module that starts a program. It needs no file. */
const starter = (path, code) => ({
  name: 'start',
  resolveId: id => id === path ? path : null,
  load: id => id === path ? code : null,
});
const withBabel = config => async (code, filename) =>
  (await babel.transformAsync(code, { filename, cwd: here, babelrc: false, configFile: false, parserOpts: { plugins: ['jsx'] }, ...config })).code;

const main = `document.getElementById('main')`;
const variants = {
  vanilla: { entry: program => `./${program}.js`, start: file => `import '${file}';` },
  solid: {
    entry: program => `./${program}.jsx`,
    start: file => `import { render } from 'solid-js/web'; import App from '${file}'; render(App, ${main});`,
    plugins: [compiler(/apps\/solid\/.*\.jsx$/, withBabel({ presets: ['babel-preset-solid'] }))],
  },
  solid2: {
    entry: program => `./${program}.jsx`,
    start: file => `import { render } from '@solidjs/web'; import App from '${file}'; render(App, ${main});`,
    plugins: [compiler(/apps\/solid2\/.*\.jsx$/, withBabel({ plugins: ['@solidjs/babel-plugin'] }))],
    alias: { 'solid-js': 'solid-js-2' },
  },
  svelte: {
    entry: program => `./${program}.svelte`,
    start: file => `import { mount } from 'svelte'; import App from '${file}'; mount(App, { target: ${main} });`,
    plugins: [compiler(/\.svelte$/, (code, filename) =>
      svelte.compile(code, { filename, name: 'App', generate: 'client', runes: true, dev: false, discloseVersion: false }).js.code)],
  },
  react: {
    entry: program => `./${program}.jsx`,
    start: file => `import { createRoot } from 'react-dom/client'; import { createElement } from 'react'; import App from '${file}'; createRoot(${main}).render(createElement(App));`,
    plugins: [compiler(/apps\/react\/.*\.jsx$/, withBabel({ plugins: [['babel-plugin-react-compiler', { panicThreshold: 'all_errors' }]] }), 'jsx')],
    jsxImportSource: 'react',
  },
  preact: {
    entry: program => `./${program}.jsx`,
    start: file => `import { render, h } from 'preact'; import App from '${file}'; render(h(App), ${main});`,
    jsxImportSource: 'preact',
  },
  'vue-vapor': {
    entry: program => `./${program}.vue`,
    start: file => `import { createVaporApp } from 'vue'; import App from '${file}'; createVaporApp(App).mount(${main});`,
    plugins: [compiler(/\.vue$/, (code, filename) => {
      const { descriptor, errors } = vue.parse(code, { filename });
      if (errors.length) throw errors[0];
      return vue.compileScript(descriptor, { id: 'app', inlineTemplate: true, isProd: true }).content;
    })],
  },
};

async function build(variant, program) {
  const { entry, start, plugins = [], alias, jsxImportSource } = variants[variant];
  const from = join(here, 'apps', variant), to = join(here, 'dist', variant, program);
  rmSync(to, { recursive: true, force: true });
  mkdirSync(to, { recursive: true });

  // A page that needs no script has none.
  const hasScript = existsSync(join(from, entry(program)));
  if (hasScript) {
    const input = join(from, '__start.js');
    const bundle = await rolldown({
      input,
      platform: 'browser',
      plugins: [starter(input, start(entry(program))), ...plugins],
      resolve: { alias, conditionNames: ['production', 'browser', 'svelte', 'import', 'module', 'default'] },
      transform: {
        target: 'es2023',
        jsx: jsxImportSource && { runtime: 'automatic', importSource: jsxImportSource },
        define: {
          'process.env.NODE_ENV': '"production"',
          __VUE_OPTIONS_API__: 'false', __VUE_PROD_DEVTOOLS__: 'false', __VUE_PROD_HYDRATION_MISMATCH_DETAILS__: 'false',
        },
      },
    });
    await bundle.write({ file: join(to, 'app.js'), format: 'esm', minify: true, comments: false });
    await bundle.close();
  }

  const style = ['base', program].map(name => readFileSync(join(here, 'shared/style', `${name}.css`), 'utf8')).join('');
  writeFileSync(join(to, 'app.css'), style.replace(/\s*([{},;])\s*/g, '$1').replace(/: /g, ':').replaceAll(';}', '}').trim());

  const body = join(from, `${program}.html`);
  const content = existsSync(body) ? readFileSync(body, 'utf8').replace(/<!--.*?-->|\n\s*/gs, '') : '';
  writeFileSync(join(to, 'index.html'),
    `<!doctype html><html lang=en><meta charset=utf-8><meta name=viewport content="width=device-width"><title>${titles[program]}</title>` +
    `<link rel=stylesheet href=app.css>${hasScript ? '<script type=module src=app.js></script>' : ''}<body><div id=main>${content}</div>`);
}

/** Counter and to-do list are the same source as the native programs. */
function buildMosaic(program) {
  const own = join(here, 'apps/mosaic'), to = join(own, program), selectors = `${to}.json`;
  const source = [own, join(here, '../native/apps/mosaic')].map(folder => join(folder, `${program}.mos`)).find(existsSync);
  rmSync(to, { recursive: true, force: true });
  execFileSync(process.env.MOSAIC, ['build', source, '--target', 'web', '--offline', '--quiet', '--out', to], { stdio: 'inherit' });
  if (existsSync(selectors)) copyFileSync(selectors, join(to, 'bench.json'));
}
if (process.env.MOSAIC) variants.mosaic = {};

const list = (text, all) => text ? text.split(',') : all;
for (const variant of list(options.variants, Object.keys(variants))) {
  if (!variants[variant]) throw new Error(`There is no variant "${variant}". There are ${Object.keys(variants).join(', ')}.`);
  for (const program of list(options.programs, Object.keys(titles))) await (variant === 'mosaic' ? buildMosaic(program) : build(variant, program));
  console.log(`Built ${variant}`);
}
