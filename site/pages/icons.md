# Icons

All of these are part of the library. An icon is 24 px large and has the color of the text around it, unless you say otherwise. In your terminal, `mosaic icons delete` finds one by what it means. A program that lets people choose one gets a list of all of them with `import std.icons.all.{icons}`.

```mosaic
Icon(.trash)
Icon(.star, size: 32px, color: color.accent)
IconButton(icon: .trash, label: "Delete")
```

They come from [Lucide](https://lucide.dev), and some from Feather, with [their licenses](/std/icons/LICENSE).
