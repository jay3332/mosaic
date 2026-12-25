import re
P=r'<<<<<<< [^\n]*\n(.*?)=======\n(.*?)>>>>>>> [^\n]*\n'
def res(p,*texts):
    s=open(p).read(); ms=list(re.finditer(P,s,re.S)); assert len(ms)==len(texts),(p,len(ms))
    for m,t in reversed(list(zip(ms,texts))):
        if callable(t): t=t(m[1],m[2])
        s=s[:m.start()]+t+s[m.end():]
    open(p,'w').write(s); return s
o=lambda a,b:a
t=lambda a,b:b
both=lambda a,b:a+b
C='crates/mosaic_check/src/'
def children(a,b):
    i=a.index("    /// Checks a handler of an event that nothing has")
    return b+"    }\n\n"+a[i:]
res(C+'body/call.rs',"use super::view::Holds;\nuse super::{Body, Direct, Ret, VarKind, Want};\nuse crate::assets::Wanted;\n",children)
res(C+'body/view/mod.rs',"pub(super) use space::Holds;\npub(crate) use style::ALL_COLUMNS;\n")
res(C+'body/view/style.rs',"    Arm, Attr, BinaryOp, CellId, CellKind, Code, Const, Conversion, Expr, ExprKind, Local, LocalId,\n    Pattern, PatternVar, StyleCond, TyId, TypeTable, UnaryOp, ViewKind,\n")
res(C+'collect.rs',o)
res(C+'decl.rs',lambda a,b:a.replace('''    /// Its path as a program writes it: `cards.track_row`, and `json` or `std.icons.all` for the library.
    pub fn written_path(&self) -> String {
        match self.path.strip_prefix("core.") {
            Some(name) if self.is_std => name.to_owned(),
            None if self.is_std => format!("std.{}", self.path),
            _ => self.path.clone(),
        }
    }
''','''    /// Its path as a program writes it: `cards.track_row`, and `json`, `scene3d` or `std.icons.all` for the library.
    pub fn written_path(&self) -> String {
        if !self.is_std {
            return self.path.clone();
        }
        match (reach(&self.path), self.path.strip_prefix("core.")) {
            (Reach::Import(name), _) | (_, Some(name)) => name.to_owned(),
            _ => format!("std.{}", self.path),
        }
    }
'''))
def lib(a,b): return a.replace('const IMPORTED: [(&str, &str); 3] = [','const IMPORTED: [(&str, &str); 4] = [').replace('    ("markdown", MARKDOWN),\n','    ("markdown", MARKDOWN),\n    ("scene3d", "ui.scene3d"),\n').replace("such as `parse`, and","such as `parse`, `Shape` or `Group`, and")
s=res(C+'library.rs',lib,o,lambda a,b:a.replace("Item = &'static str> {","Item = &'static str> + Clone {"))
assert '4] = [' in s and 'Clone' in s
res('crates/mosaic_lsp/tests/session/completion.rs',both)
res('crates/mosaic_preview/src/source.rs','''            let news = match play.map(|play| (unshown(&workspace, &play), play)) {
                Ok((None, play)) => {
                    let assets = places_of_assets(&workspace, &play);
                    News::Program(Box::new(loaded(&workspace, play, assets)))
                }
                Ok((Some(trouble), _)) => {
                    News::Trouble(trouble)
''')
res('crates/mosaic_prove/src/boxes/widths.rs',lambda a,b:a.replace('''            Content::Field(..) | Content::Image { .. } | Content::Icon(_) => Term::zero(),
''','''            Content::Scene if natural => SCENE_SIZE.0.into(),
            Content::Field(..) | Content::Image { .. } | Content::Icon(_) | Content::Scene => {
                Term::zero()
            }
'''))
res('crates/mosaic_scene/README.md',both)
add=lambda a,b:a.replace("{Content, Options, Said, level};","{Content, Options, Said, level, scene_in};").replace("{Content, Options, Said, level, parts};","{Content, Options, Said, level, parts, scene_in};")
for f in ('library','native'): assert 'scene_in' in res(f'crates/mosaic_tools/src/build/{f}.rs',add)
res('crates/mosaic_tools/src/build/web.rs',lambda a,b:b[:b.index("    let how =")]+a)
res('crates/mosaic_tools/src/docs/mod.rs','''            let import = match reach(&name_in_std.replace('/', ".")) {
                Reach::Everywhere => None,
                Reach::Import(name) => Some(name),
                // The members of `asset` have pages, though they are in a module that nobody can import.
                Reach::Inside if prefix(path).is_some() => None,
                Reach::Inside => continue,
            };
''','''                    if let Some(before) = import.or(prefix(path))
''')
res('crates/mosaic_tools/src/docs/words.rs',both)
res('crates/mosaic_tools/src/stage/script.rs',both)
res('spec/src/chapters/07-declarations.typ',both)
res('spec/src/chapters/09-views.typ',both,'''Every view with a box in the window, built in or not, accepts the #term("universal argument")[universal arguments], except for `Span`, which has no box of its own (#sec("text-spans")), and `Router`, which has no root view (#sec("apps-routes")). Things in space have a list of their own (#sec("appendix-properties-things")), for which the steps below are the same.
''')
res('spec/src/chapters/11-layout.typ',lambda a,b:b+a.split("\n",1)[1])
