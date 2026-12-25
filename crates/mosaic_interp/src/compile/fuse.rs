//! Joins an instruction with the one before it, so that the loop has less to do and nothing in between is copied.
//!
//! What is joined was made for a moment only, and nothing can jump between the two. The joined instruction stands where the first one was and
//! has its place in the source, because only that one can stop the program. Paths know the place of each of their steps.

use super::Compiler;
use crate::code::{Class, N, Op, Path, Register, Step, Text, V};

impl Compiler<'_> {
    /// The instruction before this place, unless something jumps here.
    fn last(&self) -> Option<Op> {
        let is_reached = self.chunk.ops.len() as u32 == self.fence;
        self.chunk.ops.last().copied().filter(|_| !is_reached)
    }

    /// Puts another instruction where the last one is.
    fn replace(&mut self, op: Op) {
        if let Some(last) = self.chunk.ops.last_mut() {
            *last = op;
        }
    }

    /// Reads part `i` of the struct or tuple in `s`. With `is_own`, nothing else needs `s`.
    pub(super) fn read_field(&mut self, d: Register, s: V, i: u32, is_own: bool) {
        if d == Register::None {
            return;
        }
        let last = self.last().filter(|_| is_own);
        match (last, u16::try_from(i)) {
            (
                Some(Op::Item {
                    d: from,
                    list,
                    i: at,
                }),
                Ok(field),
            ) if from == s => {
                let joined = match d {
                    Register::N(d) => Op::ItemFieldN {
                        d,
                        list,
                        i: at,
                        field,
                    },
                    _ => {
                        let d = self.value(d);
                        Op::ItemField {
                            d,
                            list,
                            i: at,
                            field,
                        }
                    }
                };
                self.replace(joined);
            }
            (Some(last), _) if self.follow(last, d, s, Step::Field(i)) => {}
            _ => match d {
                Register::N(d) => self.emit(Op::FieldN { d, s, i }),
                _ => {
                    let d = self.value(d);
                    self.emit(Op::Field { d, s, i });
                }
            },
        }
    }

    /// Reads an item of the list in `list`. With `is_own`, nothing else needs `list`.
    pub(super) fn read_item(&mut self, d: Register, list: V, i: N, is_own: bool) {
        if let Some(last) = self.last().filter(|_| is_own)
            && self.follow(last, d, list, Step::Index(i))
        {
            return;
        }
        match d {
            Register::N(d) => self.emit(Op::ItemN { d, list, i }),
            _ => {
                let d = self.value(d);
                self.emit(Op::Item { d, list, i });
            }
        }
    }

    /// Goes one step further than the last instruction, which put what it read into `s`.
    fn follow(&mut self, last: Op, d: Register, s: V, step: Step) -> bool {
        let at = self.chunk.spans.last().copied().unwrap_or_default();
        let (from, path) = match last {
            Op::Field { d, s: from, i } if d == s => {
                (from, self.new_path(&[Step::Field(i)], &[at]))
            }
            Op::Item { d, list, i } if d == s => (list, self.new_path(&[Step::Index(i)], &[at])),
            Op::ItemField { d, list, i, field } if d == s => {
                let steps = [Step::Index(i), Step::Field(field.into())];
                (list, self.new_path(&steps, &[at, at]))
            }
            Op::GetPath { d, s: from, path } if d == s => (from, path),
            _ => return false,
        };
        let span = self.span;
        let Path { steps, spans } = &mut self.chunk.paths[path as usize];
        // Paths of places don't say where their steps are.
        spans.resize(steps.len(), at);
        steps.push(step);
        spans.push(span);
        let joined = match d {
            Register::N(d) => Op::GetPathN { d, s: from, path },
            _ => {
                let d = self.value(d);
                Op::GetPath { d, s: from, path }
            }
        };
        self.replace(joined);
        true
    }

    fn new_path(&mut self, steps: &[Step], spans: &[mosaic_base::Span]) -> u32 {
        self.chunk.paths.push(Path {
            steps: steps.to_vec(),
            spans: spans.to_vec(),
        });
        self.chunk.paths.len() as u32 - 1
    }

    /// A text that was just made of an integer, only to be joined with others, stays an integer: whoever joins them writes its digits.
    pub(super) fn leave_number(&mut self, text: V) {
        if let Some(Op::ToText {
            d,
            s,
            how: Text::Int,
        }) = self.last()
            && d == text
        {
            let class = Class::Int;
            self.replace(Op::Box { d, s, class });
        }
    }

    /// Adds or subtracts floats, one of which may be a product that was made for this. Both results are rounded, as they are without this.
    pub(super) fn sum(&mut self, is_minus: bool, d: N, a: N, b: N) {
        if let Some(Op::MulF {
            d: product,
            a: x,
            b: y,
        }) = self.last()
            && product >= self.above_locals.numbers
            && (product == a) != (product == b)
            && !self.is_lifted(product)
        {
            let is_second = product == b;
            let (a, b, c) = (if is_second { a } else { b }, x, y);
            self.replace(match (is_minus, is_second) {
                (false, _) => Op::AddMulF { d, a, b, c },
                (true, true) => Op::SubMulF { d, a, b, c },
                (true, false) => Op::MulSubF { d, a, b, c },
            });
            return;
        }
        self.emit(if is_minus {
            Op::SubF { d, a, b }
        } else {
            Op::AddF { d, a, b }
        });
    }
}
