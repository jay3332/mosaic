// One package of about 50 files and 7500 lines, out of the examples: the size that the panel beside the source has to be fast with.
import { readFileSync, readdirSync } from 'node:fs';

const examples = new URL('../examples/', import.meta.url);
const read = path => readFileSync(new URL(path, examples), 'utf8');
const modules = folder => readdirSync(new URL(folder, examples)).filter(name => name.endsWith('.mos'));

/**
 * The files by their paths. Each of the apps has a folder, and a package has only one `app`, which is that of `player`.
 * @returns {Record<string, string>}
 */
export const many = () => {
  /** @type {Record<string, string>} */
  const files = {};
  for (const app of readdirSync(new URL('apps/', examples))) {
    for (const name of modules(`apps/${app}/src/`)) {
      const text = read(`apps/${app}/src/${name}`).replace(/^import /gm, `import ${app}.`)
        // Several of them give `int` the same function.
        .replace(/\.of\("/g, `.of_${app}("`).replace('func of(one', `func of_${app}(one`);
      files[`${app}/${name}`] = app === 'player' ? text : withoutApp(text);
    }
  }
  for (const name of modules('./')) files[`single/${name}`] = withoutApp(read(name));
  return files;
};

/** @param {string} text */
const withoutApp = text => text.replace(/^app \w+ \{\n[^]*?^\}\n/gm, '');

if (import.meta.main ?? process.argv[1]?.endsWith('many.mjs')) {
  const files = many(), lines = Object.values(files).join('').split('\n').length;
  console.log(`${Object.keys(files).length} files, ${lines} lines`);
}
