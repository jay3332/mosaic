//! Reading SVG path data, the format of icons.

use crate::geom::Point;
use crate::path::Path;

impl Path {
    /// Reads SVG path data such as `M4 12h16`. Returns nothing if it is malformed.
    pub fn from_svg(data: &str) -> Option<Self> {
        let mut reader = Reader {
            rest: data.as_bytes(),
        };
        let mut path = Self::new();
        // The last control point, mirrored by the smooth commands if the same kind of curve came before.
        let mut control = Point::ZERO;
        let mut last = b' ';
        reader.space();
        while let Some(command) = reader.command() {
            if last == b' ' && !command.eq_ignore_ascii_case(&b'M') {
                return None;
            }
            let mut command = command;
            loop {
                let from = path.current();
                let base = if command.is_ascii_lowercase() {
                    from
                } else {
                    Point::ZERO
                };
                let kind = command.to_ascii_uppercase();
                match kind {
                    b'M' => path.move_to(base + reader.point()?),
                    b'L' => path.line_to(base + reader.point()?),
                    b'H' => path.line_to(Point::new(base.x + reader.number()?, from.y)),
                    b'V' => path.line_to(Point::new(from.x, base.y + reader.number()?)),
                    b'C' | b'S' => {
                        let first = match kind {
                            b'C' => base + reader.point()?,
                            _ if matches!(last, b'C' | b'S') => from * 2.0 - control,
                            _ => from,
                        };
                        control = base + reader.point()?;
                        path.cubic_to(first, control, base + reader.point()?);
                    }
                    b'Q' | b'T' => {
                        control = match kind {
                            b'Q' => base + reader.point()?,
                            _ if matches!(last, b'Q' | b'T') => from * 2.0 - control,
                            _ => from,
                        };
                        path.quad_to(control, base + reader.point()?);
                    }
                    b'A' => {
                        let radius = reader.point()?;
                        let turn = reader.number()?;
                        let (large, clockwise) = (reader.flag()?, reader.flag()?);
                        path.arc_to(radius, turn, large, clockwise, base + reader.point()?);
                    }
                    b'Z' => path.close(),
                    _ => return None,
                }
                last = kind;
                if kind == b'Z' || !reader.has_number() {
                    break;
                }
                // More points after a move are lines.
                command = match command {
                    b'M' => b'L',
                    b'm' => b'l',
                    other => other,
                };
            }
        }
        reader.rest.is_empty().then_some(path)
    }
}

struct Reader<'a> {
    rest: &'a [u8],
}

impl Reader<'_> {
    fn space(&mut self) {
        while let [b' ' | b'\t' | b'\n' | b'\r' | b'\x0c' | b',', rest @ ..] = self.rest {
            self.rest = rest;
        }
    }

    fn command(&mut self) -> Option<u8> {
        let (&c, rest) = self.rest.split_first()?;
        if !c.is_ascii_alphabetic() {
            return None;
        }
        self.rest = rest;
        self.space();
        Some(c)
    }

    fn has_number(&self) -> bool {
        matches!(self.rest.first(), Some(b'0'..=b'9' | b'.' | b'-' | b'+'))
    }

    /// Flags are single digits and need no space after them.
    fn flag(&mut self) -> Option<bool> {
        let (c, rest) = self.rest.split_first()?;
        let on = match c {
            b'0' => false,
            b'1' => true,
            _ => return None,
        };
        self.rest = rest;
        self.space();
        Some(on)
    }

    fn point(&mut self) -> Option<Point> {
        Some(Point::new(self.number()?, self.number()?))
    }

    fn number(&mut self) -> Option<f32> {
        let mut at = 0;
        let digits = |at: &mut usize| {
            let start = *at;
            while self.rest.get(*at).is_some_and(u8::is_ascii_digit) {
                *at += 1;
            }
            *at > start
        };
        if matches!(self.rest.first(), Some(b'-' | b'+')) {
            at += 1;
        }
        let mut any = digits(&mut at);
        if self.rest.get(at) == Some(&b'.') {
            at += 1;
            any |= digits(&mut at);
        }
        if !any {
            return None;
        }
        if matches!(self.rest.get(at), Some(b'e' | b'E')) {
            let mut end = at + 1;
            if matches!(self.rest.get(end), Some(b'-' | b'+')) {
                end += 1;
            }
            if digits(&mut end) {
                at = end;
            }
        }
        let (number, rest) = self.rest.split_at(at);
        self.rest = rest;
        self.space();
        // Only ASCII so far.
        std::str::from_utf8(number).ok()?.parse().ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands() {
        let mut expected = Path::new();
        expected.move_to(Point::new(1.0, 2.0));
        expected.line_to(Point::new(4.0, 2.0));
        expected.line_to(Point::new(4.0, 6.5));
        expected.line_to(Point::new(3.5, 6.0));
        expected.cubic_to(
            Point::new(1.0, 1.0),
            Point::new(2.0, 2.0),
            Point::new(3.0, 3.0),
        );
        expected.cubic_to(
            Point::new(4.0, 4.0),
            Point::new(5.0, 5.0),
            Point::new(6.0, 6.0),
        );
        expected.quad_to(Point::new(7.0, 7.0), Point::new(8.0, 6.0));
        expected.quad_to(Point::new(9.0, 5.0), Point::new(10.0, 6.0));
        expected.close();
        for data in [
            "M1 2H4V6.5L3.5 6C1 1 2 2 3 3S5 5 6 6Q7 7 8 6T10 6Z",
            "m1,2h3v4.5l-.5-.5C1 1 2 2 3 3s2 2 3 3q1 1 2 0t2 0z",
            " M 1 2 4 2 4 6.5 3.5 6 c-2.5-5-1.5-4-.5-3 S 5 5 6 6 Q 7 7 8 6 T 1e1 6 z ",
        ] {
            assert_eq!(Path::from_svg(data).as_ref(), Some(&expected), "{data}");
        }
    }

    #[test]
    fn compact_arcs() {
        let a = Path::from_svg("M12 2a10 10 0 1 0 10 10").unwrap();
        let b = Path::from_svg("M12 2a10 10 0 1010 10").unwrap();
        assert_eq!(a, b);
        assert_eq!(a.current(), Point::new(22.0, 12.0));
    }

    #[test]
    fn mistakes() {
        for data in [
            "L1 1",
            "M1",
            "M1 2X3",
            "M1 2L3",
            "12",
            "M1 2 A1 1 0 2 0 1 1",
            "M--1 2",
        ] {
            assert_eq!(Path::from_svg(data), None, "{data}");
        }
        assert_eq!(Path::from_svg(""), Some(Path::new()));
    }
}
