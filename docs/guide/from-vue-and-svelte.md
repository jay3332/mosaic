# From Vue and Svelte

You know the most important part already: a value changes, and what depends on it follows. In Mosaic this is part of the language, as in Svelte. This page shows what is called differently, and where you have to think differently. Read [chapter 1](01-first-program.md) and [chapter 2](02-views.md) first.

## The same component three times

```vue
<script setup lang="ts">
import { computed, ref } from "vue";
import type { Book } from "./book";

const props = defineProps<{ books: Book[] }>();
const emit = defineEmits<{ open: [id: string] }>();
const query = ref("");
const found = computed(() =>
  props.books.filter(b => b.title.toLowerCase().includes(query.value.toLowerCase())),
);
</script>

<template>
  <label>Search <input v-model="query" /></label>
  <p v-if="found.length === 0">Nothing found</p>
  <button v-for="b in found" :key="b.id" @click="emit('open', b.id)">{{ b.title }}</button>
</template>
```

```svelte
<script lang="ts">
  import type { Book } from "./book";

  let { books, onopen }: { books: Book[]; onopen: (id: string) => void } = $props();
  let query = $state("");
  let found = $derived(
    books.filter(b => b.title.toLowerCase().includes(query.toLowerCase())),
  );
</script>

<label>Search <input bind:value={query} /></label>
{#if found.length === 0}<p>Nothing found</p>{/if}
{#each found as b (b.id)}
  <button onclick={() => onopen(b.id)}>{b.title}</button>
{/each}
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

| Vue | Svelte | Mosaic | |
|---|---|---|---|
| `ref`, `reactive` | `$state` | `state count = 0`, and then `count += 1` | [3](03-state.md) |
| `computed` | `$derived` | `computed` | [3](03-state.md) |
| `defineProps` | `$props` | `property title: string` | [5](05-components.md) |
| `defineEmits` | A callback such as `onopen` | `event open(id: string)` | [5](05-components.md) |
| `defineModel` | `$bindable` | A property `page` with the event `page_change` | [5](05-components.md) |
| `v-model` | `bind:value` | `value: bind query` | [3](03-state.md) |
| `v-if`, `v-else` | `{#if}`, `{:else}` | `if … { … } else { … }` | [3](03-state.md) |
| `v-for` with `:key` | `{#each list as x (x.id)}` | `for x in list key x.id { … }` | [6](06-lists.md) |
| `@click="save"` | `onclick={save}` | `on click => save()` | [3](03-state.md) |
| `<slot />` | `{@render children()}` | `property children: View`, and `children` where it goes | [5](05-components.md) |
| A slot with a name | A snippet | Another property of the type `View` | [5](05-components.md) |
| A slot with props | A snippet with parameters | `property row: (Book) -> View` | [language](../design/language.md#7-components) |
| `watch` | `$effect` | `watch value { … }` | [10](10-shared-state.md) |
| `onMounted`, `onUnmounted` | `onMount`, `onDestroy` | `mount { … }`, and `defer` in it | [11](11-async.md) |
| `provide`, `inject` | `setContext`, `getContext` | `context`, `provide`, `consume` | [10](10-shared-state.md) |
| Pinia | `$state` in a `.svelte.js` file, stores | `service` | [10](10-shared-state.md) |
| `<Suspense>` | `{#await}` | `async computed`, and then `match` | [11](11-async.md) |
| `useDocumentVisibility` | `visibilitychange` | `window.visible`, `window.active` | [9](09-input.md) |
| `useTemplateRef` | `bind:this` | `id: "name"`, and `focus.to("name")` | [9](09-input.md) |
| `<Teleport>` | | `Dialog`, `Popover` and others, which come to the front by themselves | [12](12-screens.md) |
| `<Transition>` | `transition:`, `in:`, `out:` | `enter`, `exit` | [13](13-motion.md) |
| `<TransitionGroup>` | `animate:flip` | `animate: motion.settle` on each view of the `for` | [13](13-motion.md) |
| | `crossfade` | `shared: "name"` | [13](13-motion.md) |
| `<style scoped>`, `:class` | `<style>`, `class` | Arguments, `when`, `template` | [8](08-look.md) |
| Vue Router, Nuxt | SvelteKit | `route` in the `app`, and `Link` | [12](12-screens.md) |
| `defineCustomElement` | `customElement` | `mosaic build --lib --target web` | [18](18-other-languages.md#into-a-page-of-somebody-else) |

## What works differently

**One language instead of three.** There is no script, no template and no style, only a component with members and a view. `if` and `for` are written the same way in a view and in a function. A file can have as many components as you like, and `export` shows them to other files.

**Values, not proxies.** In Vue and Svelte, `const copy = books` is the same list under another name, and a component can change the inside of an object that it was given. In Mosaic a copy is a copy, and a property can't be changed at all: the component sends an event. So you need no `.value`, no `toRaw`, no `$state.raw` and no `$state.snapshot`, and nothing stops being reactive because you took it apart.

**A `watch` names what it waits for.** `watchEffect` and `$effect` run at the start, and again when anything changes that they have read. `watch query { … }` runs only after `query` has changed, like Vue's `watch`. If it still waits for something when the next change comes, that run is stopped, so there is nothing to clean up. Loading isn't for `watch` but for `async computed`.

**There is no CSS.** What a view looks like stands in its parentheses. There are no classes, no selectors and no `:deep`. Little more than `color`, `font` and `text_align` goes on to what is inside. There are no margins: space is `pad` inside of a view, and `gap` between the children of a container. What you want to use twice becomes a `template`:

```mosaic
import std.ui.{Heading}

template Tile for Column {
  set pad = space.lg
  set radius = radius.lg
  set background = color.surface_raised
  set animate = motion.quick
  when hovered { set shadow = shadow.md }
}

component BookTile {
  property title: string
  property author: string

  Column(use Tile, gap: space.xs) {
    Heading(title)
    Text(author, color: color.text_muted)
  }
}

export component App {
  Row(pad: space.xl, gap: space.lg) {
    BookTile(title: "Emma", author: "Jane Austen")
    BookTile(title: "Dune", author: "Frank Herbert", width: 240px)
  }
}
```

`width` in the last line is an argument that `BookTile` doesn't know. It goes to the outermost view, as `class` and `style` do in Vue. All your components take all arguments that views take.

**There is no HTML.** `Row`, `Text` and `Button` aren't elements, and there are no attributes to look up. In a browser they become HTML, elsewhere they don't. So nothing depends on a browser, and the same program runs on phones, on desktops and in terminals.

## What trips people up

| Instead of | Write |
|---|---|
| `{{ title }}`, `{title}` | `title` alone, or `"by $author"` in a text |
| `<p>Nothing found</p>` | `Text("Nothing found")`. Texts stand in quotes |
| `'text'` | `"text"`. In single quotes stands one character |
| `a ? b : c` | `if a { b } else { c }` |
| `===`, `null`, `undefined` | `==`, `none` |
| `list.length`, `list.includes(x)` | `list.count`, `x in list` |
| `v-show`, `<KeepAlive>` | `if`. What must not get lost is a state further out, or in a service |
| `width: 16`, `1rem` | `16px`. Numbers for sizes have a unit |

`mosaic docs` knows the names that you know: `mosaic docs v-model` shows `bind`.

---

[Contents](README.md) · [From React](from-react.md) · [From SwiftUI](from-swiftui.md) · [From Flutter and Jetpack Compose](from-flutter-and-compose.md)
