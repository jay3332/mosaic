// Plays the editor for the page of the panel, in Chromium: it gives the page that the extension makes, with the colors of the editor, takes the place of
// the extension, and gives nothing else.
import { existsSync, readFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { createRequire } from 'node:module';
import { extname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { page as pageOf } from '../src/page.ts';

let chromium;
try {
  ({ chromium } = createRequire(import.meta.url)('playwright'));
} catch {}

const dist = fileURLToPath(new URL('../dist/', import.meta.url));
/** Why there is no browser, or false. */
export const skip = !chromium ? 'there is no Playwright' : !existsSync(`${dist}show.wasm`) && 'there is no playground/show.wasm';

const TYPES = { '.js': 'text/javascript', '.css': 'text/css', '.wasm': 'application/wasm' };
/** What the editor calls some of its colors, in its usual themes. */
const THEMES = {
  dark: {
    kinds: 'vscode-dark', background: '#1f1f1f', foreground: '#cccccc', descriptionForeground: '#9d9d9d', focusBorder: '#0078d4', 'editorGroup-border': '#ffffff17', 'sideBar-background': '#181818',
    'dropdown-background': '#313131', 'dropdown-foreground': '#cccccc', 'dropdown-border': '#3c3c3c', 'input-background': '#313131', 'input-foreground': '#cccccc', 'input-border': '#3c3c3c',
    'toolbar-hoverBackground': '#5a5d5e50', 'inputOption-activeBackground': '#2489db82', 'inputOption-activeBorder': '#2488db', 'inputOption-activeForeground': '#ffffff',
    'editorWidget-background': '#202020', 'editorWidget-foreground': '#cccccc', 'editorError-foreground': '#f14c4c', 'inputValidation-errorBorder': '#be1100',
    'button-secondaryBackground': '#313131', 'button-secondaryForeground': '#cccccc', 'button-secondaryHoverBackground': '#3c3c3c', 'textLink-foreground': '#4daafc',
  },
  light: {
    kinds: 'vscode-light', background: '#ffffff', foreground: '#3b3b3b', descriptionForeground: '#3b3b3b', focusBorder: '#005fb8', 'editorGroup-border': '#e5e5e5', 'sideBar-background': '#f8f8f8',
    'dropdown-background': '#ffffff', 'dropdown-foreground': '#3b3b3b', 'dropdown-border': '#cecece', 'input-background': '#ffffff', 'input-foreground': '#3b3b3b', 'input-border': '#cecece',
    'toolbar-hoverBackground': '#b8b8b850', 'inputOption-activeBackground': '#bed6ed', 'inputOption-activeBorder': '#005fb8', 'inputOption-activeForeground': '#000000',
    'editorWidget-background': '#f8f8f8', 'editorWidget-foreground': '#3b3b3b', 'editorError-foreground': '#e51400', 'inputValidation-errorBorder': '#be1100',
    'button-secondaryBackground': '#e5e5e5', 'button-secondaryForeground': '#3b3b3b', 'button-secondaryHoverBackground': '#cccccc', 'textLink-foreground': '#005fb8',
  },
  contrast: {
    kinds: 'vscode-high-contrast', background: '#000000', foreground: '#ffffff', descriptionForeground: '#ffffffb3', focusBorder: '#f38518', contrastBorder: '#6fc3df', 'editorGroup-border': '#6fc3df', 'sideBar-background': '#000000',
    'dropdown-background': '#000000', 'dropdown-foreground': '#ffffff', 'dropdown-border': '#6fc3df', 'input-background': '#000000', 'input-foreground': '#ffffff', 'input-border': '#6fc3df',
    'toolbar-hoverOutline': '#f38518', 'inputOption-activeBorder': '#6fc3df', 'inputOption-activeBackground': '#00000000', 'inputOption-activeForeground': '#ffffff',
    'editorWidget-background': '#0c141f', 'editorWidget-foreground': '#ffffff', 'editorError-foreground': '#f48771', 'inputValidation-errorBorder': '#be1100',
    'button-secondaryForeground': '#ffffff', 'textLink-foreground': '#21a6ff',
  },
};

/** Begins a server for the page, and a browser. */
export async function begin() {
  const server = createServer(({ url }, answer) => {
    if (url === '/') {
      const nonce = 'abcdef';
      return answer.writeHead(200, { 'content-type': 'text/html' }).end(pageOf({ script: '/panel.js', style: '/panel.css', module: '/show.wasm', all: "'self'" }, nonce));
    }
    if (!existsSync(dist + url.slice(1))) return answer.writeHead(404).end();
    answer.writeHead(200, { 'content-type': TYPES[extname(url)] ?? 'text/plain' }).end(readFileSync(dist + url.slice(1)));
  });
  await new Promise(done => server.listen(0, '127.0.0.1', done));
  const browser = await chromium.launch();
  return {
    /** A panel as the editor opens it. `kept` is what it remembers from before, and `start` what the extension says first. */
    async open({ theme = 'dark', width = 480, height = 600, start = {}, kept, scale = 1 } = {}) {
      const context = await browser.newContext({ viewport: { width, height }, deviceScaleFactor: scale });
      const page = await context.newPage();
      page.problems = [];
      page.on('pageerror', error => page.problems.push(String(error)));
      page.on('console', message => ['error', 'warning'].includes(message.type()) && page.problems.push(message.text()));
      await page.addInitScript(({ kept, start }) => {
        globalThis.heard = [];
        globalThis.kept = kept;
        globalThis.acquireVsCodeApi = () => ({
          getState: () => globalThis.kept,
          setState: state => void (globalThis.kept = structuredClone(state)),
          postMessage: message => {
            heard.push(structuredClone(message));
            if (message.type === 'ready') postMessage({ type: 'start', chosen: {}, stays: false, ...start });
          },
        });
        addEventListener('DOMContentLoaded', () => setTheme('dark'));
      }, { kept, start });
      await page.addInitScript(themes => {
        globalThis.setTheme = name => {
          const { kinds, ...colors } = themes[name];
          document.body.className = kinds;
          const { style } = document.documentElement;
          style.cssText = '';
          for (const [name, color] of Object.entries(colors)) style.setProperty(`--vscode-${name}`, color);
          style.setProperty('--vscode-editor-background', colors.background);
          style.setProperty('--vscode-font-family', 'system-ui, "Liberation Sans", sans-serif');
          style.setProperty('--vscode-font-size', '13px');
        };
      }, THEMES);
      await page.goto(`http://127.0.0.1:${server.address().port}/`);
      await page.evaluate(theme => setTheme(theme), theme);
      return page;
    },
    async end() {
      await browser.close();
      server.close();
    },
  };
}

/** Says to the page what the extension says when texts are different. All of them, unless there is `gone`. */
export const say = (page, files, { component = null, gone, isFromHere = false, packages = null } = {}) => page.evaluate(message => postMessage(message), {
  type: 'files', component, gone, isFromHere, packages, spot: { uri: 'file:///main.mos', line: 0, character: 0 },
  files: Object.entries(files).map(([path, text]) => ({ path, text })),
});
