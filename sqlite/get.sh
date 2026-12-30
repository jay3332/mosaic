#!/bin/sh
# Fetches the source of SQLite into this folder, if it isn't there. For a newer one, change the address and the SHA-256 of the archive.
set -e
name=sqlite-autoconf-3550000
hash=1d9c4569215c99f8e8e1c4a8aa405a89105de45bb1ce010a6bfba9dfa74049e8
cd "$(dirname "$0")"
if [ -f sqlite3.c ] && [ -f sqlite3.h ]; then exit 0; fi
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
curl -fsSL --retry 3 -o "$work/a.tar.gz" "https://sqlite.org/2026/$name.tar.gz"
if command -v sha256sum > /dev/null; then found=$(sha256sum < "$work/a.tar.gz"); else found=$(shasum -a 256 < "$work/a.tar.gz"); fi
if [ "${found%% *}" != "$hash" ]; then
  echo "$name.tar.gz has the SHA-256 ${found%% *}, and not $hash. Nothing was kept." >&2
  exit 1
fi
(cd "$work" && tar -xzf a.tar.gz "$name/sqlite3.c" "$name/sqlite3.h")
mv "$work/$name/sqlite3.h" "$work/$name/sqlite3.c" .
