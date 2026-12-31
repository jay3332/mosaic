# Into a program with React

You have a program with React, and want one part of it in Mosaic. This page puts a component in, gives it values, hears its events, and ships it. It works in the same way with Vue, Svelte, or no framework at all.

> **What exists today.** There are two ways. `mosaic build --lib --target web` makes an element, `<books-review>`, which React 19 can use like any other: [chapter 18](18-other-languages.md#into-a-page-of-somebody-else) has all about it. It is smaller and is as high as its content, but it can't have dialogs, menus, pictures or a `router` yet. This page shows the other way, which can have everything: the component is a small page of its own, and React shows it in a frame. What that means for you is [at the end](#what-a-frame-can-and-cant-do). A finished component for React, with its own types, doesn't exist yet.

The example is `Review`: the title of a book, and stars to give. React says which book it is and how many stars it has, and hears how many somebody gives.

## The component

Put a package for Mosaic into a folder `mosaic` of your program. It has a `mosaic.toml`:

```toml mosaic.toml
name = "books"
version = "1.0.0"
```

The component is in `mosaic/src/review.mos`. It knows nothing of React:

```mosaic src/review.mos
//! What people think of a book.

import std.ui.{Rating}

/// The title of a book, and stars to give.
export component Review {
  property title: string
  property stars: int = 0
  event rate(stars: int)

  Column(pad: space.lg, gap: space.sm) {
    Text(title, font: font.label)
    Rating(label: "Your rating", value: stars, on change(value) => rate(value))
  }
}
```

`mosaic/src/main.mos` makes a page of it. `Given` has the values that come from outside, and `extern js` names three functions of a file beside it:

```mosaic src/main.mos
import review.{Review}

/// What the program around the page gives.
struct Given {
  title: string
  stars: int
}

extern js "./host.js" {
  func hear(call: (Given) -> void)
  func rate(stars: int)
  func resize(height: px)
}

app Books {
  targets { web }
  window Main { Inside() }
}

/// `Review` with the values from outside.
component Inside {
  state given: Given? = none

  mount { hear(it => given = it) }

  if let it = given {
    Column(on resize(size) => resize(size.height)) {
      Review(title: it.title, stars: it.stars, on rate(stars) => rate(stars))
    }
  }
}
```

![The title "Emma", and below it five stars, four of them filled](into-react.png)

That file is `mosaic/src/host.js`. It sends messages to the page around the frame, and takes those that come from there:

```js src/host.js
const own = location.origin;
const send = (kind, value) => parent.postMessage({ kind, value }, own);

export const hear = call => {
  addEventListener("message", event => {
    if (event.source === parent && event.origin === own) call(event.data);
  });
  send("ready");
};
export const rate = stars => send("rate", stars);
export const resize = height => send("resize", height);
```

To work on the component you don't need your program. In the folder `mosaic`, this shows it and follows each change that you save:

```sh
mosaic run Review --target native --props '{"title": "Emma", "stars": 4}'
```

## In React

Build the page into the folder of files that your bundler takes over as they are. With Vite and Next.js that is `public`:

```sh
mosaic build mosaic --target web --out public/mosaic/review
```

Then this component is `src/Review.jsx`. In Next.js, `"use client"` belongs above it:

```jsx react/src/Review.jsx
import { useEffect, useRef, useState } from "react";

export function Review({ title, stars = 0, onRate }) {
  const frame = useRef(null);
  const [height, setHeight] = useState(84);
  // What the page gets, and who hears of its events. Both are the newest ones, whenever a message comes.
  const now = useRef({});
  const send = () => frame.current?.contentWindow.postMessage(now.current.values, location.origin);

  useEffect(() => {
    now.current = { values: { title, stars }, onRate };
  });
  useEffect(send, [title, stars]);

  useEffect(() => {
    const hear = event => {
      if (event.source !== frame.current?.contentWindow || event.origin !== location.origin) return;
      const { kind, value } = event.data;
      if (kind === "ready") send();
      if (kind === "resize") setHeight(value);
      if (kind === "rate") now.current.onRate?.(value);
    };
    addEventListener("message", hear);
    return () => removeEventListener("message", hear);
  }, []);

  return (
    <iframe
      ref={frame}
      src="/mosaic/review/index.html"
      title="Your rating"
      style={{ display: "block", width: "100%", height, border: 0 }}
    />
  );
}
```

And you use it as any other component:

```jsx
<Review title={book.title} stars={book.stars} onRate={stars => save(book.id, stars)} />
```

- **Values go in** as one object each time that one of them changes. Its names and types are those of `Given`. If something is missing or has another type, the page stops and says so in the console: `the foreign function hear gave …`.
- **Events come out** as messages with a `kind`. For another event, add a function to `host.js` and to `extern js`, and a line to `hear` in React.
- **The stars belong to React.** `Review` shows what it is given, so a press shows nothing until `onRate` has changed `stars`. If you want it otherwise, give `Review` a `state`.
- **Lists and structs** cross too: a `struct` is an object, a `List` an array, a `T?` can be missing. [The specification](../../spec) has the table, in the chapter about other languages.
- **The height** follows from the content, because the page tells it. The width is that of the place where the frame is.

## Light and dark

The page follows the system. If your program has a switch of its own, add `dark: bool` to `Given` and to the values in React, and give the `Column` in `Inside` two more arguments:

```text
Column(
  theme: if it.dark { Base.dark } else { Base.light },
  background: color.surface,
  on resize(size) => resize(size.height),
) {
```

## Ship it

Let each build begin with the one of Mosaic, in `package.json`:

```json
"scripts": {
  "mosaic": "mosaic build mosaic --target web --out public/mosaic/review",
  "dev": "npm run mosaic && vite",
  "build": "npm run mosaic && vite build"
}
```

- `public/mosaic` is made anew each time, so it belongs into `.gitignore`. The computer that builds your program then needs the command `mosaic`: see [chapter 1](01-first-program.md).
- If your program isn't at the top of its server, put its path in front of the address in `src`.
- The files have the same names in each version. Let your server send `Cache-Control: no-cache` for `/mosaic/`, so that browsers ask whether there is a new one.
- A server that forbids frames has to allow its own: `X-Frame-Options: SAMEORIGIN`, or `frame-ancestors 'self'` in the `Content-Security-Policy`.

## What a frame can and can't do

- The styles of your program and those of Mosaic never touch each other.
- Tab goes in and out again, and screen readers read what is inside.
- A `Dialog`, `Popover` or menu can't be larger than the frame. Let the component send an event, and open the dialog in React.
- React can't put its own components into the one of Mosaic.
- Each frame is a program of its own, with its own script and its own services. One frame with a whole list in it is much better than a hundred frames with one line each.

---

[Contents](README.md) · [Into SwiftUI](into-swiftui.md) · [Into Android](into-android.md) · [Into Qt](into-qt.md) · [Other languages](18-other-languages.md)
