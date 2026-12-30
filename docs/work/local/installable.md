# Pages that can be installed

Status: ready, and tested since with all others: [all-next.md](all-next.md)
Updated: 2026-12-30 04:11 UTC
Paths: `crates/mosaic_tools/src/build/web.rs`, `docs/guide/19-shipping.md`

## Done

- `mosaic build --target web` writes `manifest.json` and names it in each page, if the `app` has an `icon` that browsers take: an SVG, or a square PNG at least 192 pixels wide. It has the title, the icon and `display: standalone`. It costs 40 bytes in the page.
- A program without such an icon gets neither, so no page loads a file for nothing.
- A site in a folder of its server is right too, because all addresses begin where the file is.
- If a program has a route `/manifest.json` of its own, that one stays, and the pages don't name ours.

## How it was tested

Not compiled yet.

## Questions

None.

## For others

- No service worker: a page still needs the network to open. Chromium asks for none any more before it installs a page.
- `mosaic run` and `--develop` write no manifest.
- `protocol_handlers`, `file_handlers` and `launch_handler` for `arrivals` can stand in this file now. They are experimental ([asks-the-system.md](../../design/asks-the-system.md)).
