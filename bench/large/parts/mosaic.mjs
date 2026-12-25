// The generated parts in Mosaic: what somebody would write by hand with the shared components.

import { code, gone } from './code.mjs'
import { months } from './words.mjs'

const shared = (...names) =>
  [...names].sort().map((name) => {
    const file = { Signal: 'pill' }[name] ?? name.replace(/(?!^)[A-Z]/g, (c) => `_${c}`).toLowerCase()
    return [file, name]
  })

/** The lines that import shared components, one for each file. */
function uses(...names) {
  const files = new Map()
  for (const [file, name] of shared(...names)) files.set(file, [...(files.get(file) ?? []), name])
  return [...files].sort(([a], [b]) => (a < b ? -1 : 1)).map(([file, list]) => `import shared.${file}.{${list.join(', ')}}`)
}

/** All imports of a file, in the order that `mosaic fmt` puts them. */
const imports = (...lines) => lines.flat().sort()

/** A call in one line if it fits, else with a line for each argument, as `mosaic fmt` does it. */
function call(depth, name, ...args) {
  const line = `${name}(${args.join(', ')})`
  return depth + line.length <= 110 ? line : [`${name}(`, ...args.map((arg) => `  ${arg},`), ')']
}

/** A list of texts as an argument, in one line or broken as `mosaic fmt` does it: short ones stay together. */
function names(depth, name, list) {
  const texts = list.map((text) => `"${text}"`)
  const line = texts.join(', ')
  if (depth + name.length + line.length + 5 <= 110) return `${name}: [${line}]`
  const lines = texts.every((text) => text.length <= 14) ? [line] : texts
  return `${name}: [\n${lines.map((text) => `    ${text},`).join('\n')}\n  ]`
}

const folder = (f) => `${f.area.snake}.${f.many.snake}`
const from = (f, part, ...names) => `import ${folder(f)}.${f.snake}_${part}.{${names.join(', ')}}`

const value = (type, x) => (type === 'string' ? `"${x}"` : `${x}`)

function tag(f) {
  return code`
    import shared.pill.{Pill, Signal}

    /// How far ${f.a} is.
    export enum ${f.Type}Status { ${f.statuses.map(([name]) => `case ${name}`).join('  ')} }

    /// The status of ${f.a} in one word.
    export component ${f.Type}Tag {
      property status: ${f.Type}Status

      computed name = match status {
        ${f.statuses.map(([name]) => `case ${name} => "${name[0].toUpperCase()}${name.slice(1)}"`)}
      }
      computed signal: Signal = match status {
        ${f.statuses.map(([name, signal]) => `case ${name} => .${signal}`)}
      }

      Pill(name, signal: signal)
    }
  `
}

function row(f) {
  const it = f.word
  const below = {
    due: `"#{${it}.owner}, due #{${it}.due}"`,
    more: `"#{${it}.owner}, #{${it}.${f.facts[0][0]}}"`,
    owner: `${it}.owner`,
  }[f.look.below]
  return code`
    ${imports(uses('BodyText', 'Caption', ...(f.look.initials ? ['Initials'] : []), 'SignalDot'), from(f, 'tag', `${f.Type}Status`, `${f.Type}Tag`))}

    /// What is known about ${f.a}.
    export struct ${f.Type} {
      title: string
      owner: string
      mark: string
      status: ${f.Type}Status
      amount: int
      due: string
      done: int
      urgent: bool = false
      ${f.facts.map(([name, type]) => `${name}: ${type}`)}
    }

    /// One ${f.text} in a list.
    export component ${f.Type}Row {
      property ${it}: ${f.Type}
      property chosen: bool = false
      event open()

      Row(
        width: .fill,
        height: ${f.look.height}px,
        pad_x: space.md,
        gap: space.md,
        radius: radius.sm,
        background: if chosen { color.accent_soft } else { .clear },
        label: ${it}.title,
        on click => open(),
        when hovered && !chosen { set background = color.hover },
      ) {
        ${f.look.initials ? `Initials(${it}.mark)` : gone}
        Column(fill: true) {
          BodyText(${it}.title, strong: chosen)
          Caption(${below})
        }
        if ${it}.urgent { SignalDot(.bad) }
        ${f.look.amount ? `Caption("#{${it}.amount}", strong: true)` : gone}
        ${f.Type}Tag(${it}.status)
      }
    }
  `
}

function list(f) {
  const it = f.word
  return code`
    ${imports(uses('EmptyNote'), from(f, 'row', f.Type, `${f.Type}Row`), from(f, 'tag', `${f.Type}Status`))}

    /// The ${f.many.text} that fit what somebody looks for.
    export component ${f.Type}List {
      property ${f.many.word}: List<${f.Type}>
      property only: ${f.Type}Status? = none
      property query: string = ""
      property chosen: int
      event choose(index: int)

      func shows(${it}: ${f.Type}) -> bool {
        let fits = only == none || ${it}.status == only
        return fits && ${it}.title.lower().starts_with(query.lower())
      }

      Column(width: .fill) {
        for (index, ${it}) in ${f.many.word}.enumerated() {
          if shows(${it}) {
            ${f.Type}Row(${it}: ${it}, chosen: index == chosen, on open => choose(index))
          }
        }
        if ${f.many.word}.is_empty {
          EmptyNote(title: "No ${f.many.text} yet", hint: "New ones show up here.")
        }
      }
    }
  `
}

function filters(f) {
  return code`
    ${imports(uses('FilterChip', 'SearchBox'), from(f, 'tag', `${f.Type}Status`))}

    /// What somebody looks for among the ${f.many.text}.
    export component ${f.Type}Filters {
      property query: string
      property only: ${f.Type}Status? = none
      event search(query: string)
      event show(status: ${f.Type}Status?)

      Column(width: .fill, gap: space.md) {
        SearchBox(hint: "Search ${f.many.text}", value: query, on edited(value) => search(value))
        Row(gap: space.sm) {
          FilterChip("All", active: only == none, on clicked => show(none))
          ${f.statuses.map(([name]) => `FilterChip("${name[0].toUpperCase()}${name.slice(1)}", active: only == .${name}, on clicked => show(.${name}))`)}
        }
      }
    }
  `
}

function summary(f) {
  const good = f.statuses[2][0]
  const bad = f.statuses[3][0]
  return code`
    ${uses('Figure')}

    /// How the ${f.many.text} are doing, in three numbers.
    export component ${f.Type}Summary {
      property count: int
      property ${good}: int
      property ${bad}: int

      Row(width: .fill, gap: space.lg) {
        Figure(
          name: "${f.many.Title}",
          value: "$count",
          note: if count > ${f.look.many} { "more than usual" } else { "as many as usual" },
          signal: .info,
        )
        Figure(
          name: "${good[0].toUpperCase()}${good.slice(1)}",
          value: "$${good} of $count",
          note: if ${good} == count { "all of them" } else { "#{count - ${good}} to go" },
          signal: if ${good} == count { .good } else { .plain },
        )
        Figure(
          name: "${bad[0].toUpperCase()}${bad.slice(1)}",
          value: "$${bad}",
          note: if ${bad} > 0 { "need a look" } else { "nothing to do" },
          signal: if ${bad} > 0 { .bad } else { .good },
        )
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
      property ${good}: bool
      event edit()
      event finish()
      event remove()
      state asking = false

      Column(width: .fill, gap: space.sm) {
        Row(gap: space.sm) {
          ActionButton("Edit", on clicked => edit())
          ActionButton("Mark as ${good}", primary: true, enabled: !${good}, on clicked => finish())
          ActionButton("Remove", on clicked => asking = !asking)
        }
        if asking {
          Row(gap: space.sm) {
            Caption("This can't be undone.")
            ActionButton(
              "Remove it",
              on clicked {
                asking = false
                remove()
              },
            )
          }
        }
      }
    }
  `
}

function details(f) {
  const it = f.word
  const good = f.statuses[2][0]
  const other = f.friend
  return code`
    ${imports(
      uses('Caption', 'FactRow', 'Meter', 'Panel', 'Pill', 'Rule'),
      other ? from(other, 'tag', `${other.Type}Tag`) : [],
      from(f, 'actions', `${f.Type}Actions`),
      from(f, 'row', f.Type),
      from(f, 'tag', `${f.Type}Tag`),
    )}

    /// All about one ${f.text}.
    export component ${f.Type}Details {
      property ${it}: ${f.Type}
      event edit()
      event finish()
      event remove()

      Panel(title: ${it}.title) {
        Row(gap: space.sm) {
          ${f.Type}Tag(${it}.status)
          if ${it}.urgent { Pill("Urgent", signal: .bad) }
        }
        Column(width: .fill) {
          FactRow(name: "Owner", value: ${it}.owner)
          FactRow(name: "Due", value: ${it}.due)
          FactRow(name: "Amount", value: "#{${it}.amount}")
          ${f.facts.map(([name, type]) => `FactRow(name: "${name[0].toUpperCase()}${name.slice(1)}", value: ${type === 'string' ? `${it}.${name}` : `"#{${it}.${name}}"`})`)}
        }
        ${other ? code`
          Row(gap: space.sm) {
            Caption("Its ${other.text} is")
            ${other.Type}Tag(.${other.statuses[f.look.friend][0]})
          }
        ` : gone}
        Rule()
        Caption(if ${it}.done == 100 { "All of it is done" } else { "#{${it}.done}% of it is done" })
        Meter(${it}.done)
        ${call(4, `${f.Type}Actions`, `${good}: ${it}.status == .${good}`, 'on edit => edit()', 'on finish => finish()', 'on remove => remove()')}
      }
    }
  `
}

function editor(f) {
  const it = f.word
  const [count] = f.facts.find(([, type]) => type === 'int') ?? ['amount']
  return code`
    ${imports(uses('ActionButton', 'CheckLine', 'CountStepper', 'EntryField', 'Panel', 'ToggleSwitch'), from(f, 'row', f.Type))}

    /// A form to change ${f.a}.
    export component ${f.Type}Editor {
      property ${it}: ${f.Type}
      event save(${it}: ${f.Type})
      event cancel()
      state draft = ${it}

      computed wrong = if draft.title == "" { "It needs a title." } else { "" }

      Panel(title: "Change the ${f.text}") {
        ${call(4, 'EntryField', 'name: "Title"', 'value: draft.title', 'wrong: wrong', 'on edited(value) => draft.title = value')}
        EntryField(name: "Owner", value: draft.owner, on edited(value) => draft.owner = value)
        EntryField(name: "Due", value: draft.due, on edited(value) => draft.due = value)
        ${call(4, 'CountStepper', `name: "${count[0].toUpperCase()}${count.slice(1)}"`, `value: draft.${count}`, 'high: 999', `on changed(value) => draft.${count} = value`)}
        CheckLine(
          "All of it is done",
          checked: draft.done == 100,
          on toggled(value) => draft.done = if value { 100 } else { 0 },
        )
        ToggleSwitch("Urgent", on: draft.urgent, on toggled(value) => draft.urgent = value)
        Row(gap: space.sm) {
          ActionButton("Save", primary: true, enabled: wrong == "", on clicked => save(draft))
          ActionButton("Cancel", on clicked => cancel())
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
      day: string
      what: string
      signal: Signal = .plain
    }

    /// What happened to the ${f.many.text}, with the newest first.
    export component ${f.Type}History {
      state entries = [
        ${f.entries.map((e) => `${f.Type}Entry(day: "${e.day}", what: "${e.what}"${e.signal === 'plain' ? '' : `, signal: .${e.signal}`}),`)}
      ]
      state everything = false

      Panel(title: "What happened") {
        Column(width: .fill) {
          for (index, entry) in entries.enumerated() {
            if everything || index < 3 {
              Row(width: .fill, height: 28px, gap: space.sm) {
                SignalDot(entry.signal)
                Row(fill: true) { BodyText(entry.what) }
                Caption(entry.day)
              }
            }
          }
        }
        Row {
          ActionButton(
            if everything { "Show less" } else { "Show all #{entries.count}" },
            on clicked => everything = !everything,
          )
        }
      }
    }
  `
}

function chart(f) {
  return code`
    ${uses('Caption', 'Panel', 'ValueBar')}

    /// How many ${f.many.text} there were in each month.
    export component ${f.Type}Chart {
      state counts = [${f.counts.join(', ')}]
      state chosen = -1

      func month(index: int) -> string = [${f.counts.map((_, i) => `"${months[i]}"`).join(', ')}][index]

      Panel(title: "${f.many.Title} by month") {
        Column(width: .fill) {
          for (index, count) in counts.enumerated() {
            ValueBar(
              name: month(index),
              value: count,
              most: ${Math.max(...f.counts)},
              active: index == chosen,
              on clicked => chosen = if chosen == index { -1 } else { index },
            )
          }
        }
        if chosen >= 0 {
          Caption("#{counts[chosen]} ${f.many.text} in #{month(chosen)}")
        } else {
          Caption("Choose a month to see its number.")
        }
      }
    }
  `
}

function note(f) {
  return code`
    ${uses('BodyText', 'GlyphButton')}

    /// A hint for people who see the ${f.many.text} for the first time.
    export component ${f.Type}Note {
      event close()

      Row(
        width: .fill,
        height: 44px,
        pad_x: space.md,
        gap: space.md,
        radius: radius.md,
        background: color.accent_soft,
      ) {
        Row(fill: true) { BodyText("${f.hint}") }
        GlyphButton("×", name: "Close", on clicked => close())
      }
    }
  `
}

function legend(f) {
  const what = ['nothing happened yet', 'somebody works on it', 'nothing is left to do', 'somebody has to look at it']
  return code`
    ${imports(uses('Caption', 'Panel'), from(f, 'tag', `${f.Type}Tag`))}

    /// What the words for the status of ${f.a} mean.
    export component ${f.Type}Legend {
      Panel(title: "What the words mean") {
        ${f.statuses.map(([name], i) => code`
          Row(gap: space.sm) {
            ${f.Type}Tag(.${name})
            Caption("${what[i]}")
          }
        `)}
      }
    }
  `
}

function screen(f) {
  const it = f.word
  const items = f.many.word
  const good = f.statuses[2][0]
  const bad = f.statuses[3][0]
  const has = (kind) => f.kinds.includes(kind)
  const below = ['chart', 'history', 'legend'].filter(has)
  const part = (kind) => `${f.Type}${kind[0].toUpperCase()}${kind.slice(1)}`
  const sampled = (s) => code`
    ${f.Type}(
      title: "${s.title}",
      owner: "${s.owner}",
      mark: "${s.mark}",
      status: .${f.statuses[s.status][0]},
      amount: ${s.amount},
      due: "${s.due}",
      done: ${s.done},
      ${s.urgent ? 'urgent: true,' : gone}
      ${s.more.map((x, i) => `${f.facts[i][0]}: ${value(f.facts[i][1], x)},`)}
    )`
  return code`
    ${imports(
      uses('ActionButton', 'PageBar', 'Panel'),
      f.kinds.filter((kind) => !['actions', 'screen'].includes(kind)).map((kind) =>
        from(f, kind, ...(kind === 'row' ? [f.Type] : kind === 'tag' ? [`${f.Type}Status`] : [part(kind)]))),
    )}

    /// Everything about ${f.many.text} on one page.
    export component ${f.Type}Screen {
      state ${items} = [
        ${f.samples.map((s) => `${sampled(s)},`)}
      ]
      state only: ${f.Type}Status? = none
      state query = ""
      state chosen = 0
      ${has('note') ? 'state hint = true' : gone}
      ${has('editor') ? 'state editing = false' : gone}

      func add() {
        ${items}.push(${items}[0].with(title: "Another ${f.text}", status: .${f.statuses[0][0]}, done: 0))
        ${has('editor') ? `choose(${items}.count - 1)` : `chosen = ${items}.count - 1`}
      }

      ${has('editor') ? code`
        func choose(index: int) {
          chosen = index
          editing = false
        }
      ` : gone}

      Scroll(width: .fill, height: .fill) {
        Column(width: .fill, pad: space.xl, gap: space.lg) {
          PageBar(title: "${f.many.Title}", note: "${f.about}") {
            ActionButton("New ${f.text}", primary: true, on clicked => add())
          }
          ${has('note') ? `if hint { ${f.Type}Note(on close => hint = false) }` : gone}
          ${f.Type}Summary(count: ${items}.count, ${good}: ${f.good}, ${bad}: ${f.bad})
          Row(width: .fill, gap: space.lg, align: .start) {
            Panel(title: "All ${f.many.text}") {
              ${f.Type}Filters(
                query: query,
                only: only,
                on search(value) => query = value,
                on show(status) => only = status,
              )
              ${call(10, `${f.Type}List`, `${items}: ${items}`, 'only: only', 'query: query', 'chosen: chosen', `on choose(index) => ${has('editor') ? 'choose(index)' : 'chosen = index'}`)}
            }
            ${has('editor') ? code`
              Column(width: 340px) {
                if let ${it} = ${items}.get(chosen) {
                  if editing {
                    ${f.Type}Editor(
                      ${it}: ${it},
                      on save(changed) {
                        ${items}[chosen] = changed
                        editing = false
                      },
                      on cancel => editing = false,
                    )
                  } else {
                    ${f.Type}Details(
                      ${it}: ${it},
                      on edit => editing = true,
                      on finish => ${items}[chosen].status = .${good},
                      on remove {
                        ${items}.remove(at: chosen)
                        chosen = 0
                      },
                    )
                  }
                }
              }
            ` : code`
              Column(width: 340px) {
                if let ${it} = ${items}.get(chosen) {
                  ${f.Type}Details(
                    ${it}: ${it},
                    on edit => ${items}[chosen].urgent = !${it}.urgent,
                    on finish => ${items}[chosen].status = .${good},
                    on remove {
                      ${items}.remove(at: chosen)
                      chosen = 0
                    },
                  )
                }
              }
            `}
          }
          ${below.length ? code`
            ${below.length === 1
              ? `Row(width: .fill, gap: space.lg, align: .start) { ${part(below[0])}() }`
              : ['Row(width: .fill, gap: space.lg, align: .start) {', ...below.map((kind) => `  ${part(kind)}()`), '}']}
          ` : gone}
        }
      }
    }
  `
}

const parts = { tag, row, list, filters, summary, actions, details, editor, history, chart, note, legend, screen }

function areaPage(a) {
  return code`
    ${imports('import shared.tab_strip.{TabStrip}', a.features.map((f) => from(f, 'screen', `${f.Type}Screen`)))}

    /// The area ${a.Title}, with a page for each kind of thing in it.
    export component ${a.Type}Area {
      state tab = 0

      Column(width: .fill, height: .fill) {
        ${call(4, 'TabStrip', names(6, 'titles', a.features.map((f) => f.many.Title)), 'current: tab', 'on changed(index) => tab = index')}
        match tab {
          ${a.features.map((f, i) => `case ${i === a.features.length - 1 ? '_' : i} => ${f.Type}Screen()`)}
        }
      }
    }
  `
}

function shell(areas) {
  return code`
    ${imports(uses('PanelTitle', 'SideEntry'), areas.map((a) => `import ${a.snake}.${a.snake}_area.{${a.Type}Area}`))}

    /// The whole window: the areas at the side, and the chosen one beside them.
    export component Shell {
      state area = 0

      Row(width: .fill, height: .fill, align: .stretch, background: color.surface) {
        Column(
          width: 200px,
          pad: space.md,
          gap: space.md,
          background: color.surface_sunken,
          border_end: color.line,
        ) {
          PanelTitle("Ledger")
          Scroll(fill: true) {
            ${areas.map((a, i) => `SideEntry(name: "${a.Title}", count: ${a.features.length}, active: area == ${i}, on clicked => area = ${i})`)}
          }
        }
        Column(fill: true) {
          match area {
            ${areas.map((a, i) => `case ${i === areas.length - 1 ? '_' : i} => ${a.Type}Area()`)}
          }
        }
      }
    }
  `
}

const main = code`
  //! A program for the work of an office, to measure how the tools do with many files.

  import shell.{Shell}
  import theme.{Ledger}

  app LedgerApp {
    id = "com.example.ledger"
    title = "Ledger"
    theme = Ledger

    window Main(title: "Ledger", width: 1200px, height: 800px, min_width: 1200px, min_height: 800px) { Shell() }
  }
`

const manifest = code`
  name = "ledger"
  version = "1.0.0"
  source = "src"
`

/** All files that aren't the same in every project: path to text. */
export function mosaic({ areas }) {
  const files = new Map([
    ['mosaic.toml', manifest],
    ['src/main.mos', main],
    ['src/shell.mos', shell(areas)],
  ])
  for (const a of areas) {
    files.set(`src/${a.snake}/${a.snake}_area.mos`, areaPage(a))
    for (const f of a.features) {
      for (const kind of f.kinds) files.set(`src/${a.snake}/${f.many.snake}/${f.snake}_${kind}.mos`, parts[kind](f))
    }
  }
  return files
}
