//! What the examples of `mosaic_gpu`, `mosaic_3d` and `mosaic_compute` measure with.
//!
//! The clock on the wall also counts the way to a card and back, and every pause that the system makes. What a card does is timed by the card itself
//! where the driver has a way to ask for that: [`Timer`]. It doesn't count what the card does for other programs, but these still change how fast it is and
//! how much memory is left, so [`Watch`] says what there was.
// Each of them needs only a part.
#![allow(dead_code, unused_imports)]

use std::fmt;
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Instant;

pub use timer::Timer;

/// Measurements of the same thing.
#[derive(Clone, Debug, Default)]
pub struct Samples(Vec<f64>);

impl Samples {
    pub fn add(&mut self, value: f64) {
        let at = self.0.partition_point(|v| *v < value);
        self.0.insert(at, value);
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// The one that so much of all is below.
    fn at(&self, part: f64) -> f64 {
        let last = self.0.len().saturating_sub(1) as f64;
        self.0
            .get((last * part).round() as usize)
            .copied()
            .unwrap_or(f64::NAN)
    }

    pub fn least(&self) -> f64 {
        self.at(0.0)
    }

    pub fn most(&self) -> f64 {
        self.at(1.0)
    }

    pub fn middle(&self) -> f64 {
        self.at(0.5)
    }

    /// Where all are but the lowest and the highest tenth.
    pub fn spread(&self) -> (f64, f64) {
        (self.at(0.1), self.at(0.9))
    }
}

/// Three digits, however large or small a number is.
pub struct Short(pub f64);

impl fmt::Display for Short {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let digits = match self.0.abs() {
            v if v < 0.1 => 4,
            v if v < 1.0 => 3,
            v if v < 10.0 => 2,
            v if v < 100.0 => 1,
            _ => 0,
        };
        f.pad(&format!("{:.digits$}", self.0))
    }
}

/// The middle, and the spread behind it.
impl fmt::Display for Samples {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        if self.0.is_empty() {
            return f.pad("");
        }
        let (low, high) = self.spread();
        f.pad(&format!(
            "{} ({}-{})",
            Short(self.middle()),
            Short(low),
            Short(high)
        ))
    }
}

/// Milliseconds since then.
pub fn since(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.0
}

/// The clock of a graphics card, through OpenGL or Vulkan.
#[cfg(not(any(target_vendor = "apple", target_arch = "wasm32")))]
mod timer {
    use std::ffi::{CStr, c_void};
    use std::mem::transmute;

    use mosaic_gpu::Gpu;
    use mosaic_vulkan::check;

    type Enum = u32;

    const VERSION: Enum = 0x1f02;
    const TIME_ELAPSED: Enum = 0x88bf;
    const QUERY_COUNTER_BITS: Enum = 0x8864;
    const QUERY_RESULT: Enum = 0x8866;
    const GPU_DISJOINT: Enum = 0x8fbb;

    /// Says how long the card itself worked on some commands. With OpenGL, the context has to be current for all of this.
    pub enum Timer {
        OpenGl(Query),
        /// `mosaic_vulkan` times each submission. Only one of these can be used at a time.
        Vulkan,
    }

    pub struct Query {
        begin: unsafe extern "system" fn(Enum, u32),
        end: unsafe extern "system" fn(Enum),
        result: unsafe extern "system" fn(u32, Enum, *mut u64),
        number: unsafe extern "system" fn(Enum, *mut i32),
        query: u32,
        /// OpenGL ES can say that a time is wrong, because something happened to the clock.
        doubts: bool,
    }

    impl Timer {
        /// Nothing if the driver has no such clock.
        pub fn new(gpu: &Gpu) -> Option<Self> {
            if !gpu.make_current() {
                check::time_submissions(true);
                return Some(Self::Vulkan);
            }
            let find = |name: &CStr| Some(gpu.find(name)).filter(|f| !f.is_null());
            // SAFETY: these are functions of the context, which is current, with the types that they have by these names. There is room for what
            // they write.
            unsafe {
                let text = transmute::<
                    *const c_void,
                    unsafe extern "system" fn(Enum) -> *const std::ffi::c_char,
                >(find(c"glGetString")?);
                let error = transmute::<*const c_void, unsafe extern "system" fn() -> Enum>(find(
                    c"glGetError",
                )?);
                let bits = transmute::<
                    *const c_void,
                    unsafe extern "system" fn(Enum, Enum, *mut i32),
                >(find(c"glGetQueryiv")?);
                let make = transmute::<*const c_void, unsafe extern "system" fn(i32, *mut u32)>(
                    find(c"glGenQueries")?,
                );
                // In OpenGL ES only the one from the extension works.
                let result =
                    find(c"glGetQueryObjectui64vEXT").or_else(|| find(c"glGetQueryObjectui64v"))?;
                let version = CStr::from_ptr(text(VERSION)).to_string_lossy();
                let mut timer = Query {
                    begin: transmute::<*const c_void, unsafe extern "system" fn(Enum, u32)>(find(
                        c"glBeginQuery",
                    )?),
                    end: transmute::<*const c_void, unsafe extern "system" fn(Enum)>(find(
                        c"glEndQuery",
                    )?),
                    result: transmute::<
                        *const c_void,
                        unsafe extern "system" fn(u32, Enum, *mut u64),
                    >(result),
                    number: transmute::<*const c_void, unsafe extern "system" fn(Enum, *mut i32)>(
                        find(c"glGetIntegerv")?,
                    ),
                    query: 0,
                    doubts: version.starts_with("OpenGL ES"),
                };
                make(1, &raw mut timer.query);
                let mut count = 0;
                bits(TIME_ELAPSED, QUERY_COUNTER_BITS, &raw mut count);
                // Less would be over after a second.
                (error() == 0 && count >= 30).then_some(Self::OpenGl(timer))
            }
        }

        /// Everything until [`stop`](Self::stop) counts.
        pub fn start(&self) {
            match self {
                // SAFETY: the context is current, as promised, and has this query.
                Self::OpenGl(it) => unsafe { (it.begin)(TIME_ELAPSED, it.query) },
                Self::Vulkan => _ = check::times(),
            }
        }

        pub fn stop(&self) {
            if let Self::OpenGl(it) = self {
                // SAFETY: as before.
                unsafe { (it.end)(TIME_ELAPSED) }
            }
        }

        /// Milliseconds, or nothing if the clock was disturbed. With OpenGL, this waits until the card is done. With Vulkan it gives nothing until then:
        /// read a pixel, which is sent alone and doesn't count, and ask again.
        pub fn wait(&self) -> Option<f64> {
            match self {
                Self::OpenGl(it) => it.wait(),
                Self::Vulkan => {
                    let mut times = check::times();
                    times.pop()?;
                    (!times.is_empty()).then(|| times.iter().sum())
                }
            }
        }
    }

    impl Query {
        fn wait(&self) -> Option<f64> {
            let (mut time, mut disturbed) = (0, 0);
            // SAFETY: as before, and there is room for both numbers.
            unsafe {
                (self.result)(self.query, QUERY_RESULT, &raw mut time);
                if self.doubts {
                    (self.number)(GPU_DISJOINT, &raw mut disturbed);
                }
            }
            (disturbed == 0).then_some(time as f64 / 1e6)
        }
    }
}

#[cfg(any(target_vendor = "apple", target_arch = "wasm32"))]
mod timer {
    /// There is no such clock here that can be reached from outside of `mosaic_gpu`.
    pub struct Timer;

    impl Timer {
        pub fn new(_: &mosaic_gpu::Gpu) -> Option<Self> {
            None
        }
        pub fn start(&self) {}
        pub fn stop(&self) {}
        pub fn wait(&self) -> Option<f64> {
            None
        }
    }
}

/// What `nvidia-smi` saw.
#[derive(Default)]
struct Seen {
    /// Megahertz, the generation of the link to the card, which is the slower the lower it is, megabytes that nobody uses, and the state of the card,
    /// where P0 is the fastest.
    clocks: Vec<(Instant, [f64; 3], String)>,
    /// Percent of a second that the card worked for another program.
    others: Vec<(Instant, f64)>,
}

/// Looks at the card while something is measured. Only cards of NVIDIA can be seen in this way.
///
/// Everything is as at the moment of a look, which is mostly between two pieces of work: a card that has little to do seems slower than it is.
pub struct Watch {
    children: Vec<Child>,
    seen: Arc<Mutex<Seen>>,
}

impl Watch {
    pub fn new() -> Self {
        let mut watch = Self {
            children: Vec::new(),
            seen: Arc::default(),
        };
        let clocks = "-lms 100 --query-gpu=clocks.gr,pcie.link.gen.current,memory.free,pstate --format=csv,noheader,nounits";
        watch.follow(clocks, |seen, line| {
            let parts: Vec<_> = line.split(", ").collect();
            if let &[clock, link, free, state] = &parts[..]
                && let (Ok(clock), Ok(link), Ok(free)) = (clock.parse(), link.parse(), free.parse())
            {
                let now = Instant::now();
                seen.clocks.push((now, [clock, link, free], state.into()));
            }
        });
        // The number of the card, that of the process, its kind, and how much of the last second the card worked for it.
        let own = std::process::id().to_string();
        watch.follow("pmon -s u -d 1", move |seen, line| {
            let parts: Vec<_> = line.split_whitespace().collect();
            if let &[_, process, _, busy, ..] = &parts[..]
                && process != own
                && let Ok(busy) = busy.parse()
                && busy > 0.0
            {
                seen.others.push((Instant::now(), busy));
            }
        });
        watch
    }

    /// Takes the lines that `nvidia-smi` writes until this ends.
    fn follow(&mut self, arguments: &str, mut take: impl FnMut(&mut Seen, &str) + Send + 'static) {
        let child = Command::new("nvidia-smi")
            .args(arguments.split(' '))
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn();
        let Ok(mut child) = child else { return };
        if let Some(out) = child.stdout.take() {
            let seen = self.seen.clone();
            std::thread::spawn(move || {
                for line in BufReader::new(out).lines().map_while(Result::ok) {
                    if let Ok(mut seen) = seen.lock() {
                        take(&mut seen, &line);
                    }
                }
            });
        }
        self.children.push(child);
    }

    /// What there was since then, in words.
    pub fn since(&self, start: Instant) -> String {
        let Ok(seen) = self.seen.lock() else {
            return String::new();
        };
        let [mut clock, mut links, mut free] = [const { Samples(Vec::new()) }; 3];
        let mut states: Vec<&str> = Vec::new();
        for (_, numbers, state) in seen.clocks.iter().filter(|(at, ..)| *at > start) {
            clock.add(numbers[0]);
            links.add(numbers[1]);
            free.add(numbers[2]);
            if !states.contains(&&state[..]) {
                states.push(state);
            }
        }
        if clock.len() == 0 {
            return "nobody has looked at the card".into();
        }
        states.sort_unstable();
        let mut others = Samples::default();
        for (_, busy) in seen.others.iter().filter(|(at, _)| *at > start) {
            others.add(*busy);
        }
        let others = match others.len() {
            0 => "no other program used it".into(),
            count => format!(
                "other programs were seen {count} times, with {:.0}% of a second at most",
                others.at(1.0)
            ),
        };
        format!(
            "{:.0} MHz ({:.0}-{:.0}), {}, PCIe generation {} ({}-{}), at least {:.0} GB free; {others}",
            clock.middle(),
            clock.at(0.0),
            clock.at(1.0),
            states.join(" "),
            links.middle(),
            links.at(0.0),
            links.at(1.0),
            free.at(0.0) / 1024.0
        )
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        for child in &mut self.children {
            // It may have ended by itself.
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// Megabytes of memory that this process has: its share of all, and what is only its own. Linux says that.
pub fn memory() -> Option<(f64, f64)> {
    let text = std::fs::read_to_string("/proc/self/smaps_rollup").ok()?;
    let number = |name: &str| {
        let line = text.lines().find_map(|line| line.strip_prefix(name))?;
        let number: f64 = line.split_whitespace().next()?.parse().ok()?;
        Some(number * 1024.0 / 1e6)
    };
    Some((
        number("Pss:")?,
        number("Private_Clean:")? + number("Private_Dirty:")?,
    ))
}

/// Megabytes that this process has on a card of NVIDIA, with what the driver needs for itself.
pub fn memory_on_card() -> Option<f64> {
    let said = Command::new("nvidia-smi")
        .args(["pmon", "-c", "1", "-s", "m"])
        .output()
        .ok()?;
    let own = std::process::id().to_string();
    let text = String::from_utf8_lossy(&said.stdout);
    // The number of the card, that of the process, its kind, and then megabytes, which are counted with 1,048,576 bytes.
    let line = text
        .lines()
        .map(|line| line.split_whitespace().collect::<Vec<_>>())
        .find(|parts| parts.get(1) == Some(&&own[..]))?;
    let number: f64 = line.get(3)?.parse().ok()?;
    Some(number * 1.048_576)
}
