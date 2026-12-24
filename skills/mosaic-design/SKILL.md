---
name: mosaic-design
description: Make Mosaic interfaces look and feel well designed. Use when creating a screen, page, app or component from scratch, choosing a theme, or when something looks plain, crowded, generic or "off".
---

# Designing with Mosaic

The library and theme already give good proportions, contrast and states. What is left is deciding: what matters, what belongs together, and what this product should feel like. Most bad screens fail there, not in the pixels.

## 1 Decide before writing

Answer in one line each:

1. **Who is here, and what are they about to do?** One main task per screen.
2. **What must they see first?** Exactly one thing: a number, a title, a picture, or a form.
3. **What is this product like?** Three words, for example *quiet, precise, warm*. They choose the theme.
4. **What does it look like empty, loading, failed, with one item, with 500, and with very long names?**

## 2 Choose a look

Don't ship the default hue without thinking: a theme is five lines.

| Feels like | `hue` | `accent_hue` | `vividness` | `tint` | `roundness` | `density` | `depth` | `title_font` |
|---|---|---|---|---|---|---|---|---|
| Precise tool | 250 | 255 | 0.9 | 0.6 | 0.6 | 0.85 | 0.4 | |
| Calm reading | 70 | 40 | 0.6 | 1.8 | 0.8 | 1.15 | 0.3 | `system_serif` |
| Friendly, for everyone | 290 | 295 | 1.2 | 1.2 | 1.6 | 1.05 | 1.0 | `system_rounded` |
| Finance, serious | 230 | 160 | 0.7 | 0.8 | 0.5 | 0.95 | 0.5 | |
| Nature, food, craft | 120 | 145 | 0.8 | 1.8 | 1.2 | 1.1 | 0.6 | `system_serif` |
| Bold, editorial | 20 | 25 | 1.3 | 0.2 | 0.0 | 1.1 | 0.0 | |

One accent color. It marks what can be done and what is chosen, and nothing else. If everything is colored, nothing stands out.

## 3 Build in this order

1. **Structure in gray.** Containers and words only. If the order and the groups aren't clear without color, color won't help.
2. **Space.** Inside a group `space.xs` to `space.md`, between groups `space.xl` to `space.group`. The gap between things tells what belongs together: a title is closer to its text than to what is above it.
3. **Type.** Two or three fonts per screen from the theme: `title`, `body` or `small`, `caption`. Make things less important with `color.text_muted` before making others bigger.
4. **Surfaces.** Page on `surface`, things that can be picked up on `surface_raised` with a line or a shadow, not both strongly. No card inside a card: use space and lines.
5. **Accent.** One primary button. Links and the chosen item.
6. **States.** Hover, focus, pressed, disabled come with the library. Loading, empty and failed are yours.
7. **Motion.** Things that appear because of a press come from where it was pressed. Nothing else moves.

## 4 Look at it

```bash
mosaic render App --size 390x844,1280x800 --dark both -o /tmp/look.png
```

Look at the picture as a stranger would. Squint: is the first thing you see the one from step 1? Then go through this list, fix, and render again. Two or three rounds are normal.

- [ ] One clear start. One primary action.
- [ ] Left edges line up. Count them: more than three or four per column looks messy.
- [ ] Space comes in few sizes, and is larger between groups than within.
- [ ] Text lines are 45 to 75 characters. Nothing long is centered.
- [ ] Numbers in columns are at the end, in `.numeric` fonts, with the same number of decimals.
- [ ] No text touches an edge, a line or a picture. Padding is at least as large as the gaps inside.
- [ ] Real words. "Ana de Vries moved the launch to Friday", not "Lorem ipsum" or "Item 1".
- [ ] It holds with long German words, 0 and 1,000 items, 390px and 1440px, and in dark.
- [ ] `mosaic tree App` reports no problems.

To compare ideas instead of arguing about them, render variants side by side:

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

## Patterns that work

- **Tool** (lists, editors, dashboards): `SidebarLayout`, `font.small`, `density` below 1, tables and rows, details in a `Sheet` or `SplitPane`, actions that belong to the page at its top right, keyboard shortcuts.
- **Reading** (articles, docs, settings): one column, `max_width: 640px` to `720px`, `font.body`, generous `space.group`, no cards.
- **Form**: one column, labels above, related fields in one `Section`, the button at the end on the left or at the full width on phones, mistakes next to their field, said after leaving it or on sending, never while typing the first time.
- **Landing page**: the claim in a few words, the product itself, then proof. Alternate wide and narrow parts so that it has a rhythm. `font.display` once.
- **Mobile**: actions near the bottom, targets of at least 44px, sheets from the bottom instead of dialogs, one column.

`examples/dashboard.mos`, `examples/checkout.mos`, `examples/mail` and `examples/album.mos` show these in full.
