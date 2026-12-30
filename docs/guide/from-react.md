# From React

You know components, properties and state, so you know the most important half. This page shows what is called differently, and what you can forget. Read [chapter 1](01-first-program.md) and [chapter 2](02-views.md) first.

## The same component twice

```jsx
import { useMemo, useState } from "react";

export function BookList({ books, onOpen }) {
  const [query, setQuery] = useState("");
  const found = useMemo(
    () => books.filter(b => b.title.toLowerCase().includes(query.toLowerCase())),
    [books, query],
  );
  return (
    <div className="list">
      <label>
        Search
        <input value={query} onChange={e => setQuery(e.target.value)} />
      </label>
      {found.length === 0 && <p>Nothing found</p>}
      {found.map(b => (
        <button key={b.id} onClick={() => onOpen(b.id)}>{b.title}</button>
      ))}
    </div>
  );
}
```

```mosaic
import std.ui.{Button, TextField}

export struct Book { id: string, title: string }

export component BookList {
  property books: List<Book>
  event open(id: string)
  state query = ""
  computed found = books.filter(b => b.title.lower().contains(query.lower()))

  Column(gap: space.md) {
    TextField(label: "Search", value: bind query)
    if found.is_empty { Text("Nothing found") }
    for book in found key book.id {
      Button(on click => open(book.id)) { book.title }
    }
  }
}
```

Components with a design are imported from `std.ui`; `mosaic fix` writes the line.

## What is what

| React | Mosaic | |
|---|---|---|
| `function Name(props)` | `component Name { property … }` | [5](05-components.md) |
| `onOpen` as a property | `event open(id: string)`, and `on open(id) { … }` where it is used | [5](05-components.md) |
| `useState` | `state count = 0`, and then simply `count += 1` | [3](03-state.md) |
| `setList([...list, x])` | `list.push(x)` | [3](03-state.md) |
| `useMemo` | `computed` | [3](03-state.md) |
| `useCallback`, `memo` | Nothing. You don't need them | |
| `useEffect` to follow a value | `watch value { … }` | [11](11-async.md) |
| `useEffect` for loading | `async computed` | [11](11-async.md) |
| `useEffect(…, [])` | `mount { … }`, and `defer` in it for what has to be done at the end | [11](11-async.md) |
| `useRef` for an element | `id: "name"`, and `focus.to("name")` | [9](09-input.md) |
| `useRef` for a value | `state`. Changing one that no view reads updates nothing | [3](03-state.md) |
| `useContext`, `createContext` | `context`, `provide`, `consume` | [10](10-shared-state.md) |
| Redux, Zustand, Jotai | `service` | [10](10-shared-state.md) |
| React Query, SWR | `async computed` in a service | [11](11-async.md) |
| React Router | `route` in the `app`, and `Link` | [12](12-screens.md) |
| `children` | `property children: View` | [5](05-components.md) |
| Render props | A property such as `row: (Book) -> View` | [language](../design/language.md#7-components) |
| `{ok && <A/>}` | `if ok { A() }` | [2](02-views.md) |
| `{list.map(x => <A key={x.id}/>)}` | `for x in list key x.id { A() }` | [6](06-lists.md) |
| Suspense, `isLoading` | `case loading` in a `match` | [11](11-async.md) |
| `createPortal` | `Dialog`, `Popover`, `MenuButton` and others, which come to the front by themselves | [12](12-screens.md) |
| CSS files, Tailwind, `styled` | Arguments, `template`, and the tokens of a theme | [8](08-look.md) |
| `:hover` | `when hovered { … }` | [8](08-look.md) |
| Media queries | `if self.width < 600px { … }` | [7](07-layout.md) |
| `visibilitychange`, `document.hidden` | `window.visible`, `window.active` | [9](09-input.md) |
| Framer Motion | `animate`, `enter`, `exit`, `shared` | [13](13-motion.md) |
| Testing Library | `test`, `render`, `view.find` | [14](14-tests.md) |
| TypeScript | It is part of the language, and also true while the program runs | [4](04-values.md) |

## What works differently

**A component runs once.** In React the whole function runs again with every change. In Mosaic, the parts of a component are connected with what they read. When `query` changes, `found` is calculated again, and the list is brought up to date. The rest isn't even looked at. So there are no lists of dependencies, and nothing has to be "memoized".

**State changes at once.** After `count += 1` the new value is in `count`, on the next line already. The screen follows when the handler is done, and only once.

**There are no old values.** A handler that waits for something reads the newest state afterwards, not what it was when it began. Remember what you need if you want the old one: `let before = books`.

**Lists and structs are values.** `let copy = books` is a copy, and changes to `books` don't reach it. So you may change things in place without surprising anybody: `books[2].title = "Emma"`. It costs no more than in JavaScript, because it is really copied only if somebody else still needs the old one.

**A child can't change what its parent has.** Not even by accident: properties can't be assigned. It sends an event. For fields there is the short form `bind`.

**Nothing is missing by surprise.** There is no `undefined`. What can be missing has a type with `?`, and you have to say what happens then.

**Things stop when they aren't needed.** If a component goes away while it waits for an answer, the waiting ends. You need no `AbortController` and no variable `isMounted`.

## What you can leave at home

A bundler, a formatter, a linter, a test runner, a router, a library for state, one for forms, one for animations, one for charts, one for icons, and a set of components. All of this is in the one command and the library. What you want to keep from npm can be called with `extern js`, see [chapter 18](18-other-languages.md). A component in Mosaic can also be used in a program with React: see [Into React](into-react.md).

---

[Contents](README.md) · [From SwiftUI](from-swiftui.md) · [From Flutter and Jetpack Compose](from-flutter-and-compose.md) · [From Vue and Svelte](from-vue-and-svelte.md)
