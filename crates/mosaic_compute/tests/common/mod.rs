//! What the tests of `mosaic_compute` have in common. This part also runs in browsers, and so only knows the runtime.
#![allow(dead_code)]

#[cfg(unix)]
pub mod angle;
pub mod lists;
#[cfg(not(target_arch = "wasm32"))]
pub mod orders;
#[cfg(not(target_arch = "wasm32"))]
#[path = "../../../mosaic_shader/tests/common/mod.rs"]
pub mod shader;

use std::rc::Rc;
use std::task::{Context, Poll, Waker};

use mosaic_compute::{Arg, Compute, Data, Error, Job, Kernel, Place, Shader};

#[cfg(target_arch = "wasm32")]
#[link(wasm_import_module = "test")]
unsafe extern "C" {
    #[link_name = "say"]
    fn page_says(at: *const u8, length: usize);
    #[link_name = "now"]
    safe fn page_now() -> f64;
}

/// Shows a line.
pub fn say(line: &str) {
    #[cfg(target_arch = "wasm32")]
    // SAFETY: the page only reads the text.
    unsafe {
        page_says(line.as_ptr(), line.len());
    }
    #[cfg(not(target_arch = "wasm32"))]
    println!("{line}");
}

/// Milliseconds since some moment.
pub fn now() -> f64 {
    #[cfg(target_arch = "wasm32")]
    return page_now();
    #[cfg(not(target_arch = "wasm32"))]
    {
        static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
        let start = START.get_or_init(std::time::Instant::now);
        start.elapsed().as_secs_f64() * 1000.0
    }
}

/// Returns to the browser once.
pub async fn pause() {
    let mut is_first = true;
    std::future::poll_fn(|_| {
        if std::mem::take(&mut is_first) {
            Poll::Pending
        } else {
            Poll::Ready(())
        }
    })
    .await;
}

/// Runs a test where nothing has to return for others.
pub fn block_on(test: impl Future<Output = ()>) {
    let mut test = std::pin::pin!(test);
    let mut context = Context::from_waker(Waker::noop());
    while test.as_mut().poll(&mut context).is_pending() {}
}

/// Waits until a card is there, or it is clear that there is none.
pub async fn look(compute: &mut Compute) {
    while compute.is_looking() {
        pause().await;
    }
}

/// Waits for a job in a way that browsers can do too.
pub async fn finish(
    compute: &mut Compute,
    #[cfg_attr(not(target_arch = "wasm32"), allow(unused_mut))] mut job: Job,
) -> Result<Data, Error> {
    #[cfg(not(target_arch = "wasm32"))]
    return compute.wait(job);
    #[cfg(target_arch = "wasm32")]
    loop {
        if let Some(data) = compute.poll(&mut job)? {
            return Ok(data);
        }
        pause().await;
    }
}

/// Reads a list in a way that browsers can do too.
pub async fn words(compute: &mut Compute, data: &Data) -> Result<Rc<[u32]>, Error> {
    #[cfg(not(target_arch = "wasm32"))]
    return compute.read(data);
    #[cfg(target_arch = "wasm32")]
    loop {
        if let Some(words) = compute.poll_read(data)? {
            return Ok(words);
        }
        pause().await;
    }
}

/// A kernel to run once on a card.
pub struct Order {
    pub shader: Shader,
    /// The words of the arguments, and how many an item has if there is one for each.
    pub args: Vec<(Option<usize>, Vec<u32>)>,
    /// The first item that stops.
    pub stops: Option<usize>,
}

/// What the processor gives as the reason in an order that stops.
pub const STOP: u32 = 1000;

/// What became of it.
#[derive(Debug, PartialEq)]
pub enum Outcome {
    Words(Vec<u32>),
    /// The item, the reason, and whether only the card knows it.
    Stopped(usize, u32, bool),
    /// Something else went wrong.
    Trouble(String),
}

/// Runs an order on the card, and brings its result here.
pub async fn run(compute: &mut Compute, order: &Order) -> Outcome {
    compute.only(Some(Place::Card));
    let stops = order.stops;
    let kernel = Kernel::nearly(order.shader.clone(), move |items, _, _| match stops {
        // It is only asked about an item that stopped on the card.
        Some(at) if items.contains(&at) => Err((at, STOP)),
        _ => Ok(()),
    });
    let args = order.args.iter().map(|(each, words)| match each {
        Some(width) => Arg::Each(compute.list(*width, &words[..])),
        None => Arg::Same(words[..].into()),
    });
    let args = args.collect();
    let job = compute.over(&kernel, args).expect("equal counts");
    let mut was_there = true;
    let result = match finish(compute, job).await {
        Ok(data) => {
            was_there = data.is_on_card();
            words(compute, &data).await
        }
        Err(error) => Err(error),
    };
    let reports = compute.reports();
    if !reports.is_empty() || !was_there {
        return Outcome::Trouble(reports.join(", "));
    }
    match result {
        Ok(words) => Outcome::Words(words.to_vec()),
        Err(Error::Stopped { at, code, place }) => Outcome::Stopped(at, code, place == Place::Card),
        Err(error) => Outcome::Trouble(error.to_string()),
    }
}

/// Numbers and texts on their way to a page or from there.
#[derive(Default)]
pub struct Mail(pub Vec<u8>);

impl Mail {
    pub fn number(&mut self, number: usize) {
        let number = u32::try_from(number).expect("a small number");
        self.0.extend(number.to_le_bytes());
    }

    pub fn words(&mut self, words: &[u32]) {
        self.number(words.len());
        self.0
            .extend(words.iter().flat_map(|word| word.to_le_bytes()));
    }

    pub fn text(&mut self, text: &str) {
        self.number(text.len());
        self.0.extend(text.as_bytes());
    }

    pub fn shader(&mut self, shader: &Shader) {
        self.text(&shader.wgsl);
        self.text(&shader.pixels);
        self.number(shader.result);
        self.number(shader.lists.len());
        shader.lists.iter().for_each(|words| self.number(*words));
        self.number(shader.exact.into());
    }

    pub fn order(&mut self, order: &Order) {
        self.shader(&order.shader);
        self.number(order.args.len());
        for (each, words) in &order.args {
            self.number(each.unwrap_or(0));
            self.words(words);
        }
        self.number(order.stops.map_or(0, |at| at + 1));
    }

    pub fn outcome(&mut self, outcome: &Outcome) {
        match outcome {
            Outcome::Words(words) => {
                self.number(0);
                self.words(words);
            }
            Outcome::Stopped(at, code, is_card) => {
                for number in [1, *at, *code as usize, (*is_card).into()] {
                    self.number(number);
                }
            }
            Outcome::Trouble(why) => {
                self.number(2);
                self.text(why);
            }
        }
    }
}

/// Reads [`Mail`].
pub struct Letter<'a>(pub &'a [u8]);

impl Letter<'_> {
    pub fn number(&mut self) -> usize {
        let (number, rest) = self.0.split_first_chunk().expect("more numbers");
        self.0 = rest;
        u32::from_le_bytes(*number) as usize
    }

    pub fn words(&mut self) -> Vec<u32> {
        (0..self.number()).map(|_| self.number() as u32).collect()
    }

    pub fn text(&mut self) -> String {
        let length = self.number();
        let (text, rest) = self.0.split_at(length);
        self.0 = rest;
        String::from_utf8(text.into()).expect("a text")
    }

    pub fn shader(&mut self) -> Shader {
        Shader {
            wgsl: self.text().into(),
            pixels: self.text().into(),
            result: self.number(),
            lists: (0..self.number())
                .map(|_| self.number())
                .collect::<Vec<_>>()
                .into(),
            exact: self.number() != 0,
            ..Shader::none(0)
        }
    }

    pub fn order(&mut self) -> Order {
        let shader = self.shader();
        let args = (0..self.number()).map(|_| {
            let width = self.number();
            ((width > 0).then_some(width), self.words())
        });
        Order {
            shader,
            args: args.collect(),
            stops: self.number().checked_sub(1),
        }
    }

    pub fn outcome(&mut self) -> Outcome {
        match self.number() {
            0 => Outcome::Words(self.words()),
            1 => Outcome::Stopped(self.number(), self.number() as u32, self.number() != 0),
            _ => Outcome::Trouble(self.text()),
        }
    }
}
