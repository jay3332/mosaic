# Layout in CSS

DRAFT

## Stylesheet

```css
.m { box-sizing: border-box; margin: 0; padding: 0; border: 0 solid; flex: none; }

.R { display: flex; align-items: center; }
.C { display: flex; flex-direction: column; align-items: stretch; }
.B { display: grid; align-items: stretch; justify-items: stretch; }
.flow { flex-wrap: wrap; align-content: flex-start; }
.box { grid-template: 100% / 100%; }
.box > .m { grid-area: 1 / 1 !important; }
.grid { grid-auto-rows: minmax(max-content, auto); align-content: start; }
.B > .sp { grid-column: var(--col, span min(var(--span), var(--in))); }
.c1 > .m { --in: 1; }
.c2 > .m { --in: 2; }
.c3 > .m { --in: 3; }
.c4 > .m { --in: 4; }
.fit > .m { --col: 1 / -1; }
.grid:not(.fit) > .m { --col: initial; }
.limit { display: grid; grid-template: 100% / 100%; }
.cut { display: grid; grid-template-columns: minmax(0, 1fr); grid-auto-rows: max-content; }
.scroll { display: flex; }
.scroll.cut { display: grid; grid-template-rows: 100%; }
.scroll > * { flex: 1 1 auto; min-width: 0; min-height: 0; }
.Sy { overflow: hidden auto; }
.Sx { overflow: auto hidden; align-items: stretch; }
.Sb { overflow: auto; }

.R > .as { align-self: var(--ay); }
.C > .as { align-self: var(--ax); }
.B > .as { align-self: var(--ay); justify-self: var(--ax); }

.R > .m { flex: 0 1 auto; }
.R > .w { flex-shrink: 0; }
.fx { --fx: 1; }
.fy { --fy: 1; }
.R > .fx { flex: var(--fx) 1 0%; }
.C > .fx, .B > .fx { width: 100%; }
.C > .hx, .B > .hx { width: fit-content; }

.hy { height: fit-content; }
.C > .fy { flex: var(--fy) 1 0%; }
.R > .fy { align-self: stretch; }
.B > .fy { height: 100%; }
.R > .st, .B > .st:not(.fl) { align-self: stretch; }

.ratio { aspect-ratio: var(--ratio); min-height: 0; }
.C > .ratio { min-width: 0; }
.C > .ratio.fl, .B > .ratio.fl { aspect-ratio: auto; min-height: auto; }

.R > .fl { flex: var(--fl) 1 0%; width: auto !important; }
.C > .fl { flex: var(--fl) 1 0%; height: auto !important; }
.B > .fl { width: 100% !important; height: 100% !important; }

.C > .s:not(.h, .ratio), .C > .s.fl { flex-shrink: 1; min-height: 0; }
.Sy > .s:not(.h, .ratio), .Sy > .s.fl { flex-shrink: 0; min-height: auto; }

.Sx > .m { flex-shrink: 0; }
.Sx > .fx, .Sx > .fl { min-width: max-content; }
.Sb > .m:not(.w) { min-width: max-content; }

.pic { min-width: 0; max-width: 100%; }
.pic.w { max-width: none; }
.R > .pic.fl, .B > .pic.fl { max-width: 100%; }
.Sx > .pic.m, .Sb > .pic.m { max-width: none; }
.cover, .C > .pic.fl, .B > .pic.fl { contain: size; }
.C > .pic.fl:not(.w, .icon), .C > .pic.fl.wr:not(.icon) { width: 100% !important; }
.icon { contain: size; contain-intrinsic-size: var(--icon); }

.L { position: fixed; inset-block-start: 0; inset-inline-start: 0; max-width: 100%; max-height: 100%; }
.L.fy, .L.fl { height: 100% !important; }

.Sy { --kt: 0px; --kb: 0px; --ks: auto; --ke: auto; }
.Sx { --kt: auto; --kb: auto; --ks: 0px; --ke: 0px; }
.Sb { --kt: 0px; --kb: 0px; --ks: 0px; --ke: 0px; }
.L { --kt: auto; --kb: auto; --ks: auto; --ke: auto; }
.kt, .kb, .ks, .ke { position: sticky; }
.kt { inset-block-start: var(--kt, auto); }
.kb { inset-block-end: var(--kb, auto); }
.ks { inset-inline-start: var(--ks, auto); }
.ke { inset-inline-end: var(--ke, auto); }

.bl > .p:not(.as), .B.bl > .fy:not(.as), .B.bl > .fl:not(.as), .B > .ab.fy, .B > .ab.fl, .box > .ab { align-self: start; }
```
