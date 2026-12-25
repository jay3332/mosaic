# 18 Other languages

There is much code in the world that you don't want to write again. Mosaic can call functions in C, Rust and JavaScript, and programs in these languages can show interfaces written in Mosaic. You can skip this chapter until you need it.

## Call something

`extern` says which functions there are, where they come from, and which types they have:

```mosaic
extern js "marked" version "18" {
  pure func parse(markdown: string) -> string
}

export component App {
  state text = "# Emma\n\nA *novel* by Jane Austen."

  Column(pad: space.xl, gap: space.lg) {
    TextArea(label: "Markdown", value: bind text, rows: 5)
    Code(parse(text), block: true, language: "html")
  }
}
```

![A field with some text in Markdown, and below it the HTML that was made of it](markdown.png)

This function from a package for JavaScript is now one like any other. In a browser it is called directly. Elsewhere a small engine for JavaScript is built into the program.

`pure` is a promise by you: the function only calculates, and always gives the same for the same input. Then it may be used anywhere, also in a `computed`. Leave the word out if the function does something, such as writing a file. Then it can only be called where things may happen, in handlers for instance.

What comes back is checked. If the function gives a number where you have promised a text, the program stops there and says so, and not somewhere later.

## C

For C there is a header, and Mosaic compares your declaration with it:

```mosaic
extern c "zlib.h" link "z" {
  pure func crc32(start: uint64, data: Bytes, count: uint32) -> uint64
}

func checksum(text: string) -> uint64 {
  let data = text.to_bytes()
  return crc32(0, data, uint32.from(data.count) ?? 0)
}

export component App {
  state text = "Emma"

  Column(pad: space.xl, gap: space.lg, max_width: 420px) {
    TextField(label: "Text", value: bind text)
    Text("Checksum: ${checksum(text)}")
  }
}
```

![A field with "Emma" and a long number below it](checksum.png)

Where the library is on your computer, or its source files, stands in `mosaic.toml`:

```toml
[link.z]
include = "vendor/zlib"
sources = ["vendor/zlib/*.c"]
```

For Rust it is the same with `extern rust "image" version "0.25"`, and Mosaic builds the package for you.

## Show something that is already there

Some things exist as finished pieces of an interface, such as a map. `platform` puts them into your program:

```mosaic
struct Coordinate { latitude: float, longitude: float }

platform MapView {
  property center: Coordinate
  property zoom: float = 12.0
  event move(center: Coordinate)
  impl ios "MapKit.MKMapView"
  impl web "maplibre-gl.Map"
}

export component App {
  state center = Coordinate(latitude: 51.0632, longitude: -1.3080)

  Column(width: .fill, height: .fill) {
    MapView(center: center, fill: true, label: "Map of Winchester", on move(to) => center = to)
    Text("${center.latitude.fixed(4)}, ${center.longitude.fixed(4)}", pad: space.md)
  }
}
```

![A map, and below it two numbers](map.png)

There is an `impl` for each system on which it exists. For the others you need another way, such as a picture or a list of addresses: `match system.platform() { … }` chooses.

## The other way round

You don't have to write a whole program in Mosaic. `mosaic build --lib` makes something of the components that you `export` that others can use:

- a **web component** or a component for **React**, with your properties and events;
- a **library for C** with a header, and so for nearly every language: create the view, set properties, get events.

So one screen of an existing program can be the first one in Mosaic.

---

[Files and packages](17-packages.md) · [Contents](README.md) · Next: [Ship it](19-shipping.md)
