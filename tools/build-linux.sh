#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
export RUSTFLAGS="--remap-path-prefix=$HOME=/home/user --remap-path-prefix=$PWD=/build"
if [ "${1-}" = --portable ]; then
    cargo zigbuild --locked --release --target x86_64-unknown-linux-gnu.2.31
    directory=target/x86_64-unknown-linux-gnu/release
else
    cargo build --release --locked
    directory=target/release
fi
version=$(sed -n 's/^version = "\([0-9.]*\)\.0"$/\1/p' Cargo.toml)
stem=LLM-Status-Monitor-${version:?}
mkdir -p release
install -m 755 "$directory/llm-status-monitor" "release/$stem-Setup-amd64.run"
tar --sort=name --mtime=@0 --owner=0 --group=0 -czf "release/$stem-linux-x86_64.tar.gz" -C "$PWD/$directory" llm-status-monitor -C "$PWD/assets" NOTICE.txt icon.png -C "$PWD" LICENSE
