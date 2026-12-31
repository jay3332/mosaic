//! What library functions see of the runtime.

use std::rc::Rc;

use mosaic_base::Span;
use mosaic_ir::{EnumId, Func, FuncId, Program, StructId, Ty, TyId};
use mosaic_locale::Languages;
use mosaic_paint::{Backdrop, Sampled};
use mosaic_scene::{ArrangeCx, Canvas, Host, Scene, Size};

use crate::drawing::Images;
use crate::instance::Scope;
use crate::platform::Platform;
use crate::runtime::FocusWish;
use crate::value::{Image, same_image};
use crate::{Closure, Code, Runtime, Trap, Value};

/// What a library function can use while it runs.
pub struct Cx<'a> {
    pub(crate) runtime: &'a mut Runtime,
    pub(crate) outside: Outside<'a>,
    pub(crate) scope: Option<&'a Rc<Scope>>,
    pub(crate) func: FuncId,
    pub(crate) span: Span,
}

/// What the scene lends to the code of a `draw`, `effect` or `layout` while it runs.
#[derive(Default)]
pub(crate) enum Outside<'a> {
    #[default]
    Nothing,
    Canvas(&'a mut dyn LendCanvas),
    Children(&'a mut dyn LendChildren),
    /// What the function for pixels sees that runs, and which pictures those in there are.
    Pixel(&'a Backdrop<'a>, &'a [Rc<Image>]),
}

impl Outside<'_> {
    /// The same for something called from here.
    pub(crate) fn again(&mut self) -> Outside<'_> {
        match self {
            Self::Nothing => Outside::Nothing,
            Self::Canvas(canvas) => Outside::Canvas(&mut **canvas),
            Self::Children(children) => Outside::Children(&mut **children),
            Self::Pixel(behind, pictures) => Outside::Pixel(behind, pictures),
        }
    }
}

/// Hides how long the scene lends its canvas.
pub(crate) trait LendCanvas {
    fn with(&mut self, f: &mut dyn FnMut(&mut Canvas<'_>));
}

impl LendCanvas for Canvas<'_> {
    fn with(&mut self, f: &mut dyn FnMut(&mut Canvas<'_>)) {
        f(self);
    }
}

/// Hides how long the scene lends the children of a layout.
pub(crate) trait LendChildren {
    fn with(&mut self, f: &mut dyn FnMut(&mut ArrangeCx<'_>));
}

impl LendChildren for ArrangeCx<'_> {
    fn with(&mut self, f: &mut dyn FnMut(&mut ArrangeCx<'_>)) {
        f(self);
    }
}

impl Cx<'_> {
    /// The program that runs.
    pub fn program(&self) -> &Program {
        self.runtime.program()
    }

    /// The declaration of the function that was called, with its types.
    pub fn func(&self) -> &Func {
        &self.program().funcs[self.func]
    }

    /// The type of a parameter, counted from 0 and with `self`.
    pub fn param(&self, index: usize) -> TyId {
        let func = self.func();
        func.locals.raw[func.captures as usize + index].ty
    }

    /// A type.
    pub fn ty(&self, id: TyId) -> &Ty {
        self.program().types.get(id)
    }

    /// Where the call is written.
    pub fn span(&self) -> Span {
        self.span
    }

    /// The instance that the function runs in: for functions of a service, that service.
    ///
    /// # Panics
    /// When it runs outside of any instance.
    pub fn instance(&self) -> &Rc<Scope> {
        self.scope.expect("the function belongs to an instance")
    }

    /// The value of a property of the service that the function belongs to.
    ///
    /// # Panics
    /// When the service has no such property.
    pub fn property(&self, name: &str) -> Value {
        self.runtime.property(self.instance(), name)
    }

    /// The world outside.
    pub fn platform(&mut self) -> &mut dyn Platform {
        self.runtime.platform()
    }

    /// The window that the person has left for another program: the one that was used last. None while the program is in front.
    pub fn left_window(&self) -> Option<u32> {
        self.runtime.left_window()
    }

    /// The languages of the program.
    pub fn languages(&self) -> Rc<Languages> {
        self.runtime.languages()
    }

    /// Calls a function value and gives its result. For an `async` one, that is a task.
    pub fn call(&mut self, func: &Closure, args: &mut [Value]) -> Result<Value, Trap> {
        self.runtime.call_closure(func, args, &mut self.outside)
    }

    /// The pictures that the program has shown or drawn so far.
    pub fn images(&mut self) -> &mut Images {
        self.runtime.images()
    }

    /// What a field has when a construction leaves it out: for reading values from outside.
    ///
    /// # Panics
    /// When the field has no default.
    pub fn field_default(&mut self, id: StructId, field: usize) -> Result<Value, Trap> {
        self.runtime.field_default(id, field)
    }

    /// The same for a part of a case that has a default.
    ///
    /// # Panics
    /// When the part has none.
    pub fn part_default(&mut self, id: EnumId, case: u32, part: usize) -> Result<Value, Trap> {
        self.runtime.part_default(id, case, part)
    }

    /// `focus.to`, `focus.back` and `focus.clear`: acts when the turn is over. The last call in a turn wins.
    pub(crate) fn focus(&mut self, wish: FocusWish) {
        self.runtime.request_focus(wish);
    }

    /// The window that `window.close` is about.
    pub fn window(&self) -> u32 {
        self.runtime.window_of_caller()
    }

    /// The first view of the component that calls, if it has one.
    pub fn view(&self) -> Option<mosaic_scene::NodeId> {
        self.runtime.view_of_caller()
    }

    /// The canvas of the `paint` that runs.
    pub fn canvas<R>(&mut self, f: impl FnOnce(&mut Canvas<'_>) -> R) -> Result<R, Trap> {
        let Outside::Canvas(canvas) = &mut self.outside else {
            return Err(Trap::new(
                Code::Unsupported,
                "a canvas can be used only while its `paint` runs",
            ));
        };
        let (mut f, mut result) = (Some(f), None);
        canvas.with(&mut |canvas| result = f.take().map(|f| f(canvas)));
        Ok(result.expect("called once"))
    }

    /// What is behind the effect whose `pixel` runs.
    pub fn behind(&self) -> Result<&Backdrop<'_>, Trap> {
        match &self.outside {
            Outside::Pixel(behind, _) => Ok(behind),
            _ => Err(Trap::new(
                Code::Unsupported,
                "what is behind an effect can be used only while its `pixel` runs",
            )),
        }
    }

    /// The pixels of a picture that the `pixel` that runs was given.
    pub fn picture(&self, picture: &Value) -> Result<Sampled<'_>, Trap> {
        let trap = |why| Trap::new(Code::Unsupported, why);
        let Outside::Pixel(behind, pictures) = &self.outside else {
            return Err(trap("a picture can be read only while a `pixel` runs"));
        };
        let Value::Image(image) = picture else {
            return Err(trap("this is no picture"));
        };
        // Nearly always it is the very same one.
        let number = pictures
            .iter()
            .position(|other| Rc::ptr_eq(other, image))
            .or_else(|| pictures.iter().position(|other| same_image(other, image)));
        let number =
            number.ok_or_else(|| trap("`pixel` can read only pictures that it is given"))?;
        Ok(behind.picture(number))
    }

    /// The children of the `arrange` that runs, and the host that measuring them needs.
    pub fn children<R>(
        &mut self,
        f: impl FnOnce(&mut ArrangeCx<'_>, &mut dyn Host) -> R,
    ) -> Result<R, Trap> {
        let Outside::Children(children) = &mut self.outside else {
            return Err(Trap::new(
                Code::Unsupported,
                "a child can be used only while its `arrange` runs",
            ));
        };
        let runtime = &mut *self.runtime;
        let (mut f, mut result) = (Some(f), None);
        children.with(&mut |children| result = f.take().map(|f| f(children, runtime)));
        match self.runtime.stopped() {
            Some(trap) => Err(trap.clone()),
            None => Ok(result.expect("called once")),
        }
    }

    /// What a test rendered: the scene of its window, for looking at it.
    pub fn scene(&mut self, window: u32) -> Result<&mut Scene, Trap> {
        self.runtime.scene(window)
    }

    /// Does something with the window of a test as a person would, and then lets the program run until it is idle.
    ///
    /// `act` gets the time of the clock of the window in ms, for the input that it makes.
    pub fn act(
        &mut self,
        window: u32,
        act: &mut dyn FnMut(&mut Scene, &mut dyn Host, f64),
    ) -> Result<(), Trap> {
        self.runtime.act(window, act)
    }

    /// Looks at the window of a test with everything where it is without motion.
    pub(crate) fn look_at_rest<R>(
        &mut self,
        window: u32,
        look: impl FnOnce(&Scene) -> R,
    ) -> Result<R, Trap> {
        self.runtime.look_at_rest(window, look)
    }

    /// Lets time pass in the window of a test, in ms.
    pub fn pass(&mut self, window: u32, by: f64) -> Result<(), Trap> {
        self.runtime.pass_in(window, by)
    }

    /// Lets time pass in the window of a test until nothing moves but what repeats forever.
    pub fn settle(&mut self, window: u32) -> Result<(), Trap> {
        self.runtime.settle_window(window)
    }

    /// Lets the program go on until it is idle, if the code of a test calls. In a turn, it does that anyway.
    pub fn settle_now(&mut self) -> Result<(), Trap> {
        self.runtime.follow_test()
    }

    /// Changes the size of the window of a test, and lets the program run until it is idle.
    pub fn resize(&mut self, window: u32, size: Size) -> Result<(), Trap> {
        self.runtime.resize_test(window, size)
    }

    /// Has the window of a test hidden, or shown again.
    pub fn show(&mut self, window: u32, is_shown: bool) -> Result<(), Trap> {
        self.runtime.show_test(window, is_shown)
    }

    /// Whether the window of a test would close. If not, what waits for that goes on.
    pub fn close(&mut self, window: u32) -> Result<bool, Trap> {
        self.runtime.close_test(window)
    }

    /// The system opens an address with the program that is in the window of a test. False if it isn't one of the program's.
    pub fn open(&mut self, window: u32, address: &str) -> Result<bool, Trap> {
        self.runtime.open_in_test(window, address)
    }

    /// The system opens files with the program that is in the window of a test. `paths` is a list of texts.
    pub fn open_files(&mut self, window: u32, paths: Value) -> Result<(), Trap> {
        self.runtime.open_files_in_test(window, paths)
    }

    /// Somebody clicks a message that leads to this place. The window that was opened last shows it.
    pub fn lead(&mut self, place: &str) -> Result<(), Trap> {
        self.runtime.lead_in_test(place)
    }

    /// The title that the components of a window say with `page`, or an empty text.
    pub fn title(&mut self, window: u32) -> Result<Value, Trap> {
        self.runtime.title(window)
    }

    /// The events that a rendered component told its parent, each as a case of `C.Event`.
    pub fn events(&mut self, window: u32) -> Result<Value, Trap> {
        self.runtime.events(window)
    }
}
