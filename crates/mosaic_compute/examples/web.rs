//! The page of `tests/browser.rs`. Elsewhere it does nothing.

#[cfg(target_arch = "wasm32")]
#[path = "../tests/common/mod.rs"]
mod common;

#[cfg(target_arch = "wasm32")]
mod page {
    use std::cell::RefCell;
    use std::pin::Pin;
    use std::task::{Context, Waker};

    use mosaic_compute::Compute;

    use crate::common::{Letter, Mail, lists, look, run, say};

    #[link(wasm_import_module = "test")]
    unsafe extern "C" {
        /// Takes the card away.
        safe fn kill();
        /// Sends something to the test.
        fn send(at: *const u8, length: usize);
    }

    type Test = Pin<Box<dyn Future<Output = ()>>>;

    thread_local! {
        static MAIL: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
        static TEST: RefCell<Option<Test>> = const { RefCell::new(None) };
    }

    /// Room for what the test sends.
    #[unsafe(no_mangle)]
    pub extern "C" fn room(length: usize) -> *mut u8 {
        std::panic::set_hook(Box::new(|panic| say(&format!("failed: {panic}"))));
        MAIL.set(vec![0; length]);
        MAIL.with_borrow_mut(|mail| mail.as_mut_ptr())
    }

    /// Runs the orders in the mail, and then the tests with lists. `is_card` is 0 if the card is only software.
    #[unsafe(no_mangle)]
    pub extern "C" fn start(is_card: u32) {
        TEST.set(Some(Box::pin(all(is_card != 0, MAIL.take()))));
    }

    /// Goes on until the program has to return. Gives 1 when everything is done.
    #[unsafe(no_mangle)]
    pub extern "C" fn go() -> u32 {
        TEST.with_borrow_mut(|test| {
            let mut context = Context::from_waker(Waker::noop());
            let done = |test: &mut Test| test.as_mut().poll(&mut context).is_ready();
            test.as_mut().is_none_or(done).into()
        })
    }

    async fn found() -> Compute {
        let mut compute = Compute::new();
        look(&mut compute).await;
        compute
    }

    async fn all(is_card: bool, mail: Vec<u8>) {
        let mut letter = Letter(&mail);
        let mut compute = found().await;
        let Some(name) = compute.card_name() else {
            panic!("there is no card: {:?}", compute.reports());
        };
        say(&name);
        let shaders: Vec<_> = (0..letter.number()).map(|_| letter.shader()).collect();
        let mut answer = Mail::default();
        for _ in 0..letter.number() {
            answer.outcome(&run(&mut compute, &letter.order()).await);
        }
        // SAFETY: the page only reads the bytes.
        unsafe { send(answer.0.as_ptr(), answer.0.len()) };
        macro_rules! tests {
            ($($name:ident)*) => {$(
                say(stringify!($name));
                // The page has one card.
                drop(compute);
                compute = found().await;
                lists::$name("the browser", is_card, &mut compute, &shaders).await;
            )*};
        }
        tests! {
            long_lists_in_many_pieces
            the_first_item_that_stops
            structures_go_there_and_back
            the_most_arguments
            jobs_in_turns
            a_real_card_is_lost
            several_at_the_same_time
            loops_may_be_long
            where_kernels_run
        }
        say("a_card_goes_away_by_itself");
        drop(compute);
        compute = found().await;
        lists::a_card_goes_away_by_itself(&mut compute, &shaders, || kill()).await;
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[allow(dead_code)]
fn main() {}
