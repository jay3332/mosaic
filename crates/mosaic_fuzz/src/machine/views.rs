//! Making, updating and removing instances and what they show.

use std::collections::BTreeSet;

use super::*;
use crate::walk::{Uses, Visit};

/// The names that handlers and lambdas use, and places behind `bind`, which are looked for when the event comes.
pub(super) fn names_in_functions(program: &Program) -> BTreeSet<Id> {
    #[derive(Default)]
    struct Finds(Uses);
    impl Finds {
        fn handlers(&mut self, handlers: &[Handler]) {
            for handler in handlers {
                if let Some(of) = &handler.key {
                    self.0.walk_conds(&of.conds);
                }
                self.0.walk_block(&handler.body);
            }
        }
    }
    impl Visit for Finds {
        fn expr(&mut self, e: &Expr) {
            if let Kind::Lambda(lambda) = &e.kind {
                self.0.walk_body(&lambda.body);
            }
        }
        fn view(&mut self, view: &View) {
            match view {
                View::Node(node) => {
                    self.handlers(&node.handlers);
                    for (_, arg) in &node.args {
                        if let NodeArg::Bind(place) = arg {
                            self.0.walk_place(place);
                        }
                    }
                }
                View::Use(using) => {
                    self.handlers(&using.handlers);
                    for prop in &using.props {
                        if let PropValue::Bind(place) = &prop.value {
                            self.0.walk_place(place);
                        }
                    }
                }
                _ => {}
            }
        }
    }
    let mut finds = Finds::default();
    finds.walk_program(program);
    finds.0.0
}

impl<'p> Eval<'p> {
    fn new_place(
        &mut self,
        inst: Option<PlaceId>,
        outer: Option<PlaceId>,
        scope: usize,
    ) -> PlaceId {
        let id = self.screen.places.len();
        self.screen.places.push(Place {
            inst: inst.unwrap_or(id),
            outer,
            scope,
            cells: Vec::new(),
            lets: Vec::new(),
            contents: Vec::new(),
            is_gone: false,
            instance: None,
        });
        id
    }

    pub(super) fn new_instance(&mut self, part: usize, scope: usize) -> PlaceId {
        let id = self.new_place(None, None, scope);
        self.screen.places[id].instance = Some(Instance {
            part,
            handlers: Vec::new(),
            blocks: Vec::new(),
            links: Vec::new(),
            slots: Vec::new(),
            watches: Vec::new(),
            loads: Vec::new(),
            tasks: Vec::new(),
            finished_mounts: Vec::new(),
            props: Vec::new(),
        });
        id
    }

    fn new_reaction(&mut self, code: Code<'p>, at: PlaceId, target: Target) -> usize {
        self.screen.reactions.push(Reaction {
            code,
            at,
            reads: Vec::new(),
            is_due: false,
            target,
        });
        self.screen.reactions.len() - 1
    }

    /// Runs a piece of view code, and notes what it read.
    pub(super) fn evaluate(&mut self, id: usize) -> Result<Given, Exit> {
        let (code, at) = (self.screen.reactions[id].code, self.screen.reactions[id].at);
        let (given, reads) = self.tracked(|this| {
            let mut f = this.frame_at(at);
            Ok(match code {
                Code::Value(e) => Given::Value(this.eval(&mut f, e)?),
                Code::Place(place) => {
                    let steps = this.steps(&mut f, place)?;
                    let whole = this.root(&mut f, place.root)?;
                    Given::Value(crate::eval::read(&whole, &steps)?)
                }
                Code::If(conds, has_other) => {
                    let holds = this.conds(&mut f, conds)?;
                    if !holds {
                        f.vars.clear();
                    }
                    Given::Branch(
                        if holds {
                            Some(0)
                        } else {
                            has_other.then_some(1)
                        },
                        f.vars,
                    )
                }
                Code::Match(on, arms) => {
                    let on = this.eval(&mut f, on)?;
                    let mut found = None;
                    for (i, (pat, guard, _)) in arms.iter().enumerate() {
                        f.vars.clear();
                        if this.matches_opened(&mut f, pat, &on)?
                            && match guard {
                                Some(guard) => this.eval(&mut f, guard)?.as_bool(),
                                None => true,
                            }
                        {
                            found = Some(i);
                            break;
                        }
                    }
                    Given::Branch(Some(found.expect("one arm fits")), f.vars)
                }
                Code::For(pat, over, key) => {
                    let mut items = Vec::new();
                    for (i, item) in this.items(&mut f, over)?.into_iter().enumerate() {
                        f.vars.clear();
                        this.matches(&mut f, pat, &item)?;
                        let key = match key {
                            Some(key) => this.eval(&mut f, key)?,
                            None => Value::int(i as i64),
                        };
                        items.push((key, std::mem::take(&mut f.vars)));
                    }
                    Given::Items(items)
                }
            })
        })?;
        self.screen.reactions[id].reads = reads;
        Ok(given)
    }

    /// Runs a piece of view code and applies what it gives.
    fn react(&mut self, id: usize) -> Result<(), Exit> {
        let given = self.evaluate(id)?;
        match (self.screen.reactions[id].target, given) {
            (Target::Cell(cell), Given::Value(value)) => {
                self.set_cell(cell, value);
            }
            (Target::Node(node, i), Given::Value(value)) => {
                self.screen.nodes[node].values[i] = value
            }
            (Target::Spot(spot), Given::Branch(branch, names)) => self.show(spot, branch, names)?,
            (Target::Spot(spot), Given::Items(items)) => self.show_items(spot, items)?,
            _ => panic!("view code that gives something else"),
        }
        Ok(())
    }

    /// All members of a component or service: for an implementation, those of the service with its
    /// own instead.
    pub(super) fn members(&self, part: usize) -> Vec<&'p Member> {
        let p = self.program;
        let name = |m: &Member| match m {
            Member::State(id, ..) | Member::Computed(id, ..) | Member::Load(id, ..) => {
                Some(p.name(*id))
            }
            Member::Func(f) => Some(p.name(p.funcs[*f].name)),
            _ => None,
        };
        let own = &p.parts[part].members;
        let PartKind::Service(Some(of)) = p.parts[part].kind else {
            return own.iter().collect();
        };
        let mut all: Vec<&'p Member> = p.parts[of].members.iter().collect();
        for member in own {
            match all
                .iter_mut()
                .find(|m| name(m).is_some() && name(m) == name(member))
            {
                Some(place) => *place = member,
                None => all.push(member),
            }
        }
        all
    }

    /// "Creating an instance."
    pub(super) fn create(
        &mut self,
        i: PlaceId,
        props: &'p [Prop],
        at: Option<PlaceId>,
    ) -> Result<(), Exit> {
        let part_id = self.instance(i).part;
        let part = self.part(part_id);
        for prop in props {
            let name = part.props[prop.prop].name.expect("properties have names");
            let cell = self.new_cell(Value::Unit);
            self.screen.places[i].cells.push((name, cell));
            let code = match &prop.value {
                PropValue::Value(e) => Code::Value(e),
                PropValue::Bind(place) => {
                    let event = bound_event(self.program, part_id, prop.prop)
                        .expect("the property can be bound");
                    let at = at.expect("a bound place is in a component");
                    // The value is stored before a handler runs.
                    self.instance(i)
                        .handlers
                        .insert(0, (event, OnEvent::Store(place), at));
                    Code::Place(place)
                }
            };
            // Without a block around it, the value depends on nothing.
            let reaction = self.new_reaction(code, at.unwrap_or(i), Target::Cell(cell));
            self.react(reaction)?;
            self.instance(i).props.push(reaction);
        }
        // An implementation also has what it takes from the service.
        let of = if let PartKind::Service(Some(of)) = part.kind {
            Some(self.part(of))
        } else {
            None
        };
        for field in part.props.iter().chain(of.iter().flat_map(|of| &of.props)) {
            let name = field.name.expect("properties have names");
            if let Some(default) = &field.default
                && self.screen.places[i]
                    .cells
                    .iter()
                    .all(|(id, _)| self.program.name(*id) != self.program.name(name))
            {
                let cell = self.new_computed(default, i);
                self.screen.places[i].cells.push((name, cell));
            }
        }
        let mut consumes: Vec<Used> = of
            .iter()
            .flat_map(|of| of.consumes.iter().copied())
            .collect();
        consumes.extend(
            part.consumes
                .iter()
                .copied()
                .filter(|used| of.is_none_or(|of| !of.consumes.contains(used))),
        );
        for used in &consumes {
            let scope = self.screen.places[i].scope;
            let link = self.connect(scope, *used)?;
            self.instance(i).links.push(link);
        }
        let members = self.members(part_id);
        for member in &members {
            match member {
                Member::Computed(id, _, code) => {
                    let cell = self.new_computed(code, i);
                    self.screen.places[i].cells.push((*id, cell));
                }
                Member::Load(id, _, call) => {
                    let cell = self.new_cell(Self::loading());
                    let last = self.new_cell(Value::None);
                    self.screen.places[i].cells.push((*id, cell));
                    let load = Load {
                        call,
                        cell,
                        last,
                        // It starts when the views are up to date.
                        is_asked: true,
                        inputs: Vec::new(),
                        run: None,
                    };
                    self.instance(i).loads.push(load);
                }
                _ => {}
            }
        }
        for member in &members {
            if let Member::State(id, _, value) = member {
                let mut f = self.frame_at(i);
                let (value, _) = self.tracked(|this| this.eval(&mut f, value))?;
                let cell = self.new_cell(value);
                self.screen.places[i].cells.push((*id, cell));
            }
        }
        let scope = self.screen.places[i].scope;
        self.make_all(&part.root, i, scope)?;
        for member in &members {
            if let Member::Watch(value, body) = member {
                let reaction = self.new_reaction(Code::Value(value), i, Target::Cell(0));
                let Given::Value(known) = self.evaluate(reaction)? else {
                    panic!("a watched value")
                };
                self.instance(i).watches.push(Watch {
                    reaction,
                    known,
                    body,
                    run: None,
                });
            }
        }
        if members.iter().any(|m| matches!(m, Member::Mount(_))) {
            self.screen.fresh.push(Content::Place(i));
        }
        Ok(())
    }

    /// Makes the `let`s of a block, and then its views, each completely before the next, and puts them into it.
    fn make_all(&mut self, views: &'p [View], at: PlaceId, scope: usize) -> Result<(), Exit> {
        let (lets, views): (Vec<&View>, Vec<&View>) =
            views.iter().partition(|view| matches!(view, View::Let(..)));
        for view in lets.into_iter().chain(views) {
            if let Some(made) = self.make(view, at, scope)? {
                self.screen.places[at].contents.push(made);
            }
        }
        Ok(())
    }

    fn new_spot(&mut self, decl: &'p View, at: PlaceId, scope: usize) -> usize {
        self.screen.spots.push(Spot {
            decl,
            at,
            scope,
            contents: Vec::new(),
            shown: None,
            keys: Vec::new(),
            reactions: Vec::new(),
        });
        self.screen.spots.len() - 1
    }

    fn make(&mut self, view: &'p View, at: PlaceId, scope: usize) -> Result<Option<Content>, Exit> {
        let code = match view {
            View::Let(Pat::Name(id), value) => {
                let program = self.program;
                let named = self
                    .screen
                    .named
                    .get_or_init(|| names_in_functions(program));
                if !named.contains(id) {
                    let cell = self.new_computed(value, at);
                    self.screen.places[at].cells.push((*id, cell));
                    return Ok(None);
                }
                let cell = self.new_cell(Value::Unit);
                self.screen.places[at].cells.push((*id, cell));
                let reaction = self.new_reaction(Code::Value(value), at, Target::Cell(cell));
                self.screen.places[at].lets.push(reaction);
                self.react(reaction)?;
                return Ok(None);
            }
            View::Text(value) => {
                let node = self.new_node(Shown::Text, at);
                let reaction = self.new_reaction(Code::Value(value), at, Target::Node(node, 0));
                self.screen.nodes[node].values.push(Value::Unit);
                self.screen.nodes[node].reactions.push(reaction);
                self.react(reaction)?;
                return Ok(Some(Content::Node(node)));
            }
            View::Node(decl) => {
                let node = self.new_node(Shown::Node(decl), at);
                for (i, (_, arg)) in decl.args.iter().enumerate() {
                    self.screen.nodes[node].values.push(Value::Unit);
                    let code = match arg {
                        NodeArg::Value(e) => Code::Value(e),
                        NodeArg::Bind(place) => Code::Place(place),
                        NodeArg::Raw(_) => continue,
                    };
                    let reaction = self.new_reaction(code, at, Target::Node(node, i));
                    self.screen.nodes[node].reactions.push(reaction);
                    self.react(reaction)?;
                }
                for child in decl.children.iter().flatten() {
                    if let Some(made) = self.make(child, at, scope)? {
                        self.screen.nodes[node].contents.push(made);
                    }
                }
                if decl
                    .handlers
                    .iter()
                    .any(|h| h.event == EventName::Library("appear"))
                {
                    self.screen.fresh.push(Content::Node(node));
                }
                return Ok(Some(Content::Node(node)));
            }
            View::Use(using) => {
                let inst = self.new_instance(using.part, scope);
                let part = self.part(using.part);
                let instance = self.instance(inst);
                for handler in &using.handlers {
                    let EventName::Own(event) = handler.event else {
                        continue;
                    };
                    instance.handlers.push((event, OnEvent::Run(handler), at));
                }
                if let (Some(views), Some(slot)) = (
                    &using.children,
                    part.props
                        .iter()
                        .find(|p| p.ty == Type::View && p.default.is_none()),
                ) {
                    instance
                        .slots
                        .push((slot.name.expect("properties have names"), (views, at)));
                }
                self.create(inst, &using.props, Some(at))?;
                return Ok(Some(Content::Place(inst)));
            }
            View::Provide(part, value, views) => {
                let spot = self.new_spot(view, at, scope);
                let entry = match value {
                    Provided::Value(value) => {
                        let cell = self.new_cell(Value::Unit);
                        let reaction =
                            self.new_reaction(Code::Value(value), at, Target::Cell(cell));
                        self.react(reaction)?;
                        self.screen.spots[spot].reactions.push(reaction);
                        Entry::Context(cell)
                    }
                    Provided::Service(is, props) => {
                        let provider = Provider {
                            part: *is,
                            props,
                            at: Some(at),
                            inst: None,
                            spot: Some(spot),
                        };
                        self.screen.impls.push(provider);
                        Entry::Service(self.screen.impls.len() - 1)
                    }
                };
                self.screen.scopes.push(Scope {
                    around: Some(scope),
                    entries: vec![(*part, entry)],
                });
                let inner = self.screen.scopes.len() - 1;
                let block = self.new_block(at, inner);
                self.screen.spots[spot].contents.push(block);
                self.make_all(views, block, inner)?;
                return Ok(Some(Content::Spot(spot)));
            }
            View::Slot(id) => {
                let spot = self.new_spot(view, at, scope);
                let inst = self.screen.places[at].inst;
                let p = self.program;
                let is_it = |(of, _): &&(Id, Slot<'p>)| p.name(*of) == p.name(*id);
                let slot = self.instance(inst).slots.iter().find(is_it).copied();
                if let Some((_, (views, from))) = slot {
                    let block = self.new_block(from, scope);
                    self.screen.spots[spot].contents.push(block);
                    self.make_all(views, block, scope)?;
                }
                return Ok(Some(Content::Spot(spot)));
            }
            View::If(conds, _, other) => Code::If(conds, other.is_some()),
            View::Match(on, arms) => Code::Match(on, arms),
            View::For(pat, over, key, _) => Code::For(pat, over, key.as_ref()),
            View::Let(..) => panic!("a pattern in a `let` of a view"),
            View::Raw(_) => return Err(Exit::Fuel),
        };
        let spot = self.new_spot(view, at, scope);
        let reaction = self.new_reaction(code, at, Target::Spot(spot));
        self.screen.spots[spot].reactions.push(reaction);
        self.react(reaction)?;
        Ok(Some(Content::Spot(spot)))
    }

    fn new_node(&mut self, decl: Shown<'p>, at: PlaceId) -> usize {
        self.screen.nodes.push(SceneNode {
            decl,
            at,
            values: Vec::new(),
            reactions: Vec::new(),
            contents: Vec::new(),
            is_gone: false,
        });
        self.screen.nodes.len() - 1
    }

    /// A block instance of the instance that a block belongs to, inside of this block.
    fn new_block(&mut self, outer: PlaceId, scope: usize) -> PlaceId {
        let inst = self.screen.places[outer].inst;
        let block = self.new_place(Some(inst), Some(outer), scope);
        self.instance(inst).blocks.push(block);
        block
    }

    fn make_block(
        &mut self,
        spot: usize,
        views: &'p [View],
        names: Names,
    ) -> Result<PlaceId, Exit> {
        let (at, scope) = (self.screen.spots[spot].at, self.screen.spots[spot].scope);
        let block = self.new_block(at, scope);
        for (id, value) in names {
            let cell = self.new_cell(value);
            self.screen.places[block].cells.push((id, cell));
        }
        self.make_all(views, block, scope)?;
        Ok(block)
    }

    /// Brings an `if` or `match` up to date.
    fn show(&mut self, spot: usize, branch: Option<usize>, names: Names) -> Result<(), Exit> {
        if self.screen.spots[spot].shown == branch {
            if let Some(block) = self.screen.spots[spot].contents.first().copied() {
                self.set_names(block, names)?;
            }
            return Ok(());
        }
        while let Some(old) = self.screen.spots[spot].contents.last().copied() {
            self.remove(old);
            self.screen.spots[spot].contents.pop();
        }
        self.screen.spots[spot].shown = branch;
        let Some(branch) = branch else { return Ok(()) };
        let views = match self.screen.spots[spot].decl {
            View::If(_, then, _) if branch == 0 => then,
            View::If(_, _, Some(other)) => other,
            View::Match(_, arms) => &arms[branch].2,
            _ => panic!("a branch of something else"),
        };
        let block = self.make_block(spot, views, names)?;
        self.screen.spots[spot].contents.push(block);
        Ok(())
    }

    /// Brings a `for` up to date.
    fn show_items(&mut self, spot: usize, items: Vec<(Value, Names)>) -> Result<(), Exit> {
        let View::For(.., views) = self.screen.spots[spot].decl else {
            panic!("items of something else")
        };
        let mut keys: Vec<(Value, usize)> = Vec::new();
        for (key, _) in &items {
            let same = keys.iter().filter(|(k, _)| k.same_key(key)).count();
            keys.push((key.clone(), same));
        }
        let is_same = |a: &(Value, usize), b: &(Value, usize)| a.1 == b.1 && a.0.same_key(&b.0);
        let old_keys = std::mem::take(&mut self.screen.spots[spot].keys);
        let old = self.screen.spots[spot].contents.clone();
        for (key, block) in old_keys.iter().zip(&old).rev() {
            if !keys.iter().any(|k| is_same(k, key)) {
                self.remove(*block);
                self.screen.spots[spot].contents.retain(|b| b != block);
            }
        }
        let mut kept = vec![None; keys.len()];
        for (i, key) in keys.iter().enumerate() {
            kept[i] = old_keys
                .iter()
                .position(|k| is_same(k, key))
                .map(|at| old[at]);
        }
        let mut blocks = Vec::new();
        for (kept, (_, names)) in kept.iter().zip(&items) {
            blocks.push(match kept {
                Some(block) => *block,
                None => self.make_block(spot, views, names.clone())?,
            });
        }
        for (kept, (_, names)) in kept.iter().zip(items) {
            if let Some(block) = kept {
                self.set_names(*block, names)?;
            }
        }
        self.screen.spots[spot].keys = keys;
        self.screen.spots[spot].contents = blocks;
        Ok(())
    }

    /// Gives the names of a block other values. What depends on them is due in the same pass.
    fn set_names(&mut self, block: PlaceId, names: Names) -> Result<(), Exit> {
        for (id, value) in names {
            let cells = &self.screen.places[block].cells;
            let cell = cells
                .iter()
                .find(|(name, _)| *name == id)
                .expect("the block has the name")
                .1;
            if self.set_cell(cell, value) {
                self.note_readers(block, cell)?;
            }
        }
        Ok(())
    }

    /// A name of a block has another value: what depends on it is due in the same pass.
    fn note_readers(&mut self, block: PlaceId, cell: CellId) -> Result<(), Exit> {
        for id in self.view_code(self.screen.places[block].inst) {
            let reads = self.screen.reactions[id].reads.clone();
            let is_direct = reads.iter().any(|(read, _)| *read == cell);
            if is_direct
                || self.is_stale(&reads)? && reads.iter().any(|(read, _)| self.follows(*read, cell))
            {
                self.screen.reactions[id].is_due = true;
            }
        }
        Ok(())
    }

    /// Runs the code that is due of the `let`s of a block that handlers or lambdas name.
    fn update_lets(&mut self, block: PlaceId) -> Result<(), Exit> {
        for id in self.screen.places[block].lets.clone() {
            if !std::mem::take(&mut self.screen.reactions[id].is_due) {
                continue;
            }
            let (Target::Cell(cell), Given::Value(value)) =
                (self.screen.reactions[id].target, self.evaluate(id)?)
            else {
                panic!("a `let` is a cell")
            };
            if self.set_cell(cell, value) {
                self.note_readers(block, cell)?;
            }
        }
        Ok(())
    }

    /// The view code of an instance, in all of its blocks, wherever they are shown.
    pub(super) fn view_code(&self, inst: PlaceId) -> Vec<usize> {
        fn inside(screen: &Screen<'_>, contents: &[Content], all: &mut Vec<usize>) {
            for item in contents {
                match *item {
                    Content::Node(node) => {
                        all.extend(&screen.nodes[node].reactions);
                        inside(screen, &screen.nodes[node].contents, all);
                    }
                    Content::Spot(spot) => {
                        all.extend(&screen.spots[spot].reactions);
                        for place in &screen.spots[spot].contents {
                            inside(screen, &[Content::Place(*place)], all);
                        }
                    }
                    Content::Place(place) => {
                        all.extend(screen.places[place].instance.iter().flat_map(|i| &i.props));
                    }
                }
            }
        }
        let mut all = Vec::new();
        let screen = &self.screen;
        all.extend(&screen.places[inst].lets);
        inside(screen, &screen.places[inst].contents, &mut all);
        for block in &screen.places[inst]
            .instance
            .as_ref()
            .expect("an instance")
            .blocks
        {
            all.extend(&screen.places[*block].lets);
            inside(screen, &screen.places[*block].contents, &mut all);
        }
        all
    }

    /// "Updating the views": one walk over the tree, each thing before what is in it. What is made
    /// on the way isn't gone through.
    pub(super) fn update(&mut self, x: Content) -> Result<(), Exit> {
        let [places, nodes, spots] = self.screen.there;
        let is_new = match x {
            Content::Place(place) => place >= places,
            Content::Node(node) => node >= nodes,
            Content::Spot(spot) => spot >= spots,
        };
        if is_new {
            return Ok(());
        }
        let reactions = match x {
            Content::Node(node) => self.screen.nodes[node].reactions.clone(),
            Content::Spot(spot) => self.screen.spots[spot].reactions.clone(),
            Content::Place(place) => self.screen.places[place]
                .instance
                .as_ref()
                .map_or(Vec::new(), |i| i.props.clone()),
        };
        for reaction in reactions {
            if std::mem::take(&mut self.screen.reactions[reaction].is_due) {
                self.react(reaction)?;
            }
        }
        if let Content::Place(place) = x
            && self.screen.places[place].instance.is_some()
        {
            for reaction in self.view_code(place) {
                let reads = self.screen.reactions[reaction].reads.clone();
                self.screen.reactions[reaction].is_due = self.is_stale(&reads)?;
            }
        }
        if let Content::Place(place) = x {
            self.update_lets(place)?;
        }
        for inner in self.contents(x) {
            self.update(inner)?;
        }
        Ok(())
    }

    /// What is directly in something.
    pub(super) fn contents(&self, x: Content) -> Vec<Content> {
        match x {
            Content::Node(node) => self.screen.nodes[node].contents.clone(),
            Content::Spot(spot) => self.screen.spots[spot]
                .contents
                .iter()
                .map(|p| Content::Place(*p))
                .collect(),
            Content::Place(place) => self.screen.places[place].contents.clone(),
        }
    }

    /// Instances and blocks directly in something, in tree order.
    fn places_in(&self, x: Content, all: &mut Vec<PlaceId>) {
        for item in self.contents(x) {
            match item {
                Content::Place(place) => all.push(place),
                other => self.places_in(other, all),
            }
        }
    }

    /// The nodes of a block or instance, without those in blocks inside.
    fn nodes_in(&self, x: Content, all: &mut Vec<usize>) {
        for item in self.contents(x) {
            if let Content::Node(node) = item {
                all.push(node);
                self.nodes_in(item, all);
            }
        }
    }

    /// "Remove an instance or block instance." It is gone at once, and what it does last waits.
    pub(super) fn remove(&mut self, place: PlaceId) {
        self.screen.places[place].is_gone = true;
        let mut inner = Vec::new();
        self.places_in(Content::Place(place), &mut inner);
        for inner in inner.into_iter().rev() {
            self.remove(inner);
        }
        let mut nodes = Vec::new();
        self.nodes_in(Content::Place(place), &mut nodes);
        nodes.reverse();
        for node in &nodes {
            self.screen.nodes[*node].is_gone = true;
        }
        self.screen.ending.push((place, nodes));
        if self.screen.places[place].instance.is_none() {
            let inst = self.screen.places[place].inst;
            self.instance(inst).blocks.retain(|b| *b != place);
        }
        let screen = &mut self.screen;
        let (places, nodes) = (&screen.places, &screen.nodes);
        screen.fresh.retain(|x| match x {
            Content::Place(place) => !places[*place].is_gone,
            Content::Node(node) => !nodes[*node].is_gone,
            Content::Spot(_) => true,
        });
    }

    /// "End an instance or block instance", for all that were removed, in this order.
    pub(super) fn end_removed(&mut self) -> Result<(), Exit> {
        while !self.screen.ending.is_empty() {
            let (place, nodes) = self.screen.ending.remove(0);
            let is_instance = self.screen.places[place].instance.is_some();
            while is_instance && let Some(task) = self.instance(place).tasks.last().copied() {
                self.cancel(task)?;
            }
            for node in nodes {
                self.node_event(node, "disappear", Vec::new())?;
            }
            if is_instance {
                let left = self.instance(place).finished_mounts.clone();
                for task in left.into_iter().rev() {
                    self.run_kept(task)?;
                }
            }
        }
        Ok(())
    }

    /// Runs the handlers of a node for an event of the library.
    pub(super) fn node_event(
        &mut self,
        node: usize,
        event: &str,
        args: Vec<Value>,
    ) -> Result<(), Exit> {
        let Shown::Node(decl) = self.screen.nodes[node].decl else {
            return Ok(());
        };
        let at = self.screen.nodes[node].at;
        if event == "change" {
            for (_, arg) in &decl.args {
                if let NodeArg::Bind(place) = arg {
                    self.handle(OnEvent::Store(place), at, args.clone())?;
                }
            }
        }
        for handler in &decl.handlers {
            if matches!(handler.event, EventName::Library(name) if name == event) {
                self.handle(OnEvent::Run(handler), at, args.clone())?;
            }
        }
        Ok(())
    }
}
