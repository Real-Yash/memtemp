#!/usr/bin/env bash
set -euo pipefail

export RUSTUP_HOME=/home/yash/Games/rust/rustup
export CARGO_HOME=/home/yash/Games/rust/cargo
export PATH="$CARGO_HOME/bin:$PATH"

cd "$(dirname "$0")"

if [[ ! -x target/release/memtemp ]] || [[ src/*.rs -nt target/release/memtemp ]]; then
    cargo build --release
fi

exec ./target/release/memtemp "$@"
