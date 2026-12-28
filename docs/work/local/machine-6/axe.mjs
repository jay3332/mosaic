import { serve } from '../../../../site/serve.mjs';
import { readFileSync } from 'fs'; import { createRequire } from 'module';
const { chromium } = createRequire(process.cwd()+'/site/')('playwright');
const axe=readFileSync('site/node_modules/axe-core/axe.min.js','utf8');
const site=await serve('site/dist'); const b=await chromium.launch(); const seen=new Map();
const paths=(process.argv[2]??['', 'guide/', 'guide/state','guide/finished-app','tutorials/timer','reference/','reference/Button','reference/words','reference/language/layout-model','reference/command','reference/messages/','reference/messages/type.mismatch','examples/','examples/invite_row','agents/','agents/mosaic','spec/','spec/types','spec/appendix-diagnostics','status','not/there'].join()).split(',');
for (const m of ['light','dark']) for (const w of [390,1280]) { const c=await b.newContext({viewport:{width:w,height:800},colorScheme:m}); for (const path of paths) { const p=await c.newPage(); await p.goto(site.address+path); await p.evaluate(axe); const {violations}=await p.evaluate(()=>axe.run({runOnly:['wcag2a','wcag2aa','wcag21a','wcag21aa','wcag22aa','best-practice']})); for (const v of violations) for (const n of v.nodes) { const k=v.id+' | '+n.target.join(' ').replace(/\d+/g,'N').slice(0,90); if(!seen.has(k)) seen.set(k,[0,path,m,w,n.failureSummary.slice(0,260),n.html.slice(0,140)]); seen.get(k)[0]++; } await p.close(); } await c.close(); }
for (const [k,v] of [...seen].sort((a,b)=>b[1][0]-a[1][0]).slice(0,30)) console.log(k,'\n   ',v.join(' | ').replace(/\s+/g,' '));
console.log(seen.size,'kinds'); await b.close(); site.close();
