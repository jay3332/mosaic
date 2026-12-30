//! What tests need of views: what `render` shows, the services of a `with`, and what a test does with a window.

use std::fmt::Write;

use mosaic_ir::{CellId, CompId, ContextId, Expr, FuncId, Render, ServiceId, Ty};

use super::Views;
use super::plan::{How, Plan};
use super::site::Site;
use super::text::Text;
use crate::code::args::Want;
use crate::code::testing::ANYTHING;
use crate::code::value::{Fx, Own, Val, prec};
use crate::code::{Fun, quoted};
use crate::file::Pieces;
use crate::items::{Item, Needs};
use crate::testing::{FACTS, Level};

impl<'c, 'p> Views<'c, 'p> {
    /// What a component gives that was made for a test.
    pub(super) fn level_of(&self, comp: CompId) -> Option<&Level> {
        self.roots.tests.as_ref()?.levels.get(&comp)
    }

    /// `render C(…)`, or what a whole test has after `with`.
    pub(super) fn render<'q>(
        &self,
        fun: &mut Fun<'_, 'q>,
        render: &'q Render,
        e: &'q Expr,
    ) -> Option<Val> {
        let (level, plan) = (self.level_of(render.comp)?, self.plan_of(render.comp)?);
        fun.need(Item::Level(render.comp));
        let mut wants: Vec<_> = render.props.iter().map(|(_, e)| (e, Want::Own)).collect();
        wants.extend(render.contexts.iter().map(|(_, e)| (e, Want::Lent)));
        let size = render
            .size
            .iter()
            .flat_map(|(width, height)| [width, height]);
        wants.extend(size.map(|e| (e, Want::Lent)));
        let mut vals = fun.operands(&wants);
        if fun.is_dead {
            return Some(Val::constant("0", Own::Plain));
        }
        let fx = vals.iter().fold(ANYTHING, |fx, v| fx.and(v.fx));
        let size = vals.split_off(render.props.len() + render.contexts.len());
        let facts = vals.split_off(render.props.len());
        let look = self.look(&render.contexts, &facts);
        let args = self.arguments_of(fun, plan, |cell| {
            let at = render.props.iter().position(|(c, _)| *c == cell)?;
            vals.get(at).map(|v| v.text.clone())
        });
        let level_name = format!("{}_level", plan.name);
        if level.is_around {
            fun.need(Item::Frame(render.comp, 0));
            fun.need(Item::Inst(render.comp));
            let mut all = vec!["NULL, 0, 0, 0".to_owned()];
            all.extend(args);
            let new = format!("&{}({})->inst", plan.new, all.join(", "));
            fun.stmt(
                &format!("mos_test_around({new}, &{level_name}, {look})"),
                fx,
            );
            return Some(Val::constant("0", Own::Plain));
        }
        fun.need(Item::Made(render.comp));
        let (width, height) = match size.as_slice() {
            [width, height] => (width.text.as_str(), height.text.as_str()),
            _ => ("1280", "800"),
        };
        let text = format!(
            "mos_test_render({}_as_view({}), {width}, {height}, {look}, &{level_name}, {})",
            plan.name,
            args.join(", "),
            self.cx.at(e.span)
        );
        Some(fun.called(text, e.ty, fx))
    }

    /// The facts that were given about a window.
    fn look(&self, contexts: &[(ContextId, Expr)], vals: &[Val]) -> String {
        let of = |fact: &str| {
            let name = |id: ContextId| self.cx.program.contexts[id].setting();
            let at = contexts
                .iter()
                .position(|(id, _)| name(*id) == Some(fact))?;
            vals.get(at)
        };
        let [dark, reduced, direction, can_hover, motion, theme] =
            FACTS.map(|fact| match of(fact) {
                Some(val) if fact == "direction" => format!("{} == 1", val.at(prec::LESS)),
                Some(val) => val.text.clone(),
                None => "-1".into(),
            });
        format!("(mos_test_look){{{dark}, {reduced}, {direction}, {can_hover}, {motion}, {theme}}}")
    }

    /// The services that a component made for a test gives, and where it keeps the events.
    pub(super) fn define_level(&self, out: &mut Pieces, comp: CompId) {
        let (Some(level), Some(plan)) = (self.level_of(comp), self.plan_of(comp)) else {
            return;
        };
        let (cx, name) = (self.cx, &plan.name);
        let mut needs = Needs::default();
        needs.add(Item::Inst(comp));
        let (mut text, mut entries) = (String::new(), Vec::new());
        for given in &level.gives {
            let (service, func) = (given.service, &given.make);
            needs.add(Item::Func(*func));
            let own = format!("{name}_makes_{}", service.0);
            let (arg, unused) = if cx.services.is_placed(*func) {
                ("in".into(), "")
            } else if cx.has_instance(*func) {
                (format!("({name} *)(void *)in"), "")
            } else {
                (String::new(), "MOS_UNUSED(in); ")
            };
            _ = writeln!(
                text,
                "static mos_inst *{own}(mos_inst *in) {{ {unused}return {}({arg}); }}",
                cx.funcs[*func]
            );
            entries.push(format!("{{{}, {own}, {}}}", service.0, given.is_there));
        }
        let gives = if entries.is_empty() {
            "NULL".to_owned()
        } else {
            _ = writeln!(
                text,
                "static const mos_test_given {name}_gives[] = {{{}}};",
                entries.join(", ")
            );
            format!("{name}_gives")
        };
        let events = level.events.map_or("0".to_owned(), |cell| {
            format!("offsetof({name}, {})", plan.cells[cell].field)
        });
        _ = writeln!(
            text,
            "static const mos_test_level {name}_level = {{{gives}, {}, {}, {events}}};",
            entries.len(),
            level.is_own
        );
        out.need_all(cx, &needs);
        out.push(&text);
    }

    /// The properties for `X_new` in the middle of an expression.
    fn arguments_of(
        &self,
        fun: &mut Fun,
        plan: &Plan<'p>,
        mut given: impl FnMut(CellId) -> Option<String>,
    ) -> Vec<String> {
        let mut t = Text::new(self);
        let mut needs = Needs::default();
        let args = plan.arguments(self, &mut t, |cell| {
            given(cell).or_else(|| {
                // Statements can't stand here.
                let mut alone = Text::new(self);
                self.usual(&mut alone, plan, cell)?;
                if alone.out.is_empty() {
                    return None;
                }
                needs.add(Item::Usual(plan.id, cell));
                Some(format!("{}_{}()", plan.new, plan.cells[cell].field))
            })
        });
        fun.needs.extend(&t.needs);
        fun.needs.extend(&needs);
        args
    }

    /// The value that a property has when nobody says one, if that is the same for all.
    fn usual<'v>(
        &'v self,
        t: &mut Text<'v, 'c, 'p>,
        plan: &'v Plan<'p>,
        cell: CellId,
    ) -> Option<String> {
        if let How::Given(_) = plan.cells[cell].how {
            return None;
        }
        let prop = plan.comp.props.iter().find(|prop| prop.cell == cell)?;
        let code = prop.default.as_ref()?;
        Some(t.value(&Site::new(self, plan, 0), code, "value").text)
    }

    /// `static mos_map FakeFiles_new_texts(void)`
    pub(super) fn define_usual(&self, out: &mut Pieces, comp: CompId, cell: CellId) {
        let Some(plan) = self.plan_of(comp) else {
            return;
        };
        let mut t = Text::new(self);
        let ret = self
            .cx
            .result_ty(&mut t.needs, plan.comp.cells[cell].ty)
            .to_owned();
        let Some(value) = self.usual(&mut t, plan, cell) else {
            return;
        };
        t.line(&format!("return {value};"));
        out.problems.append(&mut t.problems);
        out.need_all(self.cx, &t.needs);
        out.push_function(&format!(
            "static {ret}{}_{}(void) {{\n{}}}\n",
            plan.new, plan.cells[cell].field, t.out
        ));
    }

    /// `FakePayments(limit: 3)` as a value. Only tests have those, where the service is put in the place of another one.
    pub(super) fn make_service<'q>(
        &self,
        site: Option<&Site<'_, '_, 'p>>,
        fun: &mut Fun<'_, 'q>,
        comp: CompId,
        props: &'q [(CellId, Expr)],
    ) -> Option<Val> {
        let plan = self.plan_of(comp)?;
        fun.need(Item::Frame(comp, 0));
        fun.need(Item::Inst(comp));
        let wants: Vec<_> = props.iter().map(|(_, e)| (e, Want::Own)).collect();
        let vals = fun.operands(&wants);
        let fx = vals.iter().fold(ANYTHING, |fx, v| fx.and(v.fx));
        let args = self.arguments_of(fun, plan, |cell| {
            let at = props.iter().position(|(c, _)| *c == cell)?;
            vals.get(at).map(|v| v.text.clone())
        });
        // One that is given by a `with` sees everything of that but itself.
        let service = plan.comp.implements.as_ref().map(|i| i.service);
        let is_given = site.is_some_and(|site| self.level_of(site.plan.id).is_some());
        let mut all = match service.filter(|_| is_given) {
            Some(service) => vec![
                "&self->inst.frame".to_owned(),
                format!("MOS_TEST_ITSELF + {}", service.0),
            ],
            None => vec!["NULL".to_owned(), "0".to_owned()],
        };
        all.extend(args);
        let text = format!("mos_test_own(&{}({})->inst)", plan.new, all.join(", "));
        Some(Val::one(text, fx))
    }

    /// A cell of such a value.
    pub(super) fn service_field<'q>(
        &self,
        fun: &mut Fun<'_, 'q>,
        of: &'q Expr,
        field: u32,
        e: &'q Expr,
    ) -> Option<Val> {
        let cx = self.cx;
        let &Ty::Service(_, comp) = cx.program.types.get(cx.layouts.base(of.ty)) else {
            return None;
        };
        let plan = self.plan_of(comp)?;
        fun.need(Item::Inst(comp));
        let val = fun.wanted(of, Want::Lent);
        let pointer = format!("(({} *)(void *){})", plan.name, val.at(prec::UNARY));
        let own = if cx.layouts.get(e.ty).counted {
            Own::Lent
        } else {
            Own::Plain
        };
        let fx = val.fx.and(Fx {
            sees: true,
            ..Fx::NONE
        });
        let cell = CellId(field);
        let known = &plan.cells[cell];
        if known.how == How::Stored {
            return Some(Val::place(format!("{pointer}->{}", known.field), own, fx));
        }
        fun.need(Item::Computed(comp, cell));
        let call = format!("{}({pointer})", known.get);
        Some(if cx.layouts.get(e.ty).by_pointer() {
            Val::place(format!("*{call}"), own, fx.and(ANYTHING))
        } else {
            Val::one(call, fx.and(ANYTHING)).owned_by(own)
        })
    }

    /// `view.find(…)`, `button.click()` and the like.
    pub(super) fn on_test<'q>(
        &self,
        fun: &mut Fun<'_, 'q>,
        name: &str,
        args: &'q [Expr],
        e: &'q Expr,
    ) -> Option<Val> {
        let (of, name) = name.split_once('.')?;
        let start = match of {
            "testview" => "mos_test",
            "found" => "mos_found",
            _ => return None,
        };
        let wants: Vec<_> = args.iter().map(|a| (a, Want::Lent)).collect();
        let mut texts = Vec::new();
        let mut fx = ANYTHING;
        for (val, arg) in fun.operands(&wants).into_iter().zip(args) {
            fx = fx.and(val.fx);
            let type_of = |ty| self.cx.program.types.get(self.cx.layouts.base(ty));
            let given = type_of(arg.ty);
            let (id, is_optional) = match given {
                Ty::Struct(id, _) => (*id, false),
                Ty::Optional(of) if let Ty::Struct(id, _) = type_of(*of) => (*id, true),
                Ty::List(_) => {
                    texts.push(format!("(const mos_list *)({})", val.text));
                    continue;
                }
                _ => {
                    texts.push(val.text);
                    continue;
                }
            };
            // The library gets the parts: of a `Point`, or of `Modifiers`. For an optional one, it first gets whether there is one.
            let val = fun.spill(val, arg.ty);
            let mut value = String::new();
            if is_optional {
                texts.push(val.member("has"));
                value.push_str("value.");
            }
            let count = self.cx.program.structs[id].fields.len() as u32;
            texts.extend(
                (0..count)
                    .map(|i| val.member(&format!("{value}{}", self.cx.layouts.field_name(id, i)))),
            );
        }
        if fun.is_dead {
            return Some(Val::constant("0", Own::Plain));
        }
        let c_type = self.cx.ty(&mut fun.needs, e.ty).trim_end().to_owned();
        if name == "events" {
            let place = format!("*(const {c_type} *)mos_test_events({})", texts[0]);
            return Some(Val::place(place, Own::Lent, fx));
        }
        texts.push(self.cx.at(e.span));
        let call = format!("{start}_{name}({})", texts.join(", "));
        Some(match name {
            "announced" | "find_all" | "spoken" => {
                fun.called(format!("({c_type}){call}"), e.ty, fx)
            }
            "bounds" => {
                let (temp, _) = fun.temp();
                fun.stmt(&format!("const mos_bounds {temp} = {call}"), fx);
                let parts = ["x", "y", "width", "height"].map(|part| format!("{temp}.{part}"));
                Val::one(format!("({c_type}){{{}}}", parts.join(", ")), Fx::NONE)
            }
            "shown" => {
                let (temp, _) = fun.temp();
                fun.stmt(&format!("const mos_painted {temp} = {call}"), fx);
                let sides = ["x", "y", "width", "height"].map(|part| format!("{temp}.box.{part}"));
                let parts = ["opacity", "scale", "rotate"].map(|part| format!("{temp}.{part}"));
                Val::one(
                    format!(
                        "({c_type}){{{{{}}}, {}}}",
                        sides.join(", "),
                        parts.join(", ")
                    ),
                    Fx::NONE,
                )
            }
            _ => fun.called(call, e.ty, fx),
        })
    }

    /// Calls a function of a test, with what stands in for services as its arguments. The tasks that it starts belong to the test.
    fn of_test(&self, needs: &mut Needs, func: FuncId) -> String {
        let cx = self.cx;
        let user = if cx.services.is_placed(func) {
            "mos_test_tasks()"
        } else if cx.services.is_themed(func) {
            "mos_around_at(NULL)"
        } else {
            ""
        };
        let of = &cx.program.funcs[func];
        let mut args: Vec<String> = (!user.is_empty())
            .then(|| user.to_owned())
            .into_iter()
            .collect();
        for param in of.locals.iter().take(of.params as usize) {
            if let Ty::Service(service, _) = *cx.program.types.get(param.ty)
                && let Some(pointer) = self.whole(needs, service)
            {
                args.push(format!("(mos_service)(void *){pointer}"));
            }
        }
        format!("{}({})", cx.funcs[func], args.join(", "))
    }

    /// The tests, and what the library needs to know of the clock and the random numbers that they have.
    pub(super) fn define_tests(&self, out: &mut Pieces) -> Option<()> {
        let tests = self.roots.tests.as_ref()?;
        let cx = self.cx;
        let mut entries = Vec::new();
        for (i, test) in tests.all.iter().enumerate() {
            let mut needs = Needs::default();
            needs.add(Item::Func(test.func));
            let mut lines = String::new();
            if let Some(around) = test.around {
                needs.add(Item::Func(around));
                _ = writeln!(lines, "  {};", self.of_test(&mut needs, around));
            }
            let call = self.of_test(&mut needs, test.func);
            _ = if cx.program.funcs[test.func].is_async {
                writeln!(lines, "  return {call};")
            } else {
                writeln!(lines, "  {call};\n  return NULL;")
            };
            out.need_all(cx, &needs);
            let name = self.global(format!("test_{}", i + 1));
            out.push_function(&format!("static mos_task *{name}(void) {{\n{lines}}}\n"));
            entries.push(format!(
                "{{{}, {}, {name}}}",
                quoted(&test.name),
                cx.at(test.span)
            ));
        }
        let clock = tests
            .clock
            .and_then(|(service, comp)| Some((service, self.plan_of(comp)?)));
        let clock = clock.map_or(String::new(), |(service, plan): (ServiceId, &Plan)| {
            out.need(cx, Item::Inst(plan.id));
            out.need(cx, Item::Frame(plan.id, 0));
            let starts = self.own_value(out, plan, "at", ".ms", "double", "0");
            let works = self.own_value(out, plan, "work", "", "double", "0");
            format!(
                ", .clock = {}, .test_clock = &{}_kind, .clock_starts = {starts}, .clock_works = {works}",
                service.0, plan.name
            )
        });
        let random = cx
            .program
            .comps
            .iter_enumerated()
            .find(|(_, c)| c.name == "TestRandom");
        let random = random
            .and_then(|(id, _)| self.plan_of(id))
            .map_or(String::new(), |plan| {
                out.need(cx, Item::Inst(plan.id));
                out.need(cx, Item::Frame(plan.id, 0));
                let seed = self.own_value(out, plan, "seed", "", "int32_t", "1");
                format!(
                    ", .test_random = &{}_kind, .random_seed = {seed}",
                    plan.name
                )
            });
        let all = if entries.is_empty() {
            "NULL"
        } else {
            out.push(&format!(
                "static const mos_test tests[] = {{\n  {},\n}};\n",
                entries.join(",\n  ")
            ));
            "tests"
        };
        out.push(&format!(
            "static const mos_tests all_tests = {{.all = {all}, .count = {}{clock}{random}, .language = {}}};\n",
            entries.len(),
            quoted(cx.program.languages.first().map_or("en", |tag| tag.as_str()))
        ));
        Some(())
    }

    /// A function that gives a property of a service of tests to the library.
    fn own_value(
        &self,
        out: &mut Pieces,
        plan: &Plan,
        name: &str,
        part: &str,
        ty: &str,
        usual: &str,
    ) -> String {
        let function = self.global(format!("{}_{name}_given", plan.name));
        let mut cells = plan.comp.cells.iter_enumerated();
        let cell = cells.find(|(_, cell)| cell.name == name).map(|(id, _)| id);
        let (value, unused) = match cell {
            Some(cell) if plan.cells[cell].how == How::Stored => {
                let place = format!("((const {} *)(const void *)in)", plan.name);
                (format!("{place}->{}{part}", plan.cells[cell].field), "")
            }
            Some(cell) => {
                out.need(self.cx, Item::Computed(plan.id, cell));
                let place = format!("({} *)(uintptr_t)in", plan.name);
                (format!("{}({place}){part}", plan.cells[cell].get), "")
            }
            None => (usual.to_owned(), "MOS_UNUSED(in); "),
        };
        out.push(&format!(
            "static {ty} {function}(const mos_inst *in) {{ {unused}return {value}; }}\n"
        ));
        function
    }
}
