#!/usr/bin/env node
// Takes the picture that other places show beside a link to the site: the beginning of the first page. `node site/card.mjs` after building.

import { writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium } from 'playwright';
import { serve } from './serve.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const site = await serve(process.argv[2] ?? join(here, 'dist'));
const browser = await chromium.launch();
const page = await browser.newPage({ viewport: { width: 1200, height: 630 } });
await page.goto(site.address);
await page.addStyleTag({ content: 'header,.landing .w4 p:last-child{display:none!important}.landing{--word:14.6vw}.hero{height:630px;grid-template-rows:repeat(3,1fr)}' });
await page.evaluate(() => document.fonts.ready);
writeFileSync(join(here, 'files/card.png'), await page.screenshot());
await browser.close();
site.close();
