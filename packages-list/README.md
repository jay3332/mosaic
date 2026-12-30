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
| `[withdrawn]` | Versions that nobody should choose any more, each with the reason: `"2.0.1" = "loses data"`. Can be left out |

Beside it, `packages/charts.license` can have the [short name](https://spdx.org/licenses/) of its license, such as `MIT` or `MIT OR Apache-2.0`, and nothing else. The site shows it. It has a file of its own because older versions of `mosaic` skip that, but refuse a package with a key that they don't know.

One pull request for each package, please. To change or remove your entry, open another one.

## What is looked at

A program checks each proposal: the file has the form above, no other package has the address, the repository has a tag with a version, and the `mosaic.toml` of the newest version has the same name and the version of the tag. So change `version` before you write the tag. If they differ, repair it in a new commit and give that the next tag.

Two names must not look alike: without `_`, and with `0` as `o` and `1` as `l`, they have to be different. `co_lors` and `c0lors` can't be there beside `colors`.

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

## The files

Once a day and after each change here, a program visits the repositories, and puts the list and each new version into [mosaic-packages-files](https://github.com/jay3332/mosaic-packages-files). `mosaic` can read them from there, also when the repository of a package is gone:

```sh
MOSAIC_PACKAGES=https://jay3332.github.io/mosaic-packages-files mosaic search charts
```

- A version is taken if its `mosaic.toml` has the name from this list and the version of the tag, everything that it needs is in this list, and `mosaic check` finds no mistake.
- A version that is there never changes. If a tag moves, the old files stay.
- A withdrawn version isn't chosen by `mosaic add` and `mosaic update` any more. Whoever has it can go on building.
- If a package gets another repository here, the first number of its next version has to grow, so that nobody gets the code of somebody else with `mosaic update`.

What wasn't taken, and why, is in the step "Visit" of the [last run](https://github.com/jay3332/mosaic-packages/actions/workflows/publish.yml).

The program has two parts. The first reads what strangers write, and has no secrets. The second has the key of the other repository, and looks at everything again: the paths, sizes and hashes of all files, and whether they only add something. If somebody took over the first one, they could still put wrong files into a **new** version, but couldn't change one that is there.

### Set up the files

For the owner of the list, once. Until it is done, the workflow *Publish* ends with a message that says what is missing.

1. Make a public repository `mosaic-packages-files` with a README, and a branch `main`. Add an empty file `.nojekyll`.
2. Make a key on your own computer, without a password: `ssh-keygen -t ed25519 -N "" -C files -f files-key`.
3. In `mosaic-packages-files`, *Settings › Deploy keys*, add `files-key.pub`, with *Allow write access*. It works for this repository only.
4. In `mosaic-packages`, *Settings › Environments*, make `files`. Under *Deployment branches*, allow only `main`. Add the secret `FILES_KEY` with everything in `files-key`. Then remove both files from your computer.
5. Start the workflow under *Actions › Publish › Run workflow*.
6. In `mosaic-packages-files`, *Settings › Pages*, choose the branch `main` and its top folder.

GitHub's pages may have 1 GB. That is about 1,000 packages with 10 versions of 100 kB.

## Check it yourself

```sh
python3 check.py                      # all files, without a network
python3 check.py packages/charts.toml # this one, and its repository
python3 test_publish.py               # the script that takes new files
```

It needs Python 3.11 or newer, and Git. With a `mosaic` that has `mosaic search`, `MOSAIC_PACKAGES=. mosaic search` in this folder reads the list as everybody else's will, and says what is wrong with it. The checks of pull requests use `check.py`, because no released `mosaic` has that command yet. When there is one, they will use both.
