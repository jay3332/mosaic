//! Long lists on a graphics card, and which place is chosen for which.

use std::rc::Rc;

use mosaic_compute::{Arg, Column, Compute, Data, Error, Job, Kernel, Place, Shader};

use super::{finish, look, now, pause, say, words};

/// The functions, and which of their parameters are lists. The kernels are in the same order.
pub const KERNELS: [(&str, &[bool]); 5] = [
    ("step", &[true, false]),
    ("checked", &[true, false]),
    ("rounds", &[true, false]),
    ("pair", &[true, true]),
    ("most", &[true, true, true, true, true, true, false]),
];

/// How many rounds a card does for one item: `mosaic_shader::MOST_CARD_ROUNDS`.
pub const MOST_CARD_ROUNDS: u32 = 1_048_576;

pub const SOURCE: &str = "
export func step(x: int, by: int) -> int {
  var y = x
  for i in 0..<20 { y = y.wrapping_mul(by).wrapping_add(i) }
  return y
}

export func checked(x: int, most: int) -> int {
  if x == most { panic(\"too much\") }
  return x + 1
}

export func rounds(count: int, end: int) -> int {
  var sum = 0
  for i in 0..<count { sum = sum.wrapping_add(i % 7) }
  return sum
}

export func pair(a: int, b: Color) -> (int, Color, bool, int, int) = (a, b, a > 5, a.wrapping_mul(a), b.red)

export struct Row { a: int, b: int, c: int, d: int, e: int, f: int }
export struct Table { a: Row, b: Row, c: Row, d: Row, e: Row, f: Row, g: Row, h: Row, i: Row, j: Row }

export func most(a: int, b: int, c: int, d: int, e: int, f: int, all: Table) -> int {
  let first = a.wrapping_mul(all.a.a).wrapping_add(b.wrapping_mul(c))
  return first.wrapping_add(d.wrapping_mul(e)).wrapping_add(f.wrapping_mul(all.j.f))
}
";

pub fn step(x: u32, by: u32) -> u32 {
    (0..20).fold(x, |y, i| y.wrapping_mul(by).wrapping_add(i))
}

pub fn step_kernel(shaders: &[Shader]) -> Rc<Kernel> {
    Kernel::new(shaders[0].clone(), |items, columns, out| {
        let &[Column::Each(x), Column::Same(&[by])] = columns else {
            panic!("other arguments");
        };
        items.zip(out).for_each(|(i, out)| *out = step(x[i], by));
        Ok(())
    })
}

pub async fn run(
    compute: &mut Compute,
    kernel: &Rc<Kernel>,
    data: &Data,
    same: u32,
) -> Result<Data, Error> {
    let args = vec![Arg::Each(data.clone()), Arg::Same(Rc::new([same]))];
    let job = compute.over(kernel, args)?;
    finish(compute, job).await
}

pub async fn long_lists_in_many_pieces(
    name: &str,
    _: bool,
    compute: &mut Compute,
    shaders: &[Shader],
) {
    let kernel = step_kernel(shaders);
    compute.only(Some(Place::Card));
    for count in [1, 63, 64, 65, 2047, 2049, 300_001, 1_500_000] {
        let numbers: Vec<u32> = (0..count).map(|i| i * 77).collect();
        let mut data = compute.list(1, numbers.clone());
        for by in [3, 5, 7] {
            data = run(compute, &kernel, &data, by).await.unwrap();
            assert!(data.is_on_card() && data.here().is_none(), "{name}");
        }
        let expected = numbers.iter().map(|x| step(step(step(*x, 3), 5), 7));
        assert!(
            expected.eq(words(compute, &data).await.unwrap().iter().copied()),
            "{name}, {count}"
        );
    }
    assert_eq!(compute.reports(), Vec::<String>::new());
}

/// Also among many that stop, in the middle of a long list.
pub async fn the_first_item_that_stops(
    name: &str,
    _: bool,
    compute: &mut Compute,
    shaders: &[Shader],
) {
    let kernel = Kernel::new(shaders[1].clone(), |items, columns, out| {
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
        let result = run(compute, &kernel, &data, 9).await;
        if first == 400_000 {
            let all = words(compute, &result.unwrap()).await.unwrap();
            assert!(all.iter().all(|x| *x == 2));
            return;
        }
        let at = first as usize;
        assert_eq!(
            result.err(),
            Some(Error::Stopped { at, code: 42 }),
            "{name}"
        );
    }
}

/// Loops of a kernel may go on for longer than those of a pixel. What is too long for a card is computed by the processor.
pub async fn loops_may_be_long(
    name: &str,
    is_card: bool,
    compute: &mut Compute,
    shaders: &[Shader],
) {
    let sum = |count: u32| (0..count).fold(0u32, |sum, i| sum.wrapping_add(i % 7));
    let kernel = Kernel::new(shaders[2].clone(), move |items, columns, out| {
        let &[Column::Each(counts), _] = columns else {
            panic!("other arguments");
        };
        items.zip(out).for_each(|(i, out)| *out = sum(counts[i]));
        Ok(())
    });
    if !is_card {
        // Software that does the work of a card takes too long.
        return;
    }
    compute.only(Some(Place::Card));
    // More than a pixel may have.
    let counts = [0, 65_537, 1_000_000];
    let result = compute.list(1, counts.to_vec());
    let result = run(compute, &kernel, &result, 0).await.unwrap();
    assert!(result.is_on_card(), "{name}");
    assert_eq!(words(compute, &result).await.unwrap()[..], counts.map(sum));
    for (count, is_on_card) in [(MOST_CARD_ROUNDS, true), (MOST_CARD_ROUNDS + 1, false)] {
        let list = compute.list(1, vec![1, count, 5]);
        let before = now();
        let result = run(compute, &kernel, &list, 0).await.unwrap();
        say(&format!(
            "{name}: {count} rounds take {:.1} ms",
            now() - before
        ));
        assert_eq!(result.is_on_card(), is_on_card, "{name}: {count}");
        assert_eq!(
            words(compute, &result).await.unwrap()[..],
            [1, count, 5].map(sum)
        );
    }
}

/// Values with several words of all kinds.
pub async fn structures_go_there_and_back(
    name: &str,
    _: bool,
    compute: &mut Compute,
    shaders: &[Shader],
) {
    let kernel = Kernel::new(shaders[3].clone(), |items, columns, out| {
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
    let mut results = Vec::new();
    for place in [Place::Card, Place::Processor] {
        compute.only(Some(place));
        let a: Vec<u32> = (0..5000u32).map(|i| i.wrapping_sub(2500)).collect();
        let b: Vec<u32> = (0..5000u32).map(|i| i.wrapping_mul(0x9e37_79b9)).collect();
        let args = vec![Arg::Each(compute.list(1, a)), Arg::Each(compute.list(1, b))];
        let job = compute.over(&kernel, args).unwrap();
        let data = finish(compute, job).await.unwrap();
        assert_eq!(
            data.is_on_card(),
            place == Place::Card,
            "{name}: {:?}",
            compute.reports()
        );
        results.push(words(compute, &data).await.unwrap());
    }
    assert_eq!(results[0], results[1], "{name}");
}

/// As many lists, and as many numbers that are the same for all items, as a kernel can have.
pub async fn the_most_arguments(name: &str, _: bool, compute: &mut Compute, shaders: &[Shader]) {
    const ITEMS: u32 = 5000;
    let result = |x: [u32; 6], all: &[u32]| {
        let both = |a: u32, b: u32| a.wrapping_mul(b);
        let all = [
            both(x[0], all[0]),
            both(x[1], x[2]),
            both(x[3], x[4]),
            both(x[5], all[59]),
        ];
        all.iter().fold(0, |a: u32, b| a.wrapping_add(*b))
    };
    let kernel = Kernel::new(shaders[4].clone(), move |items, columns, out| {
        let (lists, &[Column::Same(all)]) = columns.split_at(6) else {
            panic!("other arguments");
        };
        for (i, out) in items.zip(out) {
            let x = std::array::from_fn(|list| match lists[list] {
                Column::Each(x) | Column::Same(x) => x[i],
            });
            *out = result(x, all);
        }
        Ok(())
    });
    compute.only(Some(Place::Card));
    let number = |list: u32, i: u32| (i + list * ITEMS).wrapping_mul(0x9e37_79b9);
    let lists = [0, 1, 2, 3, 4, 5].map(|list| {
        let all: Vec<u32> = (0..ITEMS).map(|i| number(list, i)).collect();
        Arg::Each(compute.list(1, all))
    });
    // More than once, because a card takes the memory for the numbers again.
    for first in 3..6 {
        let all: Rc<[u32]> = (first..first + 60).collect();
        let args = lists.iter().cloned().chain([Arg::Same(all.clone())]);
        let job = compute.over(&kernel, args.collect::<Vec<_>>()).unwrap();
        let data = finish(compute, job).await.unwrap();
        assert!(data.is_on_card(), "{name}: {:?}", compute.reports());
        let expected =
            (0..ITEMS).map(|i| result(std::array::from_fn(|list| number(list as u32, i)), &all));
        let found = words(compute, &data).await.unwrap();
        assert!(expected.eq(found.iter().copied()), "{name}");
    }
}

/// Several jobs at once, which begin at different times and are of different lengths. The card is lost in the middle.
pub async fn jobs_in_turns(name: &str, _: bool, compute: &mut Compute, shaders: &[Shader]) {
    let kernel = step_kernel(shaders);
    compute.only(Some(Place::Card));
    let count = |i: u32| i * i * 9000 + 1;
    let numbers = |i: u32| (0..count(i)).map(move |x| x ^ i << 20);
    let mut jobs: Vec<(u32, Option<Job>, Option<Data>)> = Vec::new();
    for turn in 0_u32.. {
        if let i @ 0..12 = turn / 2
            && turn.is_multiple_of(2)
        {
            let list = compute.list(1, numbers(i).collect::<Vec<_>>());
            let args = vec![Arg::Each(list), Arg::Same(Rc::new([i]))];
            jobs.push((i, Some(compute.over(&kernel, args).unwrap()), None));
        }
        if turn == 15 {
            compute.lose();
            look(compute).await;
        }
        for (_, job, result) in &mut jobs {
            if let Some(running) = job
                && let Some(data) = compute.poll(running).unwrap()
            {
                (*job, *result) = (None, Some(data));
            }
        }
        if turn >= 24 && jobs.iter().all(|(_, job, _)| job.is_none()) {
            break;
        }
        super::pause().await;
    }
    for (i, _, data) in jobs {
        let found = words(compute, &data.unwrap()).await.unwrap();
        let expected = numbers(i).map(|x| step(x, i));
        assert!(expected.eq(found.iter().copied()), "{name}, job {i}");
    }
}

/// The real card goes away in the middle, and comes back.
pub async fn a_real_card_is_lost(name: &str, _: bool, compute: &mut Compute, shaders: &[Shader]) {
    let kernel = step_kernel(shaders);
    compute.only(Some(Place::Card));
    let numbers: Vec<u32> = (0..200_000).collect();
    let first = compute.list(1, numbers.clone());
    let second = run(compute, &kernel, &first, 3).await.unwrap();
    compute.lose();
    look(compute).await;
    assert!(second.here().is_none());
    let third = run(compute, &kernel, &second, 5).await.unwrap();
    assert!(third.is_on_card(), "{name}: {:?}", compute.reports());
    // This time browsers don't have another one yet.
    compute.lose();
    let expected = numbers.iter().map(|x| step(step(*x, 3), 5));
    assert!(
        expected.eq(words(compute, &third).await.unwrap().iter().copied()),
        "{name}"
    );
}

/// Many jobs that take turns. Some go away before they are done, and most lists while the card still works with them.
pub async fn several_at_the_same_time(
    name: &str,
    _: bool,
    compute: &mut Compute,
    shaders: &[Shader],
) {
    let kernel = step_kernel(shaders);
    compute.only(Some(Place::Card));
    let mut jobs = Vec::new();
    for by in 0..40u32 {
        let numbers: Vec<u32> = (0..1 + by * by * 100).map(|x| x ^ by).collect();
        let list = compute.list(1, numbers.clone());
        let args = vec![Arg::Each(list), Arg::Same(Rc::new([by]))];
        jobs.push(Some((compute.over(&kernel, args).unwrap(), numbers)));
    }
    let mut done = 0;
    while jobs.iter().any(Option::is_some) {
        for (by, place) in (0..).zip(&mut jobs) {
            let Some((job, numbers)) = place else {
                continue;
            };
            match compute.poll(job).unwrap() {
                Some(data) => {
                    let expected = numbers.iter().map(|x| step(*x, by));
                    let found = words(compute, &data).await.unwrap();
                    assert!(expected.eq(found.iter().copied()), "{name}, {by}");
                    done += 1;
                    *place = None;
                }
                None if by % 5 == 3 => *place = None,
                None => {}
            }
        }
        pause().await;
    }
    assert!(done >= 32, "{name}: {done}");
    assert_eq!(compute.reports(), Vec::<String>::new(), "{name}");
}

/// Short lists stay on the processor, and long ones go to the card if there is much to do for each item. How long they are depends on the
/// computer, so that is only shown.
pub async fn where_kernels_run(
    name: &str,
    is_card: bool,
    compute: &mut Compute,
    shaders: &[Shader],
) {
    let kernel = Kernel::new(shaders[2].clone(), |items, columns, out| {
        let &[Column::Each(counts), _] = columns else {
            panic!("other arguments");
        };
        let sum = |count: u32| (0..count).fold(0u32, |sum, i| sum.wrapping_add(i % 7));
        items.zip(out).for_each(|(i, out)| *out = sum(counts[i]));
        Ok(())
    });
    let mut show = async |count: usize| {
        let list = compute.list(
            1,
            (0..count as u32).map(|i| 900 + i % 200).collect::<Vec<_>>(),
        );
        let before = now();
        let result = run(compute, &kernel, &list, 0).await.unwrap();
        let place = result.is_on_card();
        let sum: u64 = words(compute, &result)
            .await
            .unwrap()
            .iter()
            .map(|x| u64::from(*x))
            .sum();
        let time = now() - before;
        say(&format!(
            "{name}: {count} items take {time:.2} ms, on the card: {place}"
        ));
        (place, sum)
    };
    let (place, _) = show(100).await;
    assert!(!place);
    // The card gets a kernel when it could have saved what a try costs. On a fast processor that takes some lists.
    let mut all = vec![show(400_000).await];
    while is_card && !all[all.len() - 1].0 && all.len() < 300 {
        all.push(show(400_000).await);
    }
    assert!(all.iter().all(|(_, sum)| *sum == all[0].1));
    // The software that stands for a card in some tests has no advantage.
    assert!(all[all.len() - 1].0 || !is_card, "{}", compute.memory());
    for count in [300, 1000, 3000, 10_000, 30_000, 100_000] {
        show(count).await;
    }
    say(&compute.memory());
}

/// The card goes away by itself, after any number of steps. `kill` does that, and nobody is told.
pub async fn a_card_goes_away_by_itself(
    compute: &mut Compute,
    shaders: &[Shader],
    kill: impl Fn(),
) {
    let kernel = step_kernel(shaders);
    compute.only(Some(Place::Card));
    let numbers: Vec<u32> = (0..100_000).collect();
    let list = compute.list(1, numbers.clone());
    let first = run(compute, &kernel, &list, 3).await.unwrap();
    let args = vec![Arg::Each(first.clone()), Arg::Same(Rc::new([5]))];
    let mut job = compute.over(&kernel, args).unwrap();
    kill();
    let second = loop {
        if let Some(data) = compute.poll(&mut job).unwrap() {
            break data;
        }
        super::pause().await;
    };
    let expected = numbers.iter().map(|x| step(step(*x, 3), 5));
    assert!(expected.eq(words(compute, &second).await.unwrap().iter().copied()));
    assert_eq!(compute.reports().len(), 1);
}
