#!/bin/sh
# Builds the runtime that `ruchy wasm` packs a program into:
# target/wasm32-wasip1/release/ruchy.wasm, with the address of the block
# for the program exported.
set -eu
cd "$(dirname "$0")/.."
cargo rustc --release --bin ruchy --target wasm32-wasip1 -- \
    -C link-arg=--export=ruchy_program -C link-arg=-zstack-size=67108864
