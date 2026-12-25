//! Random programs do in Node what the small evaluator of `mosaic_ir`'s tests says: the same values, the same output, and stops at the same places.
//!
//! `SEEDS=20000 FIRST_SEED=1000 cargo test -p mosaic_js --test random` runs more of them.

mod common;
#[path = "../../mosaic_ir/tests/common"]
#[allow(dead_code)]
mod ir {
    pub mod generate;
    pub mod reference;

    use mosaic_abi::{NodeKind, PropId};
    use mosaic_ir::builder::{node, string};
    use mosaic_ir::*;

    // The generator of views takes these from the module around it.
    fn inside(view: View) -> Node {
        match view {
            View::Node(node) => *node,
            _ => unreachable!("it is a node"),
        }
    }
    pub fn column(children: Vec<View>) -> Node {
        inside(node(NodeKind::Column, vec![], children))
    }
    pub fn text_node(value: Code) -> Node {
        let mut text = inside(node(
            NodeKind::Text,
            vec![(PropId::Text, string(""))],
            vec![],
        ));
        text.attrs[0].value = value;
        text
    }
}

use common::module::{Texts, add_call, from_env, module};
use common::run::{End, Ran, run};
use common::values::{self, Writer};
use ir::generate::{Random, arguments, random};
use ir::reference::{Machine, Outcome, V};
use mosaic_base::{Span, Symbol};
use mosaic_ir::opt::{OptLevel, OptOptions, opt};
use mosaic_ir::validate::{Stage, validate};
use mosaic_ir::*;
use mosaic_js::code::{Facts, Gen};
use mosaic_js::js::tree::{Expr as E, Name, Stmt as S};
use mosaic_js::js::write::Text;
use mosaic_js::{Entry, Options};

fn show(program: &Program, ty: TyId, value: &V) -> String {
    let ty = values::base(program, ty);
    let parts = |open: &str, types: Vec<TyId>, values: &[V], close: &str| {
        let parts = types.iter().zip(values);
        let parts: String = parts.map(|(ty, v)| show(program, *ty, v) + ",").collect();
        format!("{open}{parts}{close}")
    };
    match (program.types.get(ty), value) {
        (_, V::Void) => "()".to_owned(),
        (_, V::Bool(b)) => b.to_string(),
        (_, V::Int(i)) => i.to_string(),
        (_, V::Float(x)) => values::float(*x),
        (_, V::Str(s)) => values::text(s),
        (Ty::Tuple(types), V::Parts(all)) => parts("(", types.clone(), all, ")"),
        (Ty::Struct(id, _), V::Parts(all)) => {
            let fields = program.structs[*id].fields.iter();
            parts("(", fields.map(|f| f.ty).collect(), all, ")")
        }
        (Ty::Enum(id, _), V::Variant(case, all)) => {
            let types = program.enums[*id].cases[*case as usize].payload.iter();
            parts(
                &format!(".{case}("),
                types.map(|(_, ty)| *ty).collect(),
                all,
                ")",
            )
        }
        (_, V::None) => "-".to_owned(),
        (Ty::Optional(inner), V::Some(some)) => format!("+{}", show(program, *inner, some)),
        (Ty::List(item), V::List(items)) => {
            let items: Vec<_> = items.iter().map(|v| show(program, *item, v)).collect();
            format!("[{}]", items.join(","))
        }
        (_, V::Func(..)) => "a function".to_owned(),
        (ty, v) => panic!("{v:?} isn't a {ty:?}"),
    }
}

/// A program as a module, and what it has to do.
struct Case {
    seed: u64,
    program: Program,
    text: Text,
    wanted: Vec<Ran>,
    what: Vec<String>,
}

fn prepare(seed: u64, options: &Options, passes: Option<&OptOptions>) -> Case {
    let Random {
        mut program,
        comp,
        funcs,
        starts,
    } = random(seed);
    let mut calls = Vec::new();
    let mut what = Vec::new();
    for (i, id) in funcs.iter().enumerate() {
        let f = &program.funcs[*id];
        let params: Vec<TyId> = f
            .locals
            .iter()
            .take(f.params as usize)
            .map(|l| l.ty)
            .collect();
        for n in 0..3 {
            let args = arguments(seed * 1000 + n, &program, &params);
            let name = format!("call{}", calls.len());
            let call = add_call(&mut program, *id, args, &name);
            program.funcs[call].owner = Some((comp, BlockId(0)));
            calls.push(call);
            what.push(format!("f{i} with {n}"));
        }
    }
    for (i, start) in starts.iter().enumerate() {
        program.funcs[*start].is_async = false;
        let name = format!("start{i}");
        program.funcs[*start].name = Symbol::new(&name);
        calls.push(*start);
        what.push(name);
    }
    program.comps[comp].mounts.clear();
    if let Some(passes) = passes {
        let passes = OptOptions {
            keep_unused: true,
            ..passes.clone()
        };
        program = opt(program, &passes);
    }
    let errors = validate(&program, Stage::Mono);
    assert!(errors.is_empty(), "seed {seed}: {errors:#?}");

    // What has to happen: each call with an instance of its own, and then two calls with one.
    let cells: Vec<CellId> = (program.comps[comp].cells.iter_enumerated())
        .filter(|(_, cell)| matches!(cell.kind, CellKind::State(_)))
        .map(|(id, _)| id)
        .collect();
    let mut wanted = Vec::new();
    let mut runs = Vec::new();
    for i in 0..calls.len() {
        let both = [calls[i], calls[(i + 1) % calls.len()]];
        let mut machine = Machine::new(&program, Some(comp));
        let mut text = String::new();
        let mut done = Vec::new();
        let mut end = None;
        for id in both {
            match machine.run(id, vec![]) {
                Outcome::Value(value) => {
                    text += &show(&program, program.funcs[id].ret, &value);
                    text.push(';');
                }
                Outcome::Trap(at) => {
                    end = Some(End::Stop(String::new(), Some(at)));
                    done.push(id);
                    break;
                }
                Outcome::TooLong => {
                    end = Some(End::Stop("long".into(), None));
                    break;
                }
            }
            done.push(id);
        }
        if end == Some(End::Stop("long".into(), None)) {
            continue;
        }
        let end = end.unwrap_or_else(|| {
            for id in &cells {
                let value = machine.cells[id.0 as usize].as_ref().expect("a state");
                text += &show(&program, program.comps[comp].cells[*id].ty, value);
                text.push(';');
            }
            End::Value(text)
        });
        wanted.push(Ran {
            end,
            printed: machine.trace,
        });
        runs.push((what[i].clone(), done));
    }

    let facts = Facts::of(&program, options);
    let mut g = Gen::new(&facts, options);
    let factory = g.instance(comp, &calls, &cells, seed.is_multiple_of(2));
    let make = g.script.vars.add(Symbol::new("make"));
    let mut items = vec![(make, E::from(factory))];
    let top = g.of_runtime("top");
    let mut writer = Writer {
        program: &program,
        vars: &mut g.script.vars,
        done: Vec::new(),
        items: Vec::new(),
    };
    let mut all = Vec::new();
    for (_, done) in &runs {
        let o = writer.vars.add(Symbol::new("o"));
        let mut texts = Texts::new(&mut writer);
        let made = E::call(make.into(), vec![top.clone()], Span::default());
        texts.stmts.push(S::constant(o, made));
        let get =
            |name: &str| E::call(E::from(o).named(Name::field(name)), vec![], Span::default());
        for id in done {
            let func = &program.funcs[*id];
            texts.add(&mut writer, func.ret, get(func.name.as_str()));
        }
        for id in &cells {
            let cell = &program.comps[comp].cells[*id];
            texts.add(&mut writer, cell.ty, get(cell.name.as_str()));
        }
        all.push(texts.finish());
    }
    items.append(&mut writer.items);
    let text = module(g, items, all, options).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
    Case {
        seed,
        program,
        text,
        wanted,
        what: runs.into_iter().map(|(what, _)| what).collect(),
    }
}

fn check(name: &str, options: &Options, passes: Option<&OptOptions>) {
    let (first, count) = (from_env("FIRST_SEED", 1), from_env("SEEDS", 200));
    let folder = common::folder(&format!("random_{name}"));
    let seeds: Vec<u64> = (first..first + count).collect();
    let (mut values, mut stops) = (0, 0);
    for seeds in seeds.chunks(250) {
        let cases: Vec<Case> = (seeds.iter())
            .map(|seed| prepare(*seed, options, passes))
            .collect();
        let modules: Vec<_> = (cases.iter())
            .map(|case| (format!("p{}", case.seed), case.text.clone()))
            .collect();
        let found = run(&folder, &modules);
        let mut wrong = Vec::new();
        for case in &cases {
            let name = format!("p{}", case.seed);
            for (i, (found, wanted)) in found[&name].iter().zip(&case.wanted).enumerate() {
                let is_same = found.printed == wanted.printed
                    && match (&found.end, &wanted.end) {
                        (End::Stop(message, at), End::Stop(_, wanted)) => {
                            stops += 1;
                            at == wanted && !message.starts_with("NOT")
                        }
                        (a, b) => {
                            values += 1;
                            a == b
                        }
                    };
                if !is_same {
                    wrong.push(format!(
                        "seed {}, {}, in {}/{name}.mjs:\nfound  {found:?}\nwanted {wanted:?}",
                        case.seed,
                        case.what[i],
                        folder.display(),
                    ));
                    if std::env::var("SHOW").is_ok() {
                        println!("{}", print::program(&case.program));
                    }
                    // Others of the same program often have the same reason.
                    break;
                }
            }
        }
        let some = wrong.iter().take(6).cloned().collect::<Vec<_>>();
        assert!(
            wrong.is_empty(),
            "{} programs, such as\n{}",
            wrong.len(),
            some.join("\n")
        );
        for case in &cases {
            let _ = std::fs::remove_file(folder.join(format!("p{}.mjs", case.seed)));
        }
    }
    println!("{name}: {values} values, {stops} stops");
    assert!(values > 0 && stops > 0);
}

#[test]
fn dev() {
    let passes = OptOptions {
        level: OptLevel::Dev,
        ..OptOptions::default()
    };
    check("dev", &Options::dev(Entry::default()), Some(&passes));
}

/// Without any passes, there is more that has to be generated.
#[test]
fn as_it_is() {
    check("raw", &Options::release(Entry::default()), None);
}

#[test]
fn release() {
    let passes = OptOptions::release(Optimize::Balanced);
    check(
        "release",
        &Options::release(Entry::default()),
        Some(&passes),
    );
}

#[test]
fn fast() {
    let options = Options {
        optimize: Optimize::Speed,
        ..Options::release(Entry::default())
    };
    check(
        "fast",
        &options,
        Some(&OptOptions::release(Optimize::Speed)),
    );
}
