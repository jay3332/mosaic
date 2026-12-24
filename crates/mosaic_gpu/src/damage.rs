//! Which parts of a picture to paint.

use mosaic_paint::IRect;

use crate::canvas::without;

/// Everything is painted once for each rectangle.
const MOST: usize = 6;

fn size(r: &IRect) -> usize {
    r.width() * r.height()
}

/// The pixels of some rectangles inside `bounds`, in rectangles that don't overlap. If that would save little, or take
/// too many of them, there is only one, around all pixels.
pub(crate) fn tidy(rects: &[IRect], bounds: &IRect, out: &mut Vec<IRect>) {
    out.clear();
    let mut all = IRect::EMPTY;
    for r in rects {
        let r = r.intersect(bounds);
        if r.is_empty() {
            continue;
        }
        all = all.union(&r);
        // Only what the ones before leave.
        let first = out.len();
        out.push(r);
        for i in 0..first {
            let (hole, end) = (out[i], out.len());
            for j in first..end {
                let parts = without(out[j], &hole);
                out.extend(parts.iter().filter(|p| !p.is_empty()));
            }
            // What has been cut up isn't needed any more.
            out.drain(first..end);
        }
        if out.len() > 4 * MOST {
            // One less rectangle to cut, for the price of some pixels.
            out.clear();
            out.push(all);
        }
    }
    let sum: usize = out.iter().map(size).sum();
    if out.len() > MOST || out.len() > 1 && sum * 4 > size(&all) * 3 {
        out.clear();
        out.push(all);
    }
}

/// Adds those of the rectangles in `whole` of which some pixels are in `parts` but not all. `parts` must not overlap.
/// Returns whether there were any.
pub(crate) fn complete(parts: &mut Vec<IRect>, all: &IRect, whole: &[IRect]) -> bool {
    let before = parts.len();
    for r in whole {
        let r = r.intersect(all);
        let has: usize = parts[..before].iter().map(|p| size(&p.intersect(&r))).sum();
        if has > 0 && has < size(&r) {
            parts.push(r);
        }
    }
    parts.len() > before
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rectangles_stay_apart() {
        let bounds = IRect::new(0, 0, 100, 100);
        let mut out = Vec::new();
        let rects = [
            IRect::new(0, 0, 20, 20),
            IRect::new(10, 10, 20, 20),
            IRect::new(80, 80, 40, 40),
            IRect::new(12, 12, 5, 5),
            IRect::new(200, 0, 5, 5),
        ];
        tidy(&rects, &bounds, &mut out);
        assert_eq!(out.iter().map(size).sum::<usize>(), 700 + 400);
        for (i, a) in out.iter().enumerate() {
            assert!(out[..i].iter().all(|b| a.intersect(b).is_empty()));
        }
        // It stays as it is.
        let before = out.clone();
        tidy(&before, &bounds, &mut out);
        assert_eq!(out, before);
    }

    #[test]
    fn some_rectangles_need_all_pixels() {
        let bounds = IRect::new(0, 0, 100, 100);
        let mut parts = vec![IRect::new(0, 0, 10, 10), IRect::new(10, 0, 10, 10)];
        let whole = [IRect::new(5, 5, 10, 5), IRect::new(50, 50, 9, 9)];
        assert!(!complete(&mut parts, &bounds, &whole));
        assert!(complete(&mut parts, &bounds, &[IRect::new(5, 5, 10, 6)]));
        assert_eq!(parts[2..], [IRect::new(5, 5, 10, 6)]);
    }

    #[test]
    fn too_many_rectangles_become_one() {
        let bounds = IRect::new(0, 0, 1000, 1000);
        let mut out = Vec::new();
        let rects: Vec<IRect> = (0..40)
            .map(|i| IRect::new(i * 20, 900 - i * 20, 9, 9))
            .collect();
        tidy(&rects, &bounds, &mut out);
        assert_eq!(out, [IRect::new(0, 120, 789, 789)]);
        // Two that nearly touch.
        let rects = [IRect::new(0, 0, 50, 10), IRect::new(55, 0, 50, 10)];
        tidy(&rects, &bounds, &mut out);
        assert_eq!(out, [IRect::new(0, 0, 105, 10)]);
        tidy(&[], &bounds, &mut out);
        assert!(out.is_empty());
    }
}
