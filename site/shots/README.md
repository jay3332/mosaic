# The pictures of the site

Every picture of a program on the site is painted by Mosaic's own engine: the scene of `mosaic_scene`, with `mosaic_text` and `mosaic_gpu`, which paints on the processor here, so it gives the same pixels on every computer. `mosaic render` doesn't exist yet. Until it does, the small program in `painter/` does this part of its work. It reads a program, lets `mosaic_interp` run it, does what a person would do, and writes a picture.

```sh
cargo build --release --manifest-path site/shots/painter/Cargo.toml
site/shots/paint.py            # everything
site/shots/paint.py button     # one of them
```

`paint.py` needs Python with Pillow, which writes the WebP files. They are without loss, except where a picture is full of noise, such as that of a ray tracer: it would be seven times as large. The pictures are in the repository, in `site/files/shots` and `site/files/previews`, so the site can be built without any of this.

| Where | What |
| --- | --- |
| `shots.json` | The examples, apps, ports and tutorials: how large the window is, and what is clicked and typed before the picture is taken |
| `files/`, `fakes/` | The files that the programs open, and services in the place of a server or a disk |
| `../previews/src/` | A small program for each component. Its first lines say how large it is painted, and `//! window` that it fills a window, which gets a line around it |

Paint again when a program, the library or the engine has changed, and look at the result. The pictures aren't compared in the tests: the build only makes sure that each one is there.
