#!/usr/bin/env bash
# Do not embed the build account or checkout location in Rust panic messages.
set -euo pipefail
cd "$(dirname "$0")/.."
flags="${CARGO_ENCODED_RUSTFLAGS:-}"
if [[ -z "$flags" && -n "${RUSTFLAGS:-}" ]]; then
    flags="${RUSTFLAGS// /$'\x1f'}"
fi
for mapping in "$HOME=/build/home" "${CARGO_HOME:-$HOME/.cargo}=/build/cargo" "$PWD=/build/altrum"; do
    flags+="${flags:+$'\x1f'}--remap-path-prefix=$mapping"
done
export CARGO_ENCODED_RUSTFLAGS="$flags"
cargo build --release --locked
