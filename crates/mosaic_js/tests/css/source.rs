//! Style sheets of programs in Mosaic, with the standard library. It says of the tree what a generator does, but nothing of what views mean.

use std::collections::{BTreeSet, HashMap};

use mosaic_check::{Project, check};
use mosaic_ir::mono::mono;
use mosaic_ir::opt::{OptOptions, opt};
use mosaic_ir::style::{Layer, Styles};
use mosaic_ir::{BlockId, CompId, CompUse, ExprKind, Optimize, Program, ThemeId, View};
use mosaic_js::css::{Css, Meaning, Options, Sheet, Target, Times, ViewId};

use super::browser;
use super::program::Made;
use super::shown::Views;
use super::trees::Rng;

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
                let blocks = usage
                    .props
                    .iter()
                    .filter_map(|(_, code)| match code.expr.kind {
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
            for parent in walk.views(&Item {
                comp: id,
                view,
                times: Times::Once,
            }) {
                for item in walk.items(id, &node.children, Times::Once, 0) {
                    let views = walk.views(&item);
                    // The root of a component can be one of several.
                    let times = match views.len() {
                        1 => item.times,
                        _ => item.times.or_not(),
                    };
                    for child in views {
                        walk.css.put(parent, child, times);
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
    times: Times,
}

impl<'p> Walk<'p> {
    /// What can be in a place where these views are written.
    fn items(&self, comp: CompId, views: &'p [View], times: Times, depth: usize) -> Vec<Item<'p>> {
        let block = |comp: CompId, id: BlockId, times| {
            self.items(
                comp,
                &self.program.comps[comp].blocks[id].views,
                times,
                depth + 1,
            )
        };
        let mut out = Vec::new();
        for view in views {
            match view {
                View::Node(_) | View::Comp(_) => out.push(Item { comp, view, times }),
                View::If { then, or_else, .. } => {
                    let both = [Some(*then), *or_else].into_iter().flatten();
                    out.extend(both.flat_map(|id| block(comp, id, times.or_not())));
                }
                View::Match { arms, .. } => {
                    out.extend(arms.iter().flat_map(|arm| block(comp, arm.body, times.or_not())));
                }
                View::For { body, .. } => out.extend(block(comp, *body, Times::Any)),
                View::ProvideContext { body, .. } | View::ProvideService { body, .. } => {
                    out.extend(block(comp, *body, times));
                }
                // Anything that is given to the component. Something can give on what it was given.
                View::Slot { .. } if depth < 8 => {
                    let given = self.given.get(&comp).into_iter().flatten();
                    out.extend(given.flat_map(|(comp, id)| block(*comp, *id, Times::Any)));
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
                vec![self.css.view(
                    node.kind,
                    (style, &layer.slots),
                    Some(item.comp),
                    meaning,
                    name,
                )]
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
            let id = self.css.call(
                root,
                (style, &layer.slots),
                Some(comp),
                Meaning::default(),
                &name,
            );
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
        for item in self.items(comp, &block.views, Times::Once, 0) {
            for id in self.views(&item) {
                self.css.root(comp, id);
                out.push(id);
            }
        }
        out
    }
}

/// The style sheets of all examples and of random programs. A browser understands every word of them, and they are the same each time.
#[test]
fn every_style_sheet_is_right() {
    let folder = browser::folder("css_valid");
    // The sheet, and the custom properties that the program sets.
    let text = |sheet: Sheet| {
        let values = sheet.views.iter().flat_map(|view| &view.values);
        let set = values.filter_map(|value| match &value.target {
            Target::Variable(name) => Some(name.as_str()),
            Target::Style(_) => None,
        });
        let set: BTreeSet<&str> = set.collect();
        format!("{}/* set {set:?} */", sheet.text)
    };
    let put = |name: &str, write: &dyn Fn(bool) -> String| {
        for is_readable in [true, false] {
            let text = write(is_readable);
            assert_eq!(
                text,
                write(is_readable),
                "the style sheet of {name} isn't always the same"
            );
            let name = format!("{name}-{is_readable}.css");
            std::fs::write(folder.join(name), text).expect("a file");
        }
    };
    let examples = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples");
    let mut paths: Vec<_> = std::fs::read_dir(examples)
        .expect("examples")
        .map(|e| e.expect("a file").path())
        .collect();
    paths.sort();
    for path in paths
        .iter()
        .filter(|path| path.extension().is_some_and(|e| e == "mos"))
    {
        let program = program(&std::fs::read_to_string(path).expect("source"));
        put(
            &path.file_stem().expect("a name").to_string_lossy(),
            &|is_readable| {
                let options = Options {
                    is_readable,
                    ..Options::default()
                };
                text(sheet(&program, options))
            },
        );
    }
    for seed in 0..60 {
        let made = Made::new(&mut Rng(seed));
        put(&seed.to_string(), &|is_readable| {
            let options = Options {
                is_readable,
                can_mirror: seed % 2 == 0,
                sets_dark: seed % 3 == 0,
                can_claim: seed % 5 == 0,
                themes: if made.nights.is_empty() {
                    Vec::new()
                } else {
                    vec![ThemeId(2)]
                },
                ..Options::default()
            };
            let mut css = Css::new(&made.program, options);
            let root = Views::new(&made).component(&mut css, made.main);
            css.put_in_window(root);
            text(css.finish())
        });
    }
    if browser::is_there() {
        print!("{}", browser::run(&folder, "valid.js"));
    }
    let _ = std::fs::remove_dir_all(&folder);
}
