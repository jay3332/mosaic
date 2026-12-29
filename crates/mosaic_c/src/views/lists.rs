//! `for`: a frame for each item, which stays as long as its key is there.
//!
//! The core compares the items with those that it has. It asks functions about an item of the new list by its number; what they need to answer
//! is in the struct `X_list`, which lives as long as the update, or as long as the views for a lazy list.

use std::fmt::Write;

use mosaic_ir::{CellId, CellKind, Code, IntTy, Pattern, PatternVar, Program, TyId, TypeTable};

use super::frame::Writer;
use super::pieces::Place;
use super::plan::{ForPiece, Piece, Plan, Source};
use super::reads;
use super::site::Site;
use super::text::{Text, not};
use super::{Views, declared};
use crate::code::Fun;
use crate::code::value::{Fx, Own, Val};
use crate::items::{Item, Needs, Op};
use crate::types::layout::Repr;

/// What a `for` goes over.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Of {
    /// `0..n`
    Range(IntTy),
    List(TyId),
    /// `at` has the numbers of the entries.
    Set(TyId),
    Map(TyId, TyId),
    /// `at` has the characters.
    Str,
}

/// The field of an item with its key, where [`kept_key`] gives one.
pub(super) const KEY: &str = "mos_key";

/// The key of an item whose frame keeps it, because it reads something else than the item: `for x in xs key selected`. By the next update that
/// has another value, so nobody could say what the key was.
pub(super) fn kept_key<'p>(program: &Program, plan: &Plan<'p>, frame: usize) -> Option<&'p Code> {
    let each = piece_of(plan, frame)?;
    let key = each.key?;
    let reads = plan.bits(&reads::of(program, plan.id, &key.expr));
    (reads & !item_bits(plan, each) != 0).then_some(key)
}

/// The bits of the names of an item.
fn item_bits(plan: &Plan<'_>, each: &ForPiece<'_>) -> u32 {
    let block = plan.frames[each.frame].block;
    (plan.comp.cells.iter_enumerated())
        .filter(|(_, c)| c.block == block && matches!(c.kind, CellKind::Item))
        .filter_map(|(cell, _)| plan.dirty.get(&Source::Cell(cell)))
        .fold(0, |all, bit| all | bit)
}

/// The piece whose items a frame has.
pub(super) fn piece_of<'a, 'p>(plan: &'a Plan<'p>, frame: usize) -> Option<&'a ForPiece<'p>> {
    fn find<'a, 'p>(views: &'a [Piece<'p>], frame: usize) -> Option<&'a ForPiece<'p>> {
        views.iter().find_map(|piece| match piece {
            Piece::Node(node) => find(&node.children, frame),
            Piece::Choice(choice) => choice.branches.iter().find_map(|b| find(&b.views, frame)),
            Piece::Provide(provide) => find(&provide.views, frame),
            Piece::For(each) => (each.frame == frame).then_some(each),
            _ => None,
        })
    }
    find(&plan.frames[plan.frames[frame].up].views, frame)
}

impl<'c, 'p> Views<'c, 'p> {
    pub(super) fn list_of(&self, each: &ForPiece<'p>) -> Of {
        let (cx, ty) = (self.cx, each.iter.expr.ty);
        if each.range.is_some() {
            let base = cx.layouts.base(ty);
            if let mosaic_ir::Ty::Tuple(parts) = cx.program.types.get(base)
                && let Repr::Int(int) = cx.layouts.get(parts[0]).repr
            {
                return Of::Range(int);
            }
            return Of::Range(IntTy::I32);
        }
        match cx.layouts.get(ty).repr {
            Repr::List(item) => Of::List(item),
            Repr::Set(item) => Of::Set(item),
            Repr::Map(key, value) => Of::Map(key, value),
            _ => Of::Str,
        }
    }

    /// What gives back what the struct `X_list` at this place keeps.
    fn list_ends(&self, needs: &mut Needs, each: &ForPiece<'p>, at: &str) -> Vec<String> {
        let count = match self.list_of(each) {
            Of::Range(_) | Of::List(_) => None,
            Of::Set(_) | Of::Map(..) => Some("head.count"),
            Of::Str => Some("bytes"),
        };
        let numbers = count
            .map(|count| format!("mos_free({at}.at, ({at}.items->{count} + 1) * sizeof *{at}.at)"));
        let items = match self.list_of(each) {
            Of::Range(_) => None,
            _ => self
                .cx
                .drop(needs, each.iter.expr.ty, &format!("{at}.items")),
        };
        numbers.into_iter().chain(items).collect()
    }

    /// `struct App_65_list {…};`
    pub(super) fn list_struct(&self, needs: &mut Needs, plan: &Plan<'p>, at: usize) -> String {
        let Some(each) = piece_of(plan, at) else {
            return String::new();
        };
        let frame = &plan.frames[at];
        let outer = &plan.frames[frame.up];
        let mut lines = format!("  {} *self;\n  mos_node parent;\n", outer.name);
        let ty = self.cx.ty(needs, each.iter.expr.ty).to_owned();
        match self.list_of(each) {
            Of::Range(_) => lines.push_str("  int64_t from;\n"),
            Of::List(_) => _ = writeln!(lines, "  {};", declared(&ty, "items")),
            _ => {
                _ = writeln!(lines, "  {};", declared(&ty, "items"));
                lines.push_str("  uint32_t *at;\n");
            }
        }
        lines.push_str("  uint32_t count, dirty;\n");
        format!("struct {}_list {{\n{lines}}};\n", frame.name)
    }

    /// The cells that an item has, with their values in the new list, as places in `c`.
    fn item_cells(
        &self,
        f: &mut Fun<'_, 'p>,
        site: &Site<'_, 'c, 'p>,
        each: &ForPiece<'p>,
    ) -> Vec<(CellId, Val, TyId)> {
        let cx = self.cx;
        let place = |ty: TyId, text: String| {
            let own = if cx.layouts.get(ty).counted {
                Own::Lent
            } else {
                Own::Plain
            };
            Val::place(text, own, Fx::NONE)
        };
        let mut names = Vec::new();
        match self.list_of(each) {
            Of::Range(int) => {
                let ty = match cx.program.types.get(cx.layouts.base(each.iter.expr.ty)) {
                    mosaic_ir::Ty::Tuple(parts) => parts[0],
                    _ => TypeTable::INT,
                };
                let text = format!("({})(c->from + i)", crate::types::layout::int_name(int));
                f.matches(&Val::one(text, Fx::NONE), ty, each.pattern, &mut names);
            }
            Of::List(item) => {
                let val = place(item, "c->items->at[i]".into());
                f.matches(&val, item, each.pattern, &mut names);
            }
            Of::Set(item) => {
                let val = place(item, "c->items->at[c->at[i]].key".into());
                f.matches(&val, item, each.pattern, &mut names);
            }
            Of::Str => {
                let val = Val::one("c->at[i]", Fx::NONE);
                f.matches(&val, TypeTable::CHAR, each.pattern, &mut names);
            }
            Of::Map(key, value) => {
                let key_val = place(key, "c->items->at[c->at[i]].key".into());
                let value_val = place(value, "c->items->at[c->at[i]].value".into());
                match each.pattern {
                    Pattern::Tuple(parts) if parts.len() == 2 => {
                        f.matches(&key_val, key, &parts[0], &mut names);
                        f.matches(&value_val, value, &parts[1], &mut names);
                    }
                    Pattern::Bind(PatternVar::Cell(cell)) => {
                        let pair = site.plan.comp.cells[*cell].ty;
                        let k = cx.copy(&mut f.needs, key, &key_val.text);
                        let v = cx.copy(&mut f.needs, value, &value_val.text);
                        let c_type = cx.ty(&mut f.needs, pair).to_owned();
                        let own = if cx.layouts.get(pair).counted {
                            Own::Given
                        } else {
                            Own::Plain
                        };
                        let val = Val {
                            is_place: true,
                            ..Val::one(format!("({c_type}){{{k}, {v}}}"), Fx::NONE).owned_by(own)
                        };
                        return vec![(*cell, val, pair)];
                    }
                    _ => {}
                }
            }
        }
        site.take_bound()
    }
}

impl<'v, 'c, 'p> Writer<'v, 'c, 'p> {
    /// Writes the statements that fill `c`, the struct with the new list. Gives the statements that end what it has.
    fn fill_list(
        &mut self,
        t: &mut Text<'v, 'c, 'p>,
        each: &ForPiece<'p>,
        site: &Site<'v, 'c, 'p>,
        parent: &str,
        dirty: &str,
    ) -> Vec<String> {
        let views = self.views;
        let (var, name) = (self.frame().var(), &self.plan.frames[each.frame].name);
        let ty = each.iter.expr.ty;
        let head = format!("struct {name}_list c = {{{var}, {parent}");
        let of = views.list_of(each);
        let value = t.value(site, each.iter, "items");
        match of {
            Of::Range(_) => {
                // The pair of start and end.
                let c_type = t.ty(ty);
                let pair = if value.text.ends_with('_') {
                    value.text
                } else {
                    t.line(&format!("{c_type}range = {};", value.text));
                    "range".to_owned()
                };
                let last = if each.range == Some(false) {
                    " + 1"
                } else {
                    ""
                };
                t.line(&format!(
                    "int64_t from = {pair}._0, end = (int64_t){pair}._1{last};"
                ));
                t.line(&format!(
                    "{head}, from, end > from ? (uint32_t)(end - from) : 0, {dirty}}};"
                ));
            }
            Of::List(_) => {
                t.line(&format!("{head}, {}, 0, {dirty}}};", value.text));
                t.line("c.count = c.items->head.count;");
            }
            Of::Set(_) | Of::Map(..) => {
                t.line(&format!("{head}, {}, NULL, 0, {dirty}}};", value.text));
                t.line("c.at = mos_alloc((c.items->head.count + 1) * sizeof *c.at);");
                t.line("for (uint32_t i = 0; i < c.items->head.used; i++)");
                t.line("  if (c.items->at[i].hash) c.at[c.count++] = i;");
            }
            Of::Str => {
                t.line(&format!("{head}, {}, NULL, 0, {dirty}}};", value.text));
                t.line("c.at = mos_alloc((c.items->bytes + 1) * sizeof *c.at);");
                t.line("for (const char *at = c.items->text, *end = at + c.items->bytes; at < end;) c.at[c.count++] = mos_char_next(&at);");
            }
        }
        self.views.list_ends(&mut t.needs, each, "c")
    }

    pub(super) fn show_for(
        &mut self,
        t: &mut Text<'v, 'c, 'p>,
        each: &'v ForPiece<'p>,
        place: &Place,
    ) {
        let (program, id) = (self.views.cx.program, self.plan.id);
        let mut bits = self.bits(&reads::of(program, id, &each.iter.expr));
        if let Some(key) = each.key {
            bits |= self.bits(&reads::of(program, id, &key.expr)) & !self.item_bits(each);
        }
        if each.waits {
            bits |= self.size_bits();
        }
        let var = self.frame().var();
        let inner = &self.plan.frames[each.frame];
        let field = format!("&{var}->{}", each.name);
        let table = format!("&{}_each", inner.name);
        self.note_items(t, each, &place.parent);
        t.need(Item::Frame(id, each.frame as u32));
        let inside = self.plan.bits_in(self.views.cx, each.frame) & !self.item_bits(each);
        let body = t.aside(1, |t| {
            t.line(&format!("mos_walk(f, {});", each.pos));
            let site = self.site();
            let deeper = usize::from(each.waits);
            let text = t.aside(deeper, |t| {
                let dirty = if inside == 0 {
                    "0".to_owned()
                } else {
                    format!("dirty & {}", self.plan.bit_names(inside))
                };
                let ends = self.fill_list(t, each, &site, &place.parent, &dirty);
                if each.lazy {
                    let kept = format!("{var}->{}_in", each.name);
                    t.line(&format!(
                        "mos_lazy_update({field}, {table}, &c, c.count, f, {}, {});",
                        each.pos, place.parent
                    ));
                    if !ends.is_empty() {
                        t.line(&format!("struct {}_list old = {kept};", inner.name));
                    }
                    t.line(&format!("{kept} = c, {kept}.dirty = 0;"));
                    let ends = self.views.list_ends(&mut t.needs, each, "old");
                    let text = t.aside(1, |t| {
                        ends.iter().for_each(|end| t.line(&format!("{end};")))
                    });
                    if !text.is_empty() {
                        t.braces("if (old.self)", &text);
                    }
                } else {
                    t.line(&format!(
                        "mos_each_update({field}, {table}, &c, c.count, f, {});",
                        each.pos
                    ));
                    for end in ends {
                        t.line(&format!("{end};"));
                    }
                }
            });
            if each.waits {
                t.braces("if (self->has_size)", &text);
            } else {
                t.out.push_str(&text);
            }
        });
        // There are always several statements with variables of their own.
        let head = format!("if ({})", self.changed(bits));
        t.line(&format!("{head} {{"));
        t.out.push_str(&body);
        let rest = inside & !bits;
        if inside == 0 || (bits != 0 && rest == 0) {
            t.line("}");
            return;
        }
        let list = if each.lazy { ".each" } else { "" };
        let rest = self.plan.bit_names(inside);
        t.line(&format!(
            "}} else if (dirty & {rest}) mos_each_changed({field}{list}, dirty & {rest}, f, {});",
            each.pos
        ));
    }

    /// The bits of the cells of the items themselves.
    fn item_bits(&self, each: &ForPiece<'p>) -> u32 {
        item_bits(self.plan, each)
    }

    /// For a lazy list, the function that the scene asks for items that can be seen.
    pub(super) fn ask(&mut self, t: &mut Text<'v, 'c, 'p>, each: &ForPiece<'p>, node: &str) {
        let inner = &self.plan.frames[each.frame].name;
        let var = self.frame().var();
        t.need(Item::Frame(self.plan.id, each.frame as u32));
        let mut body = Text::new(self.views);
        body.need(Item::Frame(self.plan.id, each.frame as u32));
        let kept = format!("{var}->{}_in", each.name);
        body.line(&format!(
            "if ({kept}.self) mos_lazy_ask(&{var}->{}, &{inner}_each, &{kept}, ranges, count, f, {});",
            each.name, each.pos
        ));
        let start = self.start(&mut body, "cx", &["ranges", "count"]);
        let name = format!("{inner}_ask");
        self.add(
            &format!("static void {name}(void *cx, const mos_range *ranges, uint32_t count)"),
            &start,
            body,
        );
        t.line(&format!("mos_node_lazy({node}, {name}, {var});"));
    }

    /// Ends what a lazy list keeps.
    pub(super) fn end_list(&mut self, t: &mut Text<'v, 'c, 'p>, each: &ForPiece<'p>) {
        let kept = format!("{}->{}_in", self.frame().var(), each.name);
        let ends = self.views.list_ends(&mut t.needs, each, &kept);
        if !ends.is_empty() {
            let text = t.aside(1, |t| {
                ends.iter().for_each(|end| t.line(&format!("{end};")));
                t.line(&format!("{kept}.self = NULL;"));
            });
            t.braces(&format!("if ({kept}.self)"), &text);
        }
    }

    /// The functions that the core calls for the items of a list.
    pub(super) fn new_item(&mut self, make: Text<'v, 'c, 'p>, has_show: bool) {
        let (views, plan, cx) = (self.views, self.plan, self.views.cx);
        let frame = self.frame();
        let Some(each) = piece_of(plan, self.at) else {
            return;
        };
        let (name, var) = (&frame.name, frame.var());
        let outer = &plan.frames[frame.up];
        let site = Site::new(views, plan, self.at);
        let cast = format!("  const struct {name}_list *c = cx;\n");
        // Making one.
        let mut t = Text::new(views);
        t.line(&format!(
            "{name} *{var} = mos_item_new(&{name}_kind, {}, {}, c->parent, c->self, i);",
            outer
                .as_frame()
                .replace(&format!("&{}->", outer.var()), "&c->self->"),
            each.pos
        ));
        t.line(&format!("mos_frame *f = {};", frame.as_frame()));
        t.code(&site, each.iter, &mut |f| {
            for (cell, val, ty) in views.item_cells(f, &site, each) {
                let val = f.owned(val, ty);
                f.stmt(&format!("{} = {}", site.place(cell), val.text), val.fx);
            }
        });
        let key = kept_key(cx.program, plan, self.at).map_or(String::new(), |key| {
            t.aside(0, |t| {
                let val = t.value(&site, key, "key");
                t.line(&format!("{var}->{KEY} = {};", val.text));
            })
        });
        let made = make.out.replace("(parent, ", "(c->parent, ");
        // A node with an `id` is told which component it belongs to.
        let around = plan.frames_around(&mut t.needs, self.at, &format!("{key}{made}"));
        t.out.push_str(&around);
        t.out.push_str(&key);
        self.fill(&mut t, &made, has_show);
        t.line("return f;");
        t.needs.extend(&make.needs);
        t.needs.add(Item::Inst(plan.id));
        self.problems.extend(make.problems);
        self.add(
            &format!("static mos_frame *{name}_make(void *cx, uint32_t i, mos_node before)"),
            &cast,
            t,
        );
        // The key.
        let mut hash = "NULL".to_owned();
        let mut same_text = Text::new(views);
        let mut unused = "  MOS_UNUSED(cx), MOS_UNUSED(i), MOS_UNUSED(item);\n".to_owned();
        if let Some(key) = each.key {
            hash = format!("{name}_hash");
            let mut t = Text::new(views);
            self.with_key(&mut t, each, key, None);
            let start = self.key_start(&mut t, &cast, frame.up);
            self.add(
                &format!("static uint32_t {name}_hash(void *cx, uint32_t i)"),
                &start,
                t,
            );
            let mut t = Text::new(views);
            self.with_key(&mut t, each, key, Some(&site));
            unused = self.key_start(&mut t, &cast, frame.up);
            let cast = format!("  {name} *{var} = ({name} *)item;\n");
            unused = format!("{cast}{unused}");
            same_text = t;
        } else {
            same_text.line("return true;");
        }
        self.add(
            &format!("static bool {name}_same(void *cx, uint32_t i, mos_frame *item)"),
            &unused,
            same_text,
        );
        // Another value for one that stays.
        let mut t = Text::new(views);
        t.code(&site, each.iter, &mut |f| {
            for (cell, val, ty) in views.item_cells(f, &site, each) {
                let place = site.place(cell);
                let val = f.settled(val, ty);
                let same = cx.op(&mut f.needs, Op::Same, ty, &place, &val.text);
                let ((), body) = f.inside(|f| {
                    let owned = f.owned(val, ty);
                    let set = cx.set(&mut f.needs, ty, &place, &owned.text);
                    f.stmt(&set, owned.fx);
                    let bits = plan.dirty_of(Source::Cell(cell));
                    if bits != 0 {
                        f.stmt(
                            &format!("item->dirty |= {}", plan.bit_names(bits)),
                            Fx {
                                changes: true,
                                ..Fx::NONE
                            },
                        );
                    }
                });
                f.braces(&format!("if ({})", not(&same)), &body);
            }
        });
        t.line("item->dirty |= c->dirty;");
        if has_show || self.has_provided() {
            t.line("mos_frame_update(item);");
        }
        t.needs.add(Item::Inst(plan.id));
        let unused = if crate::code::function::mentions(&t.out, "i") {
            ""
        } else {
            "  MOS_UNUSED(i);\n"
        };
        let item = match crate::code::function::mentions(&t.out, var) {
            true => format!("  {name} *{var} = ({name} *)item;\n"),
            // `key e { … }` has one item, which is never another.
            false => String::new(),
        };
        let start = format!("{cast}{unused}{item}");
        self.add(
            &format!("static void {name}_set(void *cx, uint32_t i, mos_frame *item)"),
            &start,
            t,
        );
        self.before.push_str(&format!(
            "static const mos_each_kind {name}_each = {{{hash}, {name}_same, {name}_make, {name}_set, {}}};\n",
            cx.at(each.line)
        ));
    }

    fn has_provided(&self) -> bool {
        let mut any = false;
        super::codes::each_provide(&self.frame().views, &mut |_| any = true);
        any
    }

    /// Writes `return` with the hash of the key of new item `i`, or whether it is the key of an `old` one.
    fn with_key(
        &mut self,
        t: &mut Text<'v, 'c, 'p>,
        each: &ForPiece<'p>,
        key: &'p mosaic_ir::Code,
        old: Option<&Site<'v, 'c, 'p>>,
    ) {
        let (views, cx) = (self.views, self.views.cx);
        let mut site = Site::new(views, self.plan, self.at);
        // The cells of the item are places in the new list.
        let mut over = Vec::new();
        t.code(&site, each.iter, &mut |f| {
            over = (views.item_cells(f, &site, each).into_iter())
                .map(|(cell, val, _)| (cell, val.text))
                .collect();
        });
        site.over = over;
        let ty = key.expr.ty;
        let new = t.value(&site, key, "key");
        let c_type = t.ty(ty);
        t.line(&format!("{c_type}key = {};", new.text));
        let result = match old {
            None => {
                let hash = cx.op(&mut t.needs, Op::Hash, ty, "key", "");
                t.line(&format!("uint32_t result = {hash};"));
                "result"
            }
            Some(_) if kept_key(cx.program, self.plan, self.at).is_some() => {
                let old = format!("{}->{KEY}", self.frame().var());
                let same = cx.op(&mut t.needs, Op::SameKey, ty, "key", &old);
                t.line(&format!("bool result = {same};"));
                "result"
            }
            Some(site) => {
                let value = t.value(site, key, "old");
                t.line(&format!("{c_type}old = {};", value.text));
                let same = cx.op(&mut t.needs, Op::SameKey, ty, "key", "old");
                t.line(&format!("bool result = {same};"));
                if let Some(drop) = cx.drop(&mut t.needs, ty, "old") {
                    t.line(&format!("{drop};"));
                }
                "result"
            }
        };
        if let Some(drop) = cx.drop(&mut t.needs, ty, "key") {
            t.line(&format!("{drop};"));
        }
        t.line(&format!("return {result};"));
    }

    /// The start of a function about a key: the list, and the frames around it.
    fn key_start(&self, t: &mut Text<'v, 'c, 'p>, cast: &str, up: usize) -> String {
        use crate::code::function::mentions;
        let outer = &self.plan.frames[up];
        let around = self.plan.frames_around(&mut t.needs, up, &t.out);
        t.needs.add(Item::Inst(self.plan.id));
        let mut start = cast.to_owned();
        if mentions(&t.out, outer.var()) || mentions(&around, outer.var()) {
            _ = writeln!(start, "  {} *{} = c->self;", outer.name, outer.var());
        }
        start.push_str(&around);
        if !mentions(&t.out, "c") && !mentions(&start, "c->self") {
            start.push_str("  MOS_UNUSED(c);\n");
        }
        if !mentions(&t.out, "i") {
            start.push_str("  MOS_UNUSED(i);\n");
        }
        start
    }
}
