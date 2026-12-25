# Programs translated to Mosaic, the fourth four

Status: working
Updated: 2026-12-25 02:43 UTC
Paths: as on the board: `examples/ports/` and `skills/mosaic-port/`, and in a commit of its own `skills/mosaic/references/`

On [the sixth machine](machine-6.md). It goes on from [the third report](ports-3.md).

## Done

Four programs, each in `examples/ports/<name>/` with its license, its tests and a README that says what became what.

| Port | From | Lines of the original | Lines here | Tests |
| --- | --- | --: | --: | --: |
| `fluid` | JavaScript with WebGL | 1,559 | 835 | 53 |
| `piano_roll` | TypeScript with React and WebGL | 26,397 | 7,128 | 297 |
| `drawing_board` | TypeScript with React | 77,681 | 9,989 | 247 |
| `uptime` | JavaScript with Vue | 22,820 | 9,294 with its tests | 141 |

Lines without comments and blank lines, and without tests where nothing else is said. The files of the originals also do much that was left out here. The READMEs say what, so the numbers compare with care.

- `fluid` is smoke in a window that follows the pointer, with glow and rays. It is the hard test for kernels and shaders, and all of it runs as functions today.
- `piano_roll` is an editor for music that opens and saves MIDI files. The same bytes come out as from a model in another language, for 2,960 files made by chance.
- `drawing_board` is a board for sketches whose shapes look as if drawn by hand, with the original's numbers and its file format.
- `uptime` watches servers and pages, and shows it to others on public pages.

## Left to do

- The findings, with numbers from 146.
- The tests that render a view, which can run since the shared branch has a runner for them.
- The names and looks of `local/look`.
