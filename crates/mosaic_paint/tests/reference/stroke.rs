//! Lines with a thickness, as many overlapping pieces: a rectangle for every segment, and something for every corner and end.

use mosaic_paint::{Cap, Join, Stroke};

use super::{Outline, P};

fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1]]
}

fn along(a: P, d: P, by: f64) -> P {
    [a[0] + d[0] * by, a[1] + d[1] * by]
}

fn length(a: P) -> f64 {
    a[0].hypot(a[1])
}

/// Part of a disc around `center`, from one direction to another.
fn pie(center: P, half: f64, from: f64, to: f64) -> Outline {
    let n = ((to - from).abs() * half.max(1.0).sqrt() * 12.0)
        .ceil()
        .max(4.0);
    let mut out = vec![center];
    out.extend((0..=n as usize).map(|i| {
        let angle = from + (to - from) * i as f64 / n;
        along(center, [angle.cos(), angle.sin()], half)
    }));
    out
}

/// The pieces of a line through some points. Those that tell so are corners; others are within a curve, where every
/// join is round.
fn pieces(points: &[(P, bool)], closed: bool, stroke: &Stroke, ends: P, out: &mut Vec<Outline>) {
    let half = f64::from(stroke.width) * 0.5;
    let mut points = points.to_vec();
    // A corner stays one if the line stands still there.
    points.dedup_by(|b, a| {
        let same = length(sub(a.0, b.0)) < 1e-9;
        a.1 |= same && b.1;
        same
    });
    while closed && points.len() > 1 && length(sub(points[0].0, points[points.len() - 1].0)) < 1e-9
    {
        points.pop();
    }
    let n = points.len();
    let mut cap = |at: P, d: P| {
        let side = [-d[1] * half, d[0] * half];
        match stroke.cap {
            Cap::Butt => {}
            Cap::Square => {
                let end = along(at, d, half);
                out.push(vec![
                    along(at, side, 1.0),
                    along(end, side, 1.0),
                    along(end, side, -1.0),
                    along(at, side, -1.0),
                ]);
            }
            Cap::Round => {
                let angle = d[1].atan2(d[0]);
                let quarter = std::f64::consts::FRAC_PI_2;
                out.push(pie(at, half, angle - quarter, angle + quarter));
            }
        }
    };
    if n < 2 {
        if n == 1 {
            cap(points[0].0, ends);
            cap(points[0].0, [-ends[0], -ends[1]]);
        }
        return;
    }
    let direction = |i: usize| {
        let d = sub(points[(i + 1) % n].0, points[i % n].0);
        let l = length(d);
        [d[0] / l, d[1] / l]
    };
    if !closed {
        let d = direction(0);
        cap(points[0].0, [-d[0], -d[1]]);
        cap(points[n - 1].0, direction(n - 2));
    }
    for i in 0..if closed { n } else { n - 1 } {
        let (a, b, d) = (points[i].0, points[(i + 1) % n].0, direction(i));
        let side = [-d[1] * half, d[0] * half];
        out.push(vec![
            along(a, side, 1.0),
            along(b, side, 1.0),
            along(b, side, -1.0),
            along(a, side, -1.0),
        ]);
    }
    for i in if closed { 0..n } else { 1..n - 1 } {
        let (at, is_corner) = points[i];
        let (a, b) = (direction((i + n - 1) % n), direction(i));
        let (cos, sin) = (a[0] * b[0] + a[1] * b[1], a[0] * b[1] - a[1] * b[0]);
        if sin == 0.0 && cos > 0.0 {
            continue;
        }
        // The outer side is the one the line turns away from.
        let out_by = if sin >= 0.0 { -half } else { half };
        let (p, q) = (
            along(at, [-a[1], a[0]], out_by),
            along(at, [-b[1], b[0]], out_by),
        );
        let join = if is_corner { stroke.join } else { Join::Round };
        if !is_corner {
            // A curve covers everything its perpendicular lines sweep over, also on the inner side.
            let (p, q) = (along(at, sub(p, at), -1.0), along(at, sub(q, at), -1.0));
            out.push(vec![at, p, q]);
        }
        let limit = f64::from(stroke.miter_limit);
        // How far the point of a miter is from the corner, in halves of the width.
        let far = (2.0 / (1.0 + cos)).sqrt();
        match join {
            Join::Round => {
                let from = sub(p, at);
                let from = from[1].atan2(from[0]);
                out.push(pie(at, half, from, from + sin.atan2(cos)));
            }
            Join::Miter if far <= limit => {
                let middle = [
                    at[0] + (p[0] + q[0] - 2.0 * at[0]) / (1.0 + cos),
                    at[1] + (p[1] + q[1] - 2.0 * at[1]) / (1.0 + cos),
                ];
                out.push(vec![at, p, middle, q]);
            }
            _ => out.push(vec![at, p, q]),
        }
    }
}

/// Points and whether curves go on there, the direction of a dash without length, and whether it is closed.
type Dash = (Vec<(P, bool)>, P, bool);

/// Cuts a line into dashes. The first and last one of a closed line are one if they meet.
fn dashes(points: &[(P, bool)], closed: bool, stroke: &Stroke) -> Vec<Dash> {
    let mut pattern: Vec<f64> = stroke.dash.iter().map(|&d| d.into()).collect();
    if pattern.len() % 2 == 1 {
        pattern.extend(pattern.clone());
    }
    let period: f64 = pattern.iter().sum();
    let mut points = points.to_vec();
    if closed {
        points.push(points[0]);
    }
    // Where the pattern changes, in lengths along the line.
    let offset = f64::from(stroke.dash_offset).rem_euclid(period);
    let total: f64 = points.windows(2).map(|w| length(sub(w[1].0, w[0].0))).sum();
    let mut spans = Vec::new();
    let mut at = -offset;
    while at < total {
        for pair in pattern.chunks(2) {
            let (from, to) = (at, at + pair[0]);
            if to >= 0.0 && from < total && (to > 0.0 || from == 0.0) {
                spans.push((from.max(0.0), to.min(total)));
            }
            at += pair[0] + pair[1];
        }
    }
    let part = |from: f64, to: f64| {
        let (mut out, mut done, mut last) = (Vec::new(), 0.0, [1.0, 0.0]);
        for w in points.windows(2) {
            let step = sub(w[1].0, w[0].0);
            let l = length(step);
            if l > 0.0 {
                let d = [step[0] / l, step[1] / l];
                let (a, b) = ((from - done).max(0.0), (to - done).min(l));
                if a <= b {
                    if out.is_empty() {
                        out.push((along(w[0].0, d, a), true));
                    }
                    last = d;
                    out.push(if b == l {
                        w[1]
                    } else {
                        (along(w[0].0, d, b), true)
                    });
                }
            }
            done += l;
        }
        (out, last)
    };
    let joins = closed && spans.len() > 1 && spans[0].0 == 0.0 && spans[spans.len() - 1].1 == total;
    if closed && spans == [(0.0, total)] {
        points.pop();
        return vec![(points, [1.0, 0.0], true)];
    }
    let mut out: Vec<_> = spans.iter().map(|s| part(s.0, s.1)).collect();
    if joins {
        let first = out.remove(0).0;
        if let Some(last) = out.last_mut() {
            last.0.extend(first);
        }
    }
    out.into_iter().map(|(p, d)| (p, d, false)).collect()
}

/// The pieces of a line. They overlap, and may go around in both directions.
pub fn stroke(points: &[(P, bool)], closed: bool, stroke: &Stroke) -> Vec<Outline> {
    let mut out = Vec::new();
    if stroke.dash.is_empty() {
        pieces(points, closed, stroke, [1.0, 0.0], &mut out);
    } else {
        for (points, direction, closed) in dashes(points, closed, stroke) {
            pieces(&points, closed, stroke, direction, &mut out);
        }
    }
    out
}

/// Turns all pieces the same way around, so that where they overlap nothing cancels.
pub fn same_way(pieces: Vec<Outline>) -> Vec<Outline> {
    let turn = |mut o: Outline| {
        let area: f64 = (0..o.len())
            .map(|i| {
                let (a, b) = (o[i], o[(i + 1) % o.len()]);
                (a[0] - o[0][0]) * (b[1] - o[0][1]) - (a[1] - o[0][1]) * (b[0] - o[0][0])
            })
            .sum();
        if area < 0.0 {
            o.reverse();
        }
        o
    };
    pieces.into_iter().map(turn).collect()
}
