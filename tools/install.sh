#!/bin/sh
# Installs the command `mosaic` for Linux and macOS, or replaces it with the newest version:
#
#   curl -fsSL https://raw.githubusercontent.com/jay3332/mosaic/main/tools/install.sh | sh
#
# It writes the command, `~/.local/bin/mosaic`, and what it links native programs with, `~/.local/lib/mosaic`. It needs no administrator, and
# changes nothing else.
#
#   MOSAIC_BIN=folder    another folder for the command. The other one is then `lib/mosaic` beside that folder
#   MOSAIC_FROM=place    an address or a folder with the archives and SHA256SUMS, instead of the newest release
set -eu

from=${MOSAIC_FROM:-https://github.com/jay3332/mosaic/releases/latest/download}
bin=${MOSAIC_BIN:-$HOME/.local/bin}

say() { printf '%s\n' "$*"; }
stop() { printf 'mosaic is not installed: %s\n' "$*" >&2; exit 1; }
has() { command -v "$1" > /dev/null 2>&1; }

main() {
  case $(uname -s) in
    Linux) system=linux ;;
    Darwin) system=macos ;;
    *) stop "there is no command for $(uname -s) yet, only for Linux, macOS and Windows" ;;
  esac
  case $(uname -m) in
    x86_64 | amd64) processor=x64 ;;
    arm64 | aarch64) processor=arm64 ;;
    *) stop "there is no command for the processor $(uname -m) yet, only for x64 and arm64" ;;
  esac
  # A shell for Intel on a Mac with an Apple processor.
  if [ $system = macos ] && [ "$(sysctl -n sysctl.proc_translated 2> /dev/null || echo 0)" = 1 ]; then processor=arm64; fi
  archive=mosaic-$system-$processor.tar.gz

  # Another program could have this name.
  before=
  if [ -e "$bin/mosaic" ]; then
    before=$("$bin/mosaic" --version 2> /dev/null < /dev/null || true)
    case $before in
      "mosaic "[0-9]*) ;;
      *) stop "$bin/mosaic is another program. MOSAIC_BIN=folder takes another folder" ;;
    esac
  fi

  work=$(mktemp -d)
  trap 'rm -rf "$work"' EXIT
  trap 'exit 1' HUP INT TERM
  say "Getting $archive from $from"
  get "$archive"
  get SHA256SUMS
  check "$archive"
  tar -xzf "$work/$archive" -C "$work" || stop "$archive can't be opened"
  now=$("$work/mosaic" --version 2>&1 < /dev/null) || stop "it doesn't start on this system: $now"

  mkdir -p "$bin" || stop "$bin can't be made"
  # First beside it, so that the command is there at each moment, and whole.
  cp "$work/mosaic" "$bin/.mosaic-new" && chmod 755 "$bin/.mosaic-new" && mv -f "$bin/.mosaic-new" "$bin/mosaic" || stop "nothing can be written into $bin"
  # Those of another version don't fit.
  lib=$(cd "$bin/.." && pwd)/lib
  rm -rf "$lib/mosaic" 2> /dev/null || true
  if ! { mkdir -p "$lib" && cp -R "$work/lib/mosaic" "$lib/mosaic"; } 2> /dev/null; then
    say "Nothing can be written into $lib, so \`mosaic build\` makes pages here, and no native programs"
  fi
  if [ -n "$before" ]; then
    say "Replaced $before with $now in $bin/mosaic"
  else
    say "Installed $now as $bin/mosaic"
  fi
  case :$PATH: in
    *:"$bin":*) say "Begin with: mosaic new hello" ;;
    *)
      say "Your shell doesn't look into $bin yet. Add this line to its settings, such as ~/.profile or ~/.zshrc:"
      say "  export PATH=\"$bin:\$PATH\""
      ;;
  esac
}

# Gets a file into the folder for this work.
get() {
  case $from in
    http://* | https://*)
      if has curl; then
        curl -fsSL "$from/$1" -o "$work/$1" || missing "$1"
      elif has wget; then
        wget -q "$from/$1" -O "$work/$1" || missing "$1"
      else
        stop "neither curl nor wget is here"
      fi
      ;;
    *) cp "$from/$1" "$work/$1" 2> /dev/null || missing "$1" ;;
  esac
}
missing() {
  if [ -n "${MOSAIC_FROM:-}" ]; then stop "$from has no $1, or it can't be reached"; fi
  stop "$1 can't be loaded. There may be no release for this system yet. With Rust, this builds the command:
  cargo install --git https://github.com/jay3332/mosaic mosaic_cli"
}

check() {
  wanted=$(awk -v name="$1" '$2 == name || $2 == "*" name { print $1 }' "$work/SHA256SUMS")
  [ -n "$wanted" ] || stop "SHA256SUMS has no line for $1"
  if has sha256sum; then
    given=$(sha256sum < "$work/$1")
  elif has shasum; then
    given=$(shasum -a 256 < "$work/$1")
  else
    stop "neither sha256sum nor shasum is here, so nobody can tell whether $1 is whole"
  fi
  [ "${given%% *}" = "$wanted" ] || stop "$1 isn't the file that it should be: its SHA-256 is ${given%% *}, and not $wanted"
  say "Its checksum is right"
}

# Everything is read before anything runs.
main
