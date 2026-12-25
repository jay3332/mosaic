//! Cutting masks up, so that only pixels along edges take memory.

use mosaic_paint::IRect;

use crate::atlas::Piece;

/// Width and height of a tile.
const TILE: usize = 8;
/// Smaller masks stay in one piece.
const SMALL: usize = 64 * 64;
/// Fewer tiles that are completely covered aren't worth a piece of their own.
const SHORT: usize = 4;
/// Pixels per row of the tiles in the atlas.
const WIDTH: usize = 512;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Empty,
    Solid,
    Mixed,
}

/// Some tiles next to each other.
#[derive(Clone, Copy)]
struct Run {
    kind: Kind,
    from: usize,
    to: usize,
}

/// A mask in pieces.
#[derive(Default)]
pub(crate) struct Cut {
    pub pieces: Vec<Piece>,
    /// The pixels of the pieces that have any, together in one rectangle.
    pub pixels: Vec<u8>,
    pub width: usize,
    pub height: usize,
}

fn kind(mask: &[u8], width: usize, x: usize, rows: std::ops::Range<usize>) -> Kind {
    let (from, to) = (x * TILE, ((x + 1) * TILE).min(width));
    let first = mask[rows.start * width + from];
    if first != 0 && first != 255 {
        return Kind::Mixed;
    }
    let same = |y| mask[y * width + from..y * width + to] == [first; TILE][..to - from];
    match (rows.into_iter().all(same), first) {
        (false, _) => Kind::Mixed,
        (true, 0) => Kind::Empty,
        _ => Kind::Solid,
    }
}

/// Cuts a mask of `width` and `height` pixels. Nothing if that isn't worth it, or if the pieces would be higher together than `limit`: rows of
/// tiles are narrow, so that happens to large masks with many edges, although they fit themselves.
pub(crate) fn cut(mask: &[u8], width: usize, height: usize, limit: usize) -> Option<Cut> {
    if width * height <= SMALL {
        return None;
    }
    let mut out = Cut::default();
    let mut runs: Vec<Run> = Vec::new();
    // Tiles in the atlas so far, and whether solid pieces end above the current row.
    let (mut column, mut line) = (0, 0);
    let mut open: Vec<usize> = Vec::new();
    for top in (0..height).step_by(TILE) {
        let bottom = (top + TILE).min(height);
        runs.clear();
        for x in 0..width.div_ceil(TILE) {
            let kind = kind(mask, width, x, top..bottom);
            match runs.last_mut() {
                Some(last) if last.kind == kind => last.to = x + 1,
                _ => runs.push(Run {
                    kind,
                    from: x,
                    to: x + 1,
                }),
            }
        }
        // Short runs become part of what is around them.
        let mut i = 0;
        while i < runs.len() {
            let mixed = |r: Option<&Run>| r.is_some_and(|r| r.kind == Kind::Mixed);
            let (before, after) = (
                i.checked_sub(1).is_some_and(|j| mixed(runs.get(j))),
                mixed(runs.get(i + 1)),
            );
            let run = runs[i];
            if run.kind == Kind::Solid && run.to - run.from < SHORT && (before || after) {
                runs[i].kind = Kind::Mixed;
            }
            if before && runs[i].kind == Kind::Mixed {
                runs[i - 1].to = run.to;
                runs.remove(i);
            } else {
                i += 1;
            }
        }
        let area = |run: &Run, bottom: usize| IRect {
            left: (run.from * TILE) as i32,
            top: top as i32,
            right: (run.to * TILE).min(width) as i32,
            bottom: bottom as i32,
        };
        let above = std::mem::take(&mut open);
        for run in &runs {
            match run.kind {
                Kind::Empty => {}
                Kind::Solid => {
                    let area = area(run, bottom);
                    let same = above.iter().copied().find(|&i| {
                        let a = out.pieces[i].area;
                        (a.left, a.right) == (area.left, area.right)
                    });
                    let i = same.unwrap_or(out.pieces.len());
                    match same {
                        Some(i) => out.pieces[i].area.bottom = area.bottom,
                        None => out.pieces.push(Piece { area, at: None }),
                    }
                    open.push(i);
                }
                Kind::Mixed => {
                    let mut from = run.from;
                    while from < run.to {
                        let n = (run.to - from).min(WIDTH / TILE - column);
                        let part = Run {
                            from,
                            to: from + n,
                            ..*run
                        };
                        out.pieces.push(Piece {
                            area: area(&part, bottom),
                            at: Some(((column * TILE) as i32, (line * TILE) as i32)),
                        });
                        from += n;
                        column += n;
                        if column == WIDTH / TILE {
                            (column, line) = (0, line + 1);
                        }
                    }
                }
            }
        }
    }
    let lines = line + usize::from(column > 0);
    out.width = if line > 0 { WIDTH } else { column * TILE };
    out.height = lines * TILE;
    if out.height > limit || out.width * out.height * 3 > width * height * 2 {
        return None;
    }
    out.pixels.resize(out.width * out.height, 0);
    for piece in &out.pieces {
        let (Some((x, y)), a) = (piece.at, piece.area) else {
            continue;
        };
        for row in 0..a.height() {
            let from = (a.top as usize + row) * width + a.left as usize;
            let to = (y as usize + row) * out.width + x as usize;
            out.pixels[to..][..a.width()].copy_from_slice(&mask[from..][..a.width()]);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mosaic_paint::{Affine, Coverage, FillRule, Path, Point};

    /// Puts the pieces together again.
    fn whole(cut: &Cut, width: usize, height: usize) -> Vec<u8> {
        let mut out = vec![0; width * height];
        for piece in &cut.pieces {
            for y in piece.area.top..piece.area.bottom {
                for x in piece.area.left..piece.area.right {
                    let at = y as usize * width + x as usize;
                    assert_eq!(out[at], 0, "pieces overlap");
                    out[at] = piece.at.map_or(255, |(u, v)| {
                        let (u, v) = (u + x - piece.area.left, v + y - piece.area.top);
                        cut.pixels[v as usize * cut.width + u as usize]
                    });
                }
            }
        }
        out
    }

    #[test]
    fn pieces_make_the_whole() {
        for (width, height, radius) in [
            (300, 200, 90.0),
            (701, 333, 160.0),
            (90, 1001, 44.0),
            (130, 131, 65.0),
        ] {
            let mut path = Path::new();
            let center = Point::new(width as f32 * 0.5, height as f32 * 0.5);
            path.circle(center, radius);
            path.circle(center, radius * 0.4);
            let mut mask = vec![0; width * height];
            let area = IRect::new(0, 0, width as i32, height as i32);
            let rule = FillRule::EvenOdd;
            Coverage::new().fill(&path, rule, &Affine::IDENTITY, area, &mut |span| {
                for y in span.area.top..span.area.bottom {
                    let row = &mut mask[y as usize * width..][..width];
                    let row = &mut row[span.area.left as usize..span.area.right as usize];
                    if span.bytes.is_empty() {
                        row.fill(span.cover);
                    } else {
                        row.copy_from_slice(span.bytes);
                    }
                }
            });
            let cut = cut(&mask, width, height, 1024).unwrap();
            assert!(cut.pixels.len() * 3 <= mask.len() * 2);
            assert!(whole(&cut, width, height) == mask);
        }
    }

    #[test]
    fn noise_stays_in_one_piece() {
        let noise: Vec<u8> = (0..200 * 100_u32)
            .map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8)
            .collect();
        assert!(cut(&noise, 200, 100, 1024).is_none());
        assert!(cut(&[255; 100], 10, 10, 1024).is_none());
        let solid = cut(&[255; 100 * 100], 100, 100, 1024).unwrap();
        assert_eq!(solid.pieces.len(), 1);
        assert!(solid.pixels.is_empty());
    }

    /// Rows of tiles are half as wide as this mask, so the pieces of a fine grid are higher together than the mask is.
    #[test]
    fn many_edges_stay_in_one_piece() {
        let size = 1024;
        let line = |at: usize| (at + 1) % 40 < 2;
        let grid: Vec<u8> = (0..size * size)
            .map(|i| 255 * u8::from(line(i % size) || line(i / size)))
            .collect();
        let large = cut(&grid, size, size, 2 * size).unwrap();
        assert!(large.height > size && whole(&large, size, size) == grid);
        assert!(cut(&grid, size, size, size).is_none());
    }
}
