//! Interfaces as people build them, made well: a form, a dashboard, a dialog over a page, and a chat. The checks for
//! problems have to find nothing in them, and exactly what is broken in them on purpose.

use std::rc::Rc;

use mosaic_abi::{
    Align, Anchor, Axis, EventId, Extent, InputKind, Interaction, Justify, Live, NodeKind,
    Overflow, PropId, Role, TextAlign, Tristate,
};
use mosaic_paint::Pixmap;

use super::{Spec, block, column, px, row, string, text, view};
use crate::{Cond, FillRule, Icon, ImageRef, Paint, Picture, Stop, Value};

/// The colors of a theme.
#[derive(Clone, Copy)]
pub(super) struct Look {
    pub page: u32,
    pub surface: u32,
    pub ink: u32,
    pub muted: u32,
    /// Around cards. People don't have to see it.
    pub line: u32,
    /// Around controls.
    pub strong: u32,
    pub accent: u32,
    pub on_accent: u32,
    pub danger: u32,
    pub soft: u32,
}

pub(super) const LIGHT: Look = Look {
    page: 0xf4f4_f7ff,
    surface: 0xffff_ffff,
    ink: 0x1b1b_21ff,
    muted: 0x5f5f_6bff,
    line: 0xe3e3_e9ff,
    strong: 0x8585_91ff,
    accent: 0x2457_e0ff,
    on_accent: 0xffff_ffff,
    danger: 0xc0262dff,
    soft: 0xe8ee_fdff,
};

pub(super) const DARK: Look = Look {
    page: 0x0f0f_12ff,
    surface: 0x1a1a_1fff,
    ink: 0xf1f1_f4ff,
    muted: 0xa3a3_b0ff,
    line: 0x2c2c_34ff,
    strong: 0x7878_85ff,
    accent: 0x7aa2_ffff,
    on_accent: 0x0b14_30ff,
    danger: 0xff8a_8aff,
    soft: 0x1f2a_47ff,
};

const CHECK: &str = "M5 12l5 5L20 7";
const SEARCH: &str = "M11 4a7 7 0 1 0 0 14a7 7 0 0 0 0-14zM16 16l4.5 4.5";
const HOUSE: &str = "M4 11l8-7l8 7v9h-5v-6h-6v6H4z";
const SEND: &str = "M4 12l16-8l-6 16l-3-7z";

/// The picture in the chat.
pub(super) const PHOTO: ImageRef = ImageRef(7);

/// A picture that is dark at the top and bright at the bottom.
pub(super) fn photo() -> Picture {
    let mut pixels = Pixmap::new(60, 40);
    for (n, pixel) in pixels.pixels_mut().iter_mut().enumerate() {
        let c = 20 + (n / 60) as u32 * 5;
        *pixel = 0xff00_0000 | c << 16 | c << 8 | c;
    }
    Picture::new(mosaic_paint::Image::new(pixels))
}

fn yes() -> Value {
    Value::Bool(true)
}

impl Spec {
    pub(super) fn is(self, role: Role) -> Self {
        self.p(PropId::Role, Value::Enum(role as u8))
    }

    pub(super) fn called(self, name: &str) -> Self {
        self.p(PropId::Label, string(name))
    }

    pub(super) fn gap(self, by: f32) -> Self {
        self.f(PropId::Gap, by)
    }

    pub(super) fn pads(self, x: f32, y: f32) -> Self {
        self.f(PropId::PadStart, x)
            .f(PropId::PadEnd, x)
            .f(PropId::PadTop, y)
            .f(PropId::PadBottom, y)
    }

    pub(super) fn high(self, height: f32) -> Self {
        self.p(PropId::Height, px(height))
    }

    pub(super) fn middle(self) -> Self {
        self.p(PropId::Align, Value::Enum(Align::Center as u8))
    }

    pub(super) fn justify(self, justify: Justify) -> Self {
        self.p(PropId::Justify, Value::Enum(justify as u8))
    }

    /// Ends with "…" where there is no more space.
    pub(super) fn short(self) -> Self {
        self.p(PropId::Overflow, Value::Enum(Overflow::Ellipsis as u8))
    }

    pub(super) fn paint(self, paint: Paint) -> Self {
        self.p(PropId::Background, Value::Paint(Rc::new(paint)))
    }

    pub(super) fn named(self, id: &str) -> Self {
        self.p(PropId::Id, string(id))
    }

    /// The view with an id, a label or a text.
    #[track_caller]
    pub(super) fn find(&mut self, what: &str) -> &mut Self {
        fn search<'a>(spec: &'a mut Spec, what: &str) -> Option<&'a mut Spec> {
            let is_it = spec.style.base.iter().any(|(prop, value)| {
                matches!(prop, PropId::Id | PropId::Label | PropId::Text)
                    && matches!(value, crate::StyleValue::Const(Value::Str(s)) if &**s == what)
            });
            if is_it {
                return Some(spec);
            }
            spec.children
                .iter_mut()
                .find_map(|child| search(child, what))
        }
        search(self, what).unwrap_or_else(|| panic!("there is no {what:?}"))
    }

    /// Changes the view with an id, a label or a text.
    #[track_caller]
    pub(super) fn change(mut self, what: &str, f: impl FnOnce(Self) -> Self) -> Self {
        let found = self.find(what);
        let old = std::mem::replace(found, row());
        *found = f(old);
        self
    }
}

pub(super) fn gradient(angle: f32, from: u32, to: u32) -> Paint {
    let stop = |at, color| Stop { at, color };
    Paint::Linear {
        angle,
        stops: vec![stop(0.0, from), stop(1.0, to)],
    }
}

pub(super) fn icon(path: &str, side: f32, color: u32) -> Spec {
    let icon = Icon {
        name: "test".into(),
        size: 24.0,
        path: path.into(),
        stroke: 2.0,
        fill_rule: FillRule::NonZero,
        mirrored: false,
    };
    view(NodeKind::Icon)
        .size(side, side)
        .p(PropId::Data, Value::Icon(Rc::new(icon)))
        .color(color)
}

impl Look {
    /// Everything in the window.
    fn window(&self) -> Spec {
        column()
            .wide()
            .p(PropId::Height, Value::Extent(Extent::Fill(1.0)))
            .fill(self.page)
            .color(self.ink)
            .font(14.0, 20.0, 400)
            .p(PropId::FocusRing, Value::Color(self.accent))
    }

    fn heading(&self, words: &str) -> Spec {
        text(words)
            .font(20.0, 28.0, 650)
            .p(PropId::Level, Value::I32(1))
    }

    fn caption(&self, words: &str) -> Spec {
        text(words).font(12.0, 16.0, 400).color(self.muted)
    }

    fn card(&self) -> Spec {
        column()
            .fill(self.surface)
            .border(1.0, self.line)
            .radius(12.0)
            .pad(20.0)
            .gap(16.0)
    }

    pub(super) fn button(&self, label: &str) -> Spec {
        row()
            .high(36.0)
            .pads(14.0, 0.0)
            .middle()
            .justify(Justify::Center)
            .radius(8.0)
            .fill(self.accent)
            .on(EventId::Click)
            .with([text(label)
                .font(14.0, 20.0, 600)
                .color(self.on_accent)
                .short()])
    }

    fn quiet_button(&self, label: &str) -> Spec {
        let mut button = self.button(label).fill(0).border(1.0, self.line);
        button.children[0] = text(label).font(14.0, 20.0, 600).short();
        button
    }

    fn icon_button(&self, label: &str, path: &str) -> Spec {
        view(NodeKind::Box)
            .size(32.0, 32.0)
            .middle()
            .radius(8.0)
            .on(EventId::Click)
            .called(label)
            .with([icon(path, 18.0, self.muted)])
    }

    /// The box of a text field, with a much lower input inside.
    pub(super) fn input(&self, label: &str, value: &str, placeholder: &str) -> Spec {
        row()
            .high(36.0)
            .pads(10.0, 0.0)
            .gap(8.0)
            .middle()
            .radius(8.0)
            .fill(self.surface)
            .border(1.0, self.strong)
            .on(EventId::PointerDown)
            .p(PropId::FocusRing, Value::Color(0))
            .when(
                Cond::Interaction(Interaction::Focused),
                &PropId::BORDER_COLORS.map(|p| (p, Value::Color(self.accent))),
            )
            .with([view(NodeKind::TextInput)
                .grow()
                .called(label)
                .p(PropId::Value, string(value))
                .p(PropId::Placeholder, string(placeholder))
                .p(PropId::PlaceholderColor, Value::Color(self.muted))])
    }

    fn field(&self, label: &str, input: Spec) -> Spec {
        column().gap(6.0).with([
            text(label).font(13.0, 18.0, 550).p(PropId::Hidden, yes()),
            input,
        ])
    }

    fn checkbox(&self, label: &str, on: bool) -> Spec {
        let mark = view(NodeKind::Box)
            .size(18.0, 18.0)
            .middle()
            .radius(5.0)
            .f(PropId::OffsetY, 1.0);
        let mark = if on {
            mark.fill(self.accent)
                .with([icon(CHECK, 14.0, self.on_accent)])
        } else {
            mark.fill(self.surface).border(1.0, self.strong)
        };
        row()
            .gap(10.0)
            .is(Role::Checkbox)
            .on(EventId::Click)
            .p(PropId::Checked, Value::Enum(tristate(on)))
            .with([mark, text(label).grow()])
    }

    fn radio(&self, label: &str, on: bool) -> Spec {
        let mark = view(NodeKind::Box)
            .size(18.0, 18.0)
            .middle()
            .radius(9.0)
            .border(1.0, if on { self.accent } else { self.strong })
            .with(on.then(|| block(8.0, 8.0, self.accent).radius(4.0)));
        row()
            .gap(8.0)
            .is(Role::Radio)
            .on(EventId::Click)
            .p(PropId::Checked, Value::Enum(tristate(on)))
            .with([mark, text(label)])
    }

    fn switch(&self, label: &str, on: bool) -> Spec {
        let track = if on { self.accent } else { self.strong };
        let thumb = block(16.0, 16.0, self.surface)
            .radius(8.0)
            .f(PropId::OffsetX, if on { 16.0 } else { 0.0 });
        row()
            .middle()
            .gap(12.0)
            .is(Role::Switch)
            .on(EventId::Click)
            .p(PropId::Checked, Value::Enum(tristate(on)))
            .with([
                text(label).grow(),
                view(NodeKind::Box)
                    .size(36.0, 20.0)
                    .pad(2.0)
                    .radius(10.0)
                    .fill(track)
                    .with([thumb]),
            ])
    }

    fn divider(&self) -> Spec {
        block(0.0, 1.0, self.line).wide().is(Role::Separator)
    }

    fn avatar(&self, name: &str) -> Spec {
        view(NodeKind::Box)
            .size(36.0, 36.0)
            .middle()
            .radius(18.0)
            .fill(self.soft)
            .is(Role::Image)
            .called(name)
            .with([text(&name[..1])
                .font(14.0, 20.0, 600)
                .p(PropId::Hidden, yes())])
    }

    fn badge(&self, words: &str) -> Spec {
        row()
            .pads(8.0, 2.0)
            .radius(10.0)
            .fill(self.soft)
            .with([text(words).font(12.0, 16.0, 600)])
    }

    // Whole windows.

    pub(super) fn form(&self) -> Spec {
        let mail = self.field(
            "Email",
            self.input("Email", "ana@example", "you@example.com")
                .border(1.0, self.danger),
        );
        let mail = mail.with([row()
            .gap(6.0)
            .middle()
            .p(PropId::Live, Value::Enum(Live::Polite as u8))
            .with([
                icon(SEARCH, 14.0, self.danger),
                text("This address has no ending, like .com")
                    .font(12.0, 16.0, 400)
                    .color(self.danger)
                    .grow(),
            ])]);
        let name = self.field("Name", self.input("Name", "", "Ana de Vries"));
        let password = self.field("Password", {
            let mut input = self.input("Password", "secret", "");
            input.children[0] =
                std::mem::replace(&mut input.children[0], row()).p(PropId::Secure, yes());
            input
        });
        let about = self.field(
            "About you",
            view(NodeKind::TextInput)
                .called("About you")
                .high(84.0)
                .pads(10.0, 8.0)
                .radius(8.0)
                .fill(self.surface)
                .border(1.0, self.strong)
                .p(PropId::Multiline, yes())
                .p(PropId::Value, string("I like maps,\nand long walks.")),
        );
        let link = view(NodeKind::Span)
            .p(PropId::Text, string("the terms"))
            .p(PropId::Href, string("/terms"))
            .p(PropId::Underline, yes())
            .color(self.accent);
        let span = |words: &str| view(NodeKind::Span).p(PropId::Text, string(words));
        self.window()
            .with([view(NodeKind::Scroll)
                .grow()
                .wide()
                .with([column().wide().pad(24.0).middle().with([self
                .card()
                .is(Role::Form)
                .called("New account")
                .named("card")
                .wide()
                .f(PropId::MaxWidth, 420.0)
                .with([
                    column().gap(4.0).with([
                        self.heading("Create your account"),
                        text("It takes a minute, and you can change everything later.")
                            .color(self.muted),
                    ]),
                    name,
                    mail,
                    password,
                    about,
                    column()
                        .gap(8.0)
                        .is(Role::RadioGroup)
                        .called("How often")
                        .with([
                            self.radio("Every day", true),
                            self.radio("Once a week", false),
                        ]),
                    self.switch("Show my profile to others", false),
                    self.switch("Dark mode", true),
                    self.checkbox(
                        "Send me news about what is new, and tips that help to get more out of it",
                        true,
                    ),
                    self.checkbox("Remember me", false),
                    view(NodeKind::Text).color(self.muted).with([
                        span("By going on you agree to "),
                        link,
                        span("."),
                    ]),
                    self.divider(),
                    row().gap(8.0).justify(Justify::End).with([
                        self.quiet_button("Cancel"),
                        self.button("Create account"),
                        self.button("Not yet")
                            .p(PropId::Disabled, yes())
                            .f(PropId::Opacity, 0.5),
                    ]),
                ])])])])
    }

    fn nav_item(&self, label: &str, on: bool) -> Spec {
        let color = if on { self.accent } else { self.muted };
        row()
            .high(32.0)
            .pads(10.0, 0.0)
            .gap(10.0)
            .middle()
            .radius(6.0)
            .fill(if on { self.soft } else { 0 })
            .on(EventId::Click)
            .p(PropId::Selected, Value::Bool(on))
            .with([
                icon(HOUSE, 16.0, color),
                text(label).grow().short(),
                self.caption("12"),
            ])
    }

    fn stat(&self, name: &str, value: &str) -> Spec {
        self.card()
            .grow()
            .gap(4.0)
            .named(name)
            .is(Role::Group)
            .called(name)
            .with([
                text(name).color(self.muted).short(),
                text(value).font(28.0, 36.0, 650),
                row().gap(6.0).middle().with([
                    self.badge("+4%"),
                    self.caption("since last week").grow().short(),
                ]),
            ])
    }

    fn table_row(&self, name: &str, plan: &str, amount: &str) -> Spec {
        let cell = |words: &str| {
            row()
                .grow()
                .is(Role::Cell)
                .with([text(words).grow().short()])
        };
        let mut last = cell(amount);
        last.children[0] = text(amount)
            .grow()
            .p(PropId::TextAlign, Value::Enum(TextAlign::End as u8));
        column().is(Role::TableRow).with([
            row()
                .high(40.0)
                .pads(16.0, 0.0)
                .gap(12.0)
                .middle()
                .on(EventId::Click)
                .with([cell(name), cell(plan), last]),
            self.divider(),
        ])
    }

    pub(super) fn dashboard(&self) -> Spec {
        let side = column()
            .p(PropId::Width, px(200.0))
            .pad(12.0)
            .gap(4.0)
            .fill(self.surface)
            .is(Role::Navigation)
            .called("Pages")
            .with([
                self.nav_item("Overview", true),
                self.nav_item("Customers with a very long name", false),
                self.nav_item("Invoices", false),
            ]);
        let mut search = self.input("Search", "", "Search");
        search.children.insert(0, icon(SEARCH, 16.0, self.muted));
        let top = row()
            .high(56.0)
            .pads(16.0, 0.0)
            .gap(12.0)
            .middle()
            .fill(self.surface)
            .is(Role::Banner)
            .with([
                self.heading("Overview").grow().short(),
                search.p(PropId::Width, px(180.0)),
                self.icon_button("Add", CHECK),
                self.avatar("Ana de Vries"),
            ]);
        let slider = row()
            .high(24.0)
            .middle()
            .gap(8.0)
            .is(Role::Slider)
            .called("Zoom")
            .p(PropId::Focusable, yes())
            .f(PropId::ValueNow, 40.0)
            .f(PropId::ValueMax, 100.0)
            .on(EventId::Drag)
            .on(EventId::Increment)
            .on(EventId::Decrement)
            .with([view(NodeKind::Box)
                .grow()
                .high(4.0)
                .radius(2.0)
                .fill(self.strong)
                .with([block(40.0, 4.0, self.accent).radius(2.0)])]);
        let chart = self.card().named("chart").with([
            row().middle().gap(12.0).with([
                text("Income").font(15.0, 22.0, 600).grow(),
                slider.p(PropId::Width, px(120.0)),
            ]),
            row()
                .high(80.0)
                .gap(6.0)
                .p(PropId::Align, Value::Enum(Align::End as u8))
                .is(Role::Image)
                .called("Income by month: it goes up")
                .with((1..=12).map(|n| {
                    view(NodeKind::Box)
                        .grow()
                        .high(n as f32 * 6.0)
                        .radius(3.0)
                        .paint(gradient(180.0, self.accent, self.soft))
                })),
        ]);
        let rows = [
            ("Ana de Vries", "Yearly", "120.00"),
            (
                "Bogdan Ionescu-Constantinescu of the Danube",
                "Monthly",
                "12.00",
            ),
            ("Chloé", "Yearly", "120.00"),
        ];
        let table = column()
            .fill(self.surface)
            .border(1.0, self.line)
            .radius(12.0)
            .p(PropId::Clip, yes())
            .is(Role::Table)
            .called("Customers")
            .named("table")
            .with(rows.map(|(name, plan, amount)| self.table_row(name, plan, amount)));
        let progress = column().gap(6.0).with([
            self.caption("3 of 4 steps"),
            view(NodeKind::Box)
                .wide()
                .high(6.0)
                .radius(3.0)
                .fill(self.line)
                .is(Role::Progress)
                .called("Setup")
                .f(PropId::ValueNow, 3.0)
                .f(PropId::ValueMax, 4.0)
                .with([block(200.0, 6.0, self.accent).radius(3.0)]),
        ]);
        let main = column().pad(16.0).gap(16.0).wide().is(Role::Main).with([
            row().gap(16.0).with([
                self.stat("Income", "€12,480"),
                self.stat("Customers", "1,204"),
                self.stat("Open", "17"),
            ]),
            chart,
            progress,
            table,
        ]);
        self.window().with([
            top,
            self.divider(),
            row().wide().grow().with([
                side.p(PropId::AlignSelf, Value::Enum(Align::Stretch as u8)),
                view(NodeKind::Scroll).grow().with([main]),
            ]),
        ])
    }

    /// A question in front of a page.
    pub(super) fn dialog(&self) -> Spec {
        let layer = view(NodeKind::Layer)
            .p(PropId::Anchor, Value::Enum(Anchor::Window as u8))
            .p(PropId::Modal, yes())
            .p(PropId::Scrim, Value::Color(0x0000_0099))
            .is(Role::Dialog)
            .called("Delete the project?")
            .named("dialog")
            .p(PropId::Width, px(340.0))
            .fill(self.surface)
            .radius(14.0)
            .with([column().wide().pad(20.0).gap(14.0).with([
                self.heading("Delete the project?"),
                text("Everything in it is gone for good. Type its name to go on.")
                    .color(self.muted),
                self.field("Name", self.input("Name", "", "atlas")),
                row().gap(8.0).justify(Justify::End).with([
                    self.quiet_button("Keep it"),
                    self.button("Delete").fill(self.danger),
                ]),
            ])]);
        let mut page = self.dashboard();
        // Nobody can see or use this now.
        page.children.push(row().with([
            text("a").color(self.page),
            block(5.0, 5.0, self.accent).on(EventId::Click),
            layer,
        ]));
        page
    }

    fn message(&self, words: &str, time: &str, mine: bool) -> Spec {
        let (back, front) = if mine {
            (gradient(180.0, self.accent, self.accent), self.on_accent)
        } else {
            (Paint::Solid(self.surface), self.ink)
        };
        let bubble = column()
            .pads(12.0, 8.0)
            .gap(2.0)
            .radius(14.0)
            .paint(back)
            .f(PropId::MaxWidth, 260.0)
            .with([
                text(words).color(front),
                text(time)
                    .font(11.0, 14.0, 400)
                    .color(front)
                    .p(PropId::AlignSelf, Value::Enum(Align::End as u8)),
            ]);
        let side = if mine { Justify::End } else { Justify::Start };
        row().wide().justify(side).is(Role::ListItem).with([bubble])
    }

    fn conversation(&self, name: &str, words: &str, on: bool) -> Spec {
        row()
            .pads(12.0, 10.0)
            .gap(10.0)
            .middle()
            .fill(if on { self.soft } else { 0 })
            .is(Role::Option)
            .on(EventId::Click)
            .p(PropId::Selected, Value::Bool(on))
            .with([
                self.avatar(name),
                column().grow().gap(2.0).with([
                    row().gap(8.0).middle().with([
                        text(name).font(14.0, 20.0, 600).grow().short(),
                        self.caption("10:24"),
                    ]),
                    text(words).color(self.muted).short(),
                ]),
            ])
    }

    pub(super) fn chat(&self) -> Spec {
        let list = view(NodeKind::Scroll)
            .p(PropId::Width, px(240.0))
            .fill(self.surface)
            .with([column().wide().is(Role::ListBox).called("Chats").with([
                self.conversation("Ana", "See you at the station, I'm on track 4", true),
                self.conversation("Bo", "👍", false),
                self.conversation("Chloé", "Sent a picture", false),
            ])]);
        let picture = view(NodeKind::Box)
            .size(240.0, 150.0)
            .radius(14.0)
            .p(PropId::Clip, yes())
            .p(PropId::Align, Value::Enum(Align::BottomStart as u8))
            .with([
                view(NodeKind::Image)
                    .size(240.0, 150.0)
                    .p(PropId::Source, Value::Image(PHOTO))
                    .called("The harbor in the morning"),
                view(NodeKind::Box)
                    .wide()
                    .pads(12.0, 10.0)
                    .named("shade")
                    .paint(gradient(180.0, 0x0000_0000, 0x0000_00d0))
                    .with([text("The harbor").named("title").color(0xffff_ffff)]),
            ]);
        let day = view(NodeKind::Box)
            .wide()
            .p(PropId::Align, Value::Enum(Align::Center as u8))
            .with([self.badge("Today")]);
        let messages = column()
            .wide()
            .pad(16.0)
            .gap(10.0)
            .is(Role::List)
            .called("Messages")
            .with([
                day,
                self.message("Hi! Are you there already?", "10:21", false),
                self.message(
                    "Almost. The train waits outside of the city, nobody knows why 🙃",
                    "10:22",
                    true,
                ),
                self.message("See you at the station, I'm on track 4", "10:24", false),
                row().wide().is(Role::ListItem).with([picture]),
            ]);
        let composer = row().pad(12.0).gap(8.0).middle().fill(self.surface).with([
            self.icon_button("Attach", HOUSE),
            self.input("Message", "", "Write something").grow(),
            self.icon_button("Send", SEND),
        ]);
        let hint = view(NodeKind::Layer)
            .p(PropId::Anchor, Value::Enum(Anchor::Above as u8))
            .p(PropId::HoverOnly, yes())
            .with([text("Send it")]);
        let composer = composer.change("Send", |send| send.with([hint]));
        let title = row()
            .high(56.0)
            .pads(16.0, 0.0)
            .gap(10.0)
            .middle()
            .fill(self.surface)
            .with([self.avatar("Ana"), self.heading("Ana").grow().short()]);
        self.window().with([row().wide().grow().with([
            list,
            column().grow().with([
                title,
                self.divider(),
                view(NodeKind::Scroll)
                    .wide()
                    .grow()
                    .p(PropId::Axis, Value::Enum(Axis::Vertical as u8))
                    .with([messages]),
                composer,
            ]),
        ])])
    }

    /// A field that filters a list, which is open below it.
    pub(super) fn picker(&self) -> Spec {
        let option = |name: &str, on: bool| {
            row()
                .high(32.0)
                .pads(10.0, 0.0)
                .middle()
                .gap(8.0)
                .radius(6.0)
                .fill(if on { self.soft } else { 0 })
                .is(Role::Option)
                .on(EventId::Click)
                .p(PropId::TabIndex, Value::I32(-1))
                .p(PropId::Selected, Value::Bool(on))
                .with([
                    view(NodeKind::Box)
                        .size(16.0, 16.0)
                        .with(on.then(|| icon(CHECK, 16.0, self.accent))),
                    text(name).grow().short(),
                ])
        };
        let layer = view(NodeKind::Layer)
            .p(PropId::Anchor, Value::Enum(Anchor::Below as u8))
            .gap(4.0)
            .p(PropId::Width, px(240.0))
            .fill(self.surface)
            .border(1.0, self.line)
            .radius(8.0)
            .with([view(NodeKind::Scroll).wide().with([column()
                .wide()
                .pad(4.0)
                .is(Role::ListBox)
                .called("Countries")
                .with([
                    option("Austria", false),
                    option("Belgium", true),
                    option("Croatia", false),
                ])])]);
        let input = view(NodeKind::TextInput)
            .grow()
            .called("Country")
            .p(PropId::Input, Value::Enum(InputKind::Search as u8))
            .p(PropId::Value, string("i"));
        let mut bar = self.input("Country", "", "");
        bar.children[0] = input;
        self.window().pad(24.0).with([
            view(NodeKind::Box)
                .p(PropId::Width, px(240.0))
                .on(EventId::Key)
                .with([bar.wide(), layer]),
            // The list is in front of it.
            text("Where do you live?"),
            self.caption("We only use it for the invoice."),
        ])
    }
}

fn tristate(on: bool) -> u8 {
    if on {
        Tristate::On as u8
    } else {
        Tristate::Off as u8
    }
}

/// All of them, with names.
pub(super) fn all(look: Look) -> [(&'static str, Spec); 5] {
    [
        ("form", look.form()),
        ("dashboard", look.dashboard()),
        ("dialog", look.dialog()),
        ("chat", look.chat()),
        ("picker", look.picker()),
    ]
}
