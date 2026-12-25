---
name: mosaic-design
description: Make Mosaic interfaces look and feel well designed. Use when creating a screen, page, app or component from scratch, choosing a theme, or when something looks plain, crowded, generic or "off".
---

# Designing with Mosaic

The library and theme already give good proportions, contrast and states. What is left is deciding what matters, what belongs together, and what this product should feel like.

## 1 Decide before writing

Answer in one line each:

1. **Who is here, and what are they about to do?** One main task per screen.
2. **What must they see first?** Exactly one thing: a number, a title, a picture, or a form.
3. **What is this product like?** Three words, for example *quiet, precise, warm*. They choose the theme.
4. **What does it look like empty, loading, failed, with one item, with 500, and with very long names?**

## 2 Choose a look

A theme is five lines, so don't ship the default hue without thinking. The look of a product belongs there and nowhere else: a screen that sets colors, radii and shadows of its own is a sign that a component of the library was overlooked.

| Feels like | `hue` | `accent_hue` | `vividness` | `tint` | `roundness` | `density` | `depth` | `title_font` |
|---|---|---|---|---|---|---|---|---|
| Precise tool | 250 | 255 | 0.9 | 0.6 | 0.6 | 0.85 | 0.4 | |
| Calm reading | 70 | 40 | 0.6 | 1.8 | 0.8 | 1.15 | 0.3 | `"system_serif"` |
| Friendly, for everyone | 290 | 295 | 1.2 | 1.2 | 1.6 | 1.05 | 1.0 | `"system_rounded"` |
| Finance, serious | 230 | 160 | 0.7 | 0.8 | 0.5 | 0.95 | 0.5 | |
| Nature, food, craft | 120 | 145 | 0.8 | 1.8 | 1.2 | 1.1 | 0.6 | `"system_serif"` |
| Bold, editorial | 20 | 25 | 1.3 | 0.2 | 0.0 | 1.1 | 0.0 | |

One accent color. It marks what can be done and what is chosen, and nothing else.

## 3 Build in this order

1. **Structure in gray.** Containers and words only, until the order and the groups are clear. The programs in [`screens/`](../mosaic/screens) of the skill `mosaic` are such structures, for eight kinds of screens. Begin with the nearest one.
2. **Space.** Inside a group `space.xs` to `space.md`, between groups `space.xl` to `space.group`. A title is closer to its text than to what is above it.
3. **Type.** Two or three fonts per screen from the theme: `title`, `body` or `small`, `caption`. Parts have `heading`, and parts within them `subheading`. Make things less important with `color.text_muted` before making others bigger.
4. **Surfaces.** Page on `surface`, things that can be picked up on `surface_raised` with a line or a shadow, not both strongly. No card inside a card: use space and lines.
5. **Accent.** One primary button. Links and the chosen item.
6. **States.** Loading, empty and failed are yours. The others come with the library.
7. **Motion.** What a press opens comes from where it was pressed. Nothing else moves.

## 4 Look at it

```bash
mosaic render App --size 390x844,1280x800 --dark both -o /tmp/look.png
```

Look at the picture as a stranger would: is the first thing you see the one from step 1? Then go through this list, fix, and render again. Two or three rounds are normal.

- [ ] One clear start. One primary action.
- [ ] Left edges line up. More than three or four per column look messy.
- [ ] Text lines are 45 to 75 characters. Nothing long is centered.
- [ ] Numbers in columns stand at the end, in `.numeric` fonts, with the same decimals.
- [ ] No text touches an edge, a line or a picture. Padding is at least as large as the gaps inside.
- [ ] Corners inside of corners share a center: the outer radius is the inner one and the distance between them.
- [ ] Go through it with Tab: each ring is whole, and what is chosen stays recognizable under the pointer.
- [ ] Real words. "Ana de Vries moved the launch to Friday", not "Lorem ipsum" or "Item 1".
- [ ] It holds with long German words, 0 and 1,000 items, 390px and 1440px, and in dark.
- [ ] `mosaic tree App` reports no problems.

To compare ideas, render variants side by side:

```bash
mosaic explore App --vary theme.look.accent_hue=30,150,260 --vary theme.look.roundness=0,1,1.8
```

## Habits that make screens look generic

| Habit | Better |
|---|---|
| Everything in equal cards in a grid | One large thing, and smaller ones that support it. Plain rows for lists |
| An icon in a tinted square beside every title | Icons only where they help to find something |
| Purple to blue gradients, glowing shadows | One flat accent. A gradient only when it means something |
| Centered hero with a badge, a huge title, two buttons | Show the product or its content right away |
| Three statistics that nobody asked for | The one number people came for, with its change and period |
| Emoji as icons | `Icon` |
| Uppercase labels with wide spacing above each part | A normal title, or nothing |
| All corners fully round, all shadows large | One radius family, one level of depth per role |
| Explaining the interface in text | Better names |
| A frame around each control of a toolbar | `Quiet` buttons, and room between the groups |
| Green, orange and red for things that are neither good nor bad | `data_1` to `data_6` for kinds, `success`, `warning` and `danger` for states, with an icon or a word |

## Patterns that work

- **Tool** (lists, editors, dashboards): `SidebarLayout`, `density` of 0.85 to 0.9 in the theme instead of smaller fonts and gaps in each view, a `Bar` above what scrolls, details in a `DetailLayout`, the page's actions at its top right, keyboard shortcuts.
- **Settings**: `Section`s with a `RowGroup` each, `max_width: 720px`. What acts at once is a `Switch`, and what destroys something stands last, with a question.
- **Reading** (articles, docs): one column, `Page(max_width: 600px)`, which is 75 letters of `font.body`, `font.lead` for what comes first, generous `space.group`, no cards. Pictures may be wider than the text.
- **Buying**: the form, and beside it the order with its sum, which stays in sight. On a phone the order comes first, closed, with the sum in its line.
- **History, journeys, failures**: a `Timeline`. Where many lie behind each other, each is a `Disclosure` in a `RowGroup`.
- **Form**: one column, related fields in one `Section`, the button at the end on the left, in a `Row`, or at the full width on phones, mistakes next to their field, said after leaving it or on sending, never while typing the first time. On sending, the focus goes to the first one.
- **Landing page**: the claim in a few words, the product itself, then proof. Wide and narrow parts alternate. `font.display` once.
- **Mobile**: one column, actions near the bottom, targets of at least 44px, sheets instead of dialogs.

The programs in [`screens/`](../mosaic/screens) show these in full. The repository of Mosaic has larger ones: `examples/mail`, `examples/album.mos`, and in `examples/apps` a board of cards that can be dragged (`board`), days and weeks (`calendar`), a player, a chat and notes.
