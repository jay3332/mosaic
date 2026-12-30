//! Specs before and after a change.

#![allow(missing_docs)]

mod small;

use mosaic_base::{SourceMap, render};
use mosaic_ir::builder::{Builder, binary, make};
use mosaic_ir::{BinaryOp, ExprKind, FuncBody, Kernel, Verify};
use mosaic_prove::weaken::{Approvals, How, Weakened, weakened};

/// A component with this spec, and what else is in the file.
fn source(spec: &str, more: &str) -> String {
    format!(
        "component Row2 {{\n  property count: int = 1\n  computed twice = count + count\n  \
         Row {{ Text(\"a\") }}\n  spec {{\n{spec}\n  }}\n}}\n{more}\n"
    )
}

fn compare(old: &str, new: &str) -> Vec<Weakened> {
    weakened(&small::compile(old), &small::compile(new))
}

/// What a change of the spec takes away.
fn change(old: (&str, &str), new: (&str, &str)) -> Vec<How> {
    let (old, new) = (source(old.0, old.1), source(new.0, new.1));
    let all = compare(&old, &new);
    assert!(all.len() < 2);
    let lost = all.iter().flat_map(|w| w.lost.iter().map(|lost| lost.how));
    lost.collect()
}

const OLD: &str = "given self.width in 320px..7680px
assert forall t in self.texts { t.height >= 20px }";

fn from_old(new: &str) -> Vec<How> {
    change((OLD, ""), (new, ""))
}

/// The table in the specification of the language.
#[test]
fn the_examples_of_the_specification() {
    let assert = "assert forall t in self.texts { t.height >= 20px }";
    let given = "given self.width in 320px..7680px";
    assert_eq!(from_old(OLD), []);
    let wider = from_old(&format!("given self.width in 200px..8000px\n{assert}"));
    assert_eq!(wider, []);
    let narrower = from_old(&format!("given self.width in 480px..7680px\n{assert}"));
    assert_eq!(narrower, [How::Assumed]);
    assert_eq!(from_old(&format!("{OLD}\ngiven dark")), [How::Assumed]);
    let taller = from_old(&format!(
        "{given}\nassert forall t in self.texts {{ t.height >= 24px }}"
    ));
    assert_eq!(taller, []);
    let fewer = from_old(&format!(
        "{given}\nassert forall t in self.texts where t.visible {{ t.height >= 20px }}"
    ));
    assert_eq!(fewer, [How::Asserted]);
    let of_all = from_old(&format!(
        "{given}\nassert forall v in self.descendants {{ v.height >= 20px }}"
    ));
    assert_eq!(of_all, [How::Asserted]);
}

/// Each says as much as before: the old one, the new one.
#[test]
fn the_same_in_other_words() {
    let same = [
        ("assert self.width > 20px", "assert 20px < self.width"),
        ("assert !(count == 1 && dark)", "assert !dark || count != 1"),
        (
            "assert self.left + 16px <= self.right",
            "assert self.left <= self.right - 16px",
        ),
        (
            "assert forall t in self.texts where t.visible { t.height >= 20px }",
            "assert forall text in self.texts { !text.visible || 20px <= text.height }",
        ),
        (
            "assert !(exists v in self.children { v.width > 5px })",
            "assert forall v in self.children { !(v.width > 5px) }",
        ),
        (
            "assert dark\nassert count == 1",
            "assert count == 1 && dark",
        ),
        ("assert twice > 3", "assert count * 2 > 3"),
        (
            "assert count in 1..5",
            "assert count >= 1\nassert count <= 5",
        ),
    ];
    for (old, new) in same {
        assert_eq!(change((old, ""), (new, "")), [], "{new}");
        assert_eq!(change((new, ""), (old, "")), [], "{old}");
    }
}

/// Each is stronger than the one before it, and only in that direction.
#[test]
fn stronger_is_one_way() {
    let chains: [&[&str]; 5] = [
        &["assert count >= 1", "assert count > 1", "assert count >= 3"],
        &[
            "assert dark || count > 0",
            "assert dark",
            "assert dark && count > 0",
        ],
        &[
            "assert exists t in self.texts { t.width >= 5px }",
            "assert exists t in self.texts { t.width >= 5px && t.visible }",
        ],
        &["assert !(count > 5)", "assert !(count > 3)"],
        &[
            "budget self.update_time <= 4ms on .phone",
            "budget self.update_time <= 2ms on .phone",
        ],
    ];
    for chain in chains {
        for pair in chain.windows(2) {
            assert_eq!(change((pair[0], ""), (pair[1], "")), [], "{pair:?}");
            assert_ne!(change((pair[1], ""), (pair[0], "")), [], "{pair:?}");
        }
    }
}

/// A spec can't be made weaker by changing what it mentions.
#[test]
fn definitions_count() {
    let spec = "assert forall t in self.texts { t.height >= least }";
    let (old, new) = ("const least = 20px", "const least = 10px");
    assert_eq!(change((spec, old), (spec, new)), [How::Asserted]);
    assert_eq!(change((spec, new), (spec, old)), []);

    let spec = "assert tall(self)";
    let old = "func tall(c: Component) -> bool = forall t in c.texts { t.height >= 20px }\nimport std.test.{Component}";
    let new = "func tall(c: Component) -> bool = forall t in c.texts { t.height >= 2px }\nimport std.test.{Component}";
    assert_eq!(change((spec, old), (spec, new)), [How::Asserted]);
    let inline = "assert forall t in self.texts { t.height >= 20px }";
    assert_eq!(change((spec, old), (inline, "")), []);
}

/// Code with steps goes by its hash: the same is the same, and a change of it is reported.
#[test]
fn functions_with_steps() {
    let spec = "assert most(count) >= 3";
    let func = |step: &str| {
        format!(
            "func most(n: int) -> int {{\n  var sum = 0\n  for i in 0..<n {{ sum += {step} }}\n  return sum\n}}"
        )
    };
    let (old, new) = (func("i"), func("1"));
    assert_eq!(change((spec, &old), (spec, &old)), []);
    assert_eq!(change((spec, &old), (spec, &new)), [How::Asserted]);
}

#[test]
fn conditions_of_types_are_assumed() {
    let with = |ty: &str| {
        format!(
            "type Small = int where self <= {ty}\ncomponent Bar {{\n  property n: Small\n  \
             Box(width: 5px)\n  spec {{ assert n <= 100 }}\n}}"
        )
    };
    let lost = |old: &str, new: &str| -> Vec<How> {
        let all = compare(&with(old), &with(new));
        let lost = all.iter().flat_map(|w| w.lost.iter().map(|lost| lost.how));
        lost.collect()
    };
    assert_eq!(lost("10", "20"), []);
    assert_eq!(lost("20", "10"), [How::Assumed]);
}

/// Conditions on something that didn't exist before take nothing away.
#[test]
fn new_properties_can_have_conditions() {
    let old = "component Bar {\n  Box(width: 5px)\n  spec { assert self.width >= 5px }\n}";
    let new = "component Bar {\n  property n: int = 1\n  Box(width: 5px)\n  \
               spec { given n > 0\n assert self.width >= 5px }\n}";
    assert!(compare(old, new).is_empty());
    assert!(compare(new, old).is_empty());
    let both = new.replace("given n > 0", "given n > 0 && dark");
    assert_eq!(compare(old, &both)[0].lost[0].how, How::Assumed);
}

#[test]
fn a_component_that_is_gone_says_nothing() {
    let old = source("assert dark", "");
    let new = old.replace("Row2", "Row3");
    let all = compare(&old, &new);
    assert_eq!(all[0].lost[0].how, How::Gone);
    let without = "component Row2 {\n  Box(width: 5px)\n}";
    assert_eq!(compare(&old, without)[0].lost[0].how, How::Asserted);
}

/// A promise for fewer inputs doesn't replace one for all of them, but it can stand beside it.
#[test]
fn each_spec_has_its_own_conditions() {
    let both = |given: &str| {
        format!(
            "component Row2 {{\n  Row {{ Text(\"a\") }}\n  spec {{ assert self.width >= 1px }}\n  \
             spec {{ given {given}\n assert self.height >= 1px }}\n}}"
        )
    };
    let (wide, narrow) = (both("self.width >= 100px"), both("self.width >= 200px"));
    assert!(compare(&narrow, &wide).is_empty());
    let lost = &compare(&wide, &narrow)[0].lost;
    assert_eq!(lost.len(), 1);
    assert_eq!(lost[0].how, How::Assumed);
}

/// With `keep if self.speedup >= …`.
fn kernel(verify: Verify, keep: Option<f64>) -> mosaic_ir::Program {
    let mut b = Builder::new();
    let (ratio, bool) = (mosaic_ir::TypeTable::RATIO, mosaic_ir::TypeTable::BOOL);
    let keep = keep.map(|least| {
        b.func("blur.keep", &[("speedup", ratio)], bool, |f| {
            let least = mosaic_ir::Const::Float(least);
            let least = make(ExprKind::Const(least), ratio);
            binary(BinaryOp::Ge, f.param(0), least)
        })
    });
    let int = mosaic_ir::TypeTable::INT;
    let reference = b.func("blur.reference", &[("a", int)], int, |f| f.param(0));
    let func = b.func("blur", &[("a", int)], int, |f| f.param(0));
    let kernel = b.program.kernels.push(Kernel {
        func,
        reference,
        impls: Vec::new(),
        card: None,
        verify,
        keep,
    });
    b.program.funcs[func].body = FuncBody::Kernel(kernel);
    b.finish()
}

#[test]
fn kernels_are_checked_as_strictly() {
    let how = |old, new| {
        let all: Vec<Weakened> = weakened(&old, &new);
        all.iter()
            .flat_map(|w| w.lost.iter().map(|lost| lost.how))
            .collect::<Vec<_>>()
    };
    let solver = || kernel(Verify::Solver, Some(2.0));
    let every = || kernel(Verify::Exhaustive, Some(2.0));
    let some = |n| kernel(Verify::Sampled(n), Some(2.0));
    assert_eq!(how(solver(), every()), []);
    assert_eq!(how(every(), solver()), []);
    assert_eq!(how(some(10), some(20)), []);
    assert_eq!(how(some(20), some(10)), [How::Checked]);
    assert_eq!(how(solver(), some(u64::MAX)), [How::Checked]);
    assert_eq!(
        how(solver(), kernel(Verify::Solver, Some(1.5))),
        [How::Kept]
    );
    assert_eq!(how(solver(), kernel(Verify::Solver, None)), [How::Kept]);
    assert_eq!(how(solver(), kernel(Verify::Solver, Some(2.5))), []);
    assert_eq!(how(kernel(Verify::Solver, None), solver()), []);
}

/// An approval is about one text, however it is written.
#[test]
fn approvals_hold_for_one_spec() {
    let old = source("assert count >= 3", "");
    let new = source("assert count >= 2", "");
    let mut approvals = Approvals::default();
    let weaker = &compare(&old, &new)[0];
    assert!(!approvals.covers(weaker));
    approvals.accept(weaker, "Ana Lopez", "2026-05-04");
    let approvals = Approvals::read(&approvals.write());
    assert!(approvals.covers(weaker));
    let same = source("assert 2 <= count", "");
    assert!(approvals.covers(&compare(&old, &same)[0]));
    let weaker = source("assert count >= 1", "");
    assert!(!approvals.covers(&compare(&old, &weaker)[0]));

    let mut kept = approvals.clone();
    kept.forget_old(&small::compile(&new));
    assert_eq!(kept, approvals);
    kept.forget_old(&small::compile(&old));
    assert_eq!(kept, Approvals::default());
}

#[test]
fn the_message_shows_both_sides() {
    let sources = [
        source(
            "given self.width >= 320px\nassert forall t in self.texts {\n  t.height >= 20px\n}",
            "",
        ),
        source(
            "given self.width >= 480px\nassert forall t in self.texts { t.height >= 20px }",
            "",
        ),
        source(
            "given self.width >= 320px\nassert forall t in self.texts { t.height >= 10px }",
            "",
        ),
    ];
    let maps: Vec<SourceMap> = sources
        .iter()
        .map(|source| {
            let mut map = SourceMap::new();
            map.add("rows.mos", source.as_str());
            map
        })
        .collect();
    let shown = |i: usize| {
        let all = compare(&sources[0], &sources[i]);
        render::text(&maps[i], &all[0].diagnostic(&maps[0], &maps[i]), false)
    };
    let given = shown(1);
    assert!(
        given.contains("the spec of `Row2` promises less than before"),
        "{given}"
    );
    assert!(
        given.contains("this leaves out inputs that counted before"),
        "{given}"
    );
    let assert = shown(2);
    let old = "No longer promised: `assert forall t in self.texts { t.height >= 20px }`.";
    assert!(assert.contains(old), "{assert}");
    assert!(assert.contains("`mosaic approve`"), "{assert}");
}
