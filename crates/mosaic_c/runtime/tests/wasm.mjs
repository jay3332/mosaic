// Runs a program for wasm32-wasi: `node wasm.mjs program.wasm [arguments]`
import { readFileSync } from 'node:fs';
import { WASI } from 'node:wasi';
process.removeAllListeners('warning');
const wasi = new WASI({ version: 'preview1', args: process.argv.slice(2), env: {}, preopens: {} });
const program = await WebAssembly.instantiate(readFileSync(process.argv[2]), wasi.getImportObject());
process.exitCode = wasi.start(program.instance);
