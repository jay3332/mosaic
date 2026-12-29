//! How much memory a program needs on a chip, as far as that can be known without one.

use std::fs;

use mosaic_base::json::Json;
use mosaic_base::obj;
use mosaic_c::driver::device::PAINTED_AT_ONCE;

use super::{DISPLAY, Failure, Played, size};
use crate::style::{Style, table};

/// What the stack and the data that is always there take together: at least so much in the programs that were measured on a chip, by
/// `mosaic_c/device/run.py --measure`. The small one of them, `counter.mos`, has 2.9 kB of data and 1.7 kB of stack. `settings.mos` has 5.0 and 4.0.
const NOT_MEASURED: u64 = 4_600;

/// The memory that a program needs until it waits for the first touch.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Memory {
    /// The pixels that are painted at a time. This is known.
    pub lines: u64,
    /// The most that it had of the heap at once. It was measured on this computer, whose pointers can be larger than those of a chip.
    pub heap: u64,
}

impl Memory {
    /// What a chip has to have at least, about. What people open later takes more.
    pub fn least(self) -> u64 {
        self.lines + self.heap + NOT_MEASURED
    }

    pub(in crate::build) fn text(self, style: Style) -> String {
        let (width, lines) = PAINTED_AT_ONCE;
        let title = format!("Memory: about {} at least", size(self.least()));
        let wider = usize::BITS > 32;
        let measured = format!(
            "{}, measured on this computer when the program has begun{}",
            size(self.heap),
            match wider {
                true => ". A chip with 32 bits needs less",
                false => "",
            }
        );
        let rows = [
            (
                "Lines",
                format!(
                    "{}, because {lines} lines of {width} pixels are painted at a time",
                    size(self.lines)
                ),
            ),
            ("Heap", measured),
            (
                "The rest",
                format!(
                    "{}, not measured: the stack and fixed data of a small program",
                    size(NOT_MEASURED)
                ),
            ),
        ];
        let rows = rows.map(|(name, text)| (name.to_owned(), text));
        let more = "What opens later needs more, and so does the project of the board.";
        format!(
            "  {}\n{}  {}\n",
            style.bold(&title),
            table(&rows, style, 4),
            style.wrap(more, 2, 2)
        )
    }

    pub(in crate::build) fn json(self) -> Json {
        obj! {
            "least" => self.least() as f64,
            "lines" => self.lines as f64,
            "heap_measured_here" => self.heap as f64,
            "not_measured" => NOT_MEASURED as f64,
        }
    }
}

impl Played {
    /// Starts it on a display of the usual size, and counts until it waits for somebody.
    ///
    /// # Errors
    /// When it stops, or never rests.
    pub fn memory(&self) -> Result<Memory, Failure> {
        let (width, height) = DISPLAY;
        let steps = ["memory:heap.txt".to_owned()];
        let heap = self.run_with(width, height, &steps, |folder| {
            fs::read_to_string(folder.join("heap.txt"))
        })?;
        let heap = heap.trim().parse();
        let (wide, lines) = PAINTED_AT_ONCE;
        Ok(Memory {
            lines: u64::from(wide * lines) * 2,
            heap: heap
                .map_err(|_| Failure::tool("the heap of the played device wasn't counted"))?,
        })
    }
}
