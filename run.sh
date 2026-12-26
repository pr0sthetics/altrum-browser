#!/bin/sh
# Launch Altrum from this checkout. Rebuilds the release binary first when it
# is missing, when ALTRUM_REBUILD=1, or when any source file, Cargo.toml,
# Cargo.lock or rust-toolchain.toml is newer than the binary, so a stale
# executable is never launched. Needs rustc >= 1.92 plus the GTK 3 and
# WebKitGTK 4.1 development files, see README.md.
set -e
cd "$(dirname "$0")"

BIN=target/release/altrum
rebuild=0
if [ ! -x "$BIN" ]; then
    echo "$BIN not found - building..." >&2
    rebuild=1
elif [ "${ALTRUM_REBUILD:-0}" = "1" ]; then
    rebuild=1
else
    inputs="src Cargo.toml Cargo.lock"
    if [ -f rust-toolchain.toml ]; then
        inputs="$inputs rust-toolchain.toml"
    fi
    if [ -n "$(find $inputs -newer "$BIN" -print -quit 2>/dev/null)" ]; then
        echo "sources are newer than $BIN - rebuilding..." >&2
        rebuild=1
    fi
fi

if [ "$rebuild" = "1" ]; then
    cargo build --release --locked
fi
exec "./$BIN" "$@"
