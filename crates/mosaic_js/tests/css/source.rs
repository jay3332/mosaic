//! Style sheets of programs in Mosaic, with the standard library. It says of the tree what a generator does, but nothing of what views mean.

use std::collections::{BTreeSet, HashMap};

use mosaic_check::{Project, check, load};
use mosaic_ir::mono::mono;
use mosaic_ir::opt::{OptOptions, opt};
use mosaic_ir::style::{Layer, Styles};
use mosaic_ir::{BlockId, CompId, CompUse, ExprKind, Optimize, Program, ThemeId, View};
use mosaic_js::css::{Count, Css, Meaning, Options, Sheet, Target, ViewId};

use super::browser;
use super::program::Made;
use super::shown::Views;
use super::trees::Rng;

/// A program as backends get it.
pub fn program(source: &str) -> Program {
    compile(&Project::single("main.mos", source))
}

fn compile(project: &Project) -> Program {
    let checked = check(project);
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
        styles: Styles::for_queries(program),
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
                count: Count::One,
            }) {
                for item in walk.items(id, &node.children, Count::One, 0) {
                    for child in walk.views(&item) {
                        walk.css.put(parent, child, item.count);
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
    count: Count,
}

impl<'p> Walk<'p> {
    /// What can be in a place where these views are written.
    fn items(&self, comp: CompId, views: &'p [View], count: Count, depth: usize) -> Vec<Item<'p>> {
        let block = |comp: CompId, id: BlockId, count| {
            self.items(
                comp,
                &self.program.comps[comp].blocks[id].views,
                count,
                depth + 1,
            )
        };
        let mut out = Vec::new();
        for view in views {
            match view {
                View::Node(_) | View::Comp(_) => out.push(Item { comp, view, count }),
                View::If { then, or_else, .. } => {
                    let both = [Some(*then), *or_else].into_iter().flatten();
                    out.extend(both.flat_map(|id| block(comp, id, count.maybe())));
                }
                View::Match { arms, .. } => {
                    out.extend(
                        arms.iter()
                            .flat_map(|arm| block(comp, arm.body, count.maybe())),
                    );
                }
                View::For { body, .. } => out.extend(block(comp, *body, Count::Many)),
                View::ProvideContext { body, .. } | View::ProvideService { body, .. } => {
                    out.extend(block(comp, *body, count));
                }
                // Anything that is given to the component. Something can give on what it was given.
                View::Slot { .. } if depth < 8 => {
                    let given = self.given.get(&comp).into_iter().flatten();
                    out.extend(given.flat_map(|(comp, id)| block(*comp, *id, Count::Many)));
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
        for item in self.items(comp, &block.views, Count::One, 0) {
            for id in self.views(&item) {
                self.css.root(comp, id);
                out.push(id);
            }
        }
        out
    }
}

/// What fills a box has no say in how wide it is when something beside it has a width of its own, also where one component is in several places.
#[test]
fn what_fills_a_box_has_no_say_in_every_place() {
    const PARTS: &str = "
component Panel {
  property has_cross: bool
  property children: View
  Box {
    Column { children }
    if has_cross { Box(width: 30px, height: 30px) }
  }
}
component Piece {
  property children: View
  Column { children }
}
app Test { window Main(width: 400px, height: 300px) { Main() } }
";
    const IN_TWO: &str = "
component Main {
  state on = true
  Column(align: .start, on click => on = !on) {
    Panel(has_cross: on, radius: 3px) { Box(width: .fill, height: 9px) }
    Row { Panel(has_cross: on, pad: 4px) { Text(\"abc\") } }
  }
}";
    const TWICE_IN_ONE: &str = "
component Main {
  state on = true
  Box(on click => on = !on) {
    Piece(radius: 3px) { if on { Box(width: .fill, height: 9px) } else { Text(\"a\") } }
    Piece(pad: 4px) { if on { Box(width: .fill, height: 5px) } else { Text(\"b\") } }
    if on { Box(width: 30px, height: 30px) }
  }
}";
    for main in [IN_TWO, TWICE_IN_ONE] {
        let program = program(&format!("{PARTS}{main}"));
        let text = sheet(&program, Options::default()).text;
        let is_there = text.contains("min-width:min(100%,100%);width:0px");
        assert!(is_there, "{main}\n{text}");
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
        let program = compile(&load(path).project);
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
                    vec![ThemeId(2).into()]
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

/// Columns that are written down are in the sheet, with nothing for the program to do. If one of `min` and `most` changes, both are set.
#[test]
fn columns_that_are_known_are_constants() {
    let columns = |columns: &str| {
        let source = format!(
            "export component App {{
  state wide = false
  Column {{
    Button(on click => wide = !wide) {{ \"Wide\" }}
    Grid(columns: {columns}, gap: 8px) {{ \"a\" \"b\" }}
  }}
}}
import std.ui.{{Button}}"
        );
        let program = program(&source);
        let options = Options {
            is_readable: true,
            ..Options::default()
        };
        let sheet = sheet(&program, options);
        let line = |line: &&str| line.contains("grid-template-columns");
        let lines: Vec<&str> = sheet.text.lines().filter(line).map(str::trim).collect();
        (
            lines.join("\n"),
            sheet.views.iter().map(|v| v.values.len()).sum::<usize>(),
        )
    };
    let is = |written, wanted: &str, values| {
        let (text, count) = columns(written);
        assert!(text.contains(wanted), "{written} is {text}");
        assert_eq!(count, values, "what `{written}` sets");
    };
    let none = columns("2").1;
    is(
        ".fit(min: 240px)",
        "repeat(auto-fill,minmax(min(240px,100%),1fr))",
        none,
    );
    is(
        ".fill(min: 240px)",
        "repeat(auto-fit,minmax(min(240px,100%),1fr))",
        none,
    );
    is(
        ".fit(min: 240px, most: 3)",
        "minmax(max(min(240px,100%),(100% + 8px)/3.5 - 8px),1fr)",
        none,
    );
    is(
        "[1fr, 200px, .hug]",
        "minmax(0,1fr) 200px max-content",
        none,
    );
    is(
        ".fit(min: if wide { 240px } else { 120px })",
        "auto-fill",
        none + 2,
    );
}

/// A component covers columns of a grid whose number is another one in each theme, also when others of its kind are in the same grid.
#[test]
fn columns_of_a_theme_are_covered() {
    let program = program(
        "theme Few: Base { cells { columns: Tracks = .fill(min: 90px) } }
theme Many: Few { cells { columns = [.hug, 1fr, 60px] } }
component Cell { Box(height: 20px) }
export component App {
  Column(theme: Many) {
    Grid(columns: cells.columns) {
      Cell(column_span: 2)
      Cell()
    }
  }
}
app Main { theme = Few; window Main { App() } }
import std.style.{Tracks}
import std.ui.{Base}",
    );
    let mut themes = program.themes.iter_enumerated();
    let many = themes.find(|(_, theme)| theme.name.as_str() == "Many");
    let options = Options {
        is_readable: true,
        themes: vec![many.expect("the theme").0.into()],
        ..Options::default()
    };
    let text = sheet(&program, options).text;
    for (theme, says) in [("not", "--col: 1/-1"), ("is", "--in: 3")] {
        let start = format!(":{theme}([data-theme=Many], [data-theme=Many] *) {{ {says}; }}");
        assert!(text.contains(&start), "no `{start}` in\n{text}");
    }
}
