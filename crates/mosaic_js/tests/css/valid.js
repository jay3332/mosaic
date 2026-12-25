// Whether Chromium understands every selector, query and declaration of the style sheets in this folder.
'use strict';
const { chromium } = require('playwright'), fs = require('fs');

function check(text) {
  const wrong = [], names = new Set(), uses = new Set(), sheet = new CSSStyleSheet(), counts = { rules: 0, decls: 0 };
  // For other browsers, and what Chromium on a computer has no use for.
  const foreign = /^(-webkit-.*|text-size-adjust|field-sizing|interpolate-size)$/;
  // Every pair of braces, by what is in front of them.
  const read = (from, inside) => {
    let start = from, i = from;
    for (; i < text.length && text[i] !== '}'; i++) {
      if (text[i] === '"') i = text.indexOf('"', i + 1);
      const isNote = text.startsWith('/*', i);
      if (!isNote && text[i] !== '{') continue;
      const head = text.slice(start, i).trim();
      i = isNote ? text.indexOf('*/', i) + 1 : head[0] === '@' ? group(head, i + 1) : rule(head, i + 1, inside);
      start = i + 1;
    }
    return i;
  };
  const group = (head, from) => {
    if (/^@keyframes/.test(head)) names.add(head);
    for (const name of head.match(/^@container (?!not )[\w-]+/) ?? []) uses.add(name);
    const query = head.match(/^@(media|container|supports|layer|keyframes)\s*(.*)$/s);
    if (!query) wrong.push(head);
    else if (query[1] === 'media' && matchMedia(query[2]).media === 'not all') wrong.push(head);
    else if (query[1] === 'supports' && !CSS.supports(query[2])) wrong.push(head);
    return read(from, query?.[1]);
  };
  const rule = (head, from, inside) => {
    const end = text.indexOf('}', from);
    counts.rules++;
    try {
      if (inside !== 'keyframes') document.querySelector(head);
    } catch {
      wrong.push(head);
    }
    for (const decl of text.slice(from, end).split(';')) {
      const colon = decl.indexOf(':'), name = decl.slice(0, colon).trim(), value = decl.slice(colon + 1).replace('!important', '').trim();
      if (!decl.trim()) continue;
      counts.decls++;
      if (name.startsWith('--')) names.add(name);
      // A view can have a class of the layout style sheet of which it has something else for each value.
      for (const [, used] of inside === 'layer' ? [] : value.matchAll(/var\((--(?!no\))[\w-]+)\)/g)) uses.add(used);
      if (name === 'animation' && value !== 'none') value.replace(/\([^)]*\)/g, '').split(',').forEach(one => uses.add('@keyframes ' + one.trim().split(' ').at(-1)));
      if (name === 'container') value.split('/')[0].trim().split(' ').forEach(one => names.add('@container ' + one));
      if (!name.startsWith('--') && !foreign.test(name) && !CSS.supports(name, value) || !value) wrong.push(`${head} { ${decl} }`);
    }
    return end;
  };
  const end = read(0);
  if (end < text.length) wrong.push(`something is after the end: ${text.slice(end, end + 50)}`);
  for (const [name] of text.slice(text.lastIndexOf('/* set')).matchAll(/--[\w-]+/g)) names.add(name);
  for (const name of uses) if (!names.has(name)) wrong.push(`${name} is nowhere`);
  sheet.replaceSync(text);
  const all = rules => [...rules].reduce((n, rule) => n + (rule.cssRules && !rule.selectorText && !rule.keyText ? all(rule.cssRules) : 1), 0);
  if (all(sheet.cssRules) !== counts.rules) wrong.push(`${counts.rules} rules, but the browser has ${all(sheet.cssRules)}`);
  return { wrong, ...counts };
}

async function main() {
  const browser = await chromium.launch({ timeout: 300000 }), page = await browser.newPage();
  let rules = 0, decls = 0, failed = 0;
  for (const name of fs.readdirSync('.').filter(name => name.endsWith('.css'))) {
    const found = await page.evaluate(check, fs.readFileSync(name, 'utf8'));
    rules += found.rules, decls += found.decls, failed += found.wrong.length;
    if (found.wrong.length) console.log(`${name}:\n  ${found.wrong.slice(0, 12).join('\n  ')}`);
  }
  console.log(`${rules} rules with ${decls} declarations`);
  await browser.close();
  process.exit(failed ? 1 : 0);
}

main().catch(error => { console.error(error); process.exit(1); });
