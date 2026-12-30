# Packages for Mosaic

The list in which [`mosaic search`](https://github.com/jay3332/mosaic/blob/main/docs/design/tools.md) looks, and where `mosaic add charts` finds an address for the name `charts`. Each package has a small file in [`packages/`](packages). Its code stays in its own repository.

The list is new and empty. Mosaic itself is being built in the open and has no release yet.

A package works without being in the list: `mosaic add github.com/ana/charts` takes any repository.

## Propose a package

1. Put the package into a repository of its own that everybody can read over `https`, with `mosaic.toml` at the top. A package in a folder of a larger repository can't be added yet.
2. Give the commit a tag with its version, such as `v1.0.0`, and push it: `git push --tags`.
3. Add a file here, `packages/charts.toml`, and open a pull request:

```toml
about = "Line, bar and pie charts"
git = "https://github.com/ana/charts"
words = ["graph", "plot"]
```

| | |
| --- | --- |
| The name of the file | The `name` in the `mosaic.toml` of the package: lower-case letters, digits and `_`, with a letter first |
| `about` | What it is for, in one sentence of at most 200 letters |
| `git` | The address of the repository, with `https://` |
| `words` | Other words that somebody may look for. Can be left out |

One pull request for each package, please. To change or remove your entry, open another one.

## What is looked at

A program checks each proposal: the file has the form above, no other package has the address, the repository has a tag with a version, and the `mosaic.toml` of the newest version has the same name.

Then somebody reads it:

- The package does what `about` says, and is of use to others.
- It has a license, and a README that says how to use it.
- Its name doesn't pretend to be something else, such as an official package or a well-known product. A name says what the package does. Who comes first gets it, but a name isn't kept for something that isn't there yet.
- Whoever proposes it can change the repository, or says why they propose it for somebody else.

## What isn't promised

- **Nobody has read all of the code.** Look at a repository before you use it, as you would without this list.
- Nobody looks at it again after a new version. That a package is here doesn't say that it is safe, maintained or good.
- An entry can go away: when its repository is gone, when it does harm, or when its owner asks for it. If a name leads to another repository from then on, the pull request says so.

Programs that have a package don't depend on this list. `mosaic add` writes the address of the repository into `mosaic.toml`, and `mosaic.lock` keeps the commit and the hash of the files. A change here changes no program.

If you find something harmful in a package, open an issue. If saying it in public would make it worse, use "Report a vulnerability" in the tab *Security*, where it is offered.

## Check it yourself

```sh
python3 check.py                      # all files, without a network
python3 check.py packages/charts.toml # this one, and its repository
```

It needs Python 3.11 or newer, and Git. With a `mosaic` that has `mosaic search`, `MOSAIC_PACKAGES=. mosaic search` in this folder reads the list as everybody else's will, and says what is wrong with it. The checks of pull requests use `check.py`, because no released `mosaic` has that command yet. When there is one, they will use both.
