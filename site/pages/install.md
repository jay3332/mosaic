# Install Mosaic

Everything is done with one command, `mosaic`. It is there for Linux, macOS and Windows, is written into a folder of your own, and needs no administrator.

## On macOS and Linux

Run this in a terminal:

```sh
curl -fsSL https://raw.githubusercontent.com/jay3332/mosaic/main/tools/install.sh | sh
```

The command is then `~/.local/bin/mosaic`. If your shell doesn't look into this folder yet, the last lines of the answer say what to add to its settings.

## On Windows

Run this in PowerShell:

```powershell
irm https://raw.githubusercontent.com/jay3332/mosaic/main/tools/install.ps1 | iex
```

The command is then `%LOCALAPPDATA%\Programs\mosaic\mosaic.exe`, and its folder is added to your `Path`. Terminals that are open already see it when they start again. Mosaic passes its automatic tests on Windows, but hasn't been tried by hand there yet. If something is wrong, [tell us](https://github.com/jay3332/mosaic/issues).

## Your first program

```sh
mosaic new hello
cd hello
mosaic run
```

A window opens. Change the text in `src/main.mos` and save, and the window follows. With `mosaic run --target web`, the program opens in your browser. [The guide](../../docs/guide/01-first-program.md) goes on from here.

## To build programs for computers: a C compiler

`mosaic run` needs nothing else, in a window, in a browser and in a terminal, and neither does `mosaic build` for the web. Only when `mosaic build` makes a program for a computer or a terminal does it need a C compiler. Many computers have one. If yours doesn't, `mosaic` says so, and this installs it:

| System | What to do |
|---|---|
| macOS | `xcode-select --install` |
| Debian, Ubuntu | `sudo apt-get install clang` |
| Fedora | `sudo dnf install clang` |
| Arch | `sudo pacman -S clang` |
| Windows | `winget install Microsoft.VisualStudio.2022.BuildTools`, with the part “Desktop development with C++”. Then work in the “Native Tools Command Prompt” |

## Your editor and your agent

`mosaic lsp` is a language server: it completes, renames, formats and shows mistakes while you type. [This page](../../editors/README.md) says how to set up Visual Studio Code, Neovim, Helix, Zed and Sublime Text. For Claude Code and other coding agents there are [skills and a server](agents.md).

## A newer version

Run the command for your system again. It replaces the old version, and says from which to which.

## Remove it

On macOS and Linux:

```sh
rm -r ~/.local/bin/mosaic ~/.local/lib/mosaic
```

On Windows, delete the folder `%LOCALAPPDATA%\Programs\mosaic`.

## Without the installer

[The release](https://github.com/jay3332/mosaic/releases/latest) has an archive for each system, and `SHA256SUMS` with their checksums. The files aren't signed yet, so your system can stop what a browser has downloaded.

If macOS says that Apple could not verify “mosaic”, choose *Done*. Put the archive, `SHA256SUMS` and `install.sh` into a folder of their own, go there in a terminal, and run:

```sh
xattr -dr com.apple.quarantine .
MOSAIC_FROM="$PWD" sh install.sh
```

With Rust 1.90 or newer, you can build the command yourself. This takes some minutes:

```sh
cargo install --git https://github.com/jay3332/mosaic mosaic_cli
```
