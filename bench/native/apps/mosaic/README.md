# Programs made by Mosaic

`run.mjs` builds nothing for Mosaic. It takes what is here, for one or more of the programs `counter`, `todo` and `rows`:

```
apps/mosaic/<program>/<program>     on Linux: the executable file, with everything next to it that it needs
apps/mosaic/<program>/<name>.app    on macOS
apps/mosaic/version                 a line of text for the report, such as a commit
```

All of a program's folder counts towards its size, so put nothing else there. Git ignores everything here but this file. Without programs, Mosaic is skipped.

[The README](../../README.md#the-programs) says exactly what programs do and where things are in their window. This says whether they are right:

```sh
node run.mjs --only check --toolkits mosaic
node run.mjs --toolkits mosaic,qt --programs rows    # measures them against another
```
