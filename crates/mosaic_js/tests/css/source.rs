//! Style sheets of programs in Mosaic, with the standard library. It says of the tree what a generator does, but nothing of what views mean.

use std::collections::HashMap;

use mosaic_check::{Project, check};
use mosaic_ir::mono::mono;
use mosaic_ir::opt::{OptOptions, opt};
use mosaic_ir::style::{Layer, Styles};
use mosaic_ir::{BlockId, CompId, CompUse, ExprKind, Optimize, Program, View};
use mosaic_js::css::{Css, Meaning, Options, Sheet, ViewId};

/// A program as backends get it.
pub fn program(source: &str) -> Program {
    let project = Project::single("main.mos", source);
    let checked = check(&project);
    if let Some(d) = checked.diagnostics.iter().find(|d| d.is_error()) {
        panic!("{}", mosaic_base::render::text(project.sources(), d, false));
    }
    let program = mono(checked.program).expect("a finite program");
    opt(program, &OptOptions::release(Optimize::Balanced))
}

/// The style sheet of a program with everything in it.
pub fn sheet<'p>(program: &'p Program, options: Options<'p>) -> Sheet {
    let mut walk = Walk {
        program,
        css: Css::new(program, options),
        styles: Styles::new(program),
        known: HashMap::new(),
        given: HashMap::new(),
    };
    let blocks = || {
        let comps = program.comps.iter_enumerated();
        comps.flat_map(|(id, comp)| comp.blocks.iter().map(move |block| (id, &block.views)))
    };
    for (id, views) in blocks() {
        each(views, &mut |view| {
            if let View::Comp(usage) = view {
                let blocks = usage.props.iter().filter_map(|(_, code)| match code.expr.kind {
                    ExprKind::ViewBlock(block) => Some((id, block)),
                    _ => None,
                });
                walk.given.entry(usage.comp).or_default().extend(blocks);
            }
        });
    }
    for (id, views) in blocks() {
        each(views, &mut |view| {
            let View::Node(node) = view else { return };
            for parent in walk.views(&Item { comp: id, view, always: true }) {
                for item in walk.items(id, &node.children, true, 0) {
                    for child in walk.views(&item) {
                        walk.css.put(parent, child, item.always);
                    }
                }
            }
        });
    }
    for window in program.app.iter().flat_map(|app| &app.windows) {
        for root in walk.roots(window.comp) {
            walk.css.put_in_window(root);
        }
    }
    walk.css.finish()
}

/// Calls `f` for all views in one block.
fn each<'p>(views: &'p [View], f: &mut dyn FnMut(&'p View)) {
    for view in views {
        f(view);
        if let View::Node(node) = view {
            each(&node.children, f);
        }
    }
}

struct Walk<'p> {
    program: &'p Program,
    css: Css<'p>,
    styles: Styles,
    /// What nodes and calls became, by their address.
    known: HashMap<usize, Vec<ViewId>>,
    /// Blocks that are given to a component.
    given: HashMap<CompId, Vec<(CompId, BlockId)>>,
}

/// A node or a call that can be somewhere.
struct Item<'p> {
    comp: CompId,
    view: &'p View,
    always: bool,
}

impl<'p> Walk<'p> {
    /// What can be in a place where these views are written.
    fn items(&self, comp: CompId, views: &'p [View], always: bool, depth: usize) -> Vec<Item<'p>> {
        let block = |comp: CompId, id: BlockId, always| {
            self.items(comp, &self.program.comps[comp].blocks[id].views, always, depth + 1)
        };
        let mut out = Vec::new();
        for view in views {
            match view {
                View::Node(_) | View::Comp(_) => out.push(Item { comp, view, always }),
                View::If { then, or_else, .. } => {
                    let both = [Some(*then), *or_else].into_iter().flatten();
                    out.extend(both.flat_map(|id| block(comp, id, false)));
                }
                View::Match { arms, .. } => {
                    out.extend(arms.iter().flat_map(|arm| block(comp, arm.body, false)));
                }
                View::For { body, .. } => out.extend(block(comp, *body, false)),
                View::ProvideContext { body, .. } | View::ProvideService { body, .. } => {
                    out.extend(block(comp, *body, always));
                }
                // Anything that is given to the component. Something can give on what it was given.
                View::Slot { .. } if depth < 8 => {
                    let given = self.given.get(&comp).into_iter().flatten();
                    out.extend(given.flat_map(|(comp, id)| block(*comp, *id, false)));
                }
                View::Slot { .. } => {}
            }
        }
        out
    }

    fn views(&mut self, item: &Item<'p>) -> Vec<ViewId> {
        let address = std::ptr::from_ref(item.view) as usize;
        if let Some(known) = self.known.get(&address) {
            return known.clone();
        }
        let ids = match item.view {
            View::Node(node) => {
                let layer = self.styles.node(self.program, node).expect("few slots");
                let style = &self.styles[layer.style];
                let name = node.kind.name();
                let meaning = Meaning::default();
                vec![self.css.view(node.kind, (style, &layer.slots), Some(item.comp), meaning, name)]
            }
            View::Comp(usage) => self.call(item.comp, usage),
            _ => Vec::new(),
        };
        self.known.insert(address, ids.clone());
        ids
    }

    fn call(&mut self, comp: CompId, usage: &'p CompUse) -> Vec<ViewId> {
        let roots = self.roots(usage.comp);
        let layer: Option<Layer<'_>> = self.styles.outer(self.program, usage).expect("few slots");
        let Some(layer) = layer else { return roots };
        let name = self.program.comps[usage.comp].name.to_string();
        let style = &self.styles[layer.style];
        let add = |root| {
            let id = self.css.call(root, (style, &layer.slots), Some(comp), Meaning::default(), &name);
            self.css.root(usage.comp, id);
            id
        };
        roots.into_iter().map(add).collect()
    }

    /// The elements that a component can be.
    fn roots(&mut self, comp: CompId) -> Vec<ViewId> {
        let Some(block) = self.program.comps[comp].blocks.raw.first() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for item in self.items(comp, &block.views, true, 0) {
            for id in self.views(&item) {
                self.css.root(comp, id);
                out.push(id);
            }
        }
        out
    }
}

#[test]
fn examples() {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples");
    let folder = std::env::var("MOSAIC_EXAMPLES").unwrap_or(folder.into());
    let mut paths: Vec<_> = std::fs::read_dir(folder).expect("examples").map(|e| e.expect("a file").path()).collect();
    paths.sort();
    for path in paths.iter().filter(|path| path.extension().is_some_and(|e| e == "mos")) {
        let source = std::fs::read_to_string(path).expect("source");
        let Ok(program) = std::panic::catch_unwind(|| program(&source)) else { continue };
        let start = std::time::Instant::now();
        let sheet = sheet(&program, Options { is_readable: std::env::var("READ").is_ok(), ..Options::default() });
        println!("{path:?}: {} views, {} bytes, {:?}", sheet.views.len(), sheet.text.len(), start.elapsed());
        std::fs::write(std::env::temp_dir().join(path.file_name().unwrap()).with_extension("css"), &sheet.text).unwrap();
    }
}
