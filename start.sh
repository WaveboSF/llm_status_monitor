#!/bin/sh
set -eu
cd -- "$(dirname -- "$0")"
if [ ! -x target/release/llm-status-monitor ]; then
    cargo build --release --locked
fi
exec ./target/release/llm-status-monitor "$@"
