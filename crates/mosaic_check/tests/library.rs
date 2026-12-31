//! The library: no diagnostics, sound code, and every generic function with several types.

mod common;

use common::{check_all, sound};
use mosaic_check::Project;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::validate::{Stage, validate};
use mosaic_ir::{
    Expr, ExprKind, Func, FuncBody, FuncId, GenericParam, Local, LocalId, Place, PlaceRoot,
    Program, Stmt, StmtKind, TraitId, Ty, TyId, TypeTable,
};

#[test]
fn nothing_is_said_about_the_library() {
    let project = Project::new();
    let checked = check_all(&project);
    assert!(checked.diagnostics.is_empty());
    let of_less = mosaic_check::diagnose(&project).diagnostics;
    assert!(of_less.is_empty(), "{of_less:?}");
    let count = checked.program.funcs.len();
    assert!(count > 350, "only {count} functions");
    let missing: Vec<&str> = checked
        .program
        .funcs
        .iter()
        .filter(|f| matches!(f.body, FuncBody::Expr(ref e) if e.ty == TypeTable::ERROR))
        .map(|f| f.name.as_str())
        .collect();
    assert!(missing.is_empty(), "{missing:?}");
    let problems = sound(checked.program);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// Of the library, only the code that a program uses is checked for what `mosaic check` says. What waits there isn't unused.
#[test]
fn nothing_is_said_about_the_library_that_a_program_does_not_use() {
    let code = "component Main { Text(\"Hello\") }\n";
    let project = Project::single("main.mos", code);
    let said = mosaic_check::diagnose(&project).diagnostics;
    let messages: Vec<_> = said.iter().map(|d| &d.message).collect();
    assert_eq!(messages, [] as [&String; 0]);
}

/// A program that is run from what [`mosaic_check::check_for`] gives has all of its code, also where only the app itself uses
/// something of the library and no view mentions it.
#[test]
fn what_only_an_app_uses_has_its_code() {
    let main = "component Main { Text(\"Hello\") }\n";
    for app in [
        "app A { route \"/\" => Main() }",
        "app A { route \"/\" => Main(); route \"/:id\" => Main() }",
        "app A { route \"/\" => Main(); window B { Router() } }",
        "app A { window B { Main() } }",
        "app A { window B { Main() }; on stop(p) { storage.set(\"last\", p.message) } }",
        "app A { window B { Main() }; theme = Base }\nimport std.ui.{Base}",
        "app A { window B { Main() }; on stop(p) { storage.set(\"last\", router.path) } }",
        "app A { window B { Main() }; on stop(p) { keep() } }\nfunc keep() needs { storage } { storage.set(\"at\", \"b\") }",
    ] {
        let project = Project::single("main.mos", format!("{app}\n{main}"));
        let checked = mosaic_check::check_for(&project, &[]);
        assert!(checked.is_ok(), "{app}: {:?}", checked.diagnostics);
        let program = mosaic_ir::mono::mono_with(checked.program, &MonoOptions::app());
        let program = program.unwrap_or_else(|e| panic!("{app}: {e:?}"));
        let problems = validate(&program, Stage::Mono);
        assert!(problems.is_empty(), "{app}: {}", problems.join("\n"));
    }
}

/// What isn't there in JSON gets its default, also in a type of the library that no other code makes.
#[test]
fn types_of_the_library_have_their_defaults_for_json() {
    let main = "import std.scene3d.{ModelData}\ncomponent Main { async computed read = ModelData.read([]); Text(\"${read.value?.triangles ?? 0}\") }\n";
    let checked = mosaic_check::check_for(&Project::single("main.mos", main), &[]);
    let wrong: Vec<_> = checked
        .diagnostics
        .iter()
        .filter(|d| d.is_error())
        .collect();
    assert!(wrong.is_empty(), "{wrong:?}");
    let mut structs = checked.program.structs.iter();
    let about = structs
        .find(|s| s.name == "AboutModel")
        .expect("it is read");
    let without = about.fields.iter().filter(|field| field.default.is_none());
    let without: Vec<_> = without.map(|field| field.name).collect();
    assert!(without.is_empty(), "{without:?}");
}

/// Puts types in the place of type parameters.
fn subst(program: &mut Program, ty: TyId, args: &[TyId]) -> TyId {
    let old = program.types.get(ty).clone();
    let mut one = |ty: TyId| subst(program, ty, args);
    let new = match old {
        Ty::Param(i, _) => return args[i as usize],
        Ty::Optional(t) => Ty::Optional(one(t)),
        Ty::List(t) => Ty::List(one(t)),
        Ty::Set(t) => Ty::Set(one(t)),
        Ty::Task(t) => Ty::Task(one(t)),
        Ty::Map(k, v) => Ty::Map(one(k), one(v)),
        Ty::Tuple(ts) => Ty::Tuple(ts.into_iter().map(one).collect()),
        Ty::Struct(id, ts) => Ty::Struct(id, ts.into_iter().map(one).collect()),
        Ty::Enum(id, ts) => Ty::Enum(id, ts.into_iter().map(one).collect()),
        Ty::Func {
            is_async,
            params,
            ret,
        } => Ty::Func {
            is_async,
            params: params.into_iter().map(&mut one).collect(),
            ret: one(ret),
        },
        _ => return ty,
    };
    program.types.intern(new)
}

/// Types to try for a type parameter with some traits.
fn choices(program: &mut Program, param: &GenericParam) -> Vec<TyId> {
    let name = |program: &Program, id: TraitId| program.traits[id].name.as_str().to_owned();
    let bounds: Vec<String> = param
        .bounds
        .iter()
        .map(|(id, _)| name(program, *id))
        .collect();
    if bounds.iter().any(|b| b == "Summable" || b == "Quantity") {
        return vec![TypeTable::INT, TypeTable::PX, TypeTable::FLOAT];
    }
    if bounds.iter().any(|b| b == "Binary") {
        let pair = Ty::Tuple(vec![TypeTable::BOOL, TypeTable::FLOAT]);
        return vec![TypeTable::INT, program.types.intern(pair)];
    }
    if bounds.iter().any(|b| b == "ClipShape") {
        let shapes = ["Rect", "Path"].map(|name| {
            let mut structs = program.structs.iter_enumerated();
            let found = structs.find(|(_, s)| s.name == name);
            found.expect("a struct of the library").0
        });
        let types = shapes.map(|id| program.types.intern(Ty::Struct(id, Vec::new())));
        return types.to_vec();
    }
    let pair = program
        .types
        .intern(Ty::Tuple(vec![TypeTable::INT, TypeTable::STR]));
    let mut all = vec![TypeTable::INT, TypeTable::STR, pair];
    if bounds
        .iter()
        .all(|b| b != "Comparable" && b != "Describable")
    {
        let list = program.types.intern(Ty::List(TypeTable::STR));
        all.push(program.types.intern(Ty::Optional(list)));
    } else if bounds.iter().any(|b| b == "Describable") {
        all.retain(|ty| *ty != pair);
    }
    all
}

/// Adds a function without type parameters that calls a generic one.
fn call_with(program: &mut Program, id: FuncId, args: &[TyId]) {
    let old = &program.funcs[id];
    let (span, inout, is_async) = (old.span, old.inout_self, old.is_async);
    let (ret, needs) = (old.ret, old.needs.clone());
    let params: Vec<Local> = old.locals.raw[..old.params as usize].to_vec();
    let mut locals: Vec<Local> = Vec::new();
    for (i, param) in params.into_iter().enumerate() {
        locals.push(Local {
            ty: subst(program, param.ty, args),
            mutable: false,
            name: format!("p{i}").as_str().into(),
            ..param
        });
    }
    let ret = subst(program, ret, args);
    let count = locals.len() as u32;
    let read = |i: usize, locals: &[Local]| {
        Expr::new(ExprKind::Local(LocalId(i as u32)), locals[i].ty, span)
    };
    let first = usize::from(inout);
    let values: Vec<Expr> = (first..locals.len()).map(|i| read(i, &locals)).collect();
    let mut body = if inout {
        let this = read(0, &locals);
        let place = LocalId(count);
        locals.push(Local {
            mutable: true,
            ..locals[0].clone()
        });
        let target = Place {
            root: PlaceRoot::Local(place),
            path: Vec::new(),
            ty: this.ty,
        };
        let call = ExprKind::CallMut(id, args.to_vec(), Box::new(target), values);
        let copy = Stmt {
            kind: StmtKind::Let(place, this),
            span,
        };
        let call = Expr::new(call, ret, span);
        Expr::new(ExprKind::Block(vec![copy], Some(Box::new(call))), ret, span)
    } else {
        Expr::new(ExprKind::Call(id, args.to_vec(), values), ret, span)
    };
    if is_async {
        let task = program.types.intern(Ty::Task(ret));
        body.ty = task;
        body = Expr::new(ExprKind::Await(Box::new(body)), ret, span);
    }
    let shown: Vec<String> = args
        .iter()
        .map(|a| mosaic_ir::print::ty(program, *a))
        .collect();
    let name = format!("{}<{}>", program.funcs[id].name, shown.join(","));
    let old = &program.funcs[id];
    let new = Func {
        name: name.as_str().into(),
        generics: Vec::new(),
        locals: locals.into_iter().collect(),
        params: count,
        defaults: vec![None; count as usize],
        inout_self: false,
        ret,
        needs,
        body: FuncBody::Expr(body),
        ..old.clone()
    };
    program.funcs.push(new);
}

#[test]
fn generic_functions_with_several_types() {
    let project = Project::new();
    let mut program = check_all(&project).program;
    let generic: Vec<FuncId> = program
        .funcs
        .indices()
        .filter(|id| {
            let f = &program.funcs[*id];
            // Closures are only made by the code around them, and functions of traits by `extend`. The checker puts
            // what is in the files in the place of those that read some. `cli.parse` only takes what a command line can say,
            // which the golden tests try.
            let reads_files = matches!(&f.body, FuncBody::Intrinsic(name) if matches!(name.as_str(), "files" | "found" | "shape_of"));
            let has_code = !matches!(f.body, FuncBody::None)
                && !reads_files
                && f.name != "parse"
                && !f.name.as_str().contains("lambda");
            !f.generics.is_empty() && f.captures == 0 && has_code
        })
        .collect();
    assert!(generic.len() > 90, "{}", generic.len());
    let mut count = 0;
    for id in generic {
        let params = program.funcs[id].generics.clone();
        let choices: Vec<Vec<TyId>> = params.iter().map(|p| choices(&mut program, p)).collect();
        let most = choices.iter().map(Vec::len).max().unwrap_or(0);
        for i in 0..most {
            // Each type once for the first, and others next to it.
            let args: Vec<TyId> = choices
                .iter()
                .enumerate()
                .map(|(n, all)| all[(i + n) % all.len()])
                .collect();
            call_with(&mut program, id, &args);
            count += 1;
        }
    }
    assert!(count > 300, "{count}");
    let problems = sound(program);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// What a package adds to a type of the library is known in that package and in those that use it. In the packages that it
/// uses, it changes nothing.
#[test]
fn an_extend_changes_nothing_in_the_packages_below() {
    let mut project = Project::new();
    let main = project.add_package("main", "main");
    let charts = project.add_package("charts", "charts");
    project.add_dependency(main, "charts", charts);
    let has_far = "trait Far { func far(by: int) -> int }\nextend int: Far { func far(by: int) -> int = by }\n";
    let own = format!("{has_far}const mine = 1.far(2) + 1.near(2)");
    project.add_file(main, "main.mos", own);
    let below = "trait Near { func near(by: int) -> int }\nextend int: Near { func near(by: int) -> int = by }\n\
                 extend int { func far() -> string = \"far\"; func both() -> string = far() + self.far() }\n\
                 const farther = 1.far(2)\nconst far_text = 1.far()";
    project.add_file(charts, "charts.mos", below);
    let found: Vec<String> = check_all(&project)
        .diagnostics
        .iter()
        .map(|d| format!("{}: {}", d.code, d.message))
        .collect();
    assert_eq!(
        found,
        ["call.arguments: `far` takes no arguments, and is given 1"]
    );
}

/// What a call could say better in a package that a program uses is for the authors of that package.
#[test]
fn names_that_other_packages_miss() {
    let mut project = Project::new();
    let main = project.add_package("main", "main/");
    let boxes = project.add_package("boxes", "boxes/");
    project.add_dependency(main, "boxes", boxes);
    let own = "import boxes.{area, turned}\n\
               func all(width: int, height: int) -> int = area(height, width, true) + turned(width, height)\n";
    project.add_file(main, "main.mos", own);
    let below = "export func area(width: int, height: int, full: bool) -> int = if full { width - height } else { 0 }\n\
                 export func turned(width: int, height: int) -> int = area(height, width, true)\n";
    project.add_file(boxes, "boxes.mos", below);
    let found = check_all(&project).diagnostics;
    let found = found
        .iter()
        .map(|d| (d.code, &*project.sources().file(d.span.file).path));
    assert_eq!(
        found.collect::<Vec<_>>(),
        [
            ("call.swapped", "main/main.mos"),
            ("call.unnamed", "main/main.mos")
        ]
    );
}

/// What a package gives to `int` counts in a program that uses the package, also for a value of a refinement type: `twice(stars)` is that of
/// an `int`, because `step` could make a value that is no `Stars`.
#[test]
fn a_package_gives_functions_to_a_type() {
    let better = "export type Stars = int where self >= 0 && self <= 5\n\
                  trait Steps { mutating func step() }\n\
                  extend int: Steps { mutating func step() { self += 1 } }\n\
                  func twice<T: Steps>(x: T) -> T { var next = x; next.step(); next.step(); return next }\n\
                  export component Better { property stars: Stars = 3; Text(\"${twice(stars)}\") }\n\
                  export component Level { property at: float; Text(\"$at\") }\n";
    let program = |shown: &str| {
        format!(
            "const names = [\"b\", \"a\"].sorted()\n\
             component Main {{ Column {{ for name in names {{ Text(name) }}; {shown} }} }}\n\
             app A {{ title = \"a\"; window Main(title: \"Main\") {{ Main() }} }}\n"
        )
    };
    let errors = |own: String| {
        let mut project = Project::new();
        let main = project.add_package("main", "main/");
        let charts = project.add_package("charts", "charts/");
        project.add_dependency(main, "charts", charts);
        project.add_file(main, "main.mos", own);
        project.add_file(charts, "charts.mos", better);
        let checked = check_all(&project);
        let mut found = checked.diagnostics;
        if !found.iter().any(|d| d.is_error()) {
            // The checker doesn't say it yet: whoever builds or tests the program does.
            let options = MonoOptions::app();
            found.extend(mono_with(checked.program, &options).err().map(|d| *d));
        }
        let errors = found.iter().filter(|d| d.is_error());
        errors
            .map(|d| format!("{} in {}", d.code, project.sources().file(d.span.file).path))
            .collect::<Vec<String>>()
    };
    let nothing: [&str; 0] = [];
    let import = "import charts\n";
    // The package has given `int` a `step` already.
    let of_its_own = better.replace("step", "go_up");
    assert_eq!(
        errors(import.to_owned() + &program("charts.Level(at: 0.5)")),
        nothing
    );
    // What `charts` gives to `int` can be seen here too, so the program needs another name.
    assert_eq!(
        errors(better.to_owned() + &program("Level(at: 0.5)")),
        ["extend.clash in main/main.mos"]
    );
    assert_eq!(
        errors(of_its_own.clone() + &program("Level(at: 0.5)")),
        nothing
    );
    assert_eq!(
        errors(import.to_owned() + &program("charts.Better()")),
        nothing
    );
    assert_eq!(errors(of_its_own.clone() + &program("Better()")), nothing);
}

/// A default of a package is right there, and wrong for who decodes a text into its type outside of `pixel`.
#[test]
fn a_default_is_wrong_where_a_text_is_decoded() {
    let mut project = Project::new();
    let main = project.add_package("main", "main/");
    let lights = project.add_package("lights", "lights/");
    project.add_dependency(main, "lights", lights);
    let own = "import std.json\nimport lights\n\
               component Main { property text: string; Text(match json.decode<lights.Seen>(text) { case ok(seen) => seen.name; case error(_) => \"bad\" }) }\n";
    project.add_file(main, "main.mos", own);
    let below = "const plain: image = image.pixels([0, 0, 0, 255], width: 1)\n\
                 export struct Seen { name: string, level: float = float(plain.value(0.5, 0.5)) }\n";
    project.add_file(lights, "lights.mos", below);
    let place = |span: mosaic_base::Span| {
        let file = project.sources().file(span.file);
        let text = &file.text[span.start as usize..span.end as usize];
        format!("{}: {text}", file.path)
    };
    let found = check_all(&project).diagnostics;
    let errors = found.iter().filter(|d| d.is_error()).map(|d| {
        let labels = d.labels.iter().map(|label| place(label.span));
        (d.code, place(d.span), labels.collect::<Vec<String>>())
    });
    assert_eq!(
        errors.collect::<Vec<_>>(),
        [(
            "gpu.unsupported",
            "main/main.mos: json.decode<lights.Seen>(text)".to_owned(),
            vec![
                "lights/lights.mos: level".to_owned(),
                "lights/lights.mos: plain.value(0.5, 0.5)".to_owned()
            ]
        )]
    );
}
