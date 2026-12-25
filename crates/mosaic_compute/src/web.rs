//! Browsers: `web/compute.js` does everything with WebGPU or WebGL 2.

use std::num::NonZeroU32;
use std::rc::Rc;

use crate::Shader;
use crate::card::{Answer, Buffer, Card, Program, Run, Ticket, Trouble};

#[link(wasm_import_module = "mosaic_compute")]
unsafe extern "C" {
    safe fn mc_now() -> f64;
    safe fn mc_open() -> u32;
    safe fn mc_close();
    safe fn mc_is_lost() -> u32;
    safe fn mc_latency() -> f64;
    safe fn mc_step() -> usize;
    fn mc_name(at: *mut u8, room: usize) -> usize;
    fn mc_why(at: *mut u8, room: usize) -> usize;
    fn mc_program(
        text: *const u8,
        length: usize,
        lists: *const usize,
        count: usize,
        result: usize,
    ) -> u32;
    safe fn mc_buffer(words: usize, items: usize) -> u32;
    fn mc_write(buffer: u32, words: *const u32, count: usize) -> u32;
    safe fn mc_free(buffer: u32);
    fn mc_run(
        program: u32,
        numbers: *const u32,
        count: usize,
        lists: *const u32,
        length: usize,
        out: u32,
    ) -> u32;
    safe fn mc_read(buffer: u32) -> u32;
    safe fn mc_answer(ticket: u32) -> u32;
    safe fn mc_stopped() -> f64;
    safe fn mc_time() -> f64;
    safe fn mc_count() -> usize;
    fn mc_take(at: *mut u32);
    safe fn mc_forget(ticket: u32);
}

// What `mc_open` gives.
const LOOKING: u32 = 1;
const WEBGPU: u32 = 2;
const WEBGL: u32 = 3;
// What `mc_answer` gives.
const WAITING: u32 = 0;
const DONE: u32 = 1;
const REFUSED: u32 = 2;

/// Nanoseconds since the page began.
pub(crate) fn clock() -> f64 {
    mc_now() * 1e6
}

/// Gets a text of the page.
fn text(get: unsafe extern "C" fn(*mut u8, usize) -> usize) -> String {
    let mut text = vec![0; 1000];
    // SAFETY: there is room for so many bytes, and the page writes at most these.
    let length = unsafe { get(text.as_mut_ptr(), text.len()) };
    text.truncate(length);
    String::from_utf8_lossy(&text).into_owned()
}

/// The card of a page.
pub(crate) struct Web {
    name: String,
    is_webgpu: bool,
}

impl Web {
    /// The card, or nothing if the page is still looking for it.
    ///
    /// # Errors
    /// If there is none, or another one of these has it.
    pub fn new() -> Result<Option<Self>, String> {
        match mc_open() {
            LOOKING => Ok(None),
            kind @ (WEBGPU | WEBGL) => Ok(Some(Self {
                name: text(mc_name),
                is_webgpu: kind == WEBGPU,
            })),
            _ => Err(text(mc_why)),
        }
    }

    /// What the page made, or why it didn't.
    fn made(name: u32) -> Result<NonZeroU32, Trouble> {
        let is_lost = mc_is_lost() != 0;
        match NonZeroU32::new(name) {
            Some(name) if !is_lost => Ok(name),
            _ if is_lost => Err(Trouble::Lost(text(mc_why))),
            _ => Err(Trouble::Refused(text(mc_why))),
        }
    }
}

impl Card for Web {
    fn name(&self) -> &str {
        &self.name
    }

    fn latency(&self) -> f64 {
        mc_latency() * 1e6
    }

    fn step(&self) -> usize {
        mc_step()
    }

    fn program(&mut self, shader: &Shader) -> Result<Program, Trouble> {
        let text = if self.is_webgpu {
            &shader.wgsl
        } else {
            &shader.pixels
        };
        if text.is_empty() {
            return Err(Trouble::Refused(
                "a kernel has no text for this card".into(),
            ));
        }
        let lists = &shader.lists;
        // SAFETY: the page only reads the text and the numbers, before it returns.
        let name = unsafe {
            mc_program(
                text.as_ptr(),
                text.len(),
                lists.as_ptr(),
                lists.len(),
                shader.result,
            )
        };
        Self::made(name).map(Program)
    }

    fn buffer(&mut self, words: usize, items: usize) -> Result<Buffer, Trouble> {
        Self::made(mc_buffer(words, items)).map(Buffer)
    }

    fn write(&mut self, buffer: Buffer, words: &[u32]) -> Result<(), Trouble> {
        // SAFETY: the page only reads these words, before it returns.
        let is_there = unsafe { mc_write(buffer.0.get(), words.as_ptr(), words.len()) };
        Self::made(is_there).map(|_| ())
    }

    fn free(&mut self, buffer: Buffer) {
        mc_free(buffer.0.get());
    }

    fn run(&mut self, run: &Run) -> Result<Ticket, Trouble> {
        let lists: Vec<u32> = run.lists.iter().map(|list| list.0.get()).collect();
        let (numbers, out) = (run.numbers, run.out.0.get());
        // SAFETY: the page only reads the numbers and names, before it returns.
        let name = unsafe {
            mc_run(
                run.program.0.get(),
                numbers.as_ptr(),
                numbers.len(),
                lists.as_ptr(),
                lists.len(),
                out,
            )
        };
        Self::made(name).map(Ticket)
    }

    fn read(&mut self, buffer: Buffer) -> Result<Ticket, Trouble> {
        Self::made(mc_read(buffer.0.get())).map(Ticket)
    }

    fn answer(&mut self, ticket: Ticket, _: bool) -> Result<Option<Answer>, Trouble> {
        match mc_answer(ticket.0.get()) {
            WAITING => Ok(None),
            DONE => {
                let (stopped, time) = (mc_stopped(), mc_time() * 1e6);
                let mut words: Rc<[u32]> = std::iter::repeat_n(0, mc_count()).collect();
                if let Some(words) = Rc::get_mut(&mut words) {
                    // SAFETY: there is room for what the page counted.
                    unsafe { mc_take(words.as_mut_ptr()) };
                }
                Ok(Some(Answer {
                    stopped: (stopped >= 0.0).then_some(stopped as usize),
                    words: words.into(),
                    time: (time > 0.0).then_some(time),
                }))
            }
            REFUSED => Err(Trouble::Refused(text(mc_why))),
            _ => Err(Trouble::Lost(text(mc_why))),
        }
    }

    fn forget(&mut self, ticket: Ticket) {
        mc_forget(ticket.0.get());
    }
}

impl Drop for Web {
    fn drop(&mut self) {
        mc_close();
    }
}
