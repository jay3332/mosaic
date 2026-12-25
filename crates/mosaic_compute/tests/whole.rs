//! Kernels that read all of a list, on graphics cards, and what the interpreter gives for the same.

mod common;

use std::rc::Rc;

use common::orders::{cards, shader_of};
use common::shader::{Rng, compile, find, words};
use mosaic_compute::{Arg, Compute, Error, Kernel, Place, Shader};
use mosaic_interp::platform::Memory;
use mosaic_interp::{Options, Runtime, Value};

const SOURCE: &str = include_str!("../../mosaic_shader/tests/whole.mos");
/// What the processor says when it is asked about an item that stopped.
const STOP: u32 = 1000;

/// An argument with a value for each item, for all of them, or a list for all.
enum Given {
    Each(Vec<Value>),
    Same(Value),
    Whole(Vec<Value>),
}

struct Tests {
    runtime: Runtime,
    program: Rc<mosaic_ir::Program>,
}

impl Tests {
    fn new() -> Self {
        let program = Rc::new(compile(SOURCE));
        let platform = Box::new(Memory::default());
        Self {
            runtime: Runtime::new(program.clone(), platform, Options::default()),
            program,
        }
    }

    fn shader(&self, name: &str, given: &[Given]) -> Shader {
        let each: Vec<_> = given.iter().map(|g| matches!(g, Given::Each(_))).collect();
        let made = mosaic_shader::Kernel::new(&self.program, find(&self.program, name), &each);
        let made = made.unwrap_or_else(|problems| panic!("{problems:#?}"));
        assert_eq!(made.pixels, "", "WebGL 2 has no buffers");
        shader_of(&made)
    }

    /// The words of all results, or the first item that stops.
    fn expected(&mut self, name: &str, given: &[Given]) -> Result<Vec<u32>, usize> {
        let func = find(&self.program, name);
        let count = given.iter().find_map(|g| match g {
            Given::Each(values) => Some(values.len()),
            _ => None,
        });
        let mut all = Vec::new();
        for i in 0..count.expect("a list") {
            let mut args: Vec<_> = given
                .iter()
                .map(|g| match g {
                    Given::Each(values) => values[i].clone(),
                    Given::Same(value) => value.clone(),
                    Given::Whole(values) => Value::list(values.clone()),
                })
                .collect();
            let result = self.runtime.call(func, &mut args).map_err(|_| i)?;
            words(&result, &mut all);
        }
        Ok(all)
    }

    fn compare(&mut self, compute: &mut Compute, name: &str, given: &[Given]) {
        let expected = self.expected(name, given);
        let kernel = Kernel::nearly(self.shader(name, given), |items, _, _| {
            Err((items.start, STOP))
        });
        let list = |values: &[Value]| {
            let mut all = Vec::new();
            values.iter().for_each(|value| words(value, &mut all));
            compute.list(all.len() / values.len(), all)
        };
        let args = given.iter().map(|g| match g {
            Given::Each(values) => Arg::Each(list(values)),
            Given::Whole(values) => Arg::Whole(list(values)),
            Given::Same(value) => {
                let mut all = Vec::new();
                words(value, &mut all);
                Arg::Same(all.into())
            }
        });
        let args = args.collect();
        compute.only(Some(Place::Card));
        let job = compute.over(&kernel, args).expect("equal counts");
        let found = compute.wait(job).and_then(|data| {
            assert!(data.is_on_card(), "{name}: {:?}", compute.reports());
            compute.read(&data)
        });
        match (expected, found) {
            (Ok(expected), Ok(found)) => assert!(found[..] == expected, "{name}"),
            (Err(first), Err(Error::Stopped { at, code })) => {
                assert_eq!((at, code), (first, STOP), "{name}");
            }
            (expected, found) => panic!("{name}: {expected:?} {found:?}"),
        }
    }
}

fn ints(values: impl IntoIterator<Item = i64>) -> Vec<Value> {
    values.into_iter().map(Value::Int).collect()
}

#[test]
fn every_item_reads_what_it_likes() {
    let mut tests = Tests::new();
    for mut way in cards() {
        println!("{}", way.name);
        let compute = &mut way.compute;
        let mut rng = Rng::new(7);
        for count in [1, 2, 63, 1000, 5000] {
            let mut below = |most: usize| rng.below(most) as i64;
            let field = ints((0..count).map(|_| below(1000) - 500));
            let places = ints((0..count as i64).rev());
            let given = [Given::Each(places), Given::Whole(field.clone())];
            tests.compare(compute, "blurred", &given);
            // Without the edges, and then with one of them, where it stops.
            let inside = 1..(count as i64 - 1).max(1);
            if count > 2 {
                let given = [
                    Given::Each(ints(inside.clone())),
                    Given::Whole(field.clone()),
                ];
                tests.compare(compute, "strict", &given);
            }
            let given = [
                Given::Each(ints(inside.chain([0, 5000]))),
                Given::Whole(field.clone()),
            ];
            tests.compare(compute, "strict", &given);
            let cells = (0..count).map(|_| {
                Value::structure([
                    Value::Float(f64::from(below(2000) as f32 / 7.0)),
                    Value::Int(below(256)),
                    Value::Bool(below(2) == 1),
                ])
            });
            let given = [
                Given::Whole(cells.collect()),
                Given::Each(ints((0..700).map(|_| below(300)))),
                Given::Same(Value::Int(3)),
                Given::Whole(ints((0..300).map(|_| below(count)))),
            ];
            tests.compare(compute, "chosen", &given);
            let given = [
                Given::Each(ints((0..200).map(|_| below(1000) - 500))),
                Given::Whole(field),
            ];
            tests.compare(compute, "nearest", &given);
        }
    }
}

/// Nothing to read is no reason for a card to refuse.
#[test]
fn an_empty_list_for_all() {
    let mut tests = Tests::new();
    let given = [Given::Each(ints([4, 5])), Given::Whole(Vec::new())];
    let expected = tests.expected("nearest", &given).expect("it goes on");
    let shader = tests.shader("nearest", &given);
    let kernel = Kernel::new(shader, move |items, columns, out| {
        assert!(matches!(columns, [_, mosaic_compute::Column::Same([])]));
        out.copy_from_slice(&expected[items]);
        Ok(())
    });
    let mut compute = Compute::new();
    compute.only(Some(Place::Card));
    let args = vec![
        Arg::Each(compute.list(1, vec![4, 5])),
        Arg::Whole(compute.list(1, vec![])),
    ];
    let job = compute.over(&kernel, args).expect("equal counts");
    let found = compute.wait(job).and_then(|data| compute.read(&data));
    assert_eq!(found.expect("a result")[..], [u32::MAX; 2]);
}
