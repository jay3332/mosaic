#!/bin/sh
# Tries `install.sh` with a folder of archives: tools/test-install.sh all
set -eu
all=$1
here=$(cd "$(dirname "$0")" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
export HOME="$work/home" MOSAIC_FROM="$all"
mkdir "$HOME"

wants() { # a text, and the command that has to say it
  text=$1
  shift
  said=$("$@" 2>&1) && ended=0 || ended=$?
  printf '%s\n-> %s\n\n' "$said" "$ended"
  case $said in *"$text"*) ;; *) echo "that doesn't say \"$text\"" && exit 1 ;; esac
}
fails() {
  wants "$@"
  [ "$ended" != 0 ] || { echo "that didn't fail" && exit 1; }
}

wants "Installed mosaic " sh "$here/install.sh"
[ "$(ls -A "$HOME/.local/bin")" = mosaic ]
wants "Replaced mosaic " sh "$here/install.sh"
[ "$(ls -A "$HOME/.local/bin")" = mosaic ]
# As it is when it comes through a pipe, in the folder of a project.
cd "$work"
wants "Begin with: mosaic new hello" env PATH="$HOME/.local/bin:$PATH" sh -c "cat '$here/install.sh' | sh"
PATH="$HOME/.local/bin:$PATH"
wants "" mosaic new hello
wants "no problems" mosaic check hello
# Linked with what came along: there is no source here, and Rust isn't asked.
mkdir no-rust
for name in cargo rustc python3; do printf '#!/bin/sh\necho "$0 was asked"\nexit 1\n' > no-rust/$name && chmod +x no-rust/$name; done
wants "" env PATH="$work/no-rust:$PATH" mosaic build hello --target terminal --out in-terminal
[ "$ended" = 0 ]
[ -x in-terminal/hello ]
wants "" env PATH="$work/no-rust:$PATH" mosaic build hello --out in-window
[ "$ended" = 0 ]
# One with the renderer for graphics cards, which is a library of its own, and what it says where that isn't.
cp -R hello with-card
{ echo 'renderer = "gpu"' && cat hello/mosaic.toml; } > with-card/mosaic.toml
wants "" env PATH="$work/no-rust:$PATH" mosaic build with-card --out with-renderer
[ "$ended" = 0 ]
find "$HOME/.local/lib/mosaic" -name libmosaic_rt_gpu.a -exec rm {} +
fails "needs the renderer for graphics cards" env PATH="$work/no-rust:$PATH" mosaic build with-card --out without-renderer

mkdir other damaged unlisted
printf '#!/bin/sh\necho other 1\n' > other/mosaic
chmod +x other/mosaic
fails "is another program" env MOSAIC_BIN="$work/other" sh "$here/install.sh"
[ "$(other/mosaic)" = "other 1" ]
cp "$all"/mosaic-*.tar.gz "$all/SHA256SUMS" damaged/
for archive in damaged/mosaic-*; do echo more >> "$archive"; done
fails "isn't the file that it should be" env MOSAIC_FROM="$work/damaged" MOSAIC_BIN="$work/new" sh "$here/install.sh"
cp "$all"/mosaic-*.tar.gz unlisted/
fails "has no SHA256SUMS" env MOSAIC_FROM="$work/unlisted" MOSAIC_BIN="$work/new" sh "$here/install.sh"
[ ! -e new ]
echo "install.sh works"
