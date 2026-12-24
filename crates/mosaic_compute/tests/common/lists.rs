//! Long lists on a graphics card, and which place is chosen for which.

use std::rc::Rc;

use mosaic_compute::{Arg, Column, Compute, Data, Error, Kernel, Place, Shader};

use super::{finish, look, now, say, words};

/// The functions, and which of their parameters are lists. The kernels are in the same order.
pub const KERNELS: [(&str, &[bool]); 4] = [
    ("step", &[true, false]),
    ("checked", &[true, false]),
    ("rounds", &[true, false]),
    ("pair", &[true, true]),
];

/// The last bits of the reason when a loop has too many rounds: a `mosaic_shader::Stop`.
pub const TOO_LONG: u32 = 7;

pub const SOURCE: &str = "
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

fn step_kernel(shaders: &[Shader]) -> Rc<Kernel> {
    Kernel::new(shaders[0].clone(), |items, columns, out| {
        let &[Column::Each(x), Column::Same(&[by])] = columns else {
            panic!("other arguments");
        };
        items.zip(out).for_each(|(i, out)| *out = step(x[i], by));
        Ok(())
    })
}

async fn run(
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

/// Loops of a kernel may go on for longer than those of a pixel, but not without end. The processor has no limit, so the card says why.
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
    if compute
        .card_name()
        .is_some_and(|name| name.starts_with("WebGL"))
    {
        // Browsers take the context away when one picture takes a second. The processor computes it then, but that isn't asked here.
        return;
    }
    // Only one item is this long, so it takes a moment.
    let most = 16_777_216;
    for (count, stops) in [(most, false), (most + 1, true)] {
        let list = compute.list(1, vec![1, count]);
        let before = now();
        let result = run(compute, &kernel, &list, 0).await;
        say(&format!(
            "{name}: {count} rounds take {:.1} ms",
            now() - before
        ));
        match result {
            Ok(_) => assert!(!stops),
            Err(Error::Stopped {
                at: 1,
                code,
                place: Place::Card,
            }) if stops => assert_eq!(code & 7, TOO_LONG),
            Err(error) => panic!("{error:?} {:?}", compute.reports()),
        }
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
    let mut all = Vec::new();
    for _ in 0..4 {
        all.push(show(400_000).await);
    }
    assert!(all.iter().all(|(_, sum)| *sum == all[0].1));
    // The software that stands for a card in some tests has no advantage.
    assert!(all[3].0 || !is_card, "{}", compute.memory());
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
