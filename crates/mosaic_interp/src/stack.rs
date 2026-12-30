//! Where calls keep their registers.

use std::rc::Rc;

use crate::Value;
use crate::code::{Chunk, Pc};
use crate::instance::Scope;
use crate::task::Task;

/// How many numbers a call can have. A window with all of them can't be left with the name of a register, so nothing has to look for that.
const WINDOW: usize = 1 << 16;

/// Registers of all calls that run, and where each of them is.
#[derive(Default)]
pub(crate) struct Stack {
    /// Always a whole window more than the last call begins with. What isn't used takes no memory.
    pub numbers: Vec<u64>,
    /// Those above the last frame are empty.
    pub values: Vec<Value>,
    pub frames: Vec<Frame>,
}

/// A call that runs.
pub(crate) struct Frame {
    pub chunk: Rc<Chunk>,
    pub pc: Pc,
    /// Its first registers.
    pub n: u32,
    pub v: u32,
    /// The block whose cells its code uses.
    pub scope: Option<Rc<Scope>>,
    /// It is what this task runs.
    pub task: Option<Rc<Task>>,
    /// Whoever called it isn't in the frame below.
    pub is_last: bool,
}

/// A call that waits, with its registers.
pub(crate) struct Saved {
    pub chunk: Rc<Chunk>,
    pub pc: Pc,
    pub scope: Option<Rc<Scope>>,
    pub numbers: Box<[u64]>,
    pub values: Box<[Value]>,
}

/// The numbers of a call that begin at `n`, all but the first of which may be those of calls that it makes.
#[inline]
pub(crate) fn window(numbers: &mut [u64], n: usize) -> &mut [u64; WINDOW] {
    numbers[n..]
        .first_chunk_mut()
        .expect("there is a window for each call")
}

impl Saved {
    /// The same call at the `defer` after the one that is next here, if there is one.
    pub(crate) fn after_next(&self) -> Option<Self> {
        Some(Self {
            chunk: self.chunk.clone(),
            pc: self.chunk.defer_after(self.pc)?,
            scope: self.scope.clone(),
            numbers: self.numbers.clone(),
            values: self.values.clone(),
        })
    }

    /// Takes over what the variables were where the call has stopped. A value that an instruction had just taken out stays as it was.
    pub(crate) fn with_variables(mut self, stopped: Self) -> Self {
        self.numbers = stopped.numbers;
        for (value, new) in self.values.iter_mut().zip(stopped.values) {
            if !matches!(new, Value::Void) {
                *value = new;
            }
        }
        self
    }
}

impl Stack {
    /// The first registers that nobody uses.
    pub(crate) fn top(&self) -> (u32, u32) {
        self.frames.last().map_or((0, 0), |frame| {
            let size = frame.chunk.size;
            (
                frame.n + u32::from(size.numbers),
                frame.v + u32::from(size.values),
            )
        })
    }

    /// Makes sure that there are registers for a call.
    #[inline]
    pub(crate) fn reserve(&mut self, n: u32, v: u32, chunk: &Chunk) {
        if self.numbers.len() < n as usize + WINDOW {
            self.more_numbers(n as usize + WINDOW);
        }
        let values = v as usize + chunk.size.values as usize;
        if self.values.len() < values {
            self.values
                .resize_with(values.next_power_of_two().max(1024), Value::default);
        }
    }

    /// New zeros come from the system, which gives memory for them only when they are written.
    #[cold]
    #[inline(never)]
    fn more_numbers(&mut self, count: usize) {
        let mut numbers = vec![0; (count + 1).next_power_of_two()];
        numbers[..self.numbers.len()].copy_from_slice(&self.numbers);
        self.numbers = numbers;
    }

    /// Takes the last frame out, with its registers.
    pub(crate) fn save(&mut self, pc: Pc) -> (Saved, Frame) {
        let mut frame = self.frames.pop().expect("a frame runs");
        let (n, v, size) = (frame.n as usize, frame.v as usize, frame.chunk.size);
        let saved = Saved {
            chunk: frame.chunk.clone(),
            pc,
            scope: frame.scope.take(),
            numbers: self.numbers[n..n + size.numbers as usize].into(),
            values: self.values[v..v + size.values as usize]
                .iter_mut()
                .map(Value::take)
                .collect(),
        };
        (saved, frame)
    }

    /// Puts a call that waited back, as the last frame.
    pub(crate) fn restore(&mut self, saved: Saved, task: Option<Rc<Task>>) {
        let (n, v) = self.top();
        self.reserve(n, v, &saved.chunk);
        self.numbers[n as usize..][..saved.numbers.len()].copy_from_slice(&saved.numbers);
        for (register, value) in self.values[v as usize..].iter_mut().zip(saved.values) {
            *register = value;
        }
        self.frames.push(Frame {
            chunk: saved.chunk,
            pc: saved.pc,
            n,
            v,
            scope: saved.scope,
            task,
            is_last: true,
        });
    }

    /// Forgets the frames above `depth`.
    pub(crate) fn unwind(&mut self, depth: usize) {
        while self.frames.len() > depth {
            if let Some(frame) = self.frames.pop() {
                let v = frame.v as usize;
                let end = (v + frame.chunk.size.values as usize).min(self.values.len());
                self.values[v..end].fill_with(Value::default);
            }
        }
    }
}
