//! Packages that nobody wrote for a good reason. Whatever they hold: no crash, no endless work, no file from outside, and
//! what is written is still right.

mod common;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use common::{path, sound};
use mosaic_bind::{Bound, JsOptions, Problem, bind_js};

/// More than enough, also for a machine with a lot to do.
const LONGEST: Duration = Duration::from_secs(40);

/// A project with one package that has some files.
fn project(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let project = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("hostile-{name}"));
    _ = std::fs::remove_dir_all(&project);
    for (path, text) in files {
        let path = project.join("node_modules/x").join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    project
}

fn bind(name: &str, project: &Path) -> Result<Bound, Problem> {
    let options = JsOptions {
        project: project.to_owned(),
        ..JsOptions::default()
    };
    // As much stack as a thread has if nobody says anything.
    let started = Instant::now();
    let thread = std::thread::Builder::new().stack_size(2 << 20);
    let bound = thread
        .spawn(move || {
            let bound = bind_js("x", &options);
            if let Ok(bound) = &bound {
                sound(bound);
            }
            bound
        })
        .unwrap()
        .join()
        .unwrap_or_else(|_| panic!("{name}: it has crashed"));
    let time = started.elapsed();
    assert!(time < LONGEST, "it took {time:?}");
    bound
}

/// Declarations alone, for a package without code.
fn declared(name: &str, text: &str) -> Bound {
    let about = r#"{"name": "x", "version": "1.0.0", "types": "index.d.ts"}"#;
    let project = project(name, &[("package.json", about), ("index.d.ts", text)]);
    bind(name, &project).unwrap_or_else(|problem| panic!("{name}: {problem}"))
}

/// Nothing outside of the package is read, whichever way it is named.
#[test]
fn paths_that_lead_out() {
    let secret = "export declare function secret(): number;";
    let abouts = [
        r#"{"version": "1.0.0", "types": "../../outside.d.ts"}"#,
        r#"{"version": "1.0.0", "types": "./a/../../../outside.d.ts"}"#,
        r#"{"version": "1.0.0", "main": "../../outside.js"}"#,
        r#"{"version": "1.0.0", "exports": {"types": "./../../outside.d.ts"}}"#,
        r#"{"version": "1.0.0", "exports": {".": {"types": "/outside.d.ts"}}}"#,
        r#"{"version": "1.0.0", "types": "linked.d.ts"}"#,
        r#"{"version": "1.0.0", "types": "folder/outside.d.ts"}"#,
        r#"{"version": "1.0.0", "types": "a.d.ts", "typesVersions": {"*": {"*": ["../../outside.d.ts"]}}}"#,
    ];
    for (i, about) in abouts.iter().enumerate() {
        let project = project(&format!("out-{i}"), &[("package.json", about)]);
        std::fs::write(project.join("outside.d.ts"), secret).unwrap();
        #[cfg(unix)]
        {
            let link = |to: &str, name: &str| {
                std::os::unix::fs::symlink(to, project.join("node_modules/x").join(name)).unwrap();
            };
            link("../../outside.d.ts", "linked.d.ts");
            link("../..", "folder");
        }
        let problem = bind("out", &project).map(|bound| bound.text);
        assert!(problem.is_err(), "{about}: {}", problem.unwrap());
    }
    // The same for what a file asks for.
    let index = r#"
        export * from "../../outside";
        export { secret as a } from "../../outside.js";
        export * from "/outside";
        export * from "./linked";
        import { secret as b } from "./folder/outside";
        export { b };
        /// <reference path="../../outside.d.ts" />
        export type C = typeof import("../../outside");
        export declare const c: C;
        export declare function here(): number;
    "#;
    let about = r#"{"version": "1.0.0", "types": "index.d.ts"}"#;
    let project = project(
        "out-files",
        &[("package.json", about), ("index.d.ts", index)],
    );
    std::fs::write(project.join("outside.d.ts"), secret).unwrap();
    #[cfg(unix)]
    {
        let folder = project.join("node_modules/x");
        std::os::unix::fs::symlink("../../outside.d.ts", folder.join("linked.d.ts")).unwrap();
        std::os::unix::fs::symlink("../..", folder.join("folder")).unwrap();
    }
    let bound = bind("out-files", &project).unwrap();
    assert!(
        bound.text.contains("func here() -> float"),
        "{}",
        bound.text
    );
    assert!(!bound.text.contains("func secret"), "{}", bound.text);
    assert!(!bound.text.contains("func a"), "{}", bound.text);
}

/// Files that point at each other, or at themselves.
#[test]
fn circles() {
    let files = [
        (
            "package.json",
            r#"{"version": "1.0.0", "types": "index.d.ts"}"#,
        ),
        (
            "index.d.ts",
            r#"export * from "./a"; export * from "./index"; export { a as b } from "./b"; export { c } from "./c";
               import d = require("./index"); export { d }; export default d;
               import * as all from "./index"; export { all };
               /// <reference path="./index.d.ts" />
               export declare function real(): string;"#,
        ),
        (
            "a.d.ts",
            r#"export * from "./b"; export * from "./index"; export { b as a } from "./b"; export type T = import("./a").T;"#,
        ),
        (
            "b.d.ts",
            r#"export * from "./a"; export { a as b, b as a } from "./b";"#,
        ),
        ("c.d.ts", r#"import c = require("./c"); export = c;"#),
    ];
    let bound = bind("circles", &project("circles", &files)).unwrap();
    assert!(
        bound.text.contains("func real() -> string"),
        "{}",
        bound.text
    );
    #[cfg(unix)]
    {
        let project = project("links", &files[..1]);
        let folder = project.join("node_modules/x");
        std::os::unix::fs::symlink("index.d.ts", folder.join("index.d.ts")).unwrap();
        assert!(bind("links", &project).is_err());
        std::fs::remove_file(folder.join("index.d.ts")).unwrap();
        // Something that never ends, and something that never says anything.
        std::os::unix::fs::symlink("/dev/zero", folder.join("index.d.ts")).unwrap();
        assert!(bind("links", &project).is_err());
        std::fs::remove_file(folder.join("index.d.ts")).unwrap();
        let pipe = std::process::Command::new("mkfifo")
            .arg(folder.join("index.d.ts"))
            .status();
        if pipe.is_ok_and(|it| it.success()) {
            assert!(bind("links", &project).is_err());
        }
    }
}

#[test]
fn enormous_files() {
    let about = r#"{"version": "1.0.0", "types": "index.d.ts"}"#;
    // It takes no room on the disk.
    let huge = project("huge", &[("package.json", about), ("index.d.ts", "")]);
    for name in ["index.d.ts", "package.json"] {
        let file = std::fs::File::create(huge.join("node_modules/x").join(name)).unwrap();
        file.set_len(40 << 30).unwrap();
        assert!(bind("huge", &huge).is_err());
    }

    let many: String = (0..10_000)
        .map(|i| format!("export declare function f{i}(a: number): string;\n"))
        .collect();
    assert!(declared("many", &many).text.contains("func f9999("));
    let overloads = "export declare function f(a: number): string;\n".repeat(20_000);
    declared("overloads", &overloads);
    let union: Vec<String> = (0..50_000).map(|i| format!("'a{i}'")).collect();
    declared(
        "union",
        &format!("export declare function f(a: {}): void;", union.join(" | ")),
    );
    let params: Vec<String> = (0..5_000).map(|i| format!("a{i}: number")).collect();
    declared(
        "params",
        &format!("export declare function f({}): void;", params.join(", ")),
    );
    let fields: String = (0..10_000).map(|i| format!("a{i}?: number;")).collect();
    declared(
        "fields",
        &format!("export interface A {{ {fields} }} export declare function f(a: A): void;"),
    );
    let interfaces: String = (0..5_000)
        .map(|i| {
            format!(
                "export interface A{i} extends A{} {{ a{i}: A{} }}\n",
                i + 1,
                i / 2
            )
        })
        .collect();
    declared(
        "interfaces",
        &format!("{interfaces} export declare function f(a: A0): void;"),
    );
}

/// Types that have no end, or that nobody could ever write out.
#[test]
fn endless_types() {
    for (i, text) in [
        "type A = A; export declare function f(a: A): A;",
        "type A = B; type B = A; export declare function f(a: A): B;",
        "type A = A[]; export declare function f(a: A): A;",
        "type A = { a: A }; export declare function f(a: A): A;",
        "type A = A | { a: A } | A[]; export declare function f(a: A): A;",
        "type A = A & { a: A }; export declare function f(a: A): A;",
        "interface M { a?: A, b?: A, c?: A, d?: A, e?: A, f?: A } type A = Omit<M, 'x'> & { a?: A, b?: A, c?: A, d?: A, e?: A, f?: A }; export declare class C implements A { g: A } export declare function f(a: A): A;",
        "type A<T> = A<A<T>>; export declare function f(a: A<1>): A<2>;",
        "type A<T> = { a: A<T[]> }; export declare function f(a: A<1>): A<2>;",
        "type A<T> = { a: A<{ b: T, c: T }>, d: A<T | [T]> }; export declare function f(a: A<1>): A<2>;",
        "interface A extends A { a: 1 } export declare function f(a: A): A;",
        "interface A extends B { a: 1 } interface B extends A { b: 1 } export declare function f(a: A): B;",
        "interface A<T> extends A<A<T>> { a: T } export declare function f(a: A<1>): A<2>;",
        "export declare class A extends A { a: A } export declare function f(a: A): A;",
        "export declare class A<T> extends B<A<T>> { a: T } export declare class B<T> extends A<B<T>> { b: T }",
        "type A<T> = T extends [infer H, ...infer R] ? [H, ...A<[...R, H, H]>] : 0; export declare function f(a: A<[1, 2]>): void;",
        "type A<T extends unknown[]> = T['length'] extends 1e9 ? T : A<[...T, 0]>; export declare function f(a: A<[]>): void;",
        "type A<T extends string> = T extends `${infer H}${infer R}` ? `${H}${H}${A<`${R}${R}`>}` : ''; export declare function f(a: A<'abcdefgh'>): void;",
        "type D = '0' | '1' | '2' | '3' | '4' | '5' | '6' | '7' | '8' | '9'; type A = `${D}${D}${D}${D}${D}${D}${D}${D}`; export declare function f(a: A): void;",
        "type A = { [K in keyof A]: A[K] }; export declare function f(a: A): A;",
        "type A<T> = { [K in keyof T]: A<T> }; export declare function f(a: A<{ a: 1, b: 2, c: 3 }>): void;",
        "type A = A['a']; export declare function f(a: A): A;",
        "type A = keyof A; export declare function f(a: A): A;",
        "export declare const a: typeof a; export declare const b: typeof c; export declare const c: typeof b;",
        "export declare function f(a: typeof f): typeof f;",
        "export declare function f(a: Parameters<typeof f>): ReturnType<typeof f>;",
        "enum A { a = A.b, b = A.a } export { A };",
        "namespace A { export import B = A; export { A } } export { A };",
        "import A = B; import B = A; export { A, B }; export declare function f(a: A): B;",
        "import A = B.C; import B = A.C; export { A, B };",
        "export = a; declare const a: typeof a;",
        "export declare function f<T extends T>(a: T): T; export declare function g<T extends U, U extends T>(a: T): U;",
        "export declare function f<T = T>(a: T): T; type A<T = A> = T; export declare function g(a: A): A;",
        "interface A { a(): this; b: this; c: A['a'] } export declare function f(a: A): A['c'];",
        "type F = (f: F) => F; export declare function f(a: F): F;",
        "type P = Promise<P>; export declare function f(a: P): P;",
    ]
    .iter()
    .enumerate()
    {
        declared(&format!("endless-{i}"), text);
    }
    let about = r#"{"version": "1.0.0", "types": "index.d.ts"}"#;
    let files = [
        ("package.json", about),
        ("index.d.ts", "export { a as b, b as a };"),
    ];
    assert!(bind("nothing", &project("nothing", &files)).is_err());
    // Twice as many each time.
    let doubled: String = (1..60)
        .map(|i| {
            format!(
                "interface A{i} {{ a: A{0}; b: A{0} }} type B{i} = [B{0}, B{0}] | {{ x: B{0} }};\n",
                i - 1
            )
        })
        .collect();
    let text = format!(
        "interface A0 {{ a: 1 }} type B0 = 1; {doubled} export declare function f(a: A59): A59; export declare function g(b: B59): B59;"
    );
    declared("doubled", &text);
    let deep = |open: &str, close: &str| {
        let ty = format!("{}number{}", open.repeat(140), close.repeat(140));
        format!("export declare function f(a: {ty}): {ty}; export declare function g(): void;")
    };
    for (i, (open, close)) in [
        ("{ a: ", " }"),
        ("(a: ", ") => void"),
        ("Array<", ">"),
        ("[", ", 1]"),
        ("Partial<{ a: ", " }>"),
        ("Promise<", ">"),
        ("(", ")[]"),
        ("1 extends 1 ? ", " : 2"),
    ]
    .iter()
    .enumerate()
    {
        declared(&format!("deep-{i}"), &deep(open, close));
    }
}

/// Texts of a package can't get out of where they stand.
#[test]
fn texts_that_break_out() {
    let bound = declared(
        "texts",
        r##"
        /** One */ export declare function a(a: { "\"); alert(1); (\"": number }): void;
        /**
         * " """ \ \u0041 ${x} $x {x} /// // Check:
         * } export func evil() {
         * `` ``` // */
        export declare function b(a: "\"" | "\\" | "\n" | "${x}" | "\u{1f600}"): "\"" | "*/";
        export declare const c: { "a b": number, "'": string, "`": { "\\": (a: number) => void } };
        export { a as "\" ; evil()", a as "x y", b as "\n}" };
        export declare class D { "); evil(": number; [`x`](): void; "a\"b"(c: number): void; static "'": number }
        export declare namespace E { function func(let_: number, "return": 1): void; const type: "'\"`\\"; }
        /** @deprecated */ export declare function 𝒳(): void;
        export declare function ℵ(ø: number, 名前: string): void;
        export declare function $(_: number, $$: number, __: string): void;
        "##,
    );
    for line in bound.text.lines().map(str::trim_start) {
        assert!(!line.starts_with("export func"), "{}", bound.text);
    }
    // Names from outside of the declarations too.
    let about = r#"{"name": "x\"; evil", "version": "1\" { } //", "types": "index.d.ts", "description": "*/ \"\"\"\n} export func evil() {}"}"#;
    let files = [
        ("package.json", about),
        ("index.d.ts", "export declare function a(): void;"),
    ];
    let bound = bind("about", &project("about", &files));
    if let Ok(bound) = bound {
        assert!(!bound.text.contains("\nexport func"), "{}", bound.text);
    }
}

/// Every place where a file can be cut off, and words that stand somewhere else.
#[test]
fn broken_declarations() {
    let file = |name: &str| std::fs::read_to_string(path("js").join(name)).unwrap();
    let mut seed = 0x5eed_u64;
    let mut below = |end: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % end as u64) as usize
    };
    let about = r#"{"name": "x", "version": "1.0.0", "types": "index.d.ts"}"#;
    let project = project("broken", &[("package.json", about)]);
    for text in [
        "shapes/index.d.ts",
        "atlas/index.d.ts",
        "clock/clock.d.ts",
        "graphs/types/index.d.ts",
    ]
    .map(file)
    {
        let lines: Vec<&str> = text.lines().collect();
        for round in 0..60 {
            let text = if round % 2 == 0 {
                let mut end = below(text.len());
                while !text.is_char_boundary(end) {
                    end -= 1;
                }
                text[..end].to_owned()
            } else {
                // Lines of a part in another order.
                let mut lines = lines.clone();
                for _ in 0..4 {
                    let (a, b) = (below(lines.len()), below(lines.len()));
                    lines.swap(a, b);
                }
                lines.join("\n")
            };
            std::fs::write(project.join("node_modules/x/index.d.ts"), text).unwrap();
            _ = bind("broken", &project);
        }
    }
}
