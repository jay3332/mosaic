// The generated parts in Slint, as its guide and its demos write them.

import { code, gone } from './code.mjs'
import { months } from './words.mjs'

const upper = (word) => word[0].toUpperCase() + word.slice(1)

/** The lines that import shared components, one for each file. */
function uses(...names) {
  const files = new Map()
  for (const name of names) {
    const file = { Signal: 'pill' }[name] ?? name.replace(/(?!^)[A-Z]/g, (c) => `-${c}`).toLowerCase()
    files.set(file, [...(files.get(file) ?? []), name].sort())
  }
  return [...files].sort(([a], [b]) => (a < b ? -1 : 1))
    .map(([file, list]) => `import { ${list.join(', ')} } from "../../shared/${file}.slint";`)
}

const theme = 'import { Theme } from "../../theme.slint";'
const from = (f, part, ...names) => `import { ${names.join(', ')} } from "${f.kebab}-${part}.slint";`

/** A tag with the status at `index`. The compiler advises against a binding to the first one, which is the default. */
const tagged = (f, index) =>
  index ? `${f.Type}Tag { status: ${f.Type}Status.${f.statuses[index][0]}; }` : `${f.Type}Tag { }`

const value = (type, x) => (type === 'string' ? `"${x}"` : `${x}`)

function tag(f) {
  const S = `${f.Type}Status`
  return code`
    ${uses('Pill', 'Signal')}

    /// How far ${f.a} is.
    export enum ${S} { ${f.statuses.map(([name]) => name).join(', ')} }

    /// The status of ${f.a} in one word.
    export component ${f.Type}Tag inherits Pill {
        in property <${S}> status;

        signal: ${f.statuses.slice(1).map(([name, signal]) => `status == ${S}.${name} ? Signal.${signal}`).join('\n    : ')}
            : Signal.${f.statuses[0][1]};
        text: ${f.statuses.slice(1).map(([name]) => `status == ${S}.${name} ? "${upper(name)}"`).join('\n    : ')}
            : "${upper(f.statuses[0][0])}";
    }
  `
}

function row(f) {
  const it = `root.${f.word}`
  const below = {
    due: `"\\{${it}.owner}, due \\{${it}.due}"`,
    more: `"\\{${it}.owner}, \\{${it}.${f.facts[0][0]}}"`,
    owner: `${it}.owner`,
  }[f.look.below]
  return code`
    ${theme}
    ${uses('BodyText', 'Caption', ...(f.look.initials ? ['Initials'] : []), 'Signal', 'SignalDot')}
    ${from(f, 'tag', `${f.Type}Status`, `${f.Type}Tag`)}

    /// What is known about ${f.a}.
    export struct ${f.Type} {
        title: string,
        owner: string,
        mark: string,
        status: ${f.Type}Status,
        amount: int,
        due: string,
        done: int,
        urgent: bool,
        ${f.facts.map(([name, type]) => `${name}: ${type},`)}
    }

    /// One ${f.text} in a list.
    export component ${f.Type}Row inherits Rectangle {
        in property <${f.Type}> ${f.word};
        in property <bool> chosen;
        callback open <=> area.clicked;

        accessible-role: button;
        accessible-label: ${f.word}.title;
        accessible-action-default => { area.clicked(); }

        background: chosen ? Theme.accent-soft : area.has-hover ? Theme.hover : transparent;
        border-radius: 6px;
        height: ${f.look.height}px;

        HorizontalLayout {
            cross-axis-alignment: center;
            padding-left: 12px;
            padding-right: 12px;
            spacing: 12px;

            ${f.look.initials ? `Initials { text: ${it}.mark; }` : gone}

            VerticalLayout {
                horizontal-stretch: 1;

                BodyText {
                    strong: root.chosen;
                    text: ${it}.title;
                }
                Caption { text: ${below}; }
            }

            if ${it}.urgent : SignalDot { signal: Signal.bad; }
            ${f.look.amount ? code`
              Caption {
                  strong: true;
                  text: ${it}.amount;
              }
            ` : gone}
            ${f.Type}Tag { status: ${it}.status; }
        }

        area := TouchArea { }
    }
  `
}

function list(f) {
  const items = f.many.word
  return code`
    ${uses('EmptyNote')}
    ${from(f, 'row', f.Type, `${f.Type}Row`)}
    ${from(f, 'tag', `${f.Type}Status`)}

    /// The ${f.many.text} that fit what somebody looks for.
    export component ${f.Type}List {
        in property <[${f.Type}]> ${items};
        in property <bool> all: true;
        in property <${f.Type}Status> only;
        in property <string> query;
        in property <int> chosen;
        callback choose(index: int);

        pure function shows(item: ${f.Type}) -> bool {
            let fits = root.all || item.status == root.only;
            return fits && item.title.to-lowercase().starts-with(root.query.to-lowercase());
        }

        VerticalLayout {
            for item[index] in root.${items} : VerticalLayout {
                if root.shows(item) : ${f.Type}Row {
                    chosen: index == root.chosen;
                    ${f.word}: item;
                    open => { root.choose(index); }
                }
            }

            if root.${items}.length == 0 : EmptyNote {
                hint: "New ones show up here.";
                title: "No ${f.many.text} yet";
            }
        }
    }
  `
}

function filters(f) {
  const S = `${f.Type}Status`
  return code`
    ${uses('FilterChip', 'SearchBox')}
    ${from(f, 'tag', S)}

    /// What somebody looks for among the ${f.many.text}.
    export component ${f.Type}Filters {
        in property <string> query;
        in property <bool> all: true;
        in property <${S}> only;
        callback search(query: string);
        callback show-all;
        callback show(status: ${S});

        VerticalLayout {
            spacing: 12px;

            SearchBox {
                edited(value) => { root.search(value); }
                hint: "Search ${f.many.text}";
                value: root.query;
            }

            HorizontalLayout {
                alignment: start;
                spacing: 8px;

                FilterChip {
                    active: root.all;
                    clicked => { root.show-all(); }
                    text: "All";
                }
                ${f.statuses.map(([name]) => code`
                  FilterChip {
                      active: !root.all && root.only == ${S}.${name};
                      clicked => { root.show(${S}.${name}); }
                      text: "${upper(name)}";
                  }
                `)}
            }
        }
    }
  `
}

function summary(f) {
  const good = f.statuses[2][0]
  const bad = f.statuses[3][0]
  return code`
    ${uses('Figure', 'Signal')}

    /// How the ${f.many.text} are doing, in three numbers.
    export component ${f.Type}Summary {
        in property <int> count;
        in property <int> ${good};
        in property <int> ${bad};

        HorizontalLayout {
            spacing: 16px;

            Figure {
                name: "${f.many.Title}";
                note: root.count > ${f.look.many} ? "more than usual" : "as many as usual";
                signal: Signal.info;
                value: root.count;
            }
            Figure {
                name: "${upper(good)}";
                note: root.${good} == root.count ? "all of them" : "\{root.count - root.${good}} to go";
                signal: root.${good} == root.count ? Signal.good : Signal.plain;
                value: "\{root.${good}} of \{root.count}";
            }
            Figure {
                name: "${upper(bad)}";
                note: root.${bad} > 0 ? "need a look" : "nothing to do";
                signal: root.${bad} > 0 ? Signal.bad : Signal.good;
                value: root.${bad};
            }
        }
    }
  `
}

function actions(f) {
  const good = f.statuses[2][0]
  return code`
    ${uses('ActionButton', 'Caption')}

    /// What can be done with ${f.a}.
    export component ${f.Type}Actions {
        in property <bool> ${good};
        callback edit;
        callback finish;
        callback remove;
        property <bool> asking;

        VerticalLayout {
            spacing: 8px;

            HorizontalLayout {
                alignment: start;
                spacing: 8px;

                ActionButton {
                    clicked => { root.edit(); }
                    text: "Edit";
                }
                ActionButton {
                    clicked => { root.finish(); }
                    enabled: !root.${good};
                    primary: true;
                    text: "Mark as ${good}";
                }
                ActionButton {
                    clicked => { root.asking = !root.asking; }
                    text: "Remove";
                }
            }

            if root.asking : HorizontalLayout {
                alignment: start;
                cross-axis-alignment: center;
                spacing: 8px;

                Caption { text: "This can't be undone."; }
                ActionButton {
                    clicked => {
                        root.asking = false;
                        root.remove();
                    }
                    text: "Remove it";
                }
            }
        }
    }
  `
}

function details(f) {
  const it = `root.${f.word}`
  const good = f.statuses[2][0]
  const other = f.friend
  const path = other && `import { ${other.Type}Status, ${other.Type}Tag } from "../${other.many.kebab}/${other.kebab}-tag.slint";`
  return code`
    ${uses('Caption', 'FactRow', 'Meter', 'Panel', 'Pill', 'Rule', 'Signal')}
    ${other ? path : gone}
    ${from(f, 'actions', `${f.Type}Actions`)}
    ${from(f, 'row', f.Type)}
    ${from(f, 'tag', `${f.Type}Status`, `${f.Type}Tag`)}

    /// All about one ${f.text}.
    export component ${f.Type}Details inherits Panel {
        in property <${f.Type}> ${f.word};
        callback edit;
        callback finish;
        callback remove;

        title: ${f.word}.title;

        HorizontalLayout {
            alignment: start;
            spacing: 8px;

            ${f.Type}Tag { status: ${it}.status; }
            if ${it}.urgent : Pill {
                signal: Signal.bad;
                text: "Urgent";
            }
        }

        VerticalLayout {
            FactRow {
                name: "Owner";
                value: ${it}.owner;
            }
            FactRow {
                name: "Due";
                value: ${it}.due;
            }
            FactRow {
                name: "Amount";
                value: ${it}.amount;
            }
            ${f.facts.map(([name]) => code`
              FactRow {
                  name: "${upper(name)}";
                  value: ${it}.${name};
              }
            `)}
        }

        ${other ? code`
          HorizontalLayout {
              alignment: start;
              cross-axis-alignment: center;
              spacing: 8px;

              Caption { text: "Its ${other.text} is"; }
              ${tagged(other, f.look.friend)}
          }

        ` : gone}
        Rule { }
        Caption { text: ${it}.done == 100 ? "All of it is done" : "\{${it}.done}% of it is done"; }
        Meter { value: ${it}.done; }

        ${f.Type}Actions {
            edit => { root.edit(); }
            finish => { root.finish(); }
            ${good}: ${it}.status == ${f.Type}Status.${good};
            remove => { root.remove(); }
        }
    }
  `
}

function editor(f) {
  const [count] = f.facts.find(([, type]) => type === 'int') ?? ['amount']
  return code`
    ${uses('ActionButton', 'CheckLine', 'CountStepper', 'EntryField', 'Panel', 'ToggleSwitch')}
    ${from(f, 'row', f.Type)}

    /// A form to change ${f.a}.
    export component ${f.Type}Editor inherits Panel {
        in property <${f.Type}> ${f.word};
        callback save(${f.word}: ${f.Type});
        callback cancel;
        property <${f.Type}> draft: ${f.word};
        property <string> wrong: draft.title == "" ? "It needs a title." : "";

        title: "Change the ${f.text}";

        EntryField {
            edited(value) => { root.draft.title = value; }
            name: "Title";
            value: root.draft.title;
            wrong: root.wrong;
        }
        EntryField {
            edited(value) => { root.draft.owner = value; }
            name: "Owner";
            value: root.draft.owner;
        }
        EntryField {
            edited(value) => { root.draft.due = value; }
            name: "Due";
            value: root.draft.due;
        }
        CountStepper {
            changed(value) => { root.draft.${count} = value; }
            high: 999;
            name: "${upper(count)}";
            value: root.draft.${count};
        }
        CheckLine {
            checked: root.draft.done == 100;
            text: "All of it is done";
            toggled(value) => { root.draft.done = value ? 100 : 0; }
        }
        ToggleSwitch {
            on: root.draft.urgent;
            text: "Urgent";
            toggled(value) => { root.draft.urgent = value; }
        }

        HorizontalLayout {
            alignment: start;
            spacing: 8px;

            ActionButton {
                clicked => { root.save(root.draft); }
                enabled: root.wrong == "";
                primary: true;
                text: "Save";
            }
            ActionButton {
                clicked => { root.cancel(); }
                text: "Cancel";
            }
        }
    }
  `
}

function history(f) {
  return code`
    ${uses('ActionButton', 'BodyText', 'Caption', 'Panel', 'Signal', 'SignalDot')}

    /// Something that happened, and when.
    struct ${f.Type}Entry {
        day: string,
        what: string,
        signal: Signal,
    }

    /// What happened to the ${f.many.text}, with the newest first.
    export component ${f.Type}History inherits Panel {
        property <[${f.Type}Entry]> entries: [
            ${f.entries.map((e) => `{ day: "${e.day}", what: "${e.what}"${e.signal === 'plain' ? '' : `, signal: Signal.${e.signal}`} },`)}
        ];
        property <bool> everything;

        title: "What happened";

        VerticalLayout {
            for entry[index] in root.entries : VerticalLayout {
                if root.everything || index < 3 : HorizontalLayout {
                    cross-axis-alignment: center;
                    height: 28px;
                    spacing: 8px;

                    SignalDot { signal: entry.signal; }
                    BodyText {
                        horizontal-stretch: 1;
                        text: entry.what;
                    }
                    Caption { text: entry.day; }
                }
            }
        }

        HorizontalLayout {
            alignment: start;

            ActionButton {
                clicked => { root.everything = !root.everything; }
                text: root.everything ? "Show less" : "Show all \{root.entries.length}";
            }
        }
    }
  `
}

function chart(f) {
  return code`
    ${uses('Caption', 'Panel', 'ValueBar')}

    /// How many ${f.many.text} there were in each month.
    export component ${f.Type}Chart inherits Panel {
        property <[int]> counts: [${f.counts.join(', ')}];
        property <[string]> names: [${f.counts.map((_, i) => `"${months[i]}"`).join(', ')}];
        property <int> chosen: -1;

        title: "${f.many.Title} by month";

        VerticalLayout {
            for count[index] in root.counts : ValueBar {
                active: index == root.chosen;
                clicked => { root.chosen = root.chosen == index ? -1 : index; }
                most: ${Math.max(...f.counts)};
                name: root.names[index];
                value: count;
            }
        }

        if root.chosen >= 0 : Caption {
            text: "\{root.counts[root.chosen]} ${f.many.text} in \{root.names[root.chosen]}";
        }
        if root.chosen < 0 : Caption { text: "Choose a month to see its number."; }
    }
  `
}

function note(f) {
  return code`
    ${theme}
    ${uses('BodyText', 'GlyphButton')}

    /// A hint for people who see the ${f.many.text} for the first time.
    export component ${f.Type}Note inherits Rectangle {
        callback close;

        background: Theme.accent-soft;
        border-radius: 8px;
        height: 44px;

        HorizontalLayout {
            cross-axis-alignment: center;
            padding-left: 12px;
            padding-right: 12px;
            spacing: 12px;

            BodyText {
                horizontal-stretch: 1;
                text: "${f.hint}";
            }
            GlyphButton {
                clicked => { root.close(); }
                glyph: "×";
                name: "Close";
            }
        }
    }
  `
}

function legend(f) {
  const what = ['nothing happened yet', 'somebody works on it', 'nothing is left to do', 'somebody has to look at it']
  return code`
    ${uses('Caption', 'Panel')}
    ${from(f, 'tag', `${f.Type}Status`, `${f.Type}Tag`)}

    /// What the words for the status of ${f.a} mean.
    export component ${f.Type}Legend inherits Panel {
        title: "What the words mean";

        ${f.statuses.map((_, i) => code`
          HorizontalLayout {
              alignment: start;
              cross-axis-alignment: center;
              spacing: 8px;

              ${tagged(f, i)}
              Caption { text: "${what[i]}"; }
          }
        `)}
    }
  `
}

function screen(f) {
  const items = f.many.word
  const good = f.statuses[2][0]
  const bad = f.statuses[3][0]
  const has = (kind) => f.kinds.includes(kind)
  const below = ['chart', 'history', 'legend'].filter(has)
  const part = (kind) => `${f.Type}${upper(kind)}`
  const S = `${f.Type}Status`
  const sampled = (s) => code`
    {
        title: "${s.title}",
        owner: "${s.owner}",
        mark: "${s.mark}",
        status: ${S}.${f.statuses[s.status][0]},
        amount: ${s.amount},
        due: "${s.due}",
        done: ${s.done},
        ${s.urgent ? 'urgent: true,' : gone}
        ${s.more.map((x, i) => `${f.facts[i][0]}: ${value(f.facts[i][1], x)},`)}
    },`
  const chosen = `root.${items}[root.chosen]`
  return code`
    import { ScrollView } from "std-widgets.slint";
    ${uses('ActionButton', 'PageBar', 'Panel')}
    ${f.kinds.filter((kind) => !['actions', 'screen'].includes(kind)).sort().map((kind) =>
      from(f, kind, ...(kind === 'row' ? [f.Type] : kind === 'tag' ? [S] : [part(kind)])))}

    /// Everything about ${f.many.text} on one page.
    export component ${f.Type}Screen {
        property <[${f.Type}]> ${items}: [
            ${f.samples.map(sampled)}
        ];
        property <bool> all: true;
        property <${S}> only;
        property <string> query;
        property <int> chosen;
        ${has('note') ? 'property <bool> hint: true;' : gone}
        ${has('editor') ? 'property <bool> editing;' : gone}

        function add() {
            root.${items}.push({
                title: "Another ${f.text}",
                owner: root.${items}[0].owner,
                mark: root.${items}[0].mark,
                status: ${S}.${f.statuses[0][0]},
                amount: root.${items}[0].amount,
                due: root.${items}[0].due,
                urgent: root.${items}[0].urgent,
                ${f.facts.map(([name]) => `${name}: root.${items}[0].${name},`)}
            });
            ${has('editor') ? `root.choose(root.${items}.length - 1);` : `root.chosen = root.${items}.length - 1;`}
        }

        ${has('editor') ? code`
          function choose(index: int) {
              root.chosen = index;
              root.editing = false;
          }
        ` : gone}

        ScrollView {
            VerticalLayout {
                alignment: start;
                padding: 24px;
                spacing: 16px;

                PageBar {
                    note: "${f.about}";
                    title: "${f.many.Title}";

                    ActionButton {
                        clicked => { root.add(); }
                        primary: true;
                        text: "New ${f.text}";
                    }
                }

                ${has('note') ? `if root.hint : ${f.Type}Note { close => { root.hint = false; } }` : gone}

                ${f.Type}Summary {
                    count: root.${items}.length;
                    ${f.bad ? `${bad}: ${f.bad};` : gone}
                    ${f.good ? `${good}: ${f.good};` : gone}
                }

                HorizontalLayout {
                    cross-axis-alignment: start;
                    spacing: 16px;

                    Panel {
                        title: "All ${f.many.text}";

                        ${f.Type}Filters {
                            all: root.all;
                            only: root.only;
                            query: root.query;
                            search(value) => { root.query = value; }
                            show-all => { root.all = true; }
                            show(status) => {
                                root.all = false;
                                root.only = status;
                            }
                        }
                        ${f.Type}List {
                            all: root.all;
                            choose(index) => { ${has('editor') ? 'root.choose(index)' : 'root.chosen = index'}; }
                            chosen: root.chosen;
                            ${items}: root.${items};
                            only: root.only;
                            query: root.query;
                        }
                    }

                    VerticalLayout {
                        width: 340px;

                        ${has('editor') ? code`
                          if root.editing && root.chosen < root.${items}.length : ${f.Type}Editor {
                              cancel => { root.editing = false; }
                              ${f.word}: ${chosen};
                              save(changed) => {
                                  ${chosen} = changed;
                                  root.editing = false;
                              }
                          }
                          if !root.editing && root.chosen < root.${items}.length : ${f.Type}Details {
                              edit => { root.editing = true; }
                              finish => { ${chosen}.status = ${S}.${good}; }
                              ${f.word}: ${chosen};
                              remove => {
                                  root.${items}.remove(root.chosen);
                                  root.chosen = 0;
                              }
                          }
                        ` : code`
                          if root.chosen < root.${items}.length : ${f.Type}Details {
                              edit => { ${chosen}.urgent = !${chosen}.urgent; }
                              finish => { ${chosen}.status = ${S}.${good}; }
                              ${f.word}: ${chosen};
                              remove => {
                                  root.${items}.remove(root.chosen);
                                  root.chosen = 0;
                              }
                          }
                        `}
                    }
                }

                ${below.length ? code`
                  HorizontalLayout {
                      cross-axis-alignment: start;
                      spacing: 16px;

                      ${below.map((kind) => `${part(kind)} { }`)}
                  }
                ` : gone}
            }
        }
    }
  `
}

const parts = { tag, row, list, filters, summary, actions, details, editor, history, chart, note, legend, screen }

function areaPage(a) {
  return code`
    import { TabStrip } from "../shared/tab-strip.slint";
    ${a.features.map((f) => `import { ${f.Type}Screen } from "${f.many.kebab}/${f.kebab}-screen.slint";`).sort()}

    /// The area ${a.Title}, with a page for each kind of thing in it.
    export component ${a.Type}Area {
        property <int> tab;

        VerticalLayout {
            TabStrip {
                changed(index) => { root.tab = index; }
                current: root.tab;
                titles: [${a.features.map((f) => `"${f.many.Title}"`).join(', ')}];
            }

            ${a.features.map((f, i) => `if root.tab == ${i} : ${f.Type}Screen { }`)}
        }
    }
  `
}

function shell(areas) {
  return code`
    import { ScrollView } from "std-widgets.slint";
    import { Theme } from "theme.slint";
    import { PanelTitle } from "shared/panel-title.slint";
    import { SideEntry } from "shared/side-entry.slint";
    ${areas.map((a) => `import { ${a.Type}Area } from "${a.kebab}/${a.kebab}-area.slint";`).sort()}

    /// The whole window: the areas at the side, and the chosen one beside them.
    export component Shell inherits Rectangle {
        property <int> area;

        background: Theme.surface;

        HorizontalLayout {
            Rectangle {
                background: Theme.surface-sunken;
                width: 200px;

                VerticalLayout {
                    padding: 12px;
                    padding-right: 13px;
                    spacing: 12px;

                    PanelTitle { text: "Ledger"; }

                    ScrollView {
                        VerticalLayout {
                            alignment: start;

                            ${areas.map((a, i) => code`
                              SideEntry {
                                  active: root.area == ${i};
                                  clicked => { root.area = ${i}; }
                                  count: ${a.features.length};
                                  name: "${a.Title}";
                              }
                            `)}
                        }
                    }
                }

                Rectangle {
                    background: Theme.line;
                    width: 1px;
                    x: parent.width - self.width;
                }
            }

            ${areas.map((a, i) => `if root.area == ${i} : ${a.Type}Area { horizontal-stretch: 1; }`)}
        }
    }
  `
}

const window = code`
  import { Shell } from "shell.slint";

  /// A program for the work of an office, to measure how the tools do with many files.
  export component AppWindow inherits Window {
      default-font-family: "DejaVu Sans";
      min-height: 800px;
      min-width: 1200px;
      title: "Ledger";

      Shell { }
  }
`

const project = `{
    "edition": "1.19",
    "main": "ui/app-window.slint"
}`

// `release` is that of Slint's template, with the same features. `small` with `least` has as little as Slint can do with, for size alone:
// it is the way of bench/native that gives the smallest program.
const cargo = code`
  [package]
  name = "ledger"
  version = "1.0.0"
  edition = "2024"
  publish = false

  [features]
  default = ["slint/default"]
  least = ["slint/std", "slint/compat-1-2", "slint/renderer-software", "slint/backend-winit-x11"]

  [dependencies]
  slint = { version = "=1.19.1", default-features = false }

  [build-dependencies]
  slint-build = "=1.19.1"

  [profile.release]
  codegen-units = 1
  lto = true

  [profile.small]
  inherits = "release"
  opt-level = "z"
  panic = "abort"
  strip = true

  [workspace]
`

const build = code`
  fn main() {
      slint_build::compile(".").unwrap();
  }
`

const main = code`
  slint::include_modules!();

  fn main() -> Result<(), slint::PlatformError> {
      AppWindow::new()?.run()
  }
`

/** All files that aren't the same in every project: path to text. */
export function slint({ areas }) {
  const files = new Map([
    ['Cargo.toml', cargo],
    ['build.rs', build],
    ['slint-project.json', project],
    ['src/main.rs', main],
    ['ui/app-window.slint', window],
    ['ui/shell.slint', shell(areas)],
  ])
  for (const a of areas) {
    files.set(`ui/${a.kebab}/${a.kebab}-area.slint`, areaPage(a))
    for (const f of a.features) {
      for (const kind of f.kinds) files.set(`ui/${a.kebab}/${f.many.kebab}/${f.kebab}-${kind}.slint`, parts[kind](f))
    }
  }
  return files
}
