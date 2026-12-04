#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")"

if [[ ! -x target/release/memtemp ]] || [[ src/*.rs -nt target/release/memtemp ]]; then
    cargo build --release
fi

exec ./target/release/memtemp "$@"
