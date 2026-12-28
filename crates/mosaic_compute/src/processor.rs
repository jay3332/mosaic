//! Kernels on the processor.

use std::ops::Range;

/// The arguments for one parameter.
#[derive(Clone, Copy, Debug)]
pub enum Column<'a> {
    /// The words of all items, one item after the other.
    Each(&'a [u32]),
    /// The words of one value for all items.
    Same(&'a [u32]),
}

/// Computes some items on the processor, and leaves their words in the slice, which has room for exactly these. If items stop, gives the
/// least one of them and a number that says why.
///
/// This is the definition of a kernel: a graphics card has to do the same.
pub type Reference =
    dyn Fn(Range<usize>, &[Column], &mut [u32]) -> Result<(), (usize, u32)> + Send + Sync;

/// Starting threads isn't worth it for less, in nanoseconds.
pub(crate) const WORTH_THREADS: f64 = 400_000.0;
/// How many pieces each thread gets on average, so that nobody waits for long if some items take longer than others.
#[cfg(not(target_arch = "wasm32"))]
const PIECES: usize = 4;

/// How many threads can work at once.
pub(crate) fn threads() -> usize {
    if cfg!(target_arch = "wasm32") {
        return 1;
    }
    std::thread::available_parallelism().map_or(1, |n| n.get().min(16))
}

/// Computes items, on so many threads.
pub(crate) fn compute(
    reference: &Reference,
    items: Range<usize>,
    columns: &[Column],
    out: &mut [u32],
    threads: usize,
) -> Result<(), (usize, u32)> {
    #[cfg(test)]
    let threads = crate::tests::work(items.len(), threads);
    #[cfg(not(target_arch = "wasm32"))]
    if threads > 1 && items.len() > 1 {
        return in_bands(reference, items, columns, out, threads);
    }
    let _ = threads;
    reference(items, columns, out)
}

#[cfg(not(target_arch = "wasm32"))]
fn in_bands(
    reference: &Reference,
    items: Range<usize>,
    columns: &[Column],
    out: &mut [u32],
    threads: usize,
) -> Result<(), (usize, u32)> {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};

    let words = out.len() / items.len();
    let step = items.len().div_ceil(threads * PIECES);
    let pieces = out.chunks_mut(step * words).enumerate();
    let pieces = Mutex::new(pieces.map(|(i, out)| {
        let first = items.start + i * step;
        (first..(first + step).min(items.end), out)
    }));
    // Pieces are given out in their order, so all before one that stops are being computed, too.
    let least = AtomicUsize::new(usize::MAX);
    let stop = Mutex::new(None);
    let work = || {
        loop {
            // Nobody panics while holding a lock, except when memory for a panic is missing.
            let Some((range, out)) = pieces.lock().ok().and_then(|mut p| p.next()) else {
                return;
            };
            if range.start > least.load(Ordering::Relaxed) {
                return;
            }
            if let Err((at, why)) = reference(range, columns, out)
                && let Ok(mut stop) = stop.lock()
                && at < least.fetch_min(at, Ordering::Relaxed)
            {
                *stop = Some((at, why));
            }
        }
    };
    std::thread::scope(|scope| {
        for _ in 1..threads {
            // If the system has no more of them, those that are there do everything.
            let more = std::thread::Builder::new().spawn_scoped(scope, work);
            if more.is_err() {
                break;
            }
        }
        work();
    });
    match stop.into_inner() {
        Ok(Some(stop)) => Err(stop),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Doubles, and stops at multiples of 1000 after the first argument that is the same for all.
    fn double(
        items: Range<usize>,
        columns: &[Column],
        out: &mut [u32],
    ) -> Result<(), (usize, u32)> {
        let &[Column::Each(x), Column::Same(&[from])] = columns else {
            panic!("other arguments");
        };
        for (i, out) in items.zip(out) {
            if i >= from as usize && i % 1000 == 0 {
                return Err((i, 7));
            }
            *out = x[i] * 2;
        }
        Ok(())
    }

    /// The program starts itself again with threads that want more memory than a process can have, so the system gives none.
    #[cfg(target_os = "linux")]
    #[test]
    fn without_more_threads_one_does_everything() {
        const NAME: &str = "processor::tests::without_more_threads_one_does_everything";
        const STACK: &str = "1000000000000000";
        if std::env::var("RUST_MIN_STACK").is_ok_and(|stack| stack == STACK) {
            let x: Vec<u32> = (0..1000).collect();
            let columns = [Column::Each(&x), Column::Same(&[u32::MAX])];
            let mut out = vec![0; 1000];
            assert_eq!(compute(&double, 0..1000, &columns, &mut out, 8), Ok(()));
            assert!(out.iter().zip(&x).all(|(out, x)| *out == 2 * x));
            return;
        }
        let program = std::env::current_exe().expect("this program");
        let mut again = std::process::Command::new(program);
        again.args([NAME, "--exact"]).env("RUST_MIN_STACK", STACK);
        let end = again.output().expect("it runs already");
        let text = String::from_utf8_lossy(&end.stdout);
        assert!(end.status.success() && text.contains("1 passed"), "{text}");
    }

    #[test]
    fn bands_do_the_same_as_one_thread() {
        let x: Vec<u32> = (0..100_003).collect();
        for threads in [1, 2, 3, 8, 16] {
            for (range, from) in [
                (0..100_003, u32::MAX),
                (5..6, 0),
                (17..90_001, 60_500),
                (0..3, 9),
            ] {
                let columns = [Column::Each(&x), Column::Same(&[from])];
                let mut out = vec![0; range.len()];
                let result = compute(&double, range.clone(), &columns, &mut out, threads);
                if from == 60_500 {
                    assert_eq!(result, Err((61_000, 7)));
                } else {
                    assert_eq!(result, Ok(()));
                    assert!(range.zip(out).all(|(i, out)| out == 2 * i as u32));
                }
            }
        }
    }
}
