// Asks the module about the place of `‸` in a text. `MODULE=<file>` takes another one than playground/mosaic.wasm.
import { readFileSync } from 'node:fs';
import { open } from '../../../../playground/compiler/module.js';
const c = open(new WebAssembly.Module(readFileSync(process.env.MODULE ?? new URL('../../../../playground/mosaic.wasm', import.meta.url))));
export const about = (method, text) => { const at = text.indexOf('‸'), whole = text.replace('‸', ''); const line = whole.slice(0, at).split('\n').length - 1, character = at - whole.lastIndexOf('\n', at - 1) - 1; const a = c.ask({ do: 'ask', files: [{ path: 'main.mos', text: whole }], message: { id: 1, method: 'textDocument/' + method, params: { textDocument: { uri: 'play:///main.mos' }, position: { line, character } } } }); if (a.error || a.said[0].error) throw Error(JSON.stringify(a)); return a.said[0].result; };
export const labels = t => about('completion', t).items.map(i => i.label);
export const show = t => { const l = labels(t); console.log(JSON.stringify(t.slice(-70)), l.length, l.slice(0, 14).join(' | ')); };
