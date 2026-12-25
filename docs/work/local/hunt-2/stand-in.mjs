// Runs the first test of a kept page with the stand-in for a browser: node stand-in.mjs <absolute folder>
import { readFileSync } from 'node:fs';
const folder = process.argv[2];
const { install } = await import(folder + '/window.js');
install({ css: readFileSync(folder + '/app.css', 'utf8') });
const { tests, runTest } = await import(folder + '/app.js');
await runTest(tests[0][1], tests[0][2]).then(() => console.log('ends'), e => console.log('stops: ' + (e.code || '') + ' ' + e.stack));
