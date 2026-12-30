//! Parts of a program that ask the system for something: secrets, gamepads, speech, places, messages, windows and their menus.
//!
//! The test gives them the stand-ins of `std.test`, and the steps say what the system does. What the names of these mean stands in
//! `std/core`, and nobody predicts it here, as for everything in [`super::scenery`].

use super::Gen;
use super::scenery::{Kind, Scene};

/// All of them, each with whether it is only about sizes.
pub(super) const KINDS: &[Kind] = &[
    (Gen::kept, false),
    (Gen::played, false),
    (Gen::played_as_keys, true),
    (Gen::read_aloud, false),
    (Gen::followed, false),
    (Gen::answered, false),
    (Gen::barred, false),
    (Gen::windowed, false),
];

impl Gen {
    /// Prints all of the text, in lines only where it is known what fits beside each other.
    pub(super) fn text_step(&self) -> String {
        match self.set.measures {
            true => "print(view.text.lines().join(\" | \"))".into(),
            false => "print(view.text.words().join(\" \"))".into(),
        }
    }

    /// Some of these steps, in any order.
    pub(super) fn steps(
        &mut self,
        least: usize,
        most: usize,
        all: &[String],
        after: &str,
    ) -> Vec<String> {
        let mut steps = Vec::new();
        for _ in 0..self.rng.below(most - least + 1) + least {
            steps.push(self.rng.pick(all).clone());
            if !after.is_empty() {
                steps.push(after.to_owned());
            }
        }
        steps
    }

    /// `secrets`, in a place that fails now and then.
    fn kept(&mut self, name: &str) -> Scene {
        let [value, count, set, removed, same] = [(); 5].map(|()| self.text_name());
        let key = self.one_of(&["a", "é", "b c"]);
        // Two calls at the same time, or one after the other.
        let both = match self.chance(50) {
            true => format!(
                "let (a, b) = await (secrets.get(\"{key}\"), secrets.get(\"other\"))\n        \
                 print(\"{same} ${{said(a)}} ${{said(b)}}\")"
            ),
            false => format!(
                "let a = await secrets.get(\"other\")\n        print(\"{same} ${{said(a)}}\")"
            ),
        };
        let items = vec![format!(
            "component {name} {{\n  consume secrets\n  state {value} = \"?\"\n  state {count} = 0\n  \
             func said(found: Result<string?, SecretError>) -> string = match found {{\n    case ok(text) => text ?? \"nothing\"\n    \
             case error(why) => \"no: ${{why.message}}\"\n  }}\n  \
             mount {{ {value} = said(await secrets.get(\"{key}\")) }}\n  Column {{\n    \
             Button(\n      on click {{\n        {count} += 1\n        let done = await secrets.set(\"{key}\", \"{set} ${count}\")\n        \
             print(\"{set} ${{done == .ok}}\")\n        {value} = said(await secrets.get(\"{key}\"))\n      }},\n    ) {{ \"{set}\" }}\n    \
             Button(\n      on click {{\n        let _ = await secrets.remove(\"{key}\")\n        {value} = said(await secrets.get(\"{key}\"))\n      }},\n    ) {{ \"{removed}\" }}\n    \
             Button(\n      on click {{\n        {both}\n      }},\n    ) {{ \"{same}\" }}\n    \
             Text(\"{count} ${value}\", id: \"{value}\")\n  }}\n}}"
        )];
        let mut all: Vec<String> = [&set, &set, &removed, &same]
            .map(|label| format!("view.find(.button, \"{label}\").click()"))
            .into();
        let why = self.one_of(&[".locked", ".unsupported", ".refused", ".failed(\"full\")"]);
        all.push(format!("secrets.fail({why})"));
        all.push("secrets.fail(none)".into());
        let after = format!("print(view.by_id(\"{value}\").text)");
        let mut steps = self.steps(3, 8, &all, &after);
        steps.push("print(json.encode(secrets.values))".into());
        let kept = match self.chance(50) {
            true => format!("kept: [\"{key}\": \"kept\", \"other\": \"x\"]"),
            false => String::new(),
        };
        Scene {
            given: vec![("secrets", format!("TestSecrets({kept})"))],
            items,
            steps,
        }
    }

    /// What a gamepad does that a program reads, or hears of. The window can go to the back meanwhile.
    fn played(&mut self, name: &str) -> Scene {
        let [heard, seen, off] = [(); 3].map(|()| self.text_name());
        let button = self.one_of(&[".south", ".left_shoulder", ".left_trigger", ".menu"]);
        let items = vec![format!(
            "component {name} {{\n  consume gamepad, clock\n  state {heard}: List<string> = []\n  state {seen} = 0\n  state {off} = false\n  \
             mount {{ await gamepad.listen(press => {heard}.push(\"${{press.pad}} ${{press.button.name}}\")) }}\n  \
             mount {{\n    while true {{\n      await clock.sleep(100ms)\n      let pad = gamepad.read()\n      \
             if pad.holds({button}) || pad.left.x > 0.5 {{ {seen} += 1 }}\n    }}\n  }}\n  Column {{\n    \
             for pad in gamepad.pads key pad.number {{ Text(\"{heard} ${{pad.number}} ${{pad.name}} ${{pad.sign({button})}}\") }}\n    \
             if !{off} {{ Text(gamepad.problem?.message ?? \"{off} fine\") }}\n    \
             Button(on click => {off} = !{off}) {{ \"{off}\" }}\n    Text(\"${{{heard}.join(\" \")}} / ${seen}\", id: \"{heard}\")\n  }}\n}}"
        )];
        let mut all = self.pad_steps();
        all.extend([
            format!("view.find(.button, \"{off}\").click()"),
            "clock.advance(100ms)".into(),
            "clock.advance(350ms)".into(),
            "view.hide()".into(),
            "view.show()".into(),
            self.text_step(),
        ]);
        let after =
            format!("if view.has(.button, \"{off}\") {{ print(view.by_id(\"{heard}\").text) }}");
        let mut steps = self.steps(5, 14, &all, &after);
        // What comes after this scene wants to see something.
        steps.push("view.show()".into());
        steps.push("print(json.encode(gamepad.rumbles.count))".into());
        Scene {
            given: vec![("gamepad", "TestGamepad(sleep: clock.sleep)".into())],
            items,
            steps,
        }
    }

    /// What is done with a gamepad, whose stand-in is called `gamepad`.
    fn pad_steps(&mut self) -> Vec<String> {
        const BUTTONS: &[&str] = &[
            ".south",
            ".east",
            ".up",
            ".down",
            ".left",
            ".right",
            ".left_shoulder",
            ".right_shoulder",
            ".left_trigger",
            ".menu",
        ];
        let kind = self.one_of(&[".xbox", ".playstation", ".nintendo", ".other"]);
        let (a, b) = (self.one_of(BUTTONS), self.one_of(BUTTONS));
        let pad = self.rng.below(2) + 1;
        let tilt = self.one_of(&["1, 0", "-1, 0", "0, 1", "0.2, -0.9", "0.1, 0.1", "0.45, 0"]);
        vec![
            format!("gamepad.press({a}, pad: {pad})"),
            format!("gamepad.press({b})"),
            format!("gamepad.hold({a}, pad: {pad})"),
            format!("gamepad.let_go_of({a}, pad: {pad})"),
            format!("gamepad.tilt(left: float2({tilt}))"),
            "gamepad.tilt(left: float2(0, 0))".into(),
            format!("gamepad.pull(right: 0.{})", self.rng.below(9) + 1),
            format!("print(\"pad ${{gamepad.connect(\"Pad {pad}\", kind: {kind})}}\")"),
            format!("gamepad.disconnect({pad})"),
            format!("gamepad.rumble(strong: 0.{pad})"),
            format!(
                "gamepad.fail({})",
                self.one_of(&[".refused", ".unsupported"])
            ),
        ]
    }

    /// A gamepad that does what the keys do: it goes from view to view, by where they are.
    fn played_as_keys(&mut self, name: &str) -> Scene {
        let [a, b, c, open, inside] = [(); 5].map(|()| self.text_name());
        let modal = self.chance(50);
        let used = self.one_of(&[".right", ".left", ".enter"]);
        let button = |label: &str| {
            format!(
                "Button(on click => print(\"{label}\"), on focus => print(\"{label} focus\")) {{ \"{label}\" }}"
            )
        };
        let items = vec![format!(
            "component {name} {{\n  consume gamepad\n  state {open} = false\n  mount {{ await gamepad.as_keys() }}\n  Column(gap: space.sm) {{\n    \
             {}\n    Row(gap: space.sm) {{\n      {}\n      Button(on click => {open} = !{open}) {{ \"{open}\" }}\n    }}\n    \
             Box(\n      width: 100px,\n      height: 20px,\n      focusable: true,\n      label: \"{b}\",\n      on key(k) {{\n        \
             print(\"{b} ${{k.named.name}} ${{k.repeated}}\")\n        return k.named == {used}\n      }},\n    )\n    \
             if {open} {{\n      Layer(modal: {modal}, on dismiss {{ print(\"{open} closes\"); {open} = false }}) {{ {} }}\n    }}\n  }}\n}}",
            button(&a),
            button(&c),
            button(&inside),
        )];
        let mut all = self.pad_steps();
        for key in [
            ".down", ".down", ".up", ".left", ".right", ".south", ".south", ".east",
        ] {
            all.push(format!("gamepad.press({key})"));
        }
        all.push("clock.advance(450ms)".into());
        all.push("clock.advance(1s)".into());
        let mut steps = self.steps(6, 16, &all, "");
        steps.push("print(\"back ${gamepad.backs}\")".into());
        Scene {
            given: vec![("gamepad", "TestGamepad(sleep: clock.sleep)".into())],
            items,
            steps,
        }
    }

    /// Texts that are read aloud one after the other, by components that go away in the middle.
    fn read_aloud(&mut self, name: &str) -> Scene {
        let reader = self.type_name();
        let [text, count, some, more, cut] = [(); 5].map(|()| self.text_name());
        let limit = self.rng.below(5) + 1;
        let items = vec![
            // A list has a member of this name, so the import isn't added by itself.
            "import std.tasks.{first}".to_owned(),
            format!(
                "component {reader} {{\n  property {text}: string\n  event done(said: string)\n  consume speech\n  mount {{\n    \
                 defer print(\"{text} ${text} is over\")\n    let result = await speech.say({text}, language: \"en-GB\")\n    \
                 done(match result {{\n      case ok => \"read\"\n      case error(why) => \"${{why.message}}\"\n    }})\n  }}\n  Text({text})\n}}"
            ),
            format!(
                "component {name} {{\n  consume speech, clock\n  state {some} = [1]\n  state {count} = 1\n  Column {{\n    \
                 for n in {some} key n {{ {reader}(\"{text} $n\", on done(said) {{ print(\"$n $said\"); {some} = {some}.filter(m => m != n) }}) }}\n    \
                 Button(on click {{ {count} += 1; {some}.push({count}) }}) {{ \"{more}\" }}\n    \
                 Button(on click => {some} = {some}.drop(1)) {{ \"{some}\" }}\n    \
                 Button(\n      on click {{\n        let is_read = await first(\n          async () => (await speech.say(\"{cut}\")) == .ok,\n          async () => {{\n            await clock.sleep({limit}s)\n            return false\n          }},\n        )\n        \
                 print(\"{cut} $is_read\")\n      }},\n    ) {{ \"{cut}\" }}\n  }}\n}}"
            ),
        ];
        let mut all: Vec<String> = [&more, &more, &some, &cut]
            .map(|label| format!("view.find(.button, \"{label}\").click()"))
            .into();
        all.extend(["speech.finish()", "speech.finish()", "clock.advance(3s)"].map(str::to_owned));
        let mut steps = self.steps(4, 12, &all, "print(speech.now ?? \"silent\")");
        steps.push("print(speech.said.join(\" | \"))".into());
        let given = match self.rng.below(6) {
            0 => "TestSpeech()".to_owned(),
            1 => format!(
                "TestSpeech(fails: {})",
                self.one_of(&[".refused", ".no_voice", ".unsupported"])
            ),
            _ => "TestSpeech(waits: true)".to_owned(),
        };
        Scene {
            given: vec![("speech", given)],
            items,
            steps,
        }
    }

    /// Where the device is, asked once and followed.
    fn followed(&mut self, name: &str) -> Scene {
        let follower = self.type_name();
        let [once, on, moves] = [(); 3].map(|()| self.text_name());
        let precision = self.one_of(&["", ".exact, ", "precision: .rough, "]);
        let items = vec![
            format!(
                "component {follower} {{\n  consume location\n  state {moves} = 0\n  state why = \"\"\n  mount {{\n    \
                 let problem = await location.follow({precision}moved: place => {{\n      {moves} += 1\n      \
                 print(\"{moves} ${{place.latitude}} ${{place.longitude}} ${{place.accuracy}}\")\n    }})\n    why = \"${{problem.message}}\"\n  }}\n  \
                 Text(\"{moves} ${moves} $why\", id: \"{moves}\")\n}}"
            ),
            format!(
                "component {name} {{\n  consume location\n  state {on} = {}\n  Column {{\n    if {on} {{ {follower}() }}\n    \
                 Button(on click => {on} = !{on}) {{ \"{on}\" }}\n    Button(\n      on click {{\n        \
                 print(match await location.now() {{\n          case ok(place) => \"{once} ${{place.latitude}} ${{place.accuracy}}\"\n          \
                 case error(why) => \"{once} ${{why.message}}\"\n        }})\n      }},\n    ) {{ \"{once}\" }}\n  }}\n}}",
                self.chance(50)
            ),
        ];
        let mut all: Vec<String> = [&once, &once, &on]
            .map(|label| format!("view.find(.button, \"{label}\").click()"))
            .into();
        let why = self.one_of(&[".refused", ".unsupported", ".unavailable", ".unavailable"]);
        all.extend([
            format!("location.move({}.5, -2.25)", self.rng.below(80)),
            format!(
                "location.move(1.5, {}.0, accuracy: 3.0)",
                self.rng.below(80)
            ),
            format!("location.fail({why})"),
            "clock.advance(5s)".into(),
            "clock.advance(31s)".into(),
        ]);
        let after = format!(
            "print(\"${{location.is_wanted}} ${{if view.has(.button, \"{on}\") {{ view.text.contains(\"{moves}\") }} else {{ false }}}}\")"
        );
        let mut steps = self.steps(4, 12, &all, &after);
        steps.push(self.text_step());
        // The place says when it was measured, so both have the same clock.
        Scene {
            given: vec![("location", "TestLocation()".into())],
            items,
            steps,
        }
    }

    /// Messages of the system with buttons, some of them planned, and their answers.
    fn answered(&mut self, name: &str) -> Scene {
        let [ask, plan, back, count] = [(); 4].map(|()| self.text_name());
        let id = match self.chance(50) {
            true => format!(", id: \"{ask}\""),
            false => String::new(),
        };
        let time = self.rng.below(5) + 1;
        let items = vec![format!(
            "component {name} {{\n  consume notifications, clock\n  state {count} = 0\n  Column {{\n    Button(\n      on click {{\n        \
             {count} += 1\n        let own = {count}\n        \
             let answer = await notifications.ask(\"{ask} $own\", text: \"{back}\", buttons: [\"yes\", \"no\"]{id})\n        \
             print(match answer {{\n          case opened => \"$own opened\"\n          case button(at) => \"$own button $at\"\n          \
             case closed => \"$own closed\"\n          case refused => \"$own refused\"\n        }})\n      }},\n    ) {{ \"{ask}\" }}\n    \
             Button(\n      on click {{\n        {count} += 1\n        \
             let how = await notifications.schedule(\"{plan} ${count}\", at: clock.now() + {time}s, id: \"{plan}${{{count} % 2}}\")\n        \
             print(\"{plan} ${{how.name}}\")\n      }},\n    ) {{ \"{plan}\" }}\n    \
             Button(on click {{ notifications.withdraw(\"{ask}\"); notifications.withdraw(\"{plan}0\") }}) {{ \"{back}\" }}\n  }}\n}}"
        )];
        let mut all: Vec<String> = [&ask, &ask, &plan, &back]
            .map(|label| format!("view.find(.button, \"{label}\").click()"))
            .into();
        let answer = |what: &str| {
            format!("if !notifications.open.is_empty {{ notifications.answer({what}) }}")
        };
        all.extend([".button(0)", ".button(1)", ".opened", ".closed"].map(answer));
        all.push("clock.advance(2s)".into());
        all.push("clock.advance(5s)".into());
        let after = "print(json.encode(notifications.open.map(m => m.text)))";
        let mut steps = self.steps(4, 12, &all, after);
        steps.push("print(json.encode(notifications.shown))".into());
        let given = match self.chance(15) {
            true => "TestNotifications(allowed: false)".to_owned(),
            false => "TestNotifications(until: clock.until)".to_owned(),
        };
        Scene {
            given: vec![("notifications", given)],
            items,
            steps,
        }
    }

    /// A `MenuBar` with menus in menus, whose commands are off now and then, beside a field that types some of their letters.
    fn barred(&mut self, name: &str) -> Scene {
        let [first, second, inner, count, off, field] = [(); 6].map(|()| self.text_name());
        let [one, two, three, four] = [(); 4].map(|()| self.text_name());
        let letters = ["j", "l", "m"];
        let [a, b, c] = [(); 3].map(|()| *self.rng.pick(&letters));
        let group = self.one_of(&["", ", group: \"x\""]);
        let settings = match self.chance(50) {
            true => format!(
                ", settings: Command(\"{four}\", keys: Shortcut(\",\"), run: () => print(\"{four}\"))"
            ),
            false => String::new(),
        };
        let more = match self.chance(60) {
            true => format!(
                ", menus: [BarMenu(\"{inner}\", [Command(\"{three} ${count}\", keys: Shortcut(\"{c}\"), run: () => print(\"{three}\"))])]"
            ),
            false => String::new(),
        };
        let items = vec![format!(
            "component {name} {{\n  state {count} = 0\n  state {off} = false\n  state {field} = \"\"\n  Column {{\n    MenuBar(\n      menus: [\n        \
             BarMenu(\"{first}\", [\n          Command(\"{one}\", keys: Shortcut(\"{a}\"), disabled: {off}, run: () => {count} += 1),\n          \
             Command(\"{two}\"{group}, keys: Shortcut(\"{b}\", shift: true), run: () => {off} = !{off}),\n        ]{more}),\n        \
             BarMenu(\"{second}\", if {off} {{ [] }} else {{ [Command(\"{second} it\", run: () => print(\"{second}\"))] }}),\n      ]{settings},\n    )\n    \
             TextInput({field}, label: \"{field}\", on change(text) => {field} = text)\n    \
             Text(\"${count} ${off} ${field}\", id: \"{count}\")\n  }}\n}}"
        )];
        let mut all = Vec::new();
        for label in [
            &first,
            &first,
            &second,
            &inner,
            &one,
            &two,
            &format!("{second} it"),
            &four,
        ] {
            for does in ["click", "hover"] {
                all.push(format!(
                    "if view.has(.menu_item, \"{label}\") && !view.find(.menu_item, \"{label}\").disabled {{ view.find(.menu_item, \"{label}\").{does}() }}"
                ));
            }
        }
        for key in [
            ".down", ".down", ".up", ".left", ".right", ".right", ".enter", ".escape", ".home",
            ".end", ".tab",
        ] {
            all.push(format!("view.press({key})"));
        }
        // On a page, this key is for the menus of the browser.
        if self.set.measures {
            all.push("view.press(.f10)".into());
        }
        for letter in [a, b, c, ","] {
            all.push(format!("view.shortcut(\"{letter}\")"));
        }
        all.push(format!("view.shortcut(\"{b}\", shift: true)"));
        all.push(format!("if view.has(.text_field, \"{field}\") {{ view.find(.text_field, \"{field}\").focus() }}"));
        all.push("clock.advance(300ms)".into());
        let after = "print(\"${view.find_all(.menu_item).map(m => \"${m.label}${if m.focused { \"*\" } else { \"\" }}\").join(\" | \")}\")";
        let mut steps = self.steps(5, 14, &all, after);
        steps.push(self.text_step());
        Scene {
            items,
            steps,
            ..Scene::default()
        }
    }

    /// What a window is asked for: the whole screen, a question before it closes, and what a screen reader says.
    fn windowed(&mut self, name: &str) -> Scene {
        let awake = self.type_name();
        let [full, asks, say, on] = [(); 4].map(|()| self.text_name());
        let urgent = self.chance(30);
        let items = vec![
            format!(
                "component {awake} {{\n  consume window\n  mount {{\n    defer print(\"{on} is over\")\n    print(\"{on} ${{(await window.keep_awake()).name}}\")\n  }}\n}}"
            ),
            format!(
                "component {name} {{\n  consume window\n  state {asks} = 0\n  state {on} = false\n  \
                 watch window.full_screen {{ print(\"{full} is ${{window.full_screen}}\") }}\n  watch window.active {{ print(\"{name} ${{window.active}}\") }}\n  \
                 Column {{\n    if {on} {{ {awake}() }}\n    \
                 Button(on click => print(\"{full} ${{await window.set_full_screen(!window.full_screen)}}\")) {{ \"{full}\" }}\n    \
                 Button(on click => print(\"{say} ${{window.announce(\"{say} ${asks}\", urgent: {urgent})}}\")) {{ \"{say}\" }}\n    \
                 Button(on click => {on} = !{on}) {{ \"{on}\" }}\n    \
                 if {on} {{ {name}Asks(on asked => {asks} += 1) }}\n    Text(\"${asks} ${{window.full_screen}}\", id: \"{asks}\")\n  }}\n}}"
            ),
            format!(
                "component {name}Asks {{\n  event asked()\n  consume window\n  mount {{\n    while true {{\n      await window.closing()\n      asked()\n    }}\n  }}\n}}"
            ),
        ];
        let mut all: Vec<String> = [&full, &full, &say, &on, &on]
            .map(|label| format!("view.find(.button, \"{label}\").click()"))
            .into();
        all.push(format!(
            "if view.text.contains(\"{on}\") {{ view.hide()\nview.show() }}"
        ));
        // Without the question, nothing would be there for the next steps.
        let mut steps = self.steps(4, 10, &all, &format!("print(view.by_id(\"{asks}\").text)"));
        steps.push("print(view.announced.join(\" | \"))".into());
        Scene {
            items,
            steps,
            ..Scene::default()
        }
    }
}
