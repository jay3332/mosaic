//! Long lists on graphics cards, and which place is chosen for which.

mod common;

use std::rc::Rc;
use std::time::Instant;

use common::{cards, kernel};
use mosaic_compute::{Arg, Column, Compute, Data, Error, Kernel, Place};

const SOURCE: &str = "
export func step(x: int, by: int) -> int {
  var y = x
  for i in 0..<20 { y = wrapping_add(wrapping_mul(y, by), i) }
  return y
}

export func checked(x: int, most: int) -> int {
  if x == most { panic(\"too much\") }
  return x + 1
}

export func rounds(count: int, end: int) -> int {
  var sum = 0
  for i in 0..<count { sum = wrapping_add(sum, i % 7) }
  return sum
}

export func pair(a: int, b: Color) -> (int, Color, bool, int, int) = (a, b, a > 5, wrapping_mul(a, a), b.red)
";

fn step(x: u32, by: u32) -> u32 {
    (0..20).fold(x, |y, i| y.wrapping_mul(by).wrapping_add(i))
}

fn step_kernel() -> Rc<Kernel> {
    kernel(SOURCE, "step", &[true, false], |items, columns, out| {
        let &[Column::Each(x), Column::Same(&[by])] = columns else {
            panic!("other arguments");
        };
        items.zip(out).for_each(|(i, out)| *out = step(x[i], by));
        Ok(())
    })
}

fn run(compute: &mut Compute, kernel: &Rc<Kernel>, data: &Data, same: u32) -> Result<Data, Error> {
    let args = vec![Arg::Each(data.clone()), Arg::Same(Rc::new([same]))];
    let job = compute.over(kernel, args)?;
    compute.wait(job)
}

#[test]
fn long_lists_in_many_pieces() {
    let kernel = step_kernel();
    for (name, _, mut compute) in cards() {
        compute.only(Some(Place::Card));
        for count in [1, 63, 64, 65, 2047, 2049, 300_001, 1_500_000] {
            let numbers: Vec<u32> = (0..count).map(|i| i * 77).collect();
            let mut data = compute.list(1, numbers.clone());
            for by in [3, 5, 7] {
                data = run(&mut compute, &kernel, &data, by).unwrap();
                assert!(data.is_on_card() && data.here().is_none(), "{name}");
            }
            let expected = numbers.iter().map(|x| step(step(step(*x, 3), 5), 7));
            assert!(
                expected.eq(compute.read(&data).unwrap().iter().copied()),
                "{name}, {count}"
            );
        }
        assert_eq!(compute.reports(), Vec::<String>::new());
    }
}

/// Also among many that stop, in the middle of a long list.
#[test]
fn the_first_item_that_stops() {
    let kernel = kernel(SOURCE, "checked", &[true, false], |items, columns, out| {
        let &[Column::Each(x), Column::Same(&[most])] = columns else {
            panic!("other arguments");
        };
        for (i, out) in items.zip(out) {
            if x[i] == most {
                return Err((i, 42));
            }
            *out = x[i] + 1;
        }
        Ok(())
    });
    for (name, _, mut compute) in cards() {
        compute.only(Some(Place::Card));
        for first in [0, 1, 63, 64, 4096, 199_999, 400_000] {
            let numbers: Vec<u32> = (0..400_000)
                .map(|i| {
                    if i >= first && (i - first) % 3 == 0 {
                        9
                    } else {
                        1
                    }
                })
                .collect();
            let data = compute.list(1, numbers);
            let result = run(&mut compute, &kernel, &data, 9);
            if first == 400_000 {
                assert!(
                    compute
                        .read(&result.unwrap())
                        .unwrap()
                        .iter()
                        .all(|x| *x == 2)
                );
                continue;
            }
            let (at, place) = (first as usize, Place::Processor);
            assert_eq!(
                result.err(),
                Some(Error::Stopped {
                    at,
                    code: 42,
                    place
                }),
                "{name}"
            );
        }
    }
}

/// Loops of a kernel may go on for longer than those of a pixel, but not without end. The processor has no limit, so the card says why.
#[test]
fn loops_may_be_long() {
    let program = common::shader::compile(SOURCE);
    let func = common::shader::find(&program, "rounds");
    let made = mosaic_shader::Kernel::new(&program, func, &[true, false]).unwrap();
    let sum = |count: u32| (0..count).fold(0u32, |sum, i| sum.wrapping_add(i % 7));
    let kernel = Kernel::new(common::shader_of(&made), move |items, columns, out| {
        let &[Column::Each(counts), _] = columns else {
            panic!("other arguments");
        };
        items.zip(out).for_each(|(i, out)| *out = sum(counts[i]));
        Ok(())
    });
    for (name, exact, mut compute) in cards() {
        if !exact {
            // Software that does the work of a card takes too long.
            continue;
        }
        compute.only(Some(Place::Card));
        // More than a pixel may have.
        let counts = [0, 65_537, 1_000_000];
        let result = compute.list(1, counts.to_vec());
        let result = run(&mut compute, &kernel, &result, 0).unwrap();
        assert!(result.is_on_card(), "{name}");
        assert_eq!(compute.read(&result).unwrap()[..], counts.map(sum));
        // Only one item is this long, so it takes a moment.
        let most = mosaic_shader::MOST_KERNEL_ROUNDS;
        for (count, stops) in [(most, false), (most + 1, true)] {
            let list = compute.list(1, vec![1, count]);
            let before = Instant::now();
            let result = run(&mut compute, &kernel, &list, 0);
            println!("{name}: {count} rounds take {:?}", before.elapsed());
            match result {
                Ok(_) => assert!(!stops),
                Err(Error::Stopped {
                    at: 1,
                    code,
                    place: Place::Card,
                }) if stops => {
                    let reason = made.stop(code).map(|stop| stop.reason);
                    assert_eq!(reason, Some(mosaic_shader::Stop::TooLong));
                }
                Err(error) => panic!("{error:?} {:?}", compute.reports()),
            }
        }
    }
}

/// Values with several words of all kinds.
#[test]
fn structures_go_there_and_back() {
    let kernel = kernel(SOURCE, "pair", &[true, true], |items, columns, out| {
        let &[Column::Each(a), Column::Each(b)] = columns else {
            panic!("other arguments");
        };
        for (i, out) in items.zip(out.chunks_mut(5)) {
            let is_more = (a[i] as i32) > 5;
            out.copy_from_slice(&[
                a[i],
                b[i],
                is_more.into(),
                a[i].wrapping_mul(a[i]),
                b[i] >> 24,
            ]);
        }
        Ok(())
    });
    for (name, _, mut compute) in cards() {
        let mut results = Vec::new();
        for place in [Place::Card, Place::Processor] {
            compute.only(Some(place));
            let a: Vec<u32> = (0..5000u32).map(|i| i.wrapping_sub(2500)).collect();
            let b: Vec<u32> = (0..5000u32).map(|i| i.wrapping_mul(0x9e37_79b9)).collect();
            let args = vec![Arg::Each(compute.list(1, a)), Arg::Each(compute.list(1, b))];
            let job = compute.over(&kernel, args).unwrap();
            let data = compute.wait(job).unwrap();
            assert_eq!(
                data.is_on_card(),
                place == Place::Card,
                "{name}: {:?}",
                compute.reports()
            );
            results.push(compute.read(&data).unwrap());
        }
        assert_eq!(results[0], results[1], "{name}");
    }
}

/// The real card goes away in the middle, and comes back.
#[test]
fn a_real_card_is_lost() {
    let kernel = step_kernel();
    for (name, _, mut compute) in cards() {
        compute.only(Some(Place::Card));
        let numbers: Vec<u32> = (0..200_000).collect();
        let first = compute.list(1, numbers.clone());
        let second = run(&mut compute, &kernel, &first, 3).unwrap();
        compute.lose();
        assert!(second.here().is_none());
        let third = run(&mut compute, &kernel, &second, 5).unwrap();
        assert!(third.is_on_card(), "{name}: {:?}", compute.reports());
        compute.lose();
        let expected = numbers.iter().map(|x| step(step(*x, 3), 5));
        assert!(
            expected.eq(compute.read(&third).unwrap().iter().copied()),
            "{name}"
        );
    }
}

/// Short lists stay on the processor, and long ones go to the card if there is much to do for each item. How long they are depends on the
/// computer, so that is only shown.
#[test]
fn where_kernels_run() {
    let kernel = kernel(SOURCE, "rounds", &[true, false], |items, columns, out| {
        let &[Column::Each(counts), _] = columns else {
            panic!("other arguments");
        };
        let sum = |count: u32| (0..count).fold(0u32, |sum, i| sum.wrapping_add(i % 7));
        items.zip(out).for_each(|(i, out)| *out = sum(counts[i]));
        Ok(())
    });
    for (name, is_card, mut compute) in cards() {
        let mut show = |count: usize| {
            let list = compute.list(
                1,
                (0..count as u32).map(|i| 900 + i % 200).collect::<Vec<_>>(),
            );
            let before = Instant::now();
            let result = run(&mut compute, &kernel, &list, 0).unwrap();
            let place = result.is_on_card();
            let sum: u64 = compute
                .read(&result)
                .unwrap()
                .iter()
                .map(|x| u64::from(*x))
                .sum();
            println!(
                "{name}: {count} items take {:?}, on the card: {place}",
                before.elapsed()
            );
            (place, sum)
        };
        let (place, _) = show(100);
        assert!(!place);
        let all: Vec<_> = (0..4).map(|_| show(400_000)).collect();
        assert!(all.iter().all(|(_, sum)| *sum == all[0].1));
        // The software that stands for a card in some tests has no advantage.
        assert!(all[3].0 || !is_card, "{}", compute.memory());
        for count in [300, 1000, 3000, 10_000, 30_000, 100_000] {
            show(count);
        }
        println!("{}", compute.memory());
    }
}
